use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use er_protocol::{
    ActionCommand, FeatureCapability, FeatureId, FeatureValue, HookRequest, HookResponse,
    TargetSnapshot, TelemetrySnapshot, ids, pickup_mask,
};
use er_trainer_core::{NamedPipeTransport, TrainerService, TrainerTransport};
use gracevault_model::ToastTone;

use crate::catalog::SharedCatalogs;
use crate::config;
use crate::trainer_memory::{self as memory, TrainerMemory, TrainerTab};

const NAME_SYNC_BATCH_SIZE: usize = 250;
const HUD_POLL_MS: u64 = 50;
#[cfg(test)]
pub(crate) mod tests;
mod worker;
mod writes;
use worker::worker_loop;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientSnapshot {
    pub connected: bool,
    pub memory: TrainerMemory,
    pub last_notice: Option<String>,
    pub toast: Option<String>,
    pub toast_tone: ToastTone,
    pub telemetry: TelemetrySnapshot,
    /// Enabled defeat and prerequisite flags from one complete, session-bound poll.
    pub defeated_flags: Option<HashSet<u32>>,
    pub boss_busy: bool,
    pub capabilities: HashMap<FeatureId, FeatureCapability>,
}

impl ClientSnapshot {
    pub fn ready(&self) -> bool {
        self.connected && self.telemetry.in_world && self.telemetry.session_id != 0
    }
    pub fn hud_enabled(&self) -> bool {
        self.memory.enabled(ids::TARGET_HUD)
    }
    pub fn feature_active(&self, id: FeatureId) -> bool {
        if id == ids::TARGET_HUD {
            self.hud_enabled()
        } else if self.ready() {
            memory::active(&self.telemetry, id)
        } else {
            self.memory.enabled(id)
        }
    }
    pub fn count(&self, page: TrainerTab) -> usize {
        page.features()
            .iter()
            .filter(|&&id| self.feature_active(id))
            .count()
    }

    fn begin_world(&mut self, session: u64) -> Option<TrainerMemory> {
        if session == 0 {
            return None;
        }
        Some(self.memory.clone())
    }

    fn can_challenge(&self, session: u64, boss: u32, rematch: bool) -> bool {
        self.connected
            && self.telemetry.in_world
            && session != 0
            && self.telemetry.session_id == session
            && self
                .defeated_flags
                .as_ref()
                .is_some_and(|flags| !rematch || er_trainer_core::bosses::can_rematch(boss, flags))
    }

    pub fn is_feature_available(&self, id: FeatureId) -> bool {
        match self.capabilities.get(&id) {
            Some(cap) => cap.available,
            None => true,
        }
    }

    pub fn feature_unavailable_reason(&self, id: FeatureId) -> Option<&str> {
        match self.capabilities.get(&id) {
            Some(cap) if !cap.available => cap.reason.as_deref(),
            _ => None,
        }
    }
}

/// Per-field sequence-tracked optimistic overrides so stale telemetry never
/// overwrites fresh clicks, failed requests revert immediately, and unrelated
/// fields never mask each other.
#[derive(Default)]
struct PendingOverrides {
    next_seq: u64,
    bools: HashMap<FeatureId, (bool, u64)>,
    player_speed: Option<(f32, u64)>,
    light_mode: Option<(u8, u64)>,
    buff_duration_mult: Option<(f32, u64)>,
    damage_out_mult: Option<(f32, u64)>,
    damage_in_mult: Option<(f32, u64)>,
    auto_pickup_range: Option<(f32, u64)>,
    auto_pickup_mask: Option<(u8, u64)>,
    parry_display: Option<(u8, u64)>,
    scadutree_blessing: Option<(u8, u64)>,
    spirit_ash_blessing: Option<(u8, u64)>,
    rollback_seq: Option<u64>,
}

impl PendingOverrides {
    fn alloc_seq(&mut self) -> u64 {
        self.next_seq = self.next_seq.wrapping_add(1);
        if self.next_seq == 0 {
            self.next_seq = 1;
        }
        self.next_seq
    }

