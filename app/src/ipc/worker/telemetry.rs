use super::*;

pub(super) struct Replay {
    memory: TrainerMemory,
    changes: Vec<(FeatureId, bool)>,
    resume_hud: bool,
}

impl<T: TrainerTransport> Connection<'_, T> {
    pub(super) fn sync(&mut self, snap: TelemetrySnapshot) {
        let in_world = snap.in_world;
        let session_id = snap.session_id;
        self.check_challenge(session_id);
        let replay = self.publish(snap);
        if self.ready_for_hud {
            self.fetch_capabilities();
        }
        if let Some(replay) = replay {
            self.replay(session_id, replay);
        }
        if in_world {
            self.sync_names();
            self.poll_bosses(session_id);
        }
    }

    fn check_challenge(&mut self, session_id: u64) {
        let WorkerContext { state, version, .. } = self.ctx;
        let service = self.service;
        if let Some((expected_session, rematch)) = self.challenge_in_flight {
            let response = service.transport().send(HookRequest::BossProgress);
            if !matches!(response, Ok(HookResponse::BossPending)) {
                self.challenge_in_flight = None;
                self.last_boss_poll = Instant::now() - Duration::from_secs(10);
                update_shared(state, version, |g| {
                    g.snap.boss_busy = false;
                    g.snap.defeated_flags = None;
                    match response {
                        Ok(HookResponse::Ack) if session_id == expected_session => {
                            set_toast_locked(
                                g,
                                if rematch {
                                    "已到达，Boss 已重置"
                                } else {
                                    "已到达目标位置"
                                }
                                .into(),
                            )
                        }
                        Ok(HookResponse::Error(msg)) => g.snap.last_notice = Some(msg),
                        _ => g.snap.last_notice = Some("无法确认传送结果，请检查所在位置".into()),
                    }
                    true
                });
            }
        }
    }

    pub(super) fn publish(&mut self, mut snap: TelemetrySnapshot) -> Option<Replay> {
        let WorkerContext {
            state,
            version,
            hud,
            ..
        } = self.ctx;
        let in_world = snap.in_world;
        let session_id = snap.session_id;
        let switched_char = in_world
            && snap.session_id != 0
            && self.last_session_id != 0
            && snap.session_id != self.last_session_id;
        if in_world && snap.session_id != 0 {
            self.last_session_id = snap.session_id;
        }
        let left_world = !in_world && self.prev_in_world;
        let entered_world = in_world && !self.prev_in_world;
        self.prev_in_world = in_world;
        self.ready_for_hud = in_world && session_id != 0;

        if switched_char || entered_world {
            self.last_boss_poll = Instant::now() - Duration::from_secs(10);
        }

        if switched_char || left_world {
            if let Some(stream) = &self.stream {
                stream.configure(0, false);
            }
            self.caps_fetched_in_world = false;
        }
        let mut restore = None;
        update_shared(state, version, |g| {
            let mut changed = !g.snap.connected;
            let entering = in_world
                && session_id != 0
                && (!g.snap.ready() || g.snap.telemetry.session_id != session_id);
            if entering && !g.closing && !g.restoring_save {
                let resume_hud = self.first_world;
                self.first_world = false;
                if let Some(m) = g.snap.begin_world(session_id) {
                    let changes = m.changes(&snap);
                    for &(id, on) in &changes {
                        m.apply(&mut snap, id, on);
                    }
                    restore = Some(Replay {
                        memory: m,
                        changes,
                        resume_hud,
                    });
                }
            }
            if switched_char || left_world || session_id == 0 {
                clear_target_locked(g, &hud.signal);
            }
            if switched_char
                || entered_world
                || left_world
                || g.snap.telemetry.session_id != snap.session_id
            {
                changed |= g.snap.defeated_flags.take().is_some();
                g.invalidate_commands();
            }
            g.pending.apply_to(&mut snap);
            if g.snap.telemetry != snap {
                changed = true;
            }
            if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                g.toast_until = None;
                g.snap.toast = None;
                changed = true;
            }
            g.snap.connected = true;
            g.snap.telemetry = snap;
            changed
        });
        restore
    }

    fn fetch_capabilities(&mut self) {
        let WorkerContext { state, version, .. } = self.ctx;
        let service = self.service;
        if !self.caps_fetched_in_world
            && let Ok(caps) = service.capabilities()
        {
            self.caps_fetched_in_world = true;
            let map: HashMap<FeatureId, FeatureCapability> =
                caps.into_iter().map(|c| (c.id, c)).collect();
            update_shared(state, version, |g| {
                let changed = g.snap.capabilities != map;
                g.snap.capabilities = map;
                changed
            });
        }
    }

    fn replay(&mut self, session_id: u64, replay: Replay) {
        let WorkerContext { state, version, .. } = self.ctx;
        let service = self.service;
        let Replay {
            memory: m,
            changes,
            resume_hud,
        } = replay;
        let mut ok = usize::from(resume_hud && m.enabled(ids::TARGET_HUD));
        let mut failed = 0;
        let mut failed_off = 0;
        for (id, on) in changes {
            let requested = m.value(id, on);
            let available = {
                let g = state.lock().unwrap_or_else(|e| e.into_inner());
                if g.closing
                    || g.restoring_save
                    || g.snap.memory.enabled(id) != on
                    || g.snap.memory.value(id, on) != requested
                {
                    continue;
                }
                !on || g.snap.is_feature_available(id)
            };
            let result = if available {
                self.worker.rollback_unconfirmed = true;
                apply_feature(service, session_id, id, requested.clone(), &m)
            } else {
                Err(er_trainer_core::TrainerError::InvalidInput(
                    "当前功能不可用",
                ))
            };
            if result.is_ok() {
                ok += usize::from(on);
            } else if on {
                if !matches!(result, Err(er_trainer_core::TrainerError::Transport(_))) {
                    update_shared(state, version, |g| {
                        g.snap.memory.reject_enable(id, &requested);
                        true
                    });
                }
                failed += 1;
            } else {
                failed_off += 1;
            }
            if !service.transport().is_connected() {
                break;
            }
        }
        if ok + failed + failed_off > 0 {
            update_shared(state, version, |g| {
                let msg = if failed_off > 0 {
                    format!("已自动开启 {ok} 项，{} 项设置未生效", failed + failed_off)
                } else if failed == 0 {
                    format!("已自动开启 {ok} 项功能")
                } else {
                    format!("已自动开启 {ok} 项，{failed} 项开启失败")
                };
                set_toast_locked(g, msg);
                true
            });
            self.last_telemetry_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    fn sync_names(&mut self) {
        let WorkerContext {
            state,
            item_tab_enabled,
            catalogs,
            names_version,
            ..
        } = self.ctx;
        let service = self.service;
        if item_tab_enabled.load(Ordering::Acquire)
            && !self.worker.name_sync_done
            && self
                .last_name_sync_try
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(600))
        {
            self.last_name_sync_try = Some(Instant::now());
            let ids_ref = self
                .worker
                .all_item_ids
                .get_or_insert_with(|| catalogs.items().all().iter().map(|i| i.id).collect());
            let batch: Vec<u32> = state
                .lock()
                .map(|g| {
                    ids_ref
                        .iter()
                        .copied()
                        .filter(|id| {
                            !g.localized_names.contains_key(id)
                                && !self.worker.attempted_name_ids.contains(id)
                        })
                        .take(NAME_SYNC_BATCH_SIZE)
                        .collect()
                })
                .unwrap_or_default();
            if batch.is_empty() {
                self.worker.name_sync_done = true;
            } else if let Ok(HookResponse::LocalizedNames(pairs)) = service
                .transport()
                .send(HookRequest::FetchLocalizedNames(batch.clone()))
            {
                if pairs.is_empty() {
                    self.worker.empty_name_batches =
                        self.worker.empty_name_batches.saturating_add(1);
                    if self.worker.empty_name_batches >= 3 {
                        self.worker.name_sync_done = true;
                    }
                } else {
                    self.worker.empty_name_batches = 0;
                    for id in batch {
                        self.worker.attempted_name_ids.insert(id);
                    }
                    let cjk_pairs: Vec<(u32, String)> = pairs
                        .into_iter()
                        .filter(|(_, name)| has_cjk(name))
                        .collect();
                    if !cjk_pairs.is_empty() {
                        let saved_map = state.lock().ok().map(|mut g| {
                            for (id, name) in cjk_pairs {
                                g.localized_names.insert(id, name);
                            }
                            g.localized_names.clone()
                        });
                        if let Some(m) = saved_map {
                            config::save_zhocn_cache(&m);
                            names_version.fetch_add(1, Ordering::Release);
                        }
                    }
                }
            }
        }
    }

    fn poll_bosses(&mut self, session_id: u64) {
        let WorkerContext {
            state,
            version,
            boss_tab_active,
            catalogs,
            ..
        } = self.ctx;
        let service = self.service;
        if boss_tab_active.load(Ordering::Acquire)
            && self.last_boss_poll.elapsed() >= Duration::from_secs(2)
        {
            self.last_boss_poll = Instant::now();
            let flags_ref = self
                .worker
                .boss_flags
                .get_or_insert_with(|| catalogs.bosses().status_flags());
            let defeated = service.boss_flags(session_id, flags_ref).ok().map(|flags| {
                flags
                    .into_iter()
                    .filter_map(|(f, set)| set.then_some(f))
                    .collect()
            });
            update_shared(state, version, |g| {
                let changed = g.snap.defeated_flags != defeated;
                g.snap.defeated_flags = defeated;
                changed
            });
        }
    }
}
