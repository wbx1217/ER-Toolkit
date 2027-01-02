use eldenring::cs::{
    CSEventFlagMan, ChrInsExt, GameDataMan, PlayerGameData, PlayerIns, WorldAreaTime, WorldChrMan,
    WorldChrManDbg, WorldChrManDbgFlags,
};
use eldenring::position::{BlockPosition, PositionDelta};
use er_protocol::{
    ActionCommand, FeatureCapability, FeatureId, FeatureValue, HookRequest, HookResponse,
    TelemetrySnapshot, ids,
};
use fromsoftware_shared::FromStatic;

use crate::log_line;
use crate::modifiers::{
    SENTRY_TORCH_SPEFFECT_ID, apply_light_mode, current_session_id, restore_scaled_buffs,
    rollback_all, sanitize_time_multiplier, update_hit, update_speed,
};
use crate::parry;
use crate::patch;
use crate::pickup;
use crate::rollback::RollbackManager;
use crate::world;

const OVERWORLD_GRID_SIZE: f32 = 256.0;
const INSTANT_WARP_MAX_DIST_SQ: f32 = 220.0 * 220.0;

const _: () = assert!(std::mem::offset_of!(WorldChrManDbgFlags, all_no_magic_qty_consume) == 0x07);
const _: () = assert!(std::mem::offset_of!(WorldChrManDbgFlags, all_no_dead) == 0x0A);
const _: () = assert!(std::mem::offset_of!(PlayerIns, player_game_data) == 0x580);
const _: () = assert!(std::mem::offset_of!(PlayerGameData, rune_arc_active) == 0xFF);

pub(crate) fn read_stealth_dbg_flags(flags: &WorldChrManDbgFlags) -> (bool, bool) {
    let base = flags as *const WorldChrManDbgFlags as *const u8;
    unsafe { (*base.add(0x08) != 0, *base.add(0x09) != 0) }
}

pub(crate) fn write_stealth_dbg_flags(flags: &mut WorldChrManDbgFlags, hide: bool, silence: bool) {
    let base = flags as *mut WorldChrManDbgFlags as *mut u8;
    unsafe {
        *base.add(0x08) = u8::from(hide);
        *base.add(0x09) = u8::from(silence);
    }
}

pub(crate) fn to_overworld_absolute(pos: [f32; 3], block_id: u32) -> [f32; 3] {
    let area = (block_id >> 24) & 0xFF;
    if area == 0x3C || area == 0x3D {
        let gx = ((block_id >> 16) & 0xFF) as f32;
        let gz = ((block_id >> 8) & 0xFF) as f32;
        [
            pos[0] + OVERWORLD_GRID_SIZE * gx,
            pos[1],
            pos[2] + OVERWORLD_GRID_SIZE * gz,
        ]
    } else {
        pos
    }
}

fn apply_havok_delta(player: &mut PlayerIns, delta: PositionDelta) {
    // Move Torrent when mounted so rider and mount stay coupled in Havok space.
    if player.chr_ins.modules.ride.is_mounted
        && let Some(mut mount_ptr) = player.chr_ins.modules.ride.last_mounted
    {
        let mount = unsafe { mount_ptr.as_mut() };
        let phys = &mut mount.modules.physics;
        let next = phys.position + delta;
        phys.position = next;
        phys.last_update_position = next;
        phys.chr_proxy_pos_update_requested = true;
    } else {
        let phys = &mut player.chr_ins.modules.physics;
        let next = phys.position + delta;
        phys.position = next;
        phys.last_update_position = next;
        phys.chr_proxy_pos_update_requested = true;
    }
}

pub(crate) fn dbg_flags_mut() -> Option<&'static mut WorldChrManDbgFlags> {
    if unsafe { WorldChrManDbg::instance() }.is_err() {
        return None;
    }
    unsafe { WorldChrManDbgFlags::instance_mut() }.ok()
}

pub(crate) fn main_player_mut() -> Option<&'static mut PlayerIns> {
    let world = unsafe { WorldChrMan::instance_mut() }.ok()?;
    world.main_player.as_deref_mut()
}

pub(crate) fn dbg_flag_mut(flags: &mut WorldChrManDbgFlags, id: FeatureId) -> Option<&mut bool> {
    Some(match id {
        ids::INF_FP => &mut flags.all_no_mp_consume,
        ids::INF_STAMINA => &mut flags.all_no_stamina_consume,
        ids::INF_GOODS => &mut flags.player_no_goods_consume,
        ids::INF_ARROWS => &mut flags.all_no_arrow_consume,
        ids::ONE_HIT_KILL => &mut flags.player_exterminate,
        ids::HORSE_NO_DEAD => &mut flags.player_horse_no_dead,
        _ => return None,
    })
}