    fn apply_to(&self, snap: &mut TelemetrySnapshot) {
        if let Some(rb_seq) = self.rollback_seq {
            snap.active_toggles.clear();
            snap.player_speed = 1.0;
            snap.light_mode = 0;
            snap.buff_duration_mult = 1.0;
            snap.damage_out_mult = 1.0;
            snap.damage_in_mult = 1.0;
            snap.auto_pickup_range = 2.0;
            snap.auto_pickup_mask = pickup_mask::DEFAULT;
            snap.parry_display = er_protocol::parry_display::PRACTICE;
            for (&id, &(enabled, seq)) in &self.bools {
                if seq > rb_seq {
                    set_toggle_in_vec(&mut snap.active_toggles, id, enabled);
                }
            }
            if let Some((v, seq)) = self.player_speed
                && seq > rb_seq
            {
                snap.player_speed = v;
            }
            if let Some((v, seq)) = self.light_mode
                && seq > rb_seq
            {
                snap.light_mode = v;
            }
            if let Some((v, seq)) = self.buff_duration_mult
                && seq > rb_seq
            {
                snap.buff_duration_mult = v;
            }
            if let Some((v, seq)) = self.damage_out_mult
                && seq > rb_seq
            {
                snap.damage_out_mult = v;
            }
            if let Some((v, seq)) = self.damage_in_mult
                && seq > rb_seq
            {
                snap.damage_in_mult = v;
            }
            if let Some((v, seq)) = self.auto_pickup_range
                && seq > rb_seq
            {
                snap.auto_pickup_range = v;
            }
            if let Some((v, seq)) = self.auto_pickup_mask
                && seq > rb_seq
            {
                snap.auto_pickup_mask = v;
            }
            if let Some((v, seq)) = self.parry_display
                && seq > rb_seq
            {
                snap.parry_display = v;
            }
        } else {
            for (&id, &(enabled, _)) in &self.bools {
                set_toggle_in_vec(&mut snap.active_toggles, id, enabled);
            }
            if let Some((v, _)) = self.player_speed {
                snap.player_speed = v;
            }
            if let Some((v, _)) = self.light_mode {
                snap.light_mode = v;
            }
            if let Some((v, _)) = self.buff_duration_mult {
                snap.buff_duration_mult = v;
            }
            if let Some((v, _)) = self.damage_out_mult {
                snap.damage_out_mult = v;
            }
            if let Some((v, _)) = self.damage_in_mult {
                snap.damage_in_mult = v;
            }
            if let Some((v, _)) = self.auto_pickup_range {
                snap.auto_pickup_range = v;
            }
            if let Some((v, _)) = self.auto_pickup_mask {
                snap.auto_pickup_mask = v;
            }
            if let Some((v, _)) = self.parry_display {
                snap.parry_display = v;
            }
        }

        if let Some((v, _)) = self.scadutree_blessing {
            snap.scadutree_blessing = v;
        }
        if let Some((v, _)) = self.spirit_ash_blessing {
            snap.spirit_ash_blessing = v;
        }
    }

    fn clear_up_to(&mut self, done_seq: u64) {
        self.bools.retain(|_, (_, seq)| *seq > done_seq);
        clear_opt_if_le(&mut self.player_speed, done_seq);
        clear_opt_if_le(&mut self.light_mode, done_seq);
        clear_opt_if_le(&mut self.buff_duration_mult, done_seq);
        clear_opt_if_le(&mut self.damage_out_mult, done_seq);
        clear_opt_if_le(&mut self.damage_in_mult, done_seq);
        clear_opt_if_le(&mut self.auto_pickup_range, done_seq);
        clear_opt_if_le(&mut self.auto_pickup_mask, done_seq);
        clear_opt_if_le(&mut self.parry_display, done_seq);
        clear_opt_if_le(&mut self.scadutree_blessing, done_seq);
        clear_opt_if_le(&mut self.spirit_ash_blessing, done_seq);
        if self.rollback_seq.is_some_and(|s| s <= done_seq) {
            self.rollback_seq = None;
        }
    }

    fn clear_all(&mut self) {
        self.bools.clear();
        self.player_speed = None;
        self.light_mode = None;
        self.buff_duration_mult = None;
        self.damage_out_mult = None;
        self.damage_in_mult = None;
        self.auto_pickup_range = None;
        self.auto_pickup_mask = None;
        self.parry_display = None;
        self.scadutree_blessing = None;
        self.spirit_ash_blessing = None;
        self.rollback_seq = None;
    }
}

fn clear_opt_if_le<T>(slot: &mut Option<(T, u64)>, done_seq: u64) {
    if slot.as_ref().is_some_and(|(_, s)| *s <= done_seq) {
        *slot = None;
    }
}

fn set_toggle_in_vec(toggles: &mut Vec<FeatureId>, id: FeatureId, enabled: bool) {
    toggles.retain(|x| *x != id);
    if enabled {
        toggles.push(id);
    }
}

