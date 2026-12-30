use std::collections::HashMap;

use er_protocol::FeatureId;

pub struct PendingBlockWarp {
    pub coord_hook_addr: usize,
    pub angle_hook_addr: usize,
    pub saw_loading: bool,
    pub frames_elapsed: u32,
    pub restore_on_land: bool,
}

pub struct RollbackManager {
    pub orig_dbg_flags: HashMap<FeatureId, bool>,
    pub orig_enemy_ai: Option<(bool, bool)>,
    pub orig_stealth: Option<(bool, bool)>,
    pub orig_show_all_maps: Option<bool>,
    pub orig_show_all_graces: Option<bool>,
    pub orig_no_rune_loss: Option<[u8; 6]>,
    pub orig_no_rune_arc: Option<u8>,
    pub orig_fast_travel: Option<[u8; 5]>,
    pub orig_open_map: Option<u8>,
    pub orig_close_map: Option<[u8; 5]>,
    pub orig_pickup_hook: Option<usize>,
    pub auto_pickup_active: bool,
    pub auto_pickup_skip_mine_stones: bool,
    pub auto_pickup_range: f32,
    pub auto_pickup_mask: u8,
    /// Snapshot of vanilla `(row_id, radius, height, base_height_offset)` for non-compounding scaling.
    pub orig_pickup_ranges: Vec<(u32, f32, f32, f32)>,
    pub orig_damage_hook: Option<usize>,
    pub damage_out_mult: f32,
    pub damage_in_mult: f32,
    pub parry_assist_active: bool,
    pub full_frame_parry_active: bool,
    pub orig_parry_eval_hook: Option<usize>,
    pub orig_time_multiplier: Option<f32>,
    pub freeze_time_active: bool,
    pub locked_time: Option<(u32, u32)>,
    pub god_mode_active: bool,
    pub god_mode_reset_pending: bool,
    pub inf_hp_active: bool,
    pub immune_status_active: bool,
    pub infinite_great_rune_active: bool,
    pub orig_rune_arc_active: Option<bool>,
    pub great_rune_reset_pending: bool,
    pub player_speed: Option<f32>,
    /// Deferred reset to 1.0 if player pointer was unavailable during speed reset/rollback.
    pub speed_reset_pending: bool,
    /// `0` = off, `1` = starlight (vanilla), `2` = lantern, `3` = glowstone inside torso.
    pub light_mode: u8,
    /// Delay frames before re-applying lantern SpEffect after switching VFX rows.
    pub light_reapply_delay: u8,
    /// Saved `(vfx_row_id, orig_midst_sfx_id, orig_midst_dmy_id)` entries for lantern VFX rollback.
    pub orig_lantern_vfx: Option<Vec<(u32, i32, i16)>>,
    /// Independent passive anti-invisibility (Sentry's Torch, SpEffect 416).
    pub sentry_reveal_active: bool,
    /// `1.0` = vanilla, `> 1.0` = duration multiplier, `0.0` = permanent.
    pub buff_duration_mult: f32,
    /// Maps live `SpecialEffectEntry` address -> original vanilla duration for non-compounding scaling.
    pub scaled_buff_orig: HashMap<usize, f32>,
    pub pending_warp: Option<PendingBlockWarp>,
    /// Countdown frames after warp landing to trigger full Grace-style status/flask restore.
    pub rest_countdown: Option<u8>,
    pub active_toggles: Vec<FeatureId>,
    // Session & deferred rollback tracking
    pub was_in_world: bool,
    pub last_session_id: u64,
    pub saw_title_screen: bool,
    pub dbg_flags_reset_pending: bool,
    pub time_reset_pending: bool,
    pub sentry_remove_pending: bool,
    pub light_remove_pending: bool,
    pub pickup_ranges_restore_pending: bool,
    pub mount_speed_reset_pending: bool,
}

impl Default for RollbackManager {
    fn default() -> Self {
        Self {
            orig_dbg_flags: HashMap::new(),
            orig_enemy_ai: None,
            orig_stealth: None,
            orig_show_all_maps: None,
            orig_show_all_graces: None,
            orig_no_rune_loss: None,
            orig_no_rune_arc: None,
            orig_fast_travel: None,
            orig_open_map: None,
            orig_close_map: None,
            orig_pickup_hook: None,
            auto_pickup_active: false,
            auto_pickup_skip_mine_stones: false,
            auto_pickup_range: 2.0,
            auto_pickup_mask: er_protocol::pickup_mask::DEFAULT,
            orig_pickup_ranges: Vec::new(),
            orig_damage_hook: None,
            damage_out_mult: 1.0,
            damage_in_mult: 1.0,
            parry_assist_active: false,
            full_frame_parry_active: false,
            orig_parry_eval_hook: None,
            orig_time_multiplier: None,
            freeze_time_active: false,
            locked_time: None,
            god_mode_active: false,
            god_mode_reset_pending: false,
            inf_hp_active: false,
            immune_status_active: false,
            infinite_great_rune_active: false,
            orig_rune_arc_active: None,
            great_rune_reset_pending: false,
            player_speed: None,
            speed_reset_pending: false,
            light_mode: 0,
            light_reapply_delay: 0,
            orig_lantern_vfx: None,
            sentry_reveal_active: false,
            buff_duration_mult: 1.0,
            scaled_buff_orig: HashMap::new(),
            pending_warp: None,
            rest_countdown: None,
            active_toggles: Vec::new(),
            was_in_world: false,
            last_session_id: 0,
            saw_title_screen: false,
            dbg_flags_reset_pending: false,
            time_reset_pending: false,
            sentry_remove_pending: false,
            light_remove_pending: false,
            pickup_ranges_restore_pending: false,
            mount_speed_reset_pending: false,
        }
    }
}