pub fn handle_request(req: HookRequest, rollback: &mut RollbackManager) -> HookResponse {
    crate::modifiers::sync_character(rollback);
    if rollback.retry_cleanup
        && matches!(
            req,
            HookRequest::SetFeature { .. }
                | HookRequest::SessionFeature { .. }
                | HookRequest::SessionAction { .. }
                | HookRequest::RunAction(_)
        )
        && !matches!(req, HookRequest::RunAction(ActionCommand::RollbackAll))
    {
        return HookResponse::Error("上次修改尚未完全还原，请稍后重试".into());
    }
    match req {
        HookRequest::SessionFeature {
            session_id,
            id,
            value,
        } => {
            if session_id == 0 || main_player_mut().is_none() || session_id != current_session_id()
            {
                return HookResponse::Error("角色已切换或离线，已取消修改".into());
            }
            set_feature(id, value, rollback)
        }
        HookRequest::SessionAction {
            session_id,
            cmd,
            night,
        } => {
            if session_id == 0 || main_player_mut().is_none() || session_id != current_session_id()
            {
                return HookResponse::Error("角色已切换或离线，已取消操作".into());
            }
            if let ActionCommand::BossChallenge { boss, rematch } = cmd {
                return crate::challenge::start(rollback, session_id, boss, rematch, night);
            }
            if night {
                return HookResponse::Error("请更新 Boss 挑战模块".into());
            }
            run_action(cmd, rollback)
        }
        HookRequest::BossProgress => rollback.challenge.progress(),
        HookRequest::BossFlags { session_id, flags } => {
            if session_id == 0 || main_player_mut().is_none() || session_id != current_session_id()
            {
                return HookResponse::Error("角色已切换".into());
            }
            query_event_flags(flags)
        }
        HookRequest::Ping => HookResponse::Pong,
        HookRequest::GetCapabilities => HookResponse::Capabilities(collect_capabilities(rollback)),
        HookRequest::GetTelemetry => {
            let snap = collect_telemetry(rollback);
            if crate::NEW_CLIENT.swap(false, std::sync::atomic::Ordering::AcqRel) || !snap.in_world
            {
                rollback.rematches.reset_observation();
            }
            if snap.in_world && !rollback.retry_cleanup {
                rollback
                    .rematches
                    .reconcile(snap.session_id, snap.block_id, snap.pos);
            }
            HookResponse::Telemetry(snap)
        }
        HookRequest::GetTargetSnapshot => {
            HookResponse::Target(crate::target::sample_locked_target())
        }
        HookRequest::QueryEventFlags(flags) => query_event_flags(flags),
        HookRequest::DumpBonfires => world::dump_bonfires(),
        HookRequest::FetchLocalizedNames(ids) => world::fetch_localized_names(ids),
        HookRequest::SetFeature { id, value } => set_feature(id, value, rollback),
        HookRequest::RunAction(cmd) => run_action(cmd, rollback),
    }
}

fn query_event_flags(flags: Vec<u32>) -> HookResponse {
    let Ok(mgr) = (unsafe { CSEventFlagMan::instance() }) else {
        return HookResponse::Error("无法读取 Boss 状态".into());
    };
    let values: Option<Vec<_>> = flags
        .into_iter()
        .map(|id| crate::challenge::read(mgr, id).map(|value| (id, value)))
        .collect();
    match values {
        Some(v) => HookResponse::EventFlags(v),
        None => HookResponse::Error("无法读取完整 Boss 状态".into()),
    }
}

