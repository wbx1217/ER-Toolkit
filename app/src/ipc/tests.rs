use super::*;

pub(crate) fn test_client() -> (TrainerClient, mpsc::Receiver<UiCommand>) {
    let (tx, rx) = mpsc::channel();
    let client = TrainerClient {
        state: Default::default(),
        version: Default::default(),
        names_version: Default::default(),
        game_pid: Default::default(),
        boss_tab_active: Default::default(),
        item_tab_enabled: Default::default(),
        hud: HudPollControl {
            signal: HudSignal {
                version: Default::default(),
                wake: async_channel::bounded(1).0,
            },
            active: Default::default(),
            dynamic: Default::default(),
        },
        tx,
    };
    (client, rx)
}

#[test]
fn hud_wakes_once_for_latest_value_rejects_stale_session_and_closes_on_disconnect() {
    let (mut client, _rx) = test_client();
    let (wake, events) = async_channel::bounded(1);
    client.hud.signal.wake = wake;
    client.set_hud_active(true);
    let mut g = client.state.lock().unwrap();
    g.snap.connected = true;
    g.snap.telemetry.in_world = true;
    g.snap.telemetry.session_id = 77;
    let mut enemy = crate::hud::sample_preview_target();
    receive_target(&mut g, &client.hud, 76, Some(enemy.clone()));
    assert!(events.is_empty());
    receive_target(&mut g, &client.hud, 77, Some(enemy.clone()));
    enemy.hp -= 1;
    receive_target(&mut g, &client.hud, 77, Some(enemy.clone()));
    assert_eq!(events.len(), 1);
    events.try_recv().unwrap();
    assert_eq!(g.target.as_ref(), Some(&enemy));
    receive_target(&mut g, &client.hud, 77, Some(enemy));
    assert!(events.is_empty());
    reset_disconnected_locked(&mut g, &client.hud.signal);
    assert!(g.target.is_none());
    assert!(events.try_recv().is_ok());
}

#[test]
fn switching_slots_shares_even_non_persisted_toggles_and_speed() {
    let (client, _) = test_client();
    let mut snap = client.snapshot();
    snap.memory.remember(ids::GOD_MODE, false);
    snap.memory.set(ids::GOD_MODE, 1.0);
    snap.memory.set(ids::INFINITE_GREAT_RUNE, 1.0);
    snap.memory.set(ids::PLAYER_SPEED, 1.5);
    for session in [11, 22, 11] {
        assert!(snap.begin_world(0).is_none());
        let prefs = snap.begin_world(session).unwrap();
        assert!(prefs.enabled(ids::GOD_MODE));
        assert!(prefs.enabled(ids::INFINITE_GREAT_RUNE));
        assert_eq!(prefs.last(ids::PLAYER_SPEED), Some(1.5));
    }
}

#[test]
fn offline_edits_never_queue_game_writes_and_manual_resets_clear_memory() {
    let (c, rx) = test_client();
    assert_eq!(c.toggle_bool(ids::NO_RUNE_LOSS, None), Some(true));
    c.set_float(ids::OUTGOING_DAMAGE_MULT, 5.);
    c.set_int(ids::LIGHT_MODE, 2);
    c.toggle_bool(ids::AUTO_PICKUP, None);
    c.toggle_bool(ids::AUTO_PICKUP_SKIP_MINE_STONES, None);
    c.toggle_pickup_mask_bit(pickup_mask::ENEMY_DROPS);
    c.set_float(ids::AUTO_PICKUP_RANGE, 8.);
    c.adjust_int(ids::SCADUTREE_BLESSING, 1, 0, 20);
    c.run_action(ActionCommand::AddRunes(100));
    let snap = c.snapshot();
    assert_eq!(snap.count(TrainerTab::Basic), 2);
    assert_eq!(snap.count(TrainerTab::Enhancements), 2);
    assert_eq!(snap.telemetry.auto_pickup_range, 8.);
    assert_eq!(
        snap.telemetry.auto_pickup_mask,
        pickup_mask::DEFAULT | pickup_mask::ENEMY_DROPS
    );
    c.run_action(ActionCommand::RollbackAll);
    assert_eq!(c.snapshot().count(TrainerTab::Basic), 0);
    assert_eq!(c.snapshot().count(TrainerTab::Enhancements), 0);
    assert_eq!(c.snapshot().memory.last(ids::LIGHT_MODE), Some(2.));
    assert!(rx.try_recv().is_err());
}

