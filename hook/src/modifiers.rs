use std::collections::HashSet;

use eldenring::cs::{
    CSEventManImp, ChrInsExt, ChrInsModuleContainer, GameDataMan, GameMan, PlayerIns,
    SoloParamRepository, SpEffectParam, SpEffectVfxParam, SpecialEffect, SpecialEffectEntry,
    TimeTransitionParams, WorldAreaTime,
};
use fromsoftware_shared::FromStatic;

use crate::log_line;
use crate::ops::{dbg_flag_mut, dbg_flags_mut, main_player_mut, write_stealth_dbg_flags};
use crate::parry;
use crate::patch;
use crate::pickup;
use crate::rollback::RollbackManager;
use crate::world;

pub(crate) const STARLIGHT_SPEFFECT_ID: i32 = 1_414_000;
pub(crate) const LANTERN_SPEFFECT_ID: i32 = 3_245;
pub(crate) const SENTRY_TORCH_SPEFFECT_ID: i32 = 416;
const GLOWSTONE_SFX_ID: i32 = 302_031;
const BODY_INNER_DMY_ID: i16 = 905;
const POST_WARP_REST_DELAY_FRAMES: u8 = 10;
const WARP_HOOK_TIMEOUT_FRAMES: u32 = 3600;
const MAX_SPEFFECT_NODES: usize = 512;

const _: () = assert!(std::mem::offset_of!(SpecialEffect, owner) == 0x10);
const _: () = assert!(std::mem::offset_of!(SpecialEffectEntry, removal_timer) == 0x40);

pub(crate) fn sanitize_time_multiplier(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 1.0 }
}

fn hash_session(save_slot: i32, char_name: &[u16; 17]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in save_slot.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    for &unit in char_name {
        for b in unit.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        if unit == 0 {
            break;
        }
    }
    if hash == 0 { 1 } else { hash }
}

pub(crate) fn current_session_id() -> u64 {
    let Ok(gdm) = (unsafe { GameDataMan::instance() }) else {
        return 0;
    };
    let save_slot = unsafe { GameMan::instance() }
        .map(|gm| gm.save_slot)
        .unwrap_or(-1);
    hash_session(save_slot, &gdm.main_player_game_data.character_name)
}

/// Traverses `SpecialEffect` doubly-linked list via raw `*mut` pointers from `&mut self`,
/// avoiding UB from casting shared `&SpecialEffectEntry` references to `*mut`.
fn for_each_speffect_mut(
    player: &mut PlayerIns,
    mut f: impl FnMut(usize, &mut SpecialEffectEntry),
) {
    let base = (&mut *player.chr_ins.special_effect) as *mut SpecialEffect as *mut u8;
    let mut cur = unsafe { *(base.add(0x08) as *mut *mut SpecialEffectEntry) };
    for _ in 0..MAX_SPEFFECT_NODES {
        let addr = cur as usize;
        if addr <= 0x10000 {
            break;
        }
        // Read `next` (offset 0x30 in SpecialEffectEntry) before yielding mutable reference.
        let next = unsafe { *((cur as *const u8).add(0x30) as *const *mut SpecialEffectEntry) };
        let entry = unsafe { &mut *cur };
        f(addr, entry);
        cur = next;
    }
}

pub(crate) fn restore_scaled_buffs(player: &mut PlayerIns, rollback: &mut RollbackManager) {
    if rollback.scaled_buff_orig.is_empty() {
        return;
    }
    let orig_map = &rollback.scaled_buff_orig;
    for_each_speffect_mut(player, |addr, entry| {
        if let Some(&orig_dur) = orig_map.get(&addr) {
            entry.duration = orig_dur;
            entry.removal_timer = entry.removal_timer.min(orig_dur);
        }
    });
    rollback.scaled_buff_orig.clear();
}