fn collect_capabilities(rollback: &RollbackManager) -> Vec<FeatureCapability> {
    let dbg_ok = dbg_flags_mut().is_some();
    let time_ok = unsafe { WorldAreaTime::instance() }.is_ok();
    let gdm_ok = unsafe { GameDataMan::instance() }.is_ok();
    let map_dbg_ok = world::can_map_debug_flags();
    let no_rune_ok = patch::can_no_rune_loss(rollback);
    let fast_travel_ok = patch::can_fast_travel(rollback);
    let dmg_ok = patch::can_damage_mult(rollback);
    let parry_assist_ok = parry::can_parry_assist();
    let full_parry_ok = patch::can_full_frame_parry(rollback);
    let pickup_ok = pickup::can_auto_pickup(rollback);

    let cap = |id, ok: bool, reason: &str| FeatureCapability {
        id,
        available: ok,
        reason: if ok { None } else { Some(reason.into()) },
    };
    const WAIT_MSG: &str = "游戏尚未进入可操作状态";
    const VER_MSG: &str = "当前游戏版本暂不支持此功能";
    const CONFLICT_MSG: &str = "可能与其他 Mod 冲突或版本不匹配";

    vec![
        cap(ids::GOD_MODE, true, WAIT_MSG),
        cap(ids::INF_HP, true, WAIT_MSG),
        cap(ids::INF_FP, dbg_ok, WAIT_MSG),
        cap(ids::INF_STAMINA, dbg_ok, WAIT_MSG),
        cap(ids::INF_GOODS, dbg_ok, WAIT_MSG),
        cap(ids::INF_ARROWS, dbg_ok, WAIT_MSG),
        cap(ids::ONE_HIT_KILL, dbg_ok, WAIT_MSG),
        cap(ids::HORSE_NO_DEAD, dbg_ok, WAIT_MSG),
        cap(ids::DISABLE_ENEMY_AI, dbg_ok, WAIT_MSG),
        cap(ids::IMMUNE_STATUS, true, WAIT_MSG),
        cap(ids::NO_RUNE_LOSS, no_rune_ok, VER_MSG),
        cap(
            ids::NO_FALL_DAMAGE,
            crate::fall::available(rollback),
            VER_MSG,
        ),
        cap(ids::OUTGOING_DAMAGE_MULT, dmg_ok, VER_MSG),
        cap(ids::INCOMING_DAMAGE_MULT, dmg_ok, VER_MSG),
        cap(ids::PARRY_DISPLAY, parry_assist_ok, VER_MSG),
        cap(ids::PARRY_ASSIST, parry_assist_ok, VER_MSG),
        cap(ids::FULL_FRAME_PARRY, full_parry_ok, VER_MSG),
        cap(ids::STEALTH_MODE, dbg_ok, WAIT_MSG),
        cap(ids::INFINITE_GREAT_RUNE, true, WAIT_MSG),
        cap(ids::FREEZE_TIME, time_ok, WAIT_MSG),
        cap(ids::PLAYER_SPEED, true, WAIT_MSG),
        cap(ids::SHOW_ALL_MAPS, map_dbg_ok, VER_MSG),
        cap(ids::SHOW_ALL_GRACES, map_dbg_ok, VER_MSG),
        cap(ids::FORCE_FAST_TRAVEL, fast_travel_ok, VER_MSG),
        cap(ids::AUTO_PICKUP, pickup_ok, CONFLICT_MSG),
        cap(ids::AUTO_PICKUP_RANGE, pickup_ok, CONFLICT_MSG),
        cap(ids::AUTO_PICKUP_SKIP_MINE_STONES, pickup_ok, CONFLICT_MSG),
        cap(ids::AUTO_PICKUP_MASK, pickup_ok, CONFLICT_MSG),
        cap(ids::LIGHT_MODE, true, WAIT_MSG),
        cap(ids::SENTRY_TORCH_REVEAL, true, WAIT_MSG),
        cap(ids::BUFF_DURATION_MULT, true, WAIT_MSG),
        cap(ids::RUNES, gdm_ok, WAIT_MSG),
        cap(ids::SCADUTREE_BLESSING, gdm_ok, WAIT_MSG),
        cap(ids::SPIRIT_ASH_BLESSING, gdm_ok, WAIT_MSG),
    ]
}

fn collect_telemetry(rollback: &RollbackManager) -> TelemetrySnapshot {
    let base = TelemetrySnapshot {
        in_world: false,
        active_toggles: rollback.active_toggles.clone(),
        player_speed: rollback.current_speed(),
        buff_duration_mult: rollback.buff_duration_mult,
        light_mode: rollback.light_mode,
        damage_out_mult: rollback.damage_out_mult,
        damage_in_mult: rollback.damage_in_mult,
        auto_pickup_range: rollback.auto_pickup_range,
        parry_display: parry::display(),
        auto_pickup_mask: rollback.auto_pickup_mask,
        ..Default::default()
    };
    let Some(player) = main_player_mut() else {
        return base;
    };
    let Ok(gdm) = (unsafe { GameDataMan::instance() }) else {
        return base;
    };

    let pgd = &gdm.main_player_game_data;
    // Save/warp operates on canonical map block-local coordinates, never raw Havok coordinates.
    let bp = player.block_position;
    let (time_hour, time_minute) = unsafe { WorldAreaTime::instance() }
        .map(|t| (t.clock.date.hours() as u32, t.clock.date.minutes() as u32))
        .unwrap_or((0, 0));

    TelemetrySnapshot {
        in_world: true,
        scadutree_blessing: pgd.scadutree_blessing,
        spirit_ash_blessing: pgd.reversed_spirit_ash,
        time_hour,
        time_minute,
        pos: [bp.x, bp.y, bp.z],
        block_id: i32::from(player.current_block_id),
        player_speed: rollback.current_speed(),
        session_id: current_session_id(),
        ..base
    }
}