#[test]
fn unified_reset_queues_one_rollback_for_both_groups() {
    let (c, rx) = test_client();
    {
        let mut g = c.state.lock().unwrap();
        g.snap.connected = true;
        g.snap.telemetry.in_world = true;
        g.snap.telemetry.session_id = 3;
        g.snap.telemetry.active_toggles = vec![ids::GOD_MODE, ids::AUTO_PICKUP];
        g.snap.telemetry.damage_in_mult = 0.;
        g.snap.memory.set(ids::AUTO_PICKUP, 1.);
    }
    c.run_action(ActionCommand::RollbackAll);
    let UiCommand::RunAction {
        seq,
        cmd: ActionCommand::RollbackAll,
        ..
    } = rx.try_recv().unwrap()
    else {
        panic!()
    };
    assert!(rx.try_recv().is_err());
    assert_eq!(c.snapshot().count(TrainerTab::Enhancements), 0);
    let mut g = c.state.lock().unwrap();
    assert_eq!(g.session_for_command(seq), Some(3));
    g.invalidate_commands();
    assert_eq!(g.session_for_command(seq), None);
    assert_eq!(g.session_for_write(seq, true), Some(0));
    g.disconnected_through = seq;
    assert_eq!(g.session_for_write(seq, true), None);
}

#[test]
fn restore_pause_blocks_writes_without_forgetting_settings() {
    let (c, rx) = test_client();
    {
        let mut g = c.state.lock().unwrap();
        g.snap.connected = true;
        g.snap.telemetry.in_world = true;
        g.snap.telemetry.session_id = 3;
        g.snap.memory.set(ids::TARGET_HUD, 1.);
        g.snap.memory.set(ids::AUTO_PICKUP, 1.);
    }
    let pause = c.pause_for_restore();
    c.run_action(ActionCommand::AddRunes(10));
    c.adjust_int(ids::SCADUTREE_BLESSING, 1, 0, 20);
    assert!(c.toggle_bool(ids::INF_HP, None).is_none());
    assert!(rx.try_recv().is_err());
    assert!(c.state.lock().unwrap().restoring_save);
    drop(pause);
    let mut g = c.state.lock().unwrap();
    assert!(!g.restoring_save);
    assert!(g.snap.hud_enabled());
    assert!(g.snap.begin_world(0).is_none());
    assert!(g.snap.begin_world(4).unwrap().enabled(ids::AUTO_PICKUP));
}

#[test]
fn pickup_parameters_precede_enable_and_share_the_character_session() {
    #[derive(Default)]
    struct Log(Mutex<Vec<(FeatureId, FeatureValue)>>);
    impl TrainerTransport for Log {
        fn is_connected(&self) -> bool {
            true
        }
        fn send(
            &self,
            req: HookRequest,
        ) -> Result<HookResponse, er_trainer_core::transport::TransportError> {
            let HookRequest::SessionFeature {
                session_id: 9,
                id,
                value,
            } = req
            else {
                panic!()
            };
            self.0.lock().unwrap().push((id, value));
            Ok(HookResponse::Ack)
        }
    }
    let service = TrainerService::new(Log::default());
    let mut m = TrainerMemory::default();
    m.set(ids::AUTO_PICKUP_RANGE, 5.);
    apply_feature(&service, 9, ids::AUTO_PICKUP, FeatureValue::Bool(true), &m).unwrap();
    let sent = service.transport().0.lock().unwrap();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[0], (ids::AUTO_PICKUP_RANGE, FeatureValue::Float(5.)));
    assert_eq!(sent[3], (ids::AUTO_PICKUP, FeatureValue::Bool(true)));
}

