use super::*;

pub(super) fn offline_shutdown(
    cmd: UiCommand,
    rollback_unconfirmed: bool,
    game_running: impl FnOnce() -> bool,
) -> bool {
    let (reply, shutdown, message) = match cmd {
        UiCommand::RestoreBarrier(tx) => {
            (tx, false, "连接中断，无法确认修改状态，请关闭游戏后重试")
        }
        UiCommand::Shutdown(tx) => (tx, true, "游戏仍在运行，请等待重新连接或关闭游戏"),
        _ => return false,
    };
    if rollback_unconfirmed && game_running() {
        let _ = reply.send(Err(message.into()));
        return false;
    }
    let _ = reply.send(Ok(()));
    shutdown
}

impl<T: TrainerTransport> Connection<'_, T> {
    pub(super) fn dispatch(&mut self, cmd: UiCommand) -> Flow {
        let WorkerContext { state, version, .. } = self.ctx;
        let service = self.service;
        let session = match &cmd {
            UiCommand::RunAction { seq, .. } | UiCommand::SetFeature { seq, .. } => {
                let g = state.lock().unwrap_or_else(|e| e.into_inner());
                let global = matches!(
                    &cmd,
                    UiCommand::RunAction {
                        cmd: ActionCommand::RollbackAll,
                        ..
                    }
                );
                let Some(session) = g.session_for_write(*seq, global) else {
                    drop(g);
                    if matches!(
                        cmd,
                        UiCommand::RunAction {
                            cmd: ActionCommand::BossChallenge { .. },
                            ..
                        }
                    ) {
                        update_shared(state, version, |g| {
                            g.snap.boss_busy = false;
                            true
                        });
                    }
                    return Flow::Next;
                };
                self.worker.rollback_unconfirmed = true;
                session
            }
            _ => 0,
        };
        match cmd {
            UiCommand::RestoreBarrier(reply) => {
                let result = if self.challenge_in_flight.is_some() {
                    Err("挑战尚未结束，请稍后重试".into())
                } else {
                    Ok(())
                };
                let _ = reply.send(result);
            }
            UiCommand::HudChanged => {
                // Reset the subscription even if a rapid off/on was coalesced.
                if let Some(stream) = &self.stream {
                    stream.configure(0, false);
                }
                self.last_target_poll = Instant::now() - Duration::from_secs(1);
            }
            UiCommand::RefreshBosses => {
                self.last_boss_poll = Instant::now() - Duration::from_secs(10);
            }
            UiCommand::Shutdown(done_tx) => match service.run_action(ActionCommand::RollbackAll) {
                Ok(()) => {
                    return Flow::Shutdown(done_tx);
                }
                Err(e) => {
                    let _ = done_tx.send(Err(e.to_string()));
                    if !service.transport().is_connected() {
                        return Flow::Reconnect;
                    }
                }
            },
            UiCommand::SetFeature {
                seq,
                id,
                value,
                toast_on_ok,
            } => {
                let m = state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .snap
                    .memory
                    .clone();
                if let Err(err) = apply_feature(service, session, id, value.clone(), &m) {
                    return self.reject(seq, err, Some((id, value)), false);
                } else {
                    self.acknowledge(seq, Some(id), toast_on_ok);
                }
            }
            UiCommand::RunAction {
                seq,
                cmd: action,
                night,
                toast_on_ok,
            } => {
                let challenge = match &action {
                    ActionCommand::BossChallenge { rematch, .. } => Some(*rematch),
                    _ => None,
                };
                let expected = (!matches!(action, ActionCommand::RollbackAll)).then_some(session);
                if let Err(err) = service.run_action_for_session(action, expected, night) {
                    return self.reject(seq, err, None, challenge.is_some());
                } else {
                    self.acknowledge(seq, None, toast_on_ok);
                    if expected.is_none() {
                        self.worker.rollback_unconfirmed = false;
                    }
                    if let Some(rematch) = challenge {
                        self.challenge_in_flight = Some((session, rematch));
                    }
                }
            }
        }
        Flow::Next
    }

    fn reject(
        &self,
        seq: u64,
        err: er_trainer_core::TrainerError,
        feature: Option<(FeatureId, FeatureValue)>,
        challenge: bool,
    ) -> Flow {
        let disconnected = matches!(err, er_trainer_core::TrainerError::Transport(_));
        let msg = err.to_string();
        update_shared(&self.ctx.state, &self.ctx.version, |g| {
            g.failed_feature = feature.as_ref().map(|(id, _)| *id);
            g.snap.last_notice = Some(msg);
            if challenge {
                g.snap.boss_busy = false;
                g.snap.defeated_flags = None;
            }
            if disconnected {
                reset_disconnected_locked(g, &self.ctx.hud.signal);
            } else {
                g.pending.clear_up_to(seq);
                if let Some((id, value)) = feature
                    && !g.pending.bools.contains_key(&id)
                    && g.pending.rollback_seq.is_none()
                {
                    g.snap.memory.reject_enable(id, &value);
                }
            }
            true
        });
        if disconnected {
            Flow::Reconnect
        } else {
            Flow::Next
        }
    }

    fn acknowledge(&self, seq: u64, feature: Option<FeatureId>, toast_on_ok: Option<String>) {
        update_shared(&self.ctx.state, &self.ctx.version, |g| {
            g.pending.clear_up_to(seq);
            let mut changed = false;
            if feature.is_some() && g.failed_feature == feature {
                g.failed_feature = None;
                changed = g.snap.last_notice.take().is_some();
            }
            if let Some(toast) = toast_on_ok {
                set_toast_locked(g, toast);
                changed = true;
            }
            changed
        });
    }
}