fn set_feature(id: FeatureId, value: FeatureValue, rollback: &mut RollbackManager) -> HookResponse {
    if main_player_mut().is_none() {
        return HookResponse::Error("请先进入游戏世界".into());
    }
    if let Some(flags) = dbg_flags_mut()
        && let Some(slot) = dbg_flag_mut(flags, id)
    {
        let FeatureValue::Bool(enabled) = value else {
            return HookResponse::Error("参数类型不匹配".into());
        };
        if enabled {
            rollback.orig_dbg_flags.entry(id).or_insert(*slot);
            *slot = true;
        } else if let Some(old) = rollback.orig_dbg_flags.remove(&id) {
            *slot = old;
        }
        rollback.set_toggle_state(id, enabled);
        log_line(&format!("flag {:?} = {enabled}", id));
        return HookResponse::Ack;
    }

    match (id, value) {
        (ids::DISABLE_ENEMY_AI, FeatureValue::Bool(enabled)) => {
            let Some(flags) = dbg_flags_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            if enabled {
                rollback
                    .orig_enemy_ai
                    .get_or_insert((flags.all_no_attack, flags.all_no_move));
                flags.all_no_attack = true;
                flags.all_no_move = true;
            } else {
                let (orig_no_attack, orig_no_move) =
                    rollback.orig_enemy_ai.take().unwrap_or((false, false));
                flags.all_no_attack = orig_no_attack;
                flags.all_no_move = orig_no_move;
            }
            rollback.set_toggle_state(ids::DISABLE_ENEMY_AI, enabled);
            log_line(&format!("DISABLE_ENEMY_AI = {enabled}"));
            HookResponse::Ack
        }
        (ids::STEALTH_MODE, FeatureValue::Bool(enabled)) => {
            let Some(flags) = dbg_flags_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            if enabled {
                rollback
                    .orig_stealth
                    .get_or_insert_with(|| read_stealth_dbg_flags(flags));
                write_stealth_dbg_flags(flags, true, true);
            } else {
                let (orig_hide, orig_silence) =
                    rollback.orig_stealth.take().unwrap_or((false, false));
                write_stealth_dbg_flags(flags, orig_hide, orig_silence);
            }
            rollback.set_toggle_state(ids::STEALTH_MODE, enabled);
            log_line(&format!("STEALTH_MODE = {enabled}"));
            HookResponse::Ack
        }
        (ids::INFINITE_GREAT_RUNE, FeatureValue::Bool(enabled)) => {
            rollback.infinite_great_rune_active = enabled;
            if let Some(player) = main_player_mut() {
                let pgd = unsafe { player.player_game_data.as_mut() };
                if enabled {
                    rollback
                        .orig_rune_arc_active
                        .get_or_insert(pgd.rune_arc_active);
                    pgd.rune_arc_active = true;
                } else if let Some(orig) = rollback.orig_rune_arc_active.take() {
                    pgd.rune_arc_active = orig;
                }
                rollback.great_rune_reset_pending = false;
            }
            rollback.set_toggle_state(ids::INFINITE_GREAT_RUNE, enabled);
            log_line(&format!("INFINITE_GREAT_RUNE = {enabled}"));
            HookResponse::Ack
        }
        (ids::GOD_MODE, FeatureValue::Bool(enabled)) => {
            rollback.god_mode_active = enabled;
            if let Some(player) = main_player_mut() {
                update_hit(player, rollback);
                rollback.god_mode_reset_pending = false;
            }
            rollback.set_toggle_state(ids::GOD_MODE, enabled);
            log_line(&format!("GOD_MODE (NoHit) = {enabled}"));
            HookResponse::Ack
        }
        (ids::INF_HP, FeatureValue::Bool(enabled)) => {
            rollback.inf_hp_active = enabled;
            rollback.set_toggle_state(ids::INF_HP, enabled);
            HookResponse::Ack
        }
        (ids::IMMUNE_STATUS, FeatureValue::Bool(enabled)) => {
            rollback.immune_status_active = enabled;
            rollback.set_toggle_state(ids::IMMUNE_STATUS, enabled);
            log_line(&format!("IMMUNE_STATUS = {enabled}"));
            HookResponse::Ack
        }
        (ids::NO_FALL_DAMAGE, FeatureValue::Bool(enabled)) => {
            let result = if enabled {
                crate::fall::enable(rollback)
            } else {
                crate::fall::disable(rollback)
            };
            if let Err(msg) = result {
                return HookResponse::Error(msg.into());
            }
            rollback.set_toggle_state(id, enabled);
            HookResponse::Ack
        }
        (ids::NO_RUNE_LOSS, FeatureValue::Bool(enabled)) => {
            match patch::set_no_rune_loss(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::NO_RUNE_LOSS, enabled);
                    log_line(&format!("NO_RUNE_LOSS = {enabled}"));
                    HookResponse::Ack
                }
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::OUTGOING_DAMAGE_MULT, FeatureValue::Float(mult)) => {
            match patch::set_damage_multipliers(mult, rollback.damage_in_mult, rollback) {
                Ok(()) => HookResponse::Ack,
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::INCOMING_DAMAGE_MULT, FeatureValue::Float(mult)) => {
            match patch::set_damage_multipliers(rollback.damage_out_mult, mult, rollback) {
                Ok(()) => HookResponse::Ack,
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::PARRY_DISPLAY, FeatureValue::Int(mask)) => {
            if !(0..=i64::from(er_protocol::parry_display::ANALYSIS)).contains(&mask) {
                return HookResponse::Error("无效的弹反显示设置".into());
            }
            parry::set_display(mask as u8);
            HookResponse::Ack
        }
        (ids::PARRY_ASSIST, FeatureValue::Bool(enabled)) => {
            if enabled && !parry::can_parry_assist() {
                return HookResponse::Error("当前游戏版本暂不支持弹反判定框".into());
            }
            parry::set_enabled(enabled, rollback);
            rollback.set_toggle_state(ids::PARRY_ASSIST, enabled);
            log_line(&format!("PARRY_ASSIST = {enabled}"));
            HookResponse::Ack
        }
        (ids::FULL_FRAME_PARRY, FeatureValue::Bool(enabled)) => {
            match parry::set_full_frame_enabled(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::FULL_FRAME_PARRY, enabled);
                    log_line(&format!("FULL_FRAME_PARRY = {enabled}"));
                    HookResponse::Ack
                }
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::FORCE_FAST_TRAVEL, FeatureValue::Bool(enabled)) => {
            match patch::set_fast_travel(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::FORCE_FAST_TRAVEL, enabled);
                    log_line(&format!("FORCE_FAST_TRAVEL = {enabled}"));
                    HookResponse::Ack
                }
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::AUTO_PICKUP, FeatureValue::Bool(enabled)) => {
            match pickup::set_enabled(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::AUTO_PICKUP, enabled);
                    log_line(&format!("AUTO_PICKUP = {enabled}"));
                    HookResponse::Ack
                }
                Err(msg) => HookResponse::Error(msg),
            }
        }
        (ids::AUTO_PICKUP_RANGE, FeatureValue::Float(range)) => {
            pickup::set_range(range, rollback);
            if rollback.pickup_ranges_restore_pending {
                return HookResponse::Error("拾取范围尚未更新，正在重试".into());
            }
            log_line(&format!(
                "AUTO_PICKUP_RANGE = {:.2}",
                rollback.auto_pickup_range
            ));
            HookResponse::Ack
        }
        (ids::AUTO_PICKUP_SKIP_MINE_STONES, FeatureValue::Bool(skip)) => {
            pickup::set_skip_mine_stones(skip, rollback);
            if rollback.pickup_ranges_restore_pending {
                return HookResponse::Error("拾取范围尚未更新，正在重试".into());
            }
            rollback.set_toggle_state(ids::AUTO_PICKUP_SKIP_MINE_STONES, skip);
            log_line(&format!("AUTO_PICKUP_SKIP_MINE_STONES = {skip}"));
            HookResponse::Ack
        }
        (ids::AUTO_PICKUP_MASK, FeatureValue::Int(mask)) => {
            pickup::set_mask(mask as u8, rollback);
            if rollback.pickup_ranges_restore_pending {
                return HookResponse::Error("拾取范围尚未更新，正在重试".into());
            }
            log_line(&format!(
                "AUTO_PICKUP_MASK = 0x{:X}",
                rollback.auto_pickup_mask
            ));
            HookResponse::Ack
        }
        (ids::FREEZE_TIME, FeatureValue::Bool(enabled)) => {
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            if rollback.orig_time_multiplier.is_none() {
                rollback.orig_time_multiplier =
                    Some(sanitize_time_multiplier(time.time_passage_multiplier));
            }
            rollback.time_reset_pending = false;
            rollback.freeze_time_active = enabled;
            if enabled {
                let h = time.clock.date.hours() as u32;
                let m = time.clock.date.minutes() as u32;
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            } else {
                rollback.locked_time = None;
                let orig = rollback
                    .orig_time_multiplier
                    .take()
                    .map(sanitize_time_multiplier)
                    .unwrap_or(1.0);
                time.time_passage_multiplier = orig;
            }
            rollback.set_toggle_state(ids::FREEZE_TIME, enabled);
            HookResponse::Ack
        }
        (ids::SHOW_ALL_MAPS, FeatureValue::Bool(enabled)) => {
            let Some(ptr) = world::map_debug_flag_ptr(0) else {
                return HookResponse::Error("地图标记不可用".into());
            };
            unsafe {
                if rollback.orig_show_all_maps.is_none() {
                    rollback.orig_show_all_maps = Some(*ptr);
                }
                *ptr = enabled;
            }
            rollback.set_toggle_state(ids::SHOW_ALL_MAPS, enabled);
            log_line(&format!("SHOW_ALL_MAPS = {enabled}"));
            HookResponse::Ack
        }
        (ids::SHOW_ALL_GRACES, FeatureValue::Bool(enabled)) => {
            let Some(ptr) = world::map_debug_flag_ptr(1) else {
                return HookResponse::Error("赐福标记不可用".into());
            };
            unsafe {
                if rollback.orig_show_all_graces.is_none() {
                    rollback.orig_show_all_graces = Some(*ptr);
                }
                *ptr = enabled;
            }
            rollback.set_toggle_state(ids::SHOW_ALL_GRACES, enabled);
            log_line(&format!("SHOW_ALL_GRACES = {enabled}"));
            HookResponse::Ack
        }
        (ids::PLAYER_SPEED, FeatureValue::Float(speed)) => {
            if !speed.is_finite() {
                return HookResponse::Error("参数无效".into());
            }
            let clamped = speed.clamp(0.5, 4.0);
            let live = main_player_mut()
                .map(|p| p.chr_ins.modules.behavior.animation_speed)
                .unwrap_or(1.0);
            rollback.player_speed = ((clamped - 1.0).abs() > 0.01).then_some(clamped);
            if let Some(player) = main_player_mut() {
                update_speed(player, rollback);
            }
            log_line(&format!("PLAYER_SPEED = {clamped:.2} (live was {live:.2})"));
            HookResponse::Ack
        }
        (ids::LIGHT_MODE, FeatureValue::Int(mode)) => {
            apply_light_mode(mode.clamp(0, 3) as u8, rollback);
            HookResponse::Ack
        }
        (ids::SENTRY_TORCH_REVEAL, FeatureValue::Bool(enabled)) => {
            rollback.sentry_reveal_active = enabled;
            rollback.set_toggle_state(ids::SENTRY_TORCH_REVEAL, enabled);
            if let Some(player) = main_player_mut() {
                if enabled {
                    player
                        .chr_ins
                        .apply_speffect(SENTRY_TORCH_SPEFFECT_ID, true);
                    rollback.sentry_remove_pending = false;
                } else {
                    player.chr_ins.remove_speffect(SENTRY_TORCH_SPEFFECT_ID);
                    rollback.sentry_remove_pending = false;
                }
            } else if !enabled {
                rollback.sentry_remove_pending = true;
            }
            log_line(&format!("SENTRY_TORCH_REVEAL = {enabled}"));
            HookResponse::Ack
        }
        (ids::BUFF_DURATION_MULT, FeatureValue::Float(mult)) => {
            let normalized = if !mult.is_finite() {
                1.0
            } else if mult <= 0.01 {
                0.0
            } else {
                mult.clamp(1.0, 10.0)
            };
            rollback.buff_duration_mult = normalized;
            if (normalized - 1.0).abs() <= 0.01
                && let Some(player) = main_player_mut()
            {
                restore_scaled_buffs(player, rollback);
            }
            log_line(&format!("BUFF_DURATION_MULT = {normalized}"));
            HookResponse::Ack
        }
        (ids::RUNES, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.rune_count = val.clamp(0, 999_999_999) as u32;
        }),
        (ids::LEVEL, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.level = val.clamp(1, 713) as u32;
        }),
        (ids::VIGOR, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.vigor = val.clamp(1, 99) as u32;
        }),
        (ids::MIND, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.mind = val.clamp(1, 99) as u32;
        }),
        (ids::ENDURANCE, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.endurance = val.clamp(1, 99) as u32;
        }),
        (ids::STRENGTH, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.strength = val.clamp(1, 99) as u32;
        }),
        (ids::DEXTERITY, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.dexterity = val.clamp(1, 99) as u32;
        }),
        (ids::INTELLIGENCE, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.intelligence = val.clamp(1, 99) as u32;
        }),
        (ids::FAITH, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.faith = val.clamp(1, 99) as u32;
        }),
        (ids::ARCANE, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.arcane = val.clamp(1, 99) as u32;
        }),
        (ids::SCADUTREE_BLESSING, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.scadutree_blessing = val.clamp(0, 20) as u8;
        }),
        (ids::SPIRIT_ASH_BLESSING, FeatureValue::Int(val)) => mutate_player_data(|pgd| {
            pgd.reversed_spirit_ash = val.clamp(0, 10) as u8;
        }),
        _ => HookResponse::Error("不支持的功能或参数".into()),
    }
}

