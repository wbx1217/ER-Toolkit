use std::collections::HashSet;

use eldenring::cs::{
    CSEventFlagMan, CSEventManImp, ChrInsExt, ChrInsModuleContainer, GameDataMan, PlayerIns,
    SoloParamRepository, SpEffectParam, SpEffectVfxParam, SpecialEffectEntry, TimeTransitionParams,
    WorldAreaTime, WorldChrMan, WorldChrManDbg, WorldChrManDbgFlags,
};
use eldenring::position::{BlockPosition, PositionDelta};
use er_protocol::{
    ActionCommand, AgentRequest, AgentResponse, FeatureCapability, FeatureId, FeatureValue,
    TelemetrySnapshot, ids,
};
use fromsoftware_shared::FromStatic;

use crate::log_line;
use crate::patch;
use crate::rollback::RollbackManager;
use crate::world;

const STARLIGHT_SPEFFECT_ID: i32 = 1_414_000;
const LANTERN_SPEFFECT_ID: i32 = 3_245;
const SENTRY_TORCH_SPEFFECT_ID: i32 = 416;
const GLOWSTONE_SFX_ID: i32 = 302_031;
const BODY_INNER_DMY_ID: i16 = 905;
const POST_WARP_REST_DELAY_FRAMES: u8 = 10;
const WARP_HOOK_TIMEOUT_FRAMES: u32 = 900;
const OVERWORLD_GRID_SIZE: f32 = 256.0;
const INSTANT_WARP_MAX_DIST_SQ: f32 = 220.0 * 220.0;

fn to_overworld_absolute(pos: [f32; 3], block_id: u32) -> [f32; 3] {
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

fn dbg_flags_mut() -> Option<&'static mut WorldChrManDbgFlags> {
    if unsafe { WorldChrManDbg::instance() }.is_err() {
        return None;
    }
    unsafe { WorldChrManDbgFlags::instance_mut() }.ok()
}

fn main_player_mut() -> Option<&'static mut PlayerIns> {
    let world = unsafe { WorldChrMan::instance_mut() }.ok()?;
    world.main_player.as_deref_mut()
}

fn dbg_flag_mut(flags: &mut WorldChrManDbgFlags, id: FeatureId) -> Option<&mut bool> {
    Some(match id {
        ids::GOD_MODE => &mut flags.player_no_dead,
        ids::INF_FP => &mut flags.all_no_mp_consume,
        ids::INF_STAMINA => &mut flags.all_no_stamina_consume,
        ids::INF_GOODS => &mut flags.player_no_goods_consume,
        ids::INF_ARROWS => &mut flags.all_no_arrow_consume,
        ids::ONE_HIT_KILL => &mut flags.player_exterminate,
        ids::HORSE_NO_DEAD => &mut flags.player_horse_no_dead,
        _ => return None,
    })
}

fn ensure_speffect(player: &mut PlayerIns, effect_id: i32) {
    let mut found = false;
    let mut refresh_ptr: Option<*mut SpecialEffectEntry> = None;
    for entry in player.chr_ins.special_effect.entries() {
        if entry.param_id == effect_id {
            found = true;
            if entry.duration > 0.0 && entry.removal_timer > 0.0 && entry.removal_timer < 15.0 {
                refresh_ptr = Some(entry as *const SpecialEffectEntry as *mut SpecialEffectEntry);
            }
            break;
        }
    }
    if let Some(ptr) = refresh_ptr {
        unsafe {
            (*ptr).removal_timer = (*ptr).duration;
        }
    } else if !found {
        player.chr_ins.apply_speffect(effect_id, true);
    }
}

fn time_diff_minutes(h1: u32, m1: u32, h2: u32, m2: u32) -> u32 {
    let t1 = (h1 % 24) * 60 + (m1 % 60);
    let t2 = (h2 % 24) * 60 + (m2 % 60);
    let d = t1.abs_diff(t2);
    d.min(1440 - d)
}