#[derive(Default)]
struct SharedState {
    invalid_through: u64,
    disconnected_through: u64,
    failed_feature: Option<FeatureId>,
    restore_count: usize,
    closing: bool,
    restoring_save: bool,
    snap: ClientSnapshot,
    target: Option<TargetSnapshot>,
    pending: PendingOverrides,
    toast_until: Option<Instant>,
    localized_names: HashMap<u32, String>,
}

impl SharedState {
    fn session_for_command(&self, seq: u64) -> Option<u64> {
        (self.snap.connected && seq > self.invalid_through)
            .then_some(self.snap.telemetry.session_id)
    }

    fn session_for_write(&self, seq: u64, global: bool) -> Option<u64> {
        if global {
            return (self.snap.connected && seq > self.disconnected_through).then_some(0);
        }
        if self.restoring_save {
            return None;
        }
        self.session_for_command(seq)
    }
    fn invalidate_commands(&mut self) {
        self.invalid_through = self.pending.next_seq;
        self.pending.clear_all();
    }
}

pub enum UiCommand {
    SetFeature {
        seq: u64,
        id: FeatureId,
        value: FeatureValue,
        toast_on_ok: Option<String>,
    },
    RunAction {
        seq: u64,
        cmd: ActionCommand,
        night: bool,
        toast_on_ok: Option<String>,
    },

    RefreshBosses,
    HudChanged,
    RestoreBarrier(mpsc::SyncSender<Result<(), String>>),
    Shutdown(mpsc::SyncSender<Result<(), String>>),
}

#[derive(Clone)]
struct HudSignal {
    version: Arc<AtomicU64>,
    wake: async_channel::Sender<()>,
}

impl HudSignal {
    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        // One pending wake is enough. GPUI always reads the newest snapshot.
        let _ = self.wake.try_send(());
    }
}

#[derive(Clone)]
struct HudPollControl {
    signal: HudSignal,
    active: Arc<AtomicBool>,
    dynamic: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct TrainerClient {
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    game_pid: Arc<AtomicU32>,
    boss_tab_active: Arc<AtomicBool>,
    item_tab_enabled: Arc<AtomicBool>,
    hud: HudPollControl,
    tx: mpsc::Sender<UiCommand>,
}

pub struct RestorePause(TrainerClient);
impl RestorePause {
    pub fn wait(&self) -> Result<(), String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.0
            .tx
            .send(UiCommand::RestoreBarrier(tx))
            .map_err(|_| "连接线程已停止")?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| "修改器尚未响应，已取消还原".to_string())?
    }
}
impl Drop for RestorePause {
    fn drop(&mut self) {
        update_shared(&self.0.state, &self.0.version, |g| {
            g.restore_count = g.restore_count.saturating_sub(1);
            g.restoring_save = g.restore_count != 0;
            true
        });
    }
}

impl TrainerClient {
    pub fn pause_for_restore(&self) -> RestorePause {
        update_shared(&self.state, &self.version, |g| {
            g.restore_count += 1;
            g.restoring_save = true;
            g.invalidate_commands();
            true
        });
        RestorePause(self.clone())
    }