impl RollbackManager {
    pub fn has_any_active_mod(&self) -> bool {
        !self.active_toggles.is_empty()
            || self.player_speed.is_some_and(|s| (s - 1.0).abs() > 0.01)
            || (self.damage_out_mult - 1.0).abs() > 0.01
            || (self.damage_in_mult - 1.0).abs() > 0.01
            || self.light_mode != 0
            || (self.buff_duration_mult - 1.0).abs() > 0.01
            || self.auto_pickup_active
    }

    pub fn has_continuous_work(&self) -> bool {
        self.has_any_active_mod()
            || self.god_mode_reset_pending
            || self.great_rune_reset_pending
            || self.speed_reset_pending
            || self.mount_speed_reset_pending
            || self.dbg_flags_reset_pending
            || self.time_reset_pending
            || self.sentry_remove_pending
            || self.light_remove_pending
            || self.pickup_ranges_restore_pending
            || self.light_reapply_delay > 0
            || self.pending_warp.is_some()
            || self.rest_countdown.is_some()
    }

    pub fn set_toggle_state(&mut self, id: FeatureId, on: bool) {
        self.active_toggles.retain(|x| *x != id);
        if on {
            self.active_toggles.push(id);
        }
    }

    pub fn current_speed(&self) -> f32 {
        self.player_speed.unwrap_or(1.0)
    }

    /// Resets character-instance-scoped transient state on character switch
    /// while keeping all active modifier toggles enabled.
    pub fn prepare_character_switch(&mut self, new_char_rune_arc_active: bool) {
        self.scaled_buff_orig.clear();
        self.rest_countdown = None;
        self.light_reapply_delay = 0;
        self.god_mode_reset_pending = false;
        self.speed_reset_pending = false;
        self.mount_speed_reset_pending = false;
        self.sentry_remove_pending = false;
        self.light_remove_pending = false;
        self.great_rune_reset_pending = false;
        self.orig_rune_arc_active = self
            .infinite_great_rune_active
            .then_some(new_char_rune_arc_active);
    }
}

#[cfg(test)]
mod tests {
    use super::RollbackManager;
    use er_protocol::ids;

    #[test]
    fn great_rune_reset_pending_keeps_continuous_work_active() {
        let mut rb = RollbackManager::default();
        assert!(!rb.has_continuous_work());
        rb.great_rune_reset_pending = true;
        assert!(rb.has_continuous_work());
        rb.great_rune_reset_pending = false;
        assert!(!rb.has_continuous_work());
    }

    #[test]
    fn character_switch_preserves_toggles_recaptures_great_rune_and_clears_stale_pending() {
        let mut rb = RollbackManager {
            active_toggles: vec![
                ids::STEALTH_MODE,
                ids::INFINITE_GREAT_RUNE,
                ids::FREEZE_TIME,
            ],
            infinite_great_rune_active: true,
            orig_rune_arc_active: Some(false),
            freeze_time_active: true,
            god_mode_reset_pending: true,
            speed_reset_pending: true,
            mount_speed_reset_pending: true,
            sentry_remove_pending: true,
            light_remove_pending: true,
            great_rune_reset_pending: true,
            rest_countdown: Some(5),
            light_reapply_delay: 2,
            ..Default::default()
        };
        rb.scaled_buff_orig.insert(0x1234, 60.0);

        rb.prepare_character_switch(true);

        assert_eq!(
            rb.active_toggles,
            vec![
                ids::STEALTH_MODE,
                ids::INFINITE_GREAT_RUNE,
                ids::FREEZE_TIME,
            ]
        );
        assert!(rb.infinite_great_rune_active);
        assert_eq!(rb.orig_rune_arc_active, Some(true));
        assert!(!rb.god_mode_reset_pending);
        assert!(!rb.speed_reset_pending);
        assert!(!rb.mount_speed_reset_pending);
        assert!(!rb.sentry_remove_pending);
        assert!(!rb.light_remove_pending);
        assert!(!rb.great_rune_reset_pending);
        assert_eq!(rb.rest_countdown, None);
        assert_eq!(rb.light_reapply_delay, 0);
        assert!(rb.scaled_buff_orig.is_empty());

        rb.infinite_great_rune_active = false;
        rb.prepare_character_switch(true);
        assert_eq!(rb.orig_rune_arc_active, None);
    }
}