fn ensure_speffect(player: &mut PlayerIns, effect_id: i32) {
    let mut found = false;
    for_each_speffect_mut(player, |_addr, entry| {
        if !found && entry.param_id == effect_id {
            found = true;
            if entry.duration > 0.0 && entry.removal_timer > 0.0 && entry.removal_timer < 15.0 {
                entry.removal_timer = entry.duration;
            }
        }
    });
    if !found {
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

pub(crate) fn apply_light_mode(mode: u8, rollback: &mut RollbackManager) {
    let mode = mode.min(3);
    rollback.light_mode = mode;

    if let Some(player) = main_player_mut() {
        player.chr_ins.remove_speffect(STARLIGHT_SPEFFECT_ID);
        player.chr_ins.remove_speffect(LANTERN_SPEFFECT_ID);
        rollback.light_remove_pending = false;
    } else if mode == 0 {
        rollback.light_remove_pending = true;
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

fn is_locomotion_anim_id(anim_id: i32) -> bool {
    anim_id >= 0 && (anim_id / 1_000_000) < 600 && (anim_id % 1_000_000) < 20_000
}

pub(crate) fn is_player_locomoting(player: &PlayerIns) -> bool {
    let flags = player.chr_ins.modules.action_flag.action_modifiers_flags;
    if flags.dodging()
        || flags.perfect_invincibility()
        || flags.force_parry_mode()
        || flags.super_armor()
    {
        return false;
    }
    let ta = &player.chr_ins.modules.time_act;
    let cur = &ta.anim_queue[(ta.read_idx as usize) % ta.anim_queue.len()];
    is_locomotion_anim_id(cur.anim_id)
}

pub(crate) fn reset_player_and_mount_speed(player: &mut PlayerIns) {
    player.chr_ins.modules.behavior.animation_speed = 1.0;
    if player.chr_ins.modules.ride.is_mounted
        && let Some(mut mount_ptr) = player.chr_ins.modules.ride.last_mounted
    {
        unsafe {
            mount_ptr.as_mut().modules.behavior.animation_speed = 1.0;
        }
    }
}

pub fn apply_continuous_modifiers(rollback: &mut RollbackManager) {
    // Drain singleton-level deferred rollbacks whenever their singletons become ready.
    if rollback.dbg_flags_reset_pending
        && let Some(flags) = dbg_flags_mut()
    {
        for (id, orig) in rollback.orig_dbg_flags.drain() {
            if let Some(slot) = dbg_flag_mut(flags, id) {
                *slot = orig;
            }
        }
        if let Some((orig_no_attack, orig_no_move)) = rollback.orig_enemy_ai.take() {
            flags.all_no_attack = orig_no_attack;
            flags.all_no_move = orig_no_move;
        }
        if let Some((orig_hide, orig_silence)) = rollback.orig_stealth.take() {
            write_stealth_dbg_flags(flags, orig_hide, orig_silence);
        }
        rollback.dbg_flags_reset_pending = false;
    }

    if rollback.time_reset_pending
        && let Ok(time) = unsafe { WorldAreaTime::instance_mut() }
    {
        if let Some(orig_mult) = rollback.orig_time_multiplier.take() {
            time.time_passage_multiplier = sanitize_time_multiplier(orig_mult);
        }
        rollback.time_reset_pending = false;
    }

    if rollback.pickup_ranges_restore_pending && !rollback.auto_pickup_active {
        let _ = pickup::sync_ranges(rollback);
    }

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
        rollback.was_in_world = false;
        rollback.scaled_buff_orig.clear();
        if unsafe { GameMan::instance() }
            .ok()
            .is_some_and(|gm| gm.save_slot < 0 || gm.character_name_is_empty)
        {
            rollback.saw_title_screen = true;
            if rollback.pending_warp.is_some() {
                patch::uninstall_warp_hooks(rollback);
            }
            rollback.rest_countdown = None;
        }
        return;
    };

    let cur_session = current_session_id();
    if rollback.last_session_id != 0 && cur_session != 0 && cur_session != rollback.last_session_id
    {
        log_line("character switch detected; preserving active modifiers for new character");
        if rollback.pending_warp.is_some() {
            patch::uninstall_warp_hooks(rollback);
        }
        let new_char_rune_arc = unsafe { player.player_game_data.as_ref().rune_arc_active };
        rollback.prepare_character_switch(new_char_rune_arc);
        rollback.saw_title_screen = true;
        rollback.was_in_world = false;
        rollback.last_session_id = cur_session;
    }

    // Re-enforce singleton/param-backed toggles after returning from loading or title screen.
    if !rollback.was_in_world {
        rollback.was_in_world = true;
        if cur_session != 0 {
            rollback.last_session_id = cur_session;
        }
        if let Some(flags) = dbg_flags_mut() {
            for &id in &rollback.active_toggles {
                if let Some(slot) = dbg_flag_mut(flags, id) {
                    *slot = true;
                } else if id == er_protocol::ids::DISABLE_ENEMY_AI {
                    flags.all_no_attack = true;
                    flags.all_no_move = true;
                } else if id == er_protocol::ids::STEALTH_MODE {
                    write_stealth_dbg_flags(flags, true, true);
                }
            }
        }
        if rollback.active_toggles.contains(&er_protocol::ids::SHOW_ALL_MAPS)
            && let Some(ptr) = world::map_debug_flag_ptr(0)
        {
            unsafe {
                *ptr = true;
            }
        }
        if rollback.active_toggles.contains(&er_protocol::ids::SHOW_ALL_GRACES)
            && let Some(ptr) = world::map_debug_flag_ptr(1)
        {
            unsafe {
                *ptr = true;
            }
        }
        if rollback.auto_pickup_active {
            let _ = pickup::sync_ranges(rollback);
        }
        if rollback.freeze_time_active
            && rollback.saw_title_screen
            && let Ok(time) = unsafe { WorldAreaTime::instance_mut() }
        {
            let h = time.clock.date.hours() as u32;
            let m = time.clock.date.minutes() as u32;
            rollback.locked_time = Some((h, m));
            time.time_passage_multiplier = 0.0;
        }
        rollback.saw_title_screen = false;
    }

    // Drain player-scoped deferred rollbacks once player is valid again.
    if rollback.sentry_remove_pending && !rollback.sentry_reveal_active {
        player.chr_ins.remove_speffect(SENTRY_TORCH_SPEFFECT_ID);
        rollback.sentry_remove_pending = false;
    }
    if rollback.light_remove_pending && rollback.light_mode == 0 {
        player.chr_ins.remove_speffect(STARLIGHT_SPEFFECT_ID);
        player.chr_ins.remove_speffect(LANTERN_SPEFFECT_ID);
        rollback.light_remove_pending = false;
    }
    if rollback.mount_speed_reset_pending
        && rollback.player_speed.is_none()
        && player.chr_ins.modules.ride.is_mounted
        && let Some(mut mount_ptr) = player.chr_ins.modules.ride.last_mounted
    {
        unsafe {
            mount_ptr.as_mut().modules.behavior.animation_speed = 1.0;
        }
        rollback.mount_speed_reset_pending = false;
    }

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

    if rollback.god_mode_active {
        player.chr_ins.debug_flags.set_disabled_hit(true);
        rollback.god_mode_reset_pending = false;
    } else if rollback.god_mode_reset_pending {
        player.chr_ins.debug_flags.set_disabled_hit(false);
        rollback.god_mode_reset_pending = false;
    }

    if rollback.inf_hp_active {
        let data = &mut player.chr_ins.modules.data;
        if data.max_hp > 0 {
            data.hp = data.max_hp;
        }
    }

    if rollback.infinite_great_rune_active {
        unsafe {
            player.player_game_data.as_mut().rune_arc_active = true;
        }
        rollback.great_rune_reset_pending = false;
    } else if rollback.great_rune_reset_pending {
        if let Some(orig) = rollback.orig_rune_arc_active.take() {
            unsafe {
                player.player_game_data.as_mut().rune_arc_active = orig;
            }
        }
        rollback.great_rune_reset_pending = false;
    }

    if rollback.immune_status_active {
        fill_player_resistances(player);
    }

    if let Some(speed) = rollback.player_speed {
        let p_speed = if is_player_locomoting(player) {
            speed
        } else {
            1.0
        };
        player.chr_ins.modules.behavior.animation_speed = p_speed;
        if player.chr_ins.modules.ride.is_mounted
            && let Some(mut mount_ptr) = player.chr_ins.modules.ride.last_mounted
        {
            let mount = unsafe { mount_ptr.as_mut() };
            let mta = &mount.modules.time_act;
            let mcur = &mta.anim_queue[(mta.read_idx as usize) % mta.anim_queue.len()];
            mount.modules.behavior.animation_speed = if is_locomotion_anim_id(mcur.anim_id) {
                speed
            } else {
                1.0
            };
        }
        rollback.speed_reset_pending = false;
    } else if rollback.speed_reset_pending {
        reset_player_and_mount_speed(player);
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
        let orig_map = &mut rollback.scaled_buff_orig;
        for_each_speffect_mut(player, |addr, entry| {
            live_ptrs.insert(addr);
            if entry.duration <= 1.0 || entry.removal_timer <= 0.0 {
                return;
            }
            let is_wep_buff = entry
                .param_data
                .is_some_and(|p| unsafe { p.as_ref().wep_param_change() != 0 });
            if !is_wep_buff {
                return;
            }
            let orig = *orig_map.entry(addr).or_insert(entry.duration);
            if buff_mode <= 0.01 {
                entry.duration = orig;
                entry.removal_timer = orig;
            } else {
                let target = orig * buff_mode;
                if (entry.duration - target).abs() > 0.05 {
                    entry.duration = target;
                    entry.removal_timer = target;
                }
            }
        });
        orig_map.retain(|addr, _| live_ptrs.contains(addr));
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
        if let Some((orig_hide, orig_silence)) = rollback.orig_stealth.take() {
            write_stealth_dbg_flags(flags, orig_hide, orig_silence);
        }
        rollback.dbg_flags_reset_pending = false;
    } else if !rollback.orig_dbg_flags.is_empty()
        || rollback.orig_enemy_ai.is_some()
        || rollback.orig_stealth.is_some()
    {
        rollback.dbg_flags_reset_pending = true;
    }

    let _ = patch::set_no_rune_loss(false, rollback);
    let _ = patch::set_fast_travel(false, rollback);
    parry::rollback_all(rollback);
    pickup::rollback_all(rollback);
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
    if let Some(orig_mult) = rollback.orig_time_multiplier {
        if let Ok(time) = unsafe { WorldAreaTime::instance_mut() } {
            time.time_passage_multiplier = sanitize_time_multiplier(orig_mult);
            rollback.orig_time_multiplier = None;
            rollback.time_reset_pending = false;
        } else {
            rollback.time_reset_pending = true;
        }
    }

    if rollback.player_speed.take().is_some() {
        if let Some(player) = main_player_mut() {
            let is_mounted = player.chr_ins.modules.ride.is_mounted;
            reset_player_and_mount_speed(player);
            rollback.speed_reset_pending = false;
            rollback.mount_speed_reset_pending = !is_mounted;
        } else {
            rollback.speed_reset_pending = true;
            rollback.mount_speed_reset_pending = true;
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
            rollback.sentry_remove_pending = false;
        } else {
            rollback.sentry_remove_pending = true;
        }
    }

    if rollback.god_mode_active || rollback.god_mode_reset_pending {
        rollback.god_mode_active = false;
        if let Some(player) = main_player_mut() {
            player.chr_ins.debug_flags.set_disabled_hit(false);
            rollback.god_mode_reset_pending = false;
        } else {
            rollback.god_mode_reset_pending = true;
        }
    }

    if rollback.infinite_great_rune_active
        || rollback.great_rune_reset_pending
        || rollback.orig_rune_arc_active.is_some()
    {
        rollback.infinite_great_rune_active = false;
        if let Some(player) = main_player_mut() {
            if let Some(orig) = rollback.orig_rune_arc_active.take() {
                unsafe {
                    player.player_game_data.as_mut().rune_arc_active = orig;
                }
            }
            rollback.great_rune_reset_pending = false;
        } else {
            rollback.great_rune_reset_pending = rollback.orig_rune_arc_active.is_some();
        }
    }

    rollback.buff_duration_mult = 1.0;
    if let Some(player) = main_player_mut() {
        restore_scaled_buffs(player, rollback);
    } else {
        rollback.scaled_buff_orig.clear();
    }
    rollback.inf_hp_active = false;
    rollback.immune_status_active = false;
    rollback.active_toggles.clear();
    log_line("RollbackAll completed");
}

#[cfg(test)]
mod tests {
    use super::{hash_session, is_locomotion_anim_id, sanitize_time_multiplier};

    #[test]
    fn recognizes_only_locomotion_anim_ids() {
        for id in [0, 2_000, 12_000, 18_500, 20_002_000] {
            assert!(is_locomotion_anim_id(id), "expected locomotion for {id}");
        }
        for id in [-1, 20_000, 30_000, 41_000, 50_000, 60_000, 692_040_000] {
            assert!(!is_locomotion_anim_id(id), "expected non-locomotion for {id}");
        }
    }

    #[test]
    fn hashes_sessions_non_zero_and_distinct() {
        let mut name_a = [0u16; 17];
        name_a[0] = 'A' as u16;
        let mut name_b = [0u16; 17];
        name_b[0] = 'B' as u16;

        let ha = hash_session(0, &name_a);
        let hb = hash_session(0, &name_b);
        let ha_slot1 = hash_session(1, &name_a);
        assert_ne!(ha, 0);
        assert_ne!(ha, hb);
        assert_ne!(ha, ha_slot1);
        assert_eq!(ha, hash_session(0, &name_a));
    }

    #[test]
    fn sanitizes_time_multiplier() {
        assert_eq!(sanitize_time_multiplier(0.0), 1.0);
        assert_eq!(sanitize_time_multiplier(-1.0), 1.0);
        assert_eq!(sanitize_time_multiplier(f32::NAN), 1.0);
        assert_eq!(sanitize_time_multiplier(f32::INFINITY), 1.0);
        assert_eq!(sanitize_time_multiplier(2.5), 2.5);
    }
}