fn patch_lantern_vfx(rollback: &mut RollbackManager, torch_head: bool) {
    let saved_ids: Vec<u32> = if let Some(orig) = &rollback.orig_lantern_vfx {
        orig.iter().map(|(id, _, _)| *id).collect()
    } else {
        let Ok(repo) = (unsafe { SoloParamRepository::instance() }) else {
            return;
        };
        let mut ids = Vec::new();
        if let Some(row) = repo.get::<SpEffectParam>(LANTERN_SPEFFECT_ID as u32) {
            for raw in [row.vfx_id(), row.vfx_id1()] {
                if raw >= 0 && !ids.contains(&(raw as u32)) {
                    ids.push(raw as u32);
                }
            }
        }
        if ids.is_empty() {
            ids.extend([5400u32, 5401u32]);
        }
        ids
    };

    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else {
        return;
    };

    if rollback.orig_lantern_vfx.is_none() {
        let mut orig = Vec::with_capacity(saved_ids.len());
        for vfx_id in saved_ids {
            if let Some(row) = repo.get_mut::<SpEffectVfxParam>(vfx_id) {
                orig.push((vfx_id, row.midst_sfx_id(), row.midst_dmy_id()));
            }
        }
        log_line(&format!("saved orig lantern vfx: {orig:?}"));
        rollback.orig_lantern_vfx = Some(orig);
    }

    let Some(orig) = rollback.orig_lantern_vfx.as_ref() else {
        return;
    };
    for (idx, &(vfx_id, orig_sfx, orig_dmy)) in orig.iter().enumerate() {
        if let Some(row) = repo.get_mut::<SpEffectVfxParam>(vfx_id) {
            if torch_head {
                if idx == 0 {
                    row.set_midst_sfx_id(GLOWSTONE_SFX_ID);
                    row.set_midst_dmy_id(BODY_INNER_DMY_ID);
                } else {
                    row.set_midst_sfx_id(-1);
                }
            } else {
                row.set_midst_sfx_id(orig_sfx);
                row.set_midst_dmy_id(orig_dmy);
            }
        }
    }
}

fn fill_player_resistances(player: &PlayerIns) {
    let modules_base = &*player.chr_ins.modules as *const ChrInsModuleContainer as *const u8;
    let resist_ptr = unsafe { *(modules_base.add(0x20) as *const usize) };
    if resist_ptr <= 0x10000 {
        return;
    }
    unsafe {
        let cur = (resist_ptr + 0x10) as *mut i32;
        let max = (resist_ptr + 0x2C) as *const i32;
        for i in 0..7usize {
            let max_val = *max.add(i);
            if max_val > 0 {
                *cur.add(i) = max_val;
            }
        }
    }
}

