use super::*;
use crate::ipc::tests::test_client;
use er_trainer_core::transport::TransportError;

struct Respond<F>(F);
impl<F: Fn(HookRequest) -> HookResponse + Send + Sync> TrainerTransport for Respond<F> {
    fn is_connected(&self) -> bool {
        true
    }
    fn send(&self, req: HookRequest) -> Result<HookResponse, TransportError> {
        Ok((self.0)(req))
    }
}

fn context(client: &TrainerClient) -> WorkerContext {
    WorkerContext {
        state: client.state.clone(),
        version: client.version.clone(),
        names_version: client.names_version.clone(),
        game_pid: client.game_pid.clone(),
        boss_tab_active: client.boss_tab_active.clone(),
        item_tab_enabled: client.item_tab_enabled.clone(),
        hud: client.hud.clone(),
        catalogs: Default::default(),
    }
}

fn world(session_id: u64) -> TelemetrySnapshot {
    TelemetrySnapshot {
        session_id,
        in_world: true,
        ..Default::default()
    }
}

#[test]
fn switching_characters_discards_old_writes_before_transport() {
    let (client, rx) = test_client();
    let ctx = context(&client);
    let service = TrainerService::new(Respond(|_| panic!("stale command reached transport")));
    let mut worker = WorkerState::default();
    let mut conn = Connection::new(&ctx, &service, &mut worker, None);
    conn.publish(world(1));
    assert_eq!(client.toggle_bool(ids::GOD_MODE, None), Some(true));
    conn.publish(world(2));
    assert!(matches!(conn.dispatch(rx.try_recv().unwrap()), Flow::Next));
    assert!(!conn.worker.rollback_unconfirmed);
    assert!(client.memory().enabled(ids::GOD_MODE));
}

#[test]
fn rejected_enable_preserves_newer_clicks_until_ack() {
    let (client, rx) = test_client();
    let ctx = context(&client);
    let first = AtomicBool::new(true);
    let service = TrainerService::new(Respond(move |req| {
        assert!(matches!(
            req,
            HookRequest::SessionFeature {
                session_id: 1,
                id: ids::GOD_MODE,
                ..
            }
        ));
        if first.swap(false, Ordering::Relaxed) {
            HookResponse::Error("failed".into())
        } else {
            HookResponse::Ack
        }
    }));
    let mut worker = WorkerState::default();
    let mut conn = Connection::new(&ctx, &service, &mut worker, None);
    conn.publish(world(1));
    for next in [true, false, true] {
        assert_eq!(client.toggle_bool(ids::GOD_MODE, None), Some(next));
    }
    conn.dispatch(rx.try_recv().unwrap());
    assert!(client.memory().enabled(ids::GOD_MODE));
    assert!(client.snapshot().last_notice.is_some());
    assert_eq!(
        ctx.state.lock().unwrap().pending.bools[&ids::GOD_MODE],
        (true, 3)
    );
    for cmd in rx.try_iter() {
        conn.dispatch(cmd);
    }
    assert!(ctx.state.lock().unwrap().pending.bools.is_empty());
    assert!(client.snapshot().last_notice.is_none());
}

#[test]
fn restore_waits_for_challenge_and_failed_rollback_keeps_worker_alive() {
    let (client, _) = test_client();
    let ctx = context(&client);
    let service = TrainerService::new(Respond(|req| {
        assert!(matches!(
            req,
            HookRequest::RunAction(ActionCommand::RollbackAll)
        ));
        HookResponse::Error("pending".into())
    }));
    let mut worker = WorkerState::default();
    let mut conn = Connection::new(&ctx, &service, &mut worker, None);
    conn.challenge_in_flight = Some((1, true));
    for busy in [true, false] {
        let (tx, rx) = mpsc::sync_channel(1);
        assert!(matches!(
            conn.dispatch(UiCommand::RestoreBarrier(tx)),
            Flow::Next
        ));
        assert_eq!(rx.try_recv().unwrap().is_err(), busy);
        conn.challenge_in_flight = None;
    }
    let (tx, rx) = mpsc::sync_channel(1);
    assert!(matches!(conn.dispatch(UiCommand::Shutdown(tx)), Flow::Next));
    assert!(rx.try_recv().unwrap().is_err());
}

#[test]
fn offline_restore_and_shutdown_require_cleanup_or_game_exit() {
    for unconfirmed in [true, false] {
        for running in [true, false] {
            for shutdown in [true, false] {
                let (tx, rx) = mpsc::sync_channel(1);
                let cmd = if shutdown {
                    UiCommand::Shutdown(tx)
                } else {
                    UiCommand::RestoreBarrier(tx)
                };
                let exit = commands::offline_shutdown(cmd, unconfirmed, || {
                    assert!(unconfirmed);
                    running
                });
                let allowed = !(unconfirmed && running);
                assert_eq!(rx.try_recv().unwrap().is_ok(), allowed);
                assert_eq!(exit, allowed && shutdown);
            }
        }
    }
}
