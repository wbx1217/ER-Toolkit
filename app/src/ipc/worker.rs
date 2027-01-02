use super::*;
mod commands;
mod telemetry;
#[cfg(test)]
mod tests;

const TELEMETRY_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Default)]
struct WorkerState {
    boss_flags: Option<Vec<u32>>,
    all_item_ids: Option<Vec<u32>>,
    name_sync_done: bool,
    attempted_name_ids: HashSet<u32>,
    empty_name_batches: u8,
    // A broken pipe is not proof that the game-side cleanup has run.
    rollback_unconfirmed: bool,
}

struct Connection<'a, T: TrainerTransport> {
    ctx: &'a WorkerContext,
    service: &'a TrainerService<T>,
    worker: &'a mut WorkerState,
    stream: Option<er_hud_link::Subscription>,
    last_boss_poll: Instant,
    last_telemetry_poll: Instant,
    last_target_poll: Instant,
    last_name_sync_try: Option<Instant>,
    last_session_id: u64,
    prev_in_world: bool,
    ready_for_hud: bool,
    caps_fetched_in_world: bool,
    first_world: bool,
    challenge_in_flight: Option<(u64, bool)>,
}

enum Flow {
    Next,
    Reconnect,
    Shutdown(mpsc::SyncSender<Result<(), String>>),
}

impl<'a, T: TrainerTransport> Connection<'a, T> {
    fn new(
        ctx: &'a WorkerContext,
        service: &'a TrainerService<T>,
        worker: &'a mut WorkerState,
        stream: Option<er_hud_link::Subscription>,
    ) -> Self {
        let due = Instant::now() - Duration::from_secs(10);
        Self {
            ctx,
            service,
            worker,
            stream,
            last_boss_poll: due,
            last_telemetry_poll: due,
            last_target_poll: due,
            last_name_sync_try: None,
            last_session_id: 0,
            prev_in_world: false,
            ready_for_hud: false,
            caps_fetched_in_world: false,
            first_world: true,
            challenge_in_flight: None,
        }
    }

    fn poll_hud(&mut self) -> Option<Duration> {
        let WorkerContext { state, hud, .. } = self.ctx;
        let service = self.service;
        let active = self.ready_for_hud && hud.active.load(Ordering::Acquire);
        if let Some(stream) = &self.stream {
            stream.configure(
                if active { HUD_POLL_MS } else { 0 },
                hud.dynamic.load(Ordering::Acquire),
            );
        }
        let wait_dur = if active && self.stream.is_none() {
            // Older DLLs and fake_hook only implement request/reply.
            let poll_dur = Duration::from_millis(HUD_POLL_MS);
            if self.last_target_poll.elapsed() >= poll_dur {
                self.last_target_poll = Instant::now();
                match service.transport().send(HookRequest::GetTargetSnapshot) {
                    Ok(HookResponse::Target(next_target)) => {
                        if let Ok(mut g) = state.lock() {
                            receive_target(&mut g, hud, self.last_session_id, next_target);
                        }
                    }
                    Ok(_) => {}
                    Err(_) => {
                        return None;
                    }
                }
            }
            let tel_rem = TELEMETRY_INTERVAL.saturating_sub(self.last_telemetry_poll.elapsed());
            let tgt_rem = poll_dur.saturating_sub(self.last_target_poll.elapsed());
            tel_rem.min(tgt_rem).max(Duration::from_millis(5))
        } else {
            if !active && let Ok(mut g) = state.lock() {
                clear_target_locked(&mut g, &hud.signal);
            }
            TELEMETRY_INTERVAL
                .saturating_sub(self.last_telemetry_poll.elapsed())
                .max(Duration::from_millis(10))
        };
        Some(wait_dur)
    }
}

impl WorkerContext {
    fn disconnected(&self) {
        self.game_pid.store(0, Ordering::Release);
        update_shared(&self.state, &self.version, |g| {
            reset_disconnected_locked(g, &self.hud.signal)
        });
    }

    fn subscribe(&self, server_pid: Option<u32>) -> Option<er_hud_link::Subscription> {
        let WorkerContext {
            game_pid,
            state,
            hud,
            ..
        } = self;
        game_pid.store(server_pid.unwrap_or(0), Ordering::Release);
        server_pid.and_then(|pid| {
            let state = state.clone();
            let hud = hud.clone();
            er_hud_link::Subscription::open(pid, move |session, target| {
                if let Ok(mut g) = state.lock() {
                    receive_target(&mut g, &hud, session, target);
                }
            })
        })
    }
}

pub(super) fn worker_loop(ctx: WorkerContext, rx: mpsc::Receiver<UiCommand>) {
    let WorkerContext {
        state,
        version,
        game_pid,
        hud,
        ..
    } = &ctx;
    let service = TrainerService::new(NamedPipeTransport::new());
    let mut worker = WorkerState::default();
    loop {
        if !service.transport().try_connect() {
            game_pid.store(0, Ordering::Release);
            update_shared(state, version, |g| {
                let mut changed = reset_disconnected_locked(g, &hud.signal);
                if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                    g.toast_until = None;
                    g.snap.toast = None;
                    changed = true;
                }
                changed
            });
            match rx.recv_timeout(Duration::from_millis(1500)) {
                Ok(cmd) => {
                    if commands::offline_shutdown(
                        cmd,
                        worker.rollback_unconfirmed,
                        gracevault_core::auto_backup::detect_game_running,
                    ) {
                        return;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                _ => {}
            }
            continue;
        }
        // Do NOT mark `connected = true` until the first telemetry snapshot arrives.
        let stream = ctx.subscribe(service.transport().server_pid());
        let mut connection = Connection::new(&ctx, &service, &mut worker, stream);
        let mut pending_cmd: Option<UiCommand> = None;
        'connected: loop {
            while let Some(cmd) = pending_cmd.take().or_else(|| rx.try_recv().ok()) {
                match connection.dispatch(cmd) {
                    Flow::Next => {}
                    Flow::Reconnect => break 'connected,
                    Flow::Shutdown(reply) => {
                        service.transport().disconnect();
                        let _ = reply.send(Ok(()));
                        return;
                    }
                }
            }
            if !service.transport().is_connected() {
                break;
            }
            if connection.last_telemetry_poll.elapsed() >= TELEMETRY_INTERVAL {
                connection.last_telemetry_poll = Instant::now();
                let Ok(snap) = service.telemetry() else { break };
                connection.sync(snap);
            }
            let Some(wait_dur) = connection.poll_hud() else {
                break;
            };
            match rx.recv_timeout(wait_dur) {
                Ok(cmd) => pending_cmd = Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        service.transport().disconnect();
        ctx.disconnected();
        drop(connection);
        std::thread::sleep(Duration::from_millis(1500));
    }
}