#[test]
fn boss_clicks_require_a_current_known_snapshot_and_reserve_the_queue_once() {
    let (client, rx) = test_client();
    {
        let mut g = client.state.lock().unwrap();
        g.snap.connected = true;
        g.snap.telemetry.in_world = true;
        g.snap.telemetry.session_id = 2;
    }
    client.challenge(2, 14000800, true, false);
    client.state.lock().unwrap().snap.defeated_flags = Some(HashSet::from([14000800]));
    client.challenge(1, 14000800, true, false);
    client.challenge(2, 16000800, true, false);
    assert!(rx.try_recv().is_err());
    client.challenge(2, 14000800, true, false);
    client.challenge(2, 14000800, true, false);
    assert!(matches!(
        rx.try_recv(),
        Ok(UiCommand::RunAction {
            cmd: ActionCommand::BossChallenge {
                boss: 14000800,
                rematch: true
            },
            ..
        })
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn slow_rollback_waits_for_the_real_reply_and_propagates_failure() {
    let (client, rx) = test_client();
    let waiter = std::thread::spawn(move || client.shutdown_and_rollback());
    let UiCommand::Shutdown(reply) = rx.recv_timeout(Duration::from_secs(5)).unwrap() else {
        panic!("shutdown request missing")
    };
    std::thread::sleep(Duration::from_millis(550));
    assert!(!waiter.is_finished());
    reply.send(Err("pending".into())).unwrap();
    assert_eq!(waiter.join().unwrap(), Err("pending".into()));
}

#[test]
fn queued_write_expires_on_disconnect_or_character_change() {
    let mut state = SharedState::default();
    state.snap.connected = true;
    state.snap.telemetry.session_id = 1;
    let first = state.pending.alloc_seq();
    let queued = state.pending.alloc_seq();
    assert_eq!(state.session_for_command(first), Some(1));
    reset_disconnected_locked(
        &mut state,
        &HudSignal {
            version: Default::default(),
            wake: async_channel::bounded(1).0,
        },
    );
    assert_eq!(state.session_for_command(queued), None);
    state.snap.connected = true;
    state.snap.telemetry.session_id = 2;
    assert_eq!(state.session_for_command(queued), None);
    let fresh = state.pending.alloc_seq();
    assert_eq!(state.session_for_command(fresh), Some(2));
    state.invalidate_commands();
    state.snap.telemetry.session_id = 3;
    assert_eq!(state.session_for_command(fresh), None);
}

#[test]
fn parry_preset_survives_stale_snapshot_until_rollback() {
    use er_protocol::parry_display::{ANALYSIS, PRACTICE};
    let mut pending = PendingOverrides::default();
    let seq = pending.alloc_seq();
    pending.parry_display = Some((ANALYSIS, seq));
    let mut snap = TelemetrySnapshot::default();
    pending.apply_to(&mut snap);
    assert_eq!(snap.parry_display, ANALYSIS);
    pending.rollback_seq = Some(pending.alloc_seq());
    pending.apply_to(&mut snap);
    assert_eq!(snap.parry_display, PRACTICE);
}

#[test]
fn pending_overrides_isolate_fields_and_preserve_newer_clicks() {
    let mut pending = PendingOverrides::default();
    let seq1 = pending.alloc_seq();
    pending.bools.insert(ids::GOD_MODE, (true, seq1));
    let seq2 = pending.alloc_seq();
    pending.player_speed = Some((2.0, seq2));

    // Incoming stale telemetry has everything off and blessing updated by game.
    let mut snap = TelemetrySnapshot {
        in_world: true,
        scadutree_blessing: 12,
        ..Default::default()
    };
    pending.apply_to(&mut snap);
    assert!(snap.active_toggles.contains(&ids::GOD_MODE));
    assert_eq!(snap.player_speed, 2.0);
    // Unrelated field is never masked.
    assert_eq!(snap.scadutree_blessing, 12);

    // First command completes (or fails): clears only seq1, keeps newer seq2.
    pending.clear_up_to(seq1);
    let mut snap2 = TelemetrySnapshot {
        in_world: true,
        ..Default::default()
    };
    pending.apply_to(&mut snap2);
    assert!(!snap2.active_toggles.contains(&ids::GOD_MODE));
    assert_eq!(snap2.player_speed, 2.0);

    // Rollback clears older fields, while a newer toggle after rollback stays applied.
    let seq_rb = pending.alloc_seq();
    pending.clear_all();
    pending.rollback_seq = Some(seq_rb);
    let seq_new = pending.alloc_seq();
    pending.bools.insert(ids::INF_HP, (true, seq_new));
    let mut snap3 = TelemetrySnapshot {
        in_world: true,
        active_toggles: vec![ids::GOD_MODE],
        player_speed: 3.0,
        ..Default::default()
    };
    pending.apply_to(&mut snap3);
    assert!(!snap3.active_toggles.contains(&ids::GOD_MODE));
    assert!(snap3.active_toggles.contains(&ids::INF_HP));
    assert_eq!(snap3.player_speed, 1.0);
}

#[test]
fn pickup_edits_merge_offline_and_queue_only_valid_bits_online() {
    let (client, rx) = test_client();
    client.toggle_pickup_mask_bit(pickup_mask::ENEMY_DROPS);
    assert!(rx.try_recv().is_err());
    {
        let mut g = client.state.lock().unwrap();
        g.snap.connected = true;
        g.snap.telemetry.in_world = true;
        g.snap.telemetry.session_id = 1;
    }
    client.toggle_pickup_mask_bit(pickup_mask::WORLD_ITEMS | 0x80);
    client.toggle_pickup_mask_bit(pickup_mask::MATERIALS);
    for expected in [7, 6] {
        let UiCommand::SetFeature {
            id: ids::AUTO_PICKUP_MASK,
            value: FeatureValue::Int(value),
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!()
        };
        assert_eq!(value, expected);
    }
    assert_eq!(client.snapshot().telemetry.auto_pickup_mask, 6);
}

#[test]
fn rollback_keeps_blessings_and_only_newer_temporary_edits() {
    let mut pending = PendingOverrides {
        next_seq: 4,
        player_speed: Some((3.0, 1)),
        scadutree_blessing: Some((12, 2)),
        rollback_seq: Some(3),
        damage_out_mult: Some((4.0, 4)),
        ..Default::default()
    };
    let mut snap = TelemetrySnapshot {
        spirit_ash_blessing: 8,
        ..Default::default()
    };
    pending.apply_to(&mut snap);
    assert_eq!(snap.player_speed, 1.0);
    assert_eq!(snap.damage_out_mult, 4.0);
    assert_eq!(snap.scadutree_blessing, 12);
    assert_eq!(snap.spirit_ash_blessing, 8);
    pending.clear_all();
    assert_eq!(pending.alloc_seq(), 5);
}

#[test]
fn consecutive_parry_changes_merge() {
    use er_protocol::parry_display as p;
    let (c, _rx) = test_client();
    c.toggle_parry_bit(p::PLAYER);
    c.toggle_parry_bit(p::ENEMY);
    assert_eq!(
        c.snapshot().telemetry.parry_display,
        p::PRACTICE ^ p::PLAYER ^ p::ENEMY
    );
}
#[test]
fn has_cjk_rejects_english_and_empty() {
    assert!(has_cjk("长牙"));
    assert!(!has_cjk("Nagakiba"));
    assert!(!has_cjk(""));
}

#[test]
fn snapshot_capabilities_default_available_and_report_reason() {
    let mut snap = ClientSnapshot::default();
    assert!(snap.is_feature_available(ids::AUTO_PICKUP));
    assert_eq!(snap.feature_unavailable_reason(ids::AUTO_PICKUP), None);
    assert!(snap.is_feature_available(ids::STEALTH_MODE));
    assert_eq!(snap.feature_unavailable_reason(ids::STEALTH_MODE), None);
    assert!(snap.is_feature_available(ids::INFINITE_GREAT_RUNE));
    assert_eq!(
        snap.feature_unavailable_reason(ids::INFINITE_GREAT_RUNE),
        None
    );

    snap.capabilities.insert(
        ids::AUTO_PICKUP,
        FeatureCapability {
            id: ids::AUTO_PICKUP,
            available: false,
            reason: Some("版本不匹配".into()),
        },
    );
    assert!(!snap.is_feature_available(ids::AUTO_PICKUP));
    assert_eq!(
        snap.feature_unavailable_reason(ids::AUTO_PICKUP),
        Some("版本不匹配")
    );
}
