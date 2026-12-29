use std::collections::{HashMap, HashSet};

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
    pub orig_show_all_maps: Option<bool>,
    pub orig_show_all_graces: Option<bool>,
    pub orig_no_rune_loss: Option<[u8; 6]>,
    pub orig_no_rune_arc: Option<u8>,
    pub orig_fast_travel: Option<[u8; 5]>,
    pub orig_damage_hook: Option<usize>,
    pub damage_out_mult: f32,
    pub damage_in_mult: f32,
    pub orig_time_multiplier: Option<f32>,
    pub freeze_time_active: bool,
    pub locked_time: Option<(u32, u32)>,
    pub inf_hp_active: bool,
    pub immune_status_active: bool,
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
    pub scaled_buff_ptrs: HashSet<usize>,
    pub pending_warp: Option<PendingBlockWarp>,
    /// Countdown frames after warp landing to trigger full Grace-style status/flask restore.
    pub rest_countdown: Option<u8>,
    pub active_toggles: Vec<FeatureId>,
}

impl Default for RollbackManager {
    fn default() -> Self {
        Self {
            orig_dbg_flags: HashMap::new(),
            orig_enemy_ai: None,
            orig_show_all_maps: None,
            orig_show_all_graces: None,
            orig_no_rune_loss: None,
            orig_no_rune_arc: None,
            orig_fast_travel: None,
            orig_damage_hook: None,
            damage_out_mult: 1.0,
            damage_in_mult: 1.0,
            orig_time_multiplier: None,
            freeze_time_active: false,
            locked_time: None,
            inf_hp_active: false,
            immune_status_active: false,
            player_speed: None,
            speed_reset_pending: false,
            light_mode: 0,
            light_reapply_delay: 0,
            orig_lantern_vfx: None,
            sentry_reveal_active: false,
            buff_duration_mult: 1.0,
            scaled_buff_ptrs: HashSet::new(),
            pending_warp: None,
            rest_countdown: None,
            active_toggles: Vec::new(),
        }
    }
}

impl RollbackManager {
    pub fn has_continuous_work(&self) -> bool {
        self.inf_hp_active
            || self.immune_status_active
            || self.freeze_time_active
            || self.light_mode != 0
            || self.light_reapply_delay > 0
            || self.sentry_reveal_active
            || self.pending_warp.is_some()
            || self.rest_countdown.is_some()
            || self.speed_reset_pending
            || self.player_speed.is_some_and(|s| (s - 1.0).abs() > 0.01)
            || (self.buff_duration_mult - 1.0).abs() > 0.01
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
}