pub fn apply_continuous_modifiers(rollback: &mut RollbackManager) {
    let player_opt = main_player_mut();

    let mut warp_event = None;
    if let Some(pending) = rollback.pending_warp.as_mut() {
        pending.frames_elapsed += 1;
        if player_opt.is_none() {
            pending.saw_loading = true;
        }
        let landed = pending.saw_loading && player_opt.is_some();
        let timed_out = pending.frames_elapsed >= WARP_HOOK_TIMEOUT_FRAMES;
        if landed || timed_out {
            warp_event = Some(landed && pending.restore_on_land);
        }
    }
    if let Some(should_restore) = warp_event {
        patch::uninstall_warp_hooks(rollback);
        if should_restore {
            rollback.rest_countdown = Some(POST_WARP_REST_DELAY_FRAMES);
        }
    }

    if player_opt.is_some()
        && let Some(left) = rollback.rest_countdown.as_mut()
    {
        if *left > 0 {
            *left -= 1;
        } else {
            rollback.rest_countdown = None;
            if let Ok(event_man) = unsafe { CSEventManImp::instance_mut() } {
                let mut params = TimeTransitionParams::bonfire_rest();
                params.reset_world = false;
                params.reset_main_character = true;
                params.reset_magic_charges = true;
                params.restore_estus = true;
                params.black_screen_time = 0.0;
                params.fade_out_time = 0.05;
                params.fade_in_time = 0.15;
                event_man.world_area_time.fade_out_and_pass_time(params);
                log_line("post-warp full rest restore triggered");
            }
        }
    }

    let Some(player) = player_opt else {
        return;
    };

    // True Time Lock: keep multiplier at 0 AND snap clock back after death/respawn jumps.
    if rollback.freeze_time_active
        && let Ok(time) = unsafe { WorldAreaTime::instance_mut() }
    {
        if time.time_passage_multiplier != 0.0 {
            time.time_passage_multiplier = 0.0;
        }
        if let Some((lh, lm)) = rollback.locked_time {
            let cur_h = time.clock.date.hours() as u32;
            let cur_m = time.clock.date.minutes() as u32;
            if time_diff_minutes(cur_h, cur_m, lh, lm) >= 2 {
                time.request_time(lh, lm, 0);
            }
        }
    }

    if rollback.inf_hp_active {
        let data = &mut player.chr_ins.modules.data;
        if data.max_hp > 0 {
            data.hp = data.max_hp;
        }
    }

    if rollback.immune_status_active {
        fill_player_resistances(player);
    }

    if let Some(speed) = rollback.player_speed {
        player.chr_ins.modules.behavior.animation_speed = speed;
        rollback.speed_reset_pending = false;
    } else if rollback.speed_reset_pending {
        player.chr_ins.modules.behavior.animation_speed = 1.0;
        rollback.speed_reset_pending = false;
    }

    if rollback.light_reapply_delay > 0 {
        rollback.light_reapply_delay -= 1;
    } else {
        match rollback.light_mode {
            1 => ensure_speffect(player, STARLIGHT_SPEFFECT_ID),
            2 | 3 => ensure_speffect(player, LANTERN_SPEFFECT_ID),
            _ => {}
        }
    }

    if rollback.sentry_reveal_active {
        ensure_speffect(player, SENTRY_TORCH_SPEFFECT_ID);
    }

    let buff_mode = rollback.buff_duration_mult;
    if (buff_mode - 1.0).abs() > 0.01 {
        let mut live_ptrs: HashSet<usize> = HashSet::new();
        let mut to_update: Vec<*mut SpecialEffectEntry> = Vec::new();
        for entry in player.chr_ins.special_effect.entries() {
            let addr = entry as *const SpecialEffectEntry as usize;
            live_ptrs.insert(addr);
            if entry.duration <= 1.0 || entry.removal_timer <= 0.0 {
                continue;
            }
            let is_wep_buff = entry
                .param_data
                .is_some_and(|p| unsafe { p.as_ref().wep_param_change() != 0 });
            if is_wep_buff {
                to_update.push(entry as *const SpecialEffectEntry as *mut SpecialEffectEntry);
            }
        }
        rollback
            .scaled_buff_ptrs
            .retain(|addr| live_ptrs.contains(addr));

        for ptr in to_update {
            let addr = ptr as usize;
            unsafe {
                if buff_mode <= 0.01 {
                    (*ptr).removal_timer = (*ptr).duration;
                } else if rollback.scaled_buff_ptrs.insert(addr) {
                    (*ptr).duration *= buff_mode;
                    (*ptr).removal_timer = (*ptr).duration;
                }
            }
        }
    }
}

pub fn handle_request(req: AgentRequest, rollback: &mut RollbackManager) -> AgentResponse {
    match req {
        AgentRequest::Ping => AgentResponse::Pong,
        AgentRequest::GetCapabilities => AgentResponse::Capabilities(collect_capabilities()),
        AgentRequest::GetTelemetry => AgentResponse::Telemetry(collect_telemetry(rollback)),
        AgentRequest::QueryEventFlags(flags) => query_event_flags(flags),
        AgentRequest::DumpBonfires => world::dump_bonfires(),
        AgentRequest::FetchLocalizedNames(ids) => world::fetch_localized_names(ids),
        AgentRequest::SetFeature { id, value } => set_feature(id, value, rollback),
        AgentRequest::RunAction(cmd) => run_action(cmd, rollback),
    }
}