fn mutate_player_data(f: impl FnOnce(&mut eldenring::cs::PlayerGameData)) -> HookResponse {
    if main_player_mut().is_none() {
        return HookResponse::Error("请先进入游戏世界".into());
    }
    let Ok(gdm) = (unsafe { GameDataMan::instance_mut() }) else {
        return HookResponse::Error("角色数据未就绪".into());
    };
    f(&mut gdm.main_player_game_data);
    HookResponse::Ack
}

fn run_action(cmd: ActionCommand, rollback: &mut RollbackManager) -> HookResponse {
    if (rollback.challenge.busy() || rollback.pending_warp.is_some())
        && matches!(
            cmd,
            ActionCommand::WarpBlock(_)
                | ActionCommand::WarpCoords { .. }
                | ActionCommand::SetTime { .. }
                | ActionCommand::AdvanceTimeHours(_)
        )
    {
        return HookResponse::Error("传送中，请稍后再试".into());
    }
    match cmd {
        ActionCommand::SetTime { hour, minute } => {
            if main_player_mut().is_none() {
                return HookResponse::Error("请先进入游戏世界".into());
            }
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            let h = hour % 24;
            let m = minute % 60;
            time.request_time(h, m, 0);
            if rollback.freeze_time_active {
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            }
            log_line(&format!("SetTime -> {h:02}:{m:02}"));
            HookResponse::Ack
        }
        ActionCommand::AdvanceTimeHours(hours) => {
            if main_player_mut().is_none() {
                return HookResponse::Error("请先进入游戏世界".into());
            }
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            let h = (time.clock.date.hours() as u32 + hours) % 24;
            let m = time.clock.date.minutes() as u32;
            time.request_time(h, m, 0);
            if rollback.freeze_time_active {
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            }
            log_line(&format!("SetTime -> {h:02}:{m:02}"));
            HookResponse::Ack
        }
        ActionCommand::WarpCoords { pos } => {
            if !pos.iter().all(|v| v.is_finite())
                || (pos[0].abs() < 0.001 && pos[1].abs() < 0.001 && pos[2].abs() < 0.001)
            {
                return HookResponse::Error("无效坐标，请重新保存位置".into());
            }
            let Some(player) = main_player_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            let delta = BlockPosition::from_xyz(pos[0], pos[1], pos[2]) - player.block_position;
            apply_havok_delta(player, delta);
            log_line(&format!(
                "WarpCoords delta=({:.2},{:.2},{:.2}) -> {pos:?}",
                delta.0, delta.1, delta.2
            ));
            HookResponse::Ack
        }
        ActionCommand::WarpBlock(target) => {
            if !target.pos.iter().all(|v| v.is_finite())
                || !target.angle.is_finite()
                || (target.pos[0].abs() < 0.001
                    && target.pos[1].abs() < 0.001
                    && target.pos[2].abs() < 0.001)
            {
                return HookResponse::Error("无效坐标，请重新保存位置".into());
            }
            let Some(player) = main_player_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            let cur_block = i32::from(player.current_block_id) as u32;
            let cur_bp = player.block_position;
            let cur_area = (cur_block >> 24) & 0xFF;
            let dst_area = (target.block_id >> 24) & 0xFF;
            if target.block_id != 0 && cur_area == dst_area {
                let cur_abs = to_overworld_absolute([cur_bp.x, cur_bp.y, cur_bp.z], cur_block);
                let dst_abs = to_overworld_absolute(target.pos, target.block_id);
                let dx = dst_abs[0] - cur_abs[0];
                let dy = dst_abs[1] - cur_abs[1];
                let dz = dst_abs[2] - cur_abs[2];
                if dx * dx + dy * dy + dz * dz <= INSTANT_WARP_MAX_DIST_SQ {
                    apply_havok_delta(player, PositionDelta(dx, dy, dz));
                    log_line(&format!(
                        "instant block-delta warp cur=0x{cur_block:X} dst=0x{:X} d=({dx:.2},{dy:.2},{dz:.2})",
                        target.block_id
                    ));
                    return HookResponse::Ack;
                }
            }
            if patch::warp_to_block(target, false, rollback) {
                HookResponse::Ack
            } else {
                HookResponse::Error("跨区域传送失败".into())
            }
        }
        ActionCommand::ApplySpEffect { effect_id, .. } => {
            let Some(player) = main_player_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            player.chr_ins.apply_speffect(effect_id, true);
            HookResponse::Ack
        }
        ActionCommand::RemoveSpEffect { effect_id } => {
            let Some(player) = main_player_mut() else {
                return HookResponse::Error("请先进入游戏世界".into());
            };
            player.chr_ins.remove_speffect(effect_id);
            HookResponse::Ack
        }
        ActionCommand::ResetEventFlags { .. } | ActionCommand::BossChallenge { .. } => {
            HookResponse::Error("请从新版 Boss 挑战页面操作".into())
        }
        ActionCommand::UnlockMap { .. } => {
            if main_player_mut().is_none() {
                return HookResponse::Error("请先进入游戏世界".into());
            }
            match world::unlock_all_maps() {
                Ok(()) => HookResponse::Ack,
                Err(msg) => HookResponse::Error(msg),
            }
        }
        ActionCommand::UnlockGrace { permanent, .. } => {
            if main_player_mut().is_none() {
                return HookResponse::Error("请先进入游戏世界".into());
            }
            if !permanent {
                return set_feature(ids::SHOW_ALL_GRACES, FeatureValue::Bool(true), rollback);
            }
            match world::unlock_all_graces() {
                Ok(()) => HookResponse::Ack,
                Err(msg) => HookResponse::Error(msg),
            }
        }
        ActionCommand::ItemGib {
            item_id,
            count,
            upgrade,
            ash_of_war,
            infusion,
        } => {
            if main_player_mut().is_none() {
                return HookResponse::Error("请先进入游戏世界".into());
            }
            match world::spawn_item(item_id, count, upgrade, ash_of_war, infusion) {
                Ok(()) => HookResponse::Ack,
                Err(msg) => HookResponse::Error(msg),
            }
        }
        ActionCommand::AddRunes(delta) => mutate_player_data(|pgd| {
            pgd.rune_count = (pgd.rune_count as i64)
                .saturating_add(delta)
                .clamp(0, 999_999_999) as u32;
        }),
        ActionCommand::RollbackAll => {
            if rollback_all(rollback) {
                HookResponse::Ack
            } else {
                HookResponse::Error("部分修改仍在还原，请等待游戏就绪后重试".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{read_stealth_dbg_flags, to_overworld_absolute, write_stealth_dbg_flags};
    use eldenring::cs::WorldChrManDbgFlags;

    #[test]
    fn converts_overworld_blocks_with_256m_grid_offset() {
        let base_block = (60u32 << 24) | (37u32 << 16) | (46u32 << 8);
        assert_eq!(
            to_overworld_absolute([-32.0, 100.0, 13.0], base_block),
            [-32.0 + 37.0 * 256.0, 100.0, 13.0 + 46.0 * 256.0]
        );
        let dlc_block = (61u32 << 24) | (46u32 << 16) | (41u32 << 8);
        assert_eq!(
            to_overworld_absolute([10.0, 20.0, 30.0], dlc_block),
            [10.0 + 46.0 * 256.0, 20.0, 30.0 + 41.0 * 256.0]
        );
        // Dungeon blocks keep local coordinates unchanged.
        let dungeon_block = 10u32 << 24;
        assert_eq!(
            to_overworld_absolute([21.23, -7.15, -11.37], dungeon_block),
            [21.23, -7.15, -11.37]
        );
    }

    #[test]
    fn stealth_dbg_flags_touch_only_offsets_08_and_09() {
        let mut flags: WorldChrManDbgFlags = unsafe { std::mem::zeroed() };
        assert_eq!(read_stealth_dbg_flags(&flags), (false, false));

        write_stealth_dbg_flags(&mut flags, true, true);
        assert_eq!(read_stealth_dbg_flags(&flags), (true, true));
        assert!(!flags.all_no_magic_qty_consume);
        assert!(!flags.all_no_dead);

        write_stealth_dbg_flags(&mut flags, true, false);
        assert_eq!(read_stealth_dbg_flags(&flags), (true, false));

        // Non-0/1 raw byte values are treated safely as true.
        let raw = &mut flags as *mut WorldChrManDbgFlags as *mut u8;
        unsafe {
            *raw.add(0x08) = 0;
            *raw.add(0x09) = 2;
        }
        assert_eq!(read_stealth_dbg_flags(&flags), (false, true));
    }
}
