use std::fs;
use std::path::Path;
use std::process::ExitCode;

use er_protocol::{
    ActionCommand, HookRequest, HookResponse, BlockWarpTarget, FeatureValue, ids,
};
use er_trainer_core::{NamedPipeTransport, NoopSaveAdapter, TrainerService, TrainerTransport};

fn pass(label: &str, detail: &str) {
    println!("[PASS] {label}: {detail}");
}

fn fail(label: &str, detail: &str) -> ExitCode {
    eprintln!("[FAIL] {label}: {detail}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let transport = NamedPipeTransport::new();
    if !transport.try_connect() {
        return fail(
            "connect",
            "cannot open named pipe; start the game via me3 or run fake_hook first",
        );
    }
    let service = TrainerService::new(transport, NoopSaveAdapter);

    if std::env::args().any(|a| a == "--dump-bonfires") {
        match service.transport().send(HookRequest::DumpBonfires) {
            Ok(HookResponse::Bonfires(rows)) => {
                let path = Path::new("docs/test-fixtures/bonfires-2.7.2.0.json");
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                match serde_json::to_string_pretty(&rows) {
                    Ok(json) => match fs::write(path, json) {
                        Ok(()) => {
                            pass(
                                "dump_bonfires",
                                &format!("saved {} rows to {}", rows.len(), path.display()),
                            );
                            return ExitCode::SUCCESS;
                        }
                        Err(e) => return fail("dump_bonfires", &e.to_string()),
                    },
                    Err(e) => return fail("dump_bonfires", &e.to_string()),
                }
            }
            other => return fail("dump_bonfires", &format!("unexpected response: {other:?}")),
        }
    }

    // 1. Ping
    match service.transport().send(HookRequest::Ping) {
        Ok(HookResponse::Pong) => pass("ping", "Pong"),
        other => return fail("ping", &format!("unexpected response: {other:?}")),
    }

    // 2. GetCapabilities
    match service.transport().send(HookRequest::GetCapabilities) {
        Ok(HookResponse::Capabilities(caps)) => {
            let avail = caps.iter().filter(|c| c.available).count();
            pass("capabilities", &format!("{avail}/{} available", caps.len()));
        }
        other => return fail("capabilities", &format!("unexpected response: {other:?}")),
    }

    // 3. GetTelemetry + record snapshot fixture when in world
    let initial = match service.telemetry() {
        Ok(snap) => snap,
        Err(e) => return fail("telemetry", &e.to_string()),
    };
    pass(
        "telemetry",
        &format!(
            "in_world={} scadu={} ash={} time={:02}:{:02} pos=({:.1},{:.1},{:.1})",
            initial.in_world,
            initial.scadutree_blessing,
            initial.spirit_ash_blessing,
            initial.time_hour,
            initial.time_minute,
            initial.pos[0],
            initial.pos[1],
            initial.pos[2],
        ),
    );

    if initial.in_world {
        let fixture_path = Path::new("docs/test-fixtures/live-snapshot.json");
        if let Some(parent) = fixture_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match serde_json::to_string_pretty(&initial) {
            Ok(json) => {
                if let Err(e) = fs::write(fixture_path, json) {
                    eprintln!("[WARN] failed to write fixture: {e}");
                } else {
                    pass("record", &format!("saved {}", fixture_path.display()));
                }
            }
            Err(e) => eprintln!("[WARN] failed to serialize snapshot: {e}"),
        }
    } else {
        println!("[SKIP] player is not in world; skipping toggle/rollback checks");
        return ExitCode::SUCCESS;
    }

    // 4. Temporary-only mutation checks (never touches persistent stats)
    let toggles = [
        ids::GOD_MODE,
        ids::INF_FP,
        ids::INF_STAMINA,
        ids::INF_GOODS,
        ids::DISABLE_ENEMY_AI,
        ids::IMMUNE_STATUS,
        ids::STEALTH_MODE,
        ids::NO_RUNE_LOSS,
        ids::INFINITE_GREAT_RUNE,
        ids::FREEZE_TIME,
        ids::SHOW_ALL_MAPS,
        ids::SHOW_ALL_GRACES,
        ids::FORCE_FAST_TRAVEL,
        ids::SENTRY_TORCH_REVEAL,
    ];
    for id in toggles {
        if let Err(e) = service.set_feature(id, FeatureValue::Bool(true)) {
            return fail("set_toggle", &format!("{id:?}: {e}"));
        }
    }
    // State Drift regression: changing time while FREEZE_TIME is active must keep FREEZE_TIME on.
    if let Err(e) = service.run_action(ActionCommand::SetTime {
        hour: 12,
        minute: 0,
    }) {
        return fail("set_time_while_frozen", &e.to_string());
    }
    if let Err(e) = service.set_feature(ids::PLAYER_SPEED, FeatureValue::Float(1.5)) {
        return fail("set_speed", &e.to_string());
    }
    for mode in [1i64, 2, 3] {
        if let Err(e) = service.set_feature(ids::LIGHT_MODE, FeatureValue::Int(mode)) {
            return fail("set_light_mode", &format!("mode={mode}: {e}"));
        }
    }
    if let Err(e) = service.set_feature(ids::BUFF_DURATION_MULT, FeatureValue::Float(0.0)) {
        return fail("set_buff_perm", &e.to_string());
    }
    if let Err(e) = service.set_feature(ids::OUTGOING_DAMAGE_MULT, FeatureValue::Float(2.0)) {
        return fail("set_damage_out", &e.to_string());
    }
    if let Err(e) = service.set_feature(ids::INCOMING_DAMAGE_MULT, FeatureValue::Float(0.5)) {
        return fail("set_damage_in", &e.to_string());
    }
    match service.query_event_flags(vec![10000800, 15000800]) {
        Ok(res) => pass("event_flags", &format!("queried {} boss flags", res.len())),
        Err(e) => return fail("event_flags", &e.to_string()),
    }
    match service
        .transport()
        .send(HookRequest::FetchLocalizedNames(vec![9_060_000, 0x40002774]))
    {
        Ok(HookResponse::LocalizedNames(pairs)) => {
            pass("localized_names", &format!("fetched {} names", pairs.len()))
        }
        other => return fail("localized_names", &format!("unexpected: {other:?}")),
    }
    let is_mock = std::env::args().any(|a| a == "--mock");
    match service.transport().send(HookRequest::GetTargetSnapshot) {
        Ok(HookResponse::Target(Some(t))) => {
            if t.max_hp <= 0 || !t.damage_mults.iter().all(|v| v.is_finite()) {
                return fail("target_snapshot", &format!("invalid target data: {t:?}"));
            }
            pass(
                "target_snapshot",
                &format!(
                    "hp={}/{} stagger={:.1}/{:.1} mults={:?}",
                    t.hp, t.max_hp, t.stagger, t.max_stagger, t.damage_mults
                ),
            );
        }
        Ok(HookResponse::Target(None)) if !is_mock => {
            pass("target_snapshot", "no locked target (expected outside lock-on)");
        }
        other => return fail("target_snapshot", &format!("unexpected: {other:?}")),
    }

    // Extra action protocol checks only when running against fake_hook (--mock)
    if is_mock {
        for act in [
            ActionCommand::AddRunes(100_000),
            ActionCommand::UnlockMap { region_id: 0 },
            ActionCommand::UnlockGrace {
                grace_id: 0,
                permanent: true,
            },
            ActionCommand::ItemGib {
                item_id: 0x40002774,
                count: 10,
                upgrade: 0,
                ash_of_war: None,
                infusion: 0,
            },
            ActionCommand::WarpBlock(BlockWarpTarget {
                block_id: 167772160,
                pos: [21.23, -7.15, -11.37],
                angle: 1.48,
            }),
        ] {
            if let Err(e) = service.run_action(act) {
                return fail("mock_action", &e.to_string());
            }
        }
        pass(
            "mock_actions",
            "AddRunes, UnlockMap, UnlockGrace, ItemGib, WarpBlock",
        );
    }

    let after = match service.telemetry() {
        Ok(s) => s,
        Err(e) => return fail("telemetry_after", &e.to_string()),
    };
    for id in toggles {
        if !after.active_toggles.contains(&id) {
            return fail(
                "verify_toggle",
                &format!("{id:?} not reported active: {:?}", after.active_toggles),
            );
        }
    }
    if (after.player_speed - 1.5).abs() >= 0.05 {
        return fail(
            "verify_speed",
            &format!("expected ~1.5, got {}", after.player_speed),
        );
    }
    if after.buff_duration_mult > 0.01 {
        return fail(
            "verify_buff_perm",
            &format!("expected 0.0 (permanent), got {}", after.buff_duration_mult),
        );
    }
    if after.light_mode != 3 {
        return fail(
            "verify_light_mode",
            &format!("expected 3 (glowstone), got {}", after.light_mode),
        );
    }
    if (after.damage_out_mult - 2.0).abs() >= 0.05 || (after.damage_in_mult - 0.5).abs() >= 0.05 {
        return fail(
            "verify_damage_mult",
            &format!(
                "expected out=2.0/in=0.5, got out={}/in={}",
                after.damage_out_mult, after.damage_in_mult
            ),
        );
    }
    pass(
        "temp_mutations",
        &format!(
            "{} toggles active (incl. freeze+SetTime), speed={:.2}x, light={}, buff=perm, dmg={:.1}x/{:.1}x",
            after.active_toggles.len(),
            after.player_speed,
            after.light_mode,
            after.damage_out_mult,
            after.damage_in_mult
        ),
    );

    // 5. RollbackAll verification
    if let Err(e) = service.run_action(ActionCommand::RollbackAll) {
        return fail("rollback", &e.to_string());
    }
    let restored = match service.telemetry() {
        Ok(s) => s,
        Err(e) => return fail("telemetry_restored", &e.to_string()),
    };
    if !restored.active_toggles.is_empty() {
        return fail(
            "verify_rollback",
            &format!("toggles still active: {:?}", restored.active_toggles),
        );
    }
    if (restored.player_speed - 1.0).abs() >= 0.05 {
        return fail(
            "verify_rollback_speed",
            &format!("expected ~1.0, got {}", restored.player_speed),
        );
    }
    if (restored.buff_duration_mult - 1.0).abs() >= 0.05 {
        return fail(
            "verify_rollback_buff",
            &format!("expected ~1.0, got {}", restored.buff_duration_mult),
        );
    }
    if restored.light_mode != 0 {
        return fail(
            "verify_rollback_light",
            &format!("expected 0 (off), got {}", restored.light_mode),
        );
    }
    if (restored.damage_out_mult - 1.0).abs() >= 0.05
        || (restored.damage_in_mult - 1.0).abs() >= 0.05
    {
        return fail(
            "verify_rollback_damage",
            &format!(
                "expected 1.0/1.0, got out={}/in={}",
                restored.damage_out_mult, restored.damage_in_mult
            ),
        );
    }
    pass(
        "rollback",
        "all temporary toggles cleared, speed=1.00x, light=off, buff_mult=1.00x, dmg=1.0x/1.0x",
    );

    ExitCode::SUCCESS
}