fn query_event_flags(flags: Vec<u32>) -> AgentResponse {
    let Ok(mgr) = (unsafe { CSEventFlagMan::instance() }) else {
        return AgentResponse::EventFlags(Vec::new());
    };
    let out = flags
        .into_iter()
        .map(|f| (f, mgr.virtual_memory_flag.get_flag(f)))
        .collect();
    AgentResponse::EventFlags(out)
}

fn collect_capabilities() -> Vec<FeatureCapability> {
    let dbg_ok = dbg_flags_mut().is_some();
    let time_ok = unsafe { WorldAreaTime::instance() }.is_ok();
    let gdm_ok = unsafe { GameDataMan::instance() }.is_ok();

    let cap = |id, ok| FeatureCapability {
        id,
        available: ok,
        reason: if ok {
            None
        } else {
            Some("游戏尚未进入可操作状态".into())
        },
    };

    vec![
        cap(ids::GOD_MODE, dbg_ok),
        cap(ids::INF_HP, true),
        cap(ids::INF_FP, dbg_ok),
        cap(ids::INF_STAMINA, dbg_ok),
        cap(ids::INF_GOODS, dbg_ok),
        cap(ids::INF_ARROWS, dbg_ok),
        cap(ids::ONE_HIT_KILL, dbg_ok),
        cap(ids::HORSE_NO_DEAD, dbg_ok),
        cap(ids::DISABLE_ENEMY_AI, dbg_ok),
        cap(ids::IMMUNE_STATUS, true),
        cap(ids::NO_RUNE_LOSS, true),
        cap(ids::OUTGOING_DAMAGE_MULT, true),
        cap(ids::INCOMING_DAMAGE_MULT, true),
        cap(ids::FREEZE_TIME, time_ok),
        cap(ids::PLAYER_SPEED, true),
        cap(ids::SHOW_ALL_MAPS, true),
        cap(ids::SHOW_ALL_GRACES, true),
        cap(ids::FORCE_FAST_TRAVEL, true),
        cap(ids::LIGHT_MODE, true),
        cap(ids::SENTRY_TORCH_REVEAL, true),
        cap(ids::BUFF_DURATION_MULT, true),
        cap(ids::RUNES, gdm_ok),
        cap(ids::SCADUTREE_BLESSING, gdm_ok),
        cap(ids::SPIRIT_ASH_BLESSING, gdm_ok),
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
    let live_speed = if let Some(s) = rollback.player_speed {
        s
    } else {
        let live = player.chr_ins.modules.behavior.animation_speed;
        if live.is_finite() && (0.1..=10.0).contains(&live) {
            live
        } else {
            1.0
        }
    };
    let (time_hour, time_minute) = unsafe { WorldAreaTime::instance() }
        .map(|t| (t.clock.date.hours() as u32, t.clock.date.minutes() as u32))
        .unwrap_or((0, 0));

    TelemetrySnapshot {
        in_world: true,
        hp: pgd.current_hp as i32,
        max_hp: pgd.current_max_hp as i32,
        fp: pgd.current_fp as i32,
        max_fp: pgd.current_max_fp as i32,
        stamina: pgd.current_stamina as i32,
        max_stamina: pgd.current_max_stamina as i32,
        level: pgd.level,
        runes: pgd.rune_count,
        vigor: pgd.vigor,
        mind: pgd.mind,
        endurance: pgd.endurance,
        strength: pgd.strength,
        dexterity: pgd.dexterity,
        intelligence: pgd.intelligence,
        faith: pgd.faith,
        arcane: pgd.arcane,
        scadutree_blessing: pgd.scadutree_blessing,
        spirit_ash_blessing: pgd.reversed_spirit_ash,
        time_hour,
        time_minute,
        pos: [bp.x, bp.y, bp.z],
        block_id: i32::from(player.current_block_id),
        player_speed: live_speed,
        ..base
    }
}

fn apply_light_mode(mode: u8, rollback: &mut RollbackManager) {
    let mode = mode.min(3);
    rollback.light_mode = mode;

    if let Some(player) = main_player_mut() {
        player.chr_ins.remove_speffect(STARLIGHT_SPEFFECT_ID);
        player.chr_ins.remove_speffect(LANTERN_SPEFFECT_ID);
    }
    patch_lantern_vfx(rollback, mode == 3);

    match mode {
        0 => rollback.light_reapply_delay = 0,
        1 => {
            rollback.light_reapply_delay = 0;
            if let Some(player) = main_player_mut() {
                player.chr_ins.apply_speffect(STARLIGHT_SPEFFECT_ID, true);
            }
        }
        2 | 3 => rollback.light_reapply_delay = 3,
        _ => {}
    }
    log_line(&format!("LIGHT_MODE = {mode}"));
}

fn set_feature(id: FeatureId, value: FeatureValue, rollback: &mut RollbackManager) -> AgentResponse {
    if main_player_mut().is_none() {
        return AgentResponse::Error("请先进入游戏世界".into());
    }
    if let Some(flags) = dbg_flags_mut()
        && let Some(slot) = dbg_flag_mut(flags, id)
    {
        let FeatureValue::Bool(enabled) = value else {
            return AgentResponse::Error("参数类型不匹配".into());
        };
        rollback.orig_dbg_flags.entry(id).or_insert(*slot);
        *slot = enabled;
        rollback.set_toggle_state(id, enabled);
        log_line(&format!("flag {:?} = {enabled}", id));
        return AgentResponse::Ack;
    }

    match (id, value) {
        (ids::DISABLE_ENEMY_AI, FeatureValue::Bool(enabled)) => {
            let Some(flags) = dbg_flags_mut() else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            if rollback.orig_enemy_ai.is_none() {
                rollback.orig_enemy_ai = Some((flags.all_no_attack, flags.all_no_move));
            }
            flags.all_no_attack = enabled;
            flags.all_no_move = enabled;
            rollback.set_toggle_state(ids::DISABLE_ENEMY_AI, enabled);
            log_line(&format!("DISABLE_ENEMY_AI = {enabled}"));
            AgentResponse::Ack
        }
        (ids::INF_HP, FeatureValue::Bool(enabled)) => {
            rollback.inf_hp_active = enabled;
            rollback.set_toggle_state(ids::INF_HP, enabled);
            AgentResponse::Ack
        }
        (ids::IMMUNE_STATUS, FeatureValue::Bool(enabled)) => {
            rollback.immune_status_active = enabled;
            rollback.set_toggle_state(ids::IMMUNE_STATUS, enabled);
            log_line(&format!("IMMUNE_STATUS = {enabled}"));
            AgentResponse::Ack
        }
        (ids::NO_RUNE_LOSS, FeatureValue::Bool(enabled)) => {
            match patch::set_no_rune_loss(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::NO_RUNE_LOSS, enabled);
                    log_line(&format!("NO_RUNE_LOSS = {enabled}"));
                    AgentResponse::Ack
                }
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        (ids::OUTGOING_DAMAGE_MULT, FeatureValue::Float(mult)) => {
            match patch::set_damage_multipliers(mult, rollback.damage_in_mult, rollback) {
                Ok(()) => AgentResponse::Ack,
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        (ids::INCOMING_DAMAGE_MULT, FeatureValue::Float(mult)) => {
            match patch::set_damage_multipliers(rollback.damage_out_mult, mult, rollback) {
                Ok(()) => AgentResponse::Ack,
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        (ids::FORCE_FAST_TRAVEL, FeatureValue::Bool(enabled)) => {
            match patch::set_fast_travel(enabled, rollback) {
                Ok(()) => {
                    rollback.set_toggle_state(ids::FORCE_FAST_TRAVEL, enabled);
                    log_line(&format!("FORCE_FAST_TRAVEL = {enabled}"));
                    AgentResponse::Ack
                }
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        (ids::FREEZE_TIME, FeatureValue::Bool(enabled)) => {
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            if rollback.orig_time_multiplier.is_none() {
                rollback.orig_time_multiplier = Some(time.time_passage_multiplier);
            }
            rollback.freeze_time_active = enabled;
            if enabled {
                let h = time.clock.date.hours() as u32;
                let m = time.clock.date.minutes() as u32;
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            } else {
                rollback.locked_time = None;
                time.time_passage_multiplier = rollback.orig_time_multiplier.unwrap_or(1.0);
            }
            rollback.set_toggle_state(ids::FREEZE_TIME, enabled);
            AgentResponse::Ack
        }
        (ids::SHOW_ALL_MAPS, FeatureValue::Bool(enabled)) => {
            let Some(ptr) = world::map_debug_flag_ptr(0) else {
                return AgentResponse::Error("地图标记不可用".into());
            };
            unsafe {
                if rollback.orig_show_all_maps.is_none() {
                    rollback.orig_show_all_maps = Some(*ptr);
                }
                *ptr = enabled;
            }
            rollback.set_toggle_state(ids::SHOW_ALL_MAPS, enabled);
            log_line(&format!("SHOW_ALL_MAPS = {enabled}"));
            AgentResponse::Ack
        }
        (ids::SHOW_ALL_GRACES, FeatureValue::Bool(enabled)) => {
            let Some(ptr) = world::map_debug_flag_ptr(1) else {
                return AgentResponse::Error("赐福标记不可用".into());
            };
            unsafe {
                if rollback.orig_show_all_graces.is_none() {
                    rollback.orig_show_all_graces = Some(*ptr);
                }
                *ptr = enabled;
            }
            rollback.set_toggle_state(ids::SHOW_ALL_GRACES, enabled);
            log_line(&format!("SHOW_ALL_GRACES = {enabled}"));
            AgentResponse::Ack
        }
        (ids::PLAYER_SPEED, FeatureValue::Float(speed)) => {
            let clamped = speed.clamp(0.5, 4.0);
            let live = main_player_mut()
                .map(|p| p.chr_ins.modules.behavior.animation_speed)
                .unwrap_or(1.0);
            if (clamped - 1.0).abs() <= 0.01 {
                rollback.player_speed = None;
                if let Some(player) = main_player_mut() {
                    player.chr_ins.modules.behavior.animation_speed = 1.0;
                    rollback.speed_reset_pending = false;
                } else {
                    rollback.speed_reset_pending = true;
                }
            } else {
                rollback.player_speed = Some(clamped);
                rollback.speed_reset_pending = false;
                if let Some(player) = main_player_mut() {
                    player.chr_ins.modules.behavior.animation_speed = clamped;
                }
            }
            log_line(&format!("PLAYER_SPEED = {clamped:.2} (live was {live:.2})"));
            AgentResponse::Ack
        }
        (ids::LIGHT_MODE, FeatureValue::Int(mode)) => {
            apply_light_mode(mode.clamp(0, 3) as u8, rollback);
            AgentResponse::Ack
        }
        (ids::SENTRY_TORCH_REVEAL, FeatureValue::Bool(enabled)) => {
            rollback.sentry_reveal_active = enabled;
            rollback.set_toggle_state(ids::SENTRY_TORCH_REVEAL, enabled);
            if let Some(player) = main_player_mut() {
                if enabled {
                    player.chr_ins.apply_speffect(SENTRY_TORCH_SPEFFECT_ID, true);
                } else {
                    player.chr_ins.remove_speffect(SENTRY_TORCH_SPEFFECT_ID);
                }
            }
            log_line(&format!("SENTRY_TORCH_REVEAL = {enabled}"));
            AgentResponse::Ack
        }
        (ids::BUFF_DURATION_MULT, FeatureValue::Float(mult)) => {
            let normalized = if mult <= 0.01 {
                0.0
            } else {
                mult.clamp(1.0, 10.0)
            };
            rollback.buff_duration_mult = normalized;
            rollback.scaled_buff_ptrs.clear();
            log_line(&format!("BUFF_DURATION_MULT = {normalized}"));
            AgentResponse::Ack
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
        _ => AgentResponse::Error("不支持的功能或参数".into()),
    }
}

fn mutate_player_data(f: impl FnOnce(&mut eldenring::cs::PlayerGameData)) -> AgentResponse {
    if main_player_mut().is_none() {
        return AgentResponse::Error("请先进入游戏世界".into());
    }
    let Ok(gdm) = (unsafe { GameDataMan::instance_mut() }) else {
        return AgentResponse::Error("角色数据未就绪".into());
    };
    f(&mut gdm.main_player_game_data);
    AgentResponse::Ack
}

fn run_action(cmd: ActionCommand, rollback: &mut RollbackManager) -> AgentResponse {
    match cmd {
        ActionCommand::SetTime { hour, minute } => {
            if main_player_mut().is_none() {
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            let h = hour % 24;
            let m = minute % 60;
            time.request_time(h, m, 0);
            if rollback.freeze_time_active {
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            }
            log_line(&format!("SetTime -> {h:02}:{m:02}"));
            AgentResponse::Ack
        }
        ActionCommand::AdvanceTimeHours(hours) => {
            if main_player_mut().is_none() {
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            let Ok(time) = (unsafe { WorldAreaTime::instance_mut() }) else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            let h = (time.clock.date.hours() as u32 + hours) % 24;
            let m = time.clock.date.minutes() as u32;
            time.request_time(h, m, 0);
            if rollback.freeze_time_active {
                rollback.locked_time = Some((h, m));
                time.time_passage_multiplier = 0.0;
            }
            log_line(&format!("SetTime -> {h:02}:{m:02}"));
            AgentResponse::Ack
        }
        ActionCommand::WarpCoords { pos } => {
            if pos[0].abs() < 0.001 && pos[1].abs() < 0.001 && pos[2].abs() < 0.001 {
                return AgentResponse::Error("无效坐标，请重新保存位置".into());
            }
            let Some(player) = main_player_mut() else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            let delta = BlockPosition::from_xyz(pos[0], pos[1], pos[2]) - player.block_position;
            apply_havok_delta(player, delta);
            log_line(&format!(
                "WarpCoords delta=({:.2},{:.2},{:.2}) -> {pos:?}",
                delta.0, delta.1, delta.2
            ));
            AgentResponse::Ack
        }
        ActionCommand::WarpBlock(target) => {
            if target.pos[0].abs() < 0.001
                && target.pos[1].abs() < 0.001
                && target.pos[2].abs() < 0.001
            {
                return AgentResponse::Error("无效坐标，请重新保存位置".into());
            }
            let Some(player) = main_player_mut() else {
                return AgentResponse::Error("请先进入游戏世界".into());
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
                    return AgentResponse::Ack;
                }
            }
            if patch::warp_to_block(target, false, rollback) {
                AgentResponse::Ack
            } else {
                AgentResponse::Error("跨区域传送失败".into())
            }
        }
        ActionCommand::ApplySpEffect { effect_id, .. } => {
            let Some(player) = main_player_mut() else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            player.chr_ins.apply_speffect(effect_id, true);
            AgentResponse::Ack
        }
        ActionCommand::RemoveSpEffect { effect_id } => {
            let Some(player) = main_player_mut() else {
                return AgentResponse::Error("请先进入游戏世界".into());
            };
            player.chr_ins.remove_speffect(effect_id);
            AgentResponse::Ack
        }
        ActionCommand::ResetEventFlags {
            flags,
            reload_world,
            warp_target,
        } => {
            if main_player_mut().is_none() {
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            let Ok(mgr) = (unsafe { CSEventFlagMan::instance_mut() }) else {
                return AgentResponse::Error("状态系统未就绪".into());
            };
            for (flag_id, val) in &flags {
                mgr.virtual_memory_flag.set_flag(*flag_id, *val);
            }
            log_line(&format!(
                "ResetEventFlags count={} reload={reload_world} warp={warp_target:?}",
                flags.len()
            ));

            let warped = warp_target.is_some_and(|t| patch::warp_to_block(t, true, rollback));
            if !warped
                && reload_world
                && let Ok(event_man) = unsafe { CSEventManImp::instance_mut() }
            {
                log_line("ResetEventFlags: falling back to in-place bonfire_rest reload");
                let mut params = TimeTransitionParams::bonfire_rest();
                params.black_screen_time = 1.0;
                params.fade_out_time = 0.4;
                params.fade_in_time = 0.4;
                event_man.world_area_time.fade_out_and_pass_time(params);
            }
            AgentResponse::Ack
        }
        ActionCommand::UnlockMap { .. } => {
            if main_player_mut().is_none() {
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            match world::unlock_all_maps() {
                Ok(()) => AgentResponse::Ack,
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        ActionCommand::UnlockGrace { permanent, .. } => {
            if main_player_mut().is_none() {
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            if !permanent {
                return set_feature(ids::SHOW_ALL_GRACES, FeatureValue::Bool(true), rollback);
            }
            match world::unlock_all_graces() {
                Ok(()) => AgentResponse::Ack,
                Err(msg) => AgentResponse::Error(msg),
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
                return AgentResponse::Error("请先进入游戏世界".into());
            }
            match world::spawn_item(item_id, count, upgrade, ash_of_war, infusion) {
                Ok(()) => AgentResponse::Ack,
                Err(msg) => AgentResponse::Error(msg),
            }
        }
        ActionCommand::RollbackAll => {
            rollback_all(rollback);
            AgentResponse::Ack
        }
    }
}

pub fn rollback_all(rollback: &mut RollbackManager) {
    if let Some(flags) = dbg_flags_mut() {
        for (id, orig) in rollback.orig_dbg_flags.drain() {
            if let Some(slot) = dbg_flag_mut(flags, id) {
                *slot = orig;
            }
        }
        if let Some((orig_no_attack, orig_no_move)) = rollback.orig_enemy_ai.take() {
            flags.all_no_attack = orig_no_attack;
            flags.all_no_move = orig_no_move;
        }
    } else {
        rollback.orig_dbg_flags.clear();
        rollback.orig_enemy_ai = None;
    }

    let _ = patch::set_no_rune_loss(false, rollback);
    let _ = patch::set_fast_travel(false, rollback);
    patch::uninstall_damage_hook(rollback);

    if let Some(orig) = rollback.orig_show_all_maps.take()
        && let Some(ptr) = world::map_debug_flag_ptr(0)
    {
        unsafe {
            *ptr = orig;
        }
    }
    if let Some(orig) = rollback.orig_show_all_graces.take()
        && let Some(ptr) = world::map_debug_flag_ptr(1)
    {
        unsafe {
            *ptr = orig;
        }
    }

    rollback.freeze_time_active = false;
    rollback.locked_time = None;
    if let Some(orig_mult) = rollback.orig_time_multiplier.take()
        && let Ok(time) = unsafe { WorldAreaTime::instance_mut() }
    {
        time.time_passage_multiplier = orig_mult;
    }

    if rollback.player_speed.take().is_some() {
        if let Some(player) = main_player_mut() {
            player.chr_ins.modules.behavior.animation_speed = 1.0;
            rollback.speed_reset_pending = false;
        } else {
            rollback.speed_reset_pending = true;
        }
    }

    if rollback.light_mode != 0 || rollback.orig_lantern_vfx.is_some() {
        apply_light_mode(0, rollback);
    }

    patch::uninstall_warp_hooks(rollback);
    rollback.rest_countdown = None;
    rollback.light_reapply_delay = 0;

    if rollback.sentry_reveal_active {
        rollback.sentry_reveal_active = false;
        if let Some(player) = main_player_mut() {
            player.chr_ins.remove_speffect(SENTRY_TORCH_SPEFFECT_ID);
        }
    }

    rollback.buff_duration_mult = 1.0;
    rollback.scaled_buff_ptrs.clear();
    rollback.inf_hp_active = false;
    rollback.immune_status_active = false;
    rollback.active_toggles.clear();
    log_line("RollbackAll completed");
}

#[cfg(test)]
mod tests {
    use super::to_overworld_absolute;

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
}