    pub fn start(
        memory: TrainerMemory,
        initial_names: HashMap<u32, String>,
        catalogs: Arc<SharedCatalogs>,
        wake: async_channel::Sender<()>,
    ) -> Self {
        let initial_names_ver = if initial_names.is_empty() { 0 } else { 1 };
        let state = Arc::new(Mutex::new(SharedState {
            invalid_through: 0,
            disconnected_through: 0,
            failed_feature: None,
            restore_count: 0,
            closing: false,
            restoring_save: false,
            snap: ClientSnapshot {
                memory,
                ..Default::default()
            },
            target: None,
            pending: PendingOverrides::default(),
            toast_until: None,
            localized_names: initial_names,
        }));
        let version = Arc::new(AtomicU64::new(0));
        let names_version = Arc::new(AtomicU64::new(initial_names_ver));
        let game_pid = Arc::new(AtomicU32::new(0));
        let boss_tab_active = Arc::new(AtomicBool::new(false));
        let item_tab_enabled = Arc::new(AtomicBool::new(true));
        let hud = HudPollControl {
            signal: HudSignal {
                version: Default::default(),
                wake,
            },
            active: Arc::new(AtomicBool::new(false)),
            dynamic: Arc::new(AtomicBool::new(true)),
        };
        let (tx, rx) = mpsc::channel();

        let worker_ctx = WorkerContext {
            state: Arc::clone(&state),
            version: Arc::clone(&version),
            names_version: Arc::clone(&names_version),
            game_pid: Arc::clone(&game_pid),
            boss_tab_active: Arc::clone(&boss_tab_active),
            item_tab_enabled: Arc::clone(&item_tab_enabled),
            hud: hud.clone(),
            catalogs,
        };

        let _ = std::thread::Builder::new()
            .name("er-trainer-ipc".into())
            .spawn(move || worker_loop(worker_ctx, rx));

        Self {
            state,
            version,
            names_version,
            game_pid,
            boss_tab_active,
            item_tab_enabled,
            hud,
            tx,
        }
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn target_version(&self) -> u64 {
        self.hud.signal.version.load(Ordering::Acquire)
    }

    pub fn game_pid(&self) -> Option<u32> {
        let p = self.game_pid.load(Ordering::Acquire);
        (p != 0).then_some(p)
    }

    pub fn is_ready(&self) -> bool {
        self.state.lock().is_ok_and(|g| g.snap.ready())
    }

    pub fn target_snapshot(&self) -> Option<TargetSnapshot> {
        self.state.lock().ok().and_then(|g| g.target.clone())
    }

    pub fn set_hud_active(&self, active: bool) {
        if self.hud.active.swap(active, Ordering::AcqRel) != active {
            let _ = self.tx.send(UiCommand::HudChanged);
        }
        if !active
            && let Ok(mut g) = self.state.lock()
            && g.target.take().is_some()
        {
            self.hud.signal.changed();
        }
    }

    pub fn set_hud_settings(&self, cfg: &config::HudConfig) {
        let dynamic = cfg.show_dmg_grid && cfg.use_dynamic_mults;
        if self.hud.dynamic.swap(dynamic, Ordering::AcqRel) != dynamic
            && self.hud.active.load(Ordering::Acquire)
        {
            let _ = self.tx.send(UiCommand::HudChanged);
        }
    }

    pub fn names_version(&self) -> u64 {
        self.names_version.load(Ordering::Acquire)
    }

    pub fn localized_names(&self) -> HashMap<u32, String> {
        self.state
            .lock()
            .map(|g| g.localized_names.clone())
            .unwrap_or_default()
    }

    pub fn set_boss_tab_active(&self, active: bool) {
        self.boss_tab_active.store(active, Ordering::Release);
        if active {
            let _ = self.tx.send(UiCommand::RefreshBosses);
        }
    }

    pub fn set_item_tab_enabled(&self, enabled: bool) {
        self.item_tab_enabled.store(enabled, Ordering::Release);
    }

    pub fn snapshot(&self) -> ClientSnapshot {
        self.state
            .lock()
            .map(|g| {
                let mut snap = g.snap.clone();
                let offline = !snap.ready();
                if offline {
                    snap.telemetry = TelemetrySnapshot::default();
                }
                snap.memory.project(&mut snap.telemetry, offline);
                snap
            })
            .unwrap_or_default()
    }

    pub fn dismiss_notice(&self) {
        update_shared(&self.state, &self.version, |g| {
            g.snap.last_notice.take().is_some()
        });
    }

    pub fn feature_unavailable_reason(&self, id: FeatureId) -> Option<String> {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.snap.feature_unavailable_reason(id).map(str::to_string))
    }

    pub fn memory(&self) -> TrainerMemory {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snap
            .memory
            .clone()
    }

    pub fn change_memory(&self, f: impl FnOnce(&mut TrainerMemory)) {
        update_shared(&self.state, &self.version, |g| {
            if g.closing {
                return false;
            }
            f(&mut g.snap.memory);
            true
        });
    }

    pub fn memory_tip(&self, id: FeatureId) -> &'static str {
        if id == ids::AUTO_PICKUP_SKIP_MINE_STONES {
            "保留拾取设置"
        } else if self.state.lock().is_ok_and(|g| g.snap.memory.remembers(id)) {
            "下次启动时保留开关状态"
        } else {
            "仅本次运行有效"
        }
    }

    pub fn show_toast(&self, msg: impl Into<String>) {
        self.show_toast_with_tone(msg, ToastTone::Success);
    }

    pub fn show_info_toast(&self, msg: impl Into<String>) {
        self.show_toast_with_tone(msg, ToastTone::Info);
    }

    pub fn show_error_toast(&self, msg: impl Into<String>) {
        self.show_toast_with_tone(msg, ToastTone::Error);
    }

    fn show_toast_with_tone(&self, msg: impl Into<String>, tone: ToastTone) {
        let text = msg.into();
        update_shared(&self.state, &self.version, |g| {
            g.snap.toast = Some(text);
            g.snap.toast_tone = tone;
            g.toast_until = Some(Instant::now() + Duration::from_millis(2500));
            true
        });
    }

    pub fn dismiss_toast(&self) {
        update_shared(&self.state, &self.version, |g| {
            if g.snap.toast.is_none() && g.toast_until.is_none() {
                return false;
            }
            g.snap.toast = None;
            g.toast_until = None;
            true
        });
    }

    pub fn expire_toast(&self) {
        let should_check = self
            .state
            .try_lock()
            .is_ok_and(|g| g.toast_until.is_some_and(|u| Instant::now() >= u));
        if should_check {
            update_shared(&self.state, &self.version, |g| {
                if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                    g.toast_until = None;
                    g.snap.toast = None;
                    true
                } else {
                    false
                }
            });
        }
    }

    pub fn refresh_bosses(&self) {
        let _ = self.tx.send(UiCommand::RefreshBosses);
    }

    pub fn set_closing(&self, closing: bool) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).closing = closing;
    }

    pub fn shutdown_and_rollback(&self) -> Result<(), String> {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        self.tx
            .send(UiCommand::Shutdown(done_tx))
            .map_err(|_| "连接线程已停止")?;
        done_rx.recv().map_err(|_| "未收到退出确认")?
    }
}

fn update_shared(
    state: &Mutex<SharedState>,
    version: &AtomicU64,
    f: impl FnOnce(&mut SharedState) -> bool,
) {
    if let Ok(mut g) = state.lock()
        && f(&mut g)
    {
        version.fetch_add(1, Ordering::Release);
    }
}

fn set_toast_locked(g: &mut SharedState, text: String) {
    g.snap.toast = Some(text);
    g.toast_until = Some(Instant::now() + Duration::from_millis(2500));
}

fn has_cjk(name: &str) -> bool {
    name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

fn clear_target_locked(g: &mut SharedState, signal: &HudSignal) {
    if g.target.take().is_some() {
        signal.changed();
    }
}

fn reset_disconnected_locked(g: &mut SharedState, signal: &HudSignal) -> bool {
    let changed = g.snap.connected
        || g.snap.defeated_flags.is_some()
        || g.snap.boss_busy
        || !g.snap.capabilities.is_empty()
        || g.snap.telemetry != TelemetrySnapshot::default();
    if g.snap.connected {
        g.snap.memory.leave_world();
    }
    g.disconnected_through = g.pending.next_seq;
    g.snap.connected = false;
    g.snap.telemetry = TelemetrySnapshot::default();
    g.snap.defeated_flags = None;
    g.snap.boss_busy = false;
    g.snap.capabilities.clear();
    clear_target_locked(g, signal);
    g.invalidate_commands();
    changed
}

struct WorkerContext {
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    game_pid: Arc<AtomicU32>,
    boss_tab_active: Arc<AtomicBool>,
    item_tab_enabled: Arc<AtomicBool>,
    hud: HudPollControl,
    catalogs: Arc<SharedCatalogs>,
}

// Configure dependent parameters before enabling a master switch, including
// after a global rollback that restored the hook's defaults.
fn apply_feature<T: TrainerTransport>(
    service: &TrainerService<T>,
    session: u64,
    id: FeatureId,
    value: FeatureValue,
    m: &TrainerMemory,
) -> Result<(), er_trainer_core::TrainerError> {
    if matches!(value, FeatureValue::Bool(true))
        && matches!(id, ids::AUTO_PICKUP | ids::PARRY_ASSIST)
    {
        for (key, val) in m.parameters() {
            if (key == ids::PARRY_DISPLAY) == (id == ids::PARRY_ASSIST) {
                service.set_feature_for_session(key, val, Some(session))?;
            }
        }
    }
    service.set_feature_for_session(id, value, Some(session))
}

fn receive_target(
    g: &mut SharedState,
    hud: &HudPollControl,
    session: u64,
    target: Option<TargetSnapshot>,
) {
    if !hud.active.load(Ordering::Acquire)
        || !g.snap.ready()
        || (target.is_some() && g.snap.telemetry.session_id != session)
    {
        return;
    }
    if g.target != target {
        g.target = target;
        hud.signal.changed();
    }
}
