use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use er_protocol::{
    ActionCommand, FeatureCapability, FeatureId, FeatureValue, HookRequest, HookResponse,
    TargetSnapshot, TelemetrySnapshot, ids, pickup_mask,
};
use er_trainer_core::{
    NamedPipeTransport, NoopSaveAdapter, RollingFileSaveAdapter, SaveGuard, TrainerService,
    TrainerTransport,
};

use crate::catalog::SharedCatalogs;
use crate::config;

const NAME_SYNC_BATCH_SIZE: usize = 250;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientSnapshot {
    pub connected: bool,
    pub last_notice: Option<String>,
    pub toast: Option<String>,
    pub telemetry: TelemetrySnapshot,
    pub defeated_flags: HashSet<u32>,
    pub capabilities: HashMap<FeatureId, FeatureCapability>,
}

impl ClientSnapshot {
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
            for (&id, &(enabled, seq)) in &self.bools {
                if seq > rb_seq {
                    set_toggle_in_vec(&mut snap.active_toggles, id, enabled);
                }
            }
            if let Some((v, seq)) = self.player_speed && seq > rb_seq {
                snap.player_speed = v;
            }
            if let Some((v, seq)) = self.light_mode && seq > rb_seq {
                snap.light_mode = v;
            }
            if let Some((v, seq)) = self.buff_duration_mult && seq > rb_seq {
                snap.buff_duration_mult = v;
            }
            if let Some((v, seq)) = self.damage_out_mult && seq > rb_seq {
                snap.damage_out_mult = v;
            }
            if let Some((v, seq)) = self.damage_in_mult && seq > rb_seq {
                snap.damage_in_mult = v;
            }
            if let Some((v, seq)) = self.auto_pickup_range && seq > rb_seq {
                snap.auto_pickup_range = v;
            }
            if let Some((v, seq)) = self.auto_pickup_mask && seq > rb_seq {
                snap.auto_pickup_mask = v;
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

struct SharedState {
    snap: ClientSnapshot,
    target: Option<TargetSnapshot>,
    pending: PendingOverrides,
    toast_until: Option<Instant>,
    localized_names: HashMap<u32, String>,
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
        toast_on_ok: Option<String>,
    },
    RefreshBosses,
    Shutdown(mpsc::SyncSender<()>),
}

#[derive(Clone)]
pub struct TrainerClient {
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    target_version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    boss_tab_active: Arc<AtomicBool>,
    item_tab_enabled: Arc<AtomicBool>,
    hud_active: Arc<AtomicBool>,
    hud_poll_ms: Arc<AtomicU64>,
    tx: mpsc::Sender<UiCommand>,
}

impl TrainerClient {
    pub fn start(initial_names: HashMap<u32, String>, catalogs: Arc<SharedCatalogs>) -> Self {
        let initial_names_ver = if initial_names.is_empty() { 0 } else { 1 };
        let state = Arc::new(Mutex::new(SharedState {
            snap: ClientSnapshot::default(),
            target: None,
            pending: PendingOverrides::default(),
            toast_until: None,
            localized_names: initial_names,
        }));
        let version = Arc::new(AtomicU64::new(0));
        let target_version = Arc::new(AtomicU64::new(0));
        let names_version = Arc::new(AtomicU64::new(initial_names_ver));
        let boss_tab_active = Arc::new(AtomicBool::new(false));
        let item_tab_enabled = Arc::new(AtomicBool::new(true));
        let hud_active = Arc::new(AtomicBool::new(false));
        let hud_poll_ms = Arc::new(AtomicU64::new(50));
        let (tx, rx) = mpsc::channel();

        let worker_state = Arc::clone(&state);
        let worker_ver = Arc::clone(&version);
        let worker_target_ver = Arc::clone(&target_version);
        let worker_names_ver = Arc::clone(&names_version);
        let worker_boss_active = Arc::clone(&boss_tab_active);
        let worker_item_enabled = Arc::clone(&item_tab_enabled);
        let worker_hud_active = Arc::clone(&hud_active);
        let worker_hud_poll_ms = Arc::clone(&hud_poll_ms);

        let _ = std::thread::Builder::new()
            .name("er-trainer-ipc".into())
            .spawn(move || {
                worker_loop(
                    worker_state,
                    worker_ver,
                    worker_target_ver,
                    worker_names_ver,
                    worker_boss_active,
                    worker_item_enabled,
                    worker_hud_active,
                    worker_hud_poll_ms,
                    catalogs,
                    rx,
                )
            });

        Self {
            state,
            version,
            target_version,
            names_version,
            boss_tab_active,
            item_tab_enabled,
            hud_active,
            hud_poll_ms,
            tx,
        }
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn target_version(&self) -> u64 {
        self.target_version.load(Ordering::Acquire)
    }

    pub fn target_snapshot(&self) -> Option<TargetSnapshot> {
        self.state.lock().ok().and_then(|g| g.target.clone())
    }

    pub fn set_hud_active(&self, active: bool) {
        self.hud_active.store(active, Ordering::Release);
        if !active
            && let Ok(mut g) = self.state.lock()
            && g.target.take().is_some()
        {
            self.target_version.fetch_add(1, Ordering::Release);
        }
    }

    pub fn set_hud_poll_hz(&self, hz: u8) {
        let ms = match hz {
            15 => 67,
            30 => 33,
            _ => 50,
        };
        self.hud_poll_ms.store(ms, Ordering::Release);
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
            .map(|g| g.snap.clone())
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

    pub fn toggle_bool(&self, id: FeatureId, toast_label: Option<&str>) -> Option<bool> {
        let mut result: Option<(u64, bool)> = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected || !g.snap.telemetry.in_world || !g.snap.is_feature_available(id) {
                return false;
            }
            let next = !g.snap.telemetry.active_toggles.contains(&id);
            let seq = g.pending.alloc_seq();
            g.pending.bools.insert(id, (next, seq));
            set_toggle_in_vec(&mut g.snap.telemetry.active_toggles, id, next);
            result = Some((seq, next));
            true
        });
        let (seq, next) = result?;
        let toast_on_ok = toast_label.map(|label| {
            format!("{label}：{}", if next { "已开启" } else { "已关闭" })
        });
        let _ = self.tx.send(UiCommand::SetFeature {
            seq,
            id,
            value: FeatureValue::Bool(next),
            toast_on_ok,
        });
        Some(next)
    }

    pub fn toggle_pickup_mask_bit(&self, bit: u8) {
        let mut out: Option<(u64, u8)> = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected
                || !g.snap.telemetry.in_world
                || !g.snap.is_feature_available(ids::AUTO_PICKUP_MASK)
            {
                return false;
            }
            let next = (g.snap.telemetry.auto_pickup_mask ^ bit) & pickup_mask::ALL;
            let seq = g.pending.alloc_seq();
            g.pending.auto_pickup_mask = Some((next, seq));
            g.snap.telemetry.auto_pickup_mask = next;
            out = Some((seq, next));
            true
        });
        if let Some((seq, next)) = out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id: ids::AUTO_PICKUP_MASK,
                value: FeatureValue::Int(next as i64),
                toast_on_ok: None,
            });
        }
    }

    pub fn adjust_int(&self, id: FeatureId, delta: i64, min: i64, max: i64) {
        let mut out: Option<(u64, i64)> = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected || !g.snap.telemetry.in_world || !g.snap.is_feature_available(id) {
                return false;
            }
            let cur = match id {
                ids::SCADUTREE_BLESSING => g.snap.telemetry.scadutree_blessing as i64,
                ids::SPIRIT_ASH_BLESSING => g.snap.telemetry.spirit_ash_blessing as i64,
                _ => return false,
            };
            let next = cur.saturating_add(delta).clamp(min, max);
            let seq = g.pending.alloc_seq();
            match id {
                ids::SCADUTREE_BLESSING => {
                    let v = next as u8;
                    g.pending.scadutree_blessing = Some((v, seq));
                    g.snap.telemetry.scadutree_blessing = v;
                }
                ids::SPIRIT_ASH_BLESSING => {
                    let v = next as u8;
                    g.pending.spirit_ash_blessing = Some((v, seq));
                    g.snap.telemetry.spirit_ash_blessing = v;
                }
                _ => return false,
            }
            out = Some((seq, next));
            true
        });
        if let Some((seq, next)) = out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Int(next),
                toast_on_ok: None,
            });
        }
    }

    pub fn set_int(&self, id: FeatureId, val: i64) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected || !g.snap.is_feature_available(id) {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            match id {
                ids::LIGHT_MODE => {
                    let next = val.clamp(0, 3) as u8;
                    g.pending.light_mode = Some((next, seq));
                    let c = g.snap.telemetry.light_mode != next;
                    g.snap.telemetry.light_mode = next;
                    c
                }
                ids::AUTO_PICKUP_MASK => {
                    let next = (val as u8) & pickup_mask::ALL;
                    g.pending.auto_pickup_mask = Some((next, seq));
                    let c = g.snap.telemetry.auto_pickup_mask != next;
                    g.snap.telemetry.auto_pickup_mask = next;
                    c
                }
                ids::SCADUTREE_BLESSING => {
                    let next = val.clamp(0, 20) as u8;
                    g.pending.scadutree_blessing = Some((next, seq));
                    let c = g.snap.telemetry.scadutree_blessing != next;
                    g.snap.telemetry.scadutree_blessing = next;
                    c
                }
                ids::SPIRIT_ASH_BLESSING => {
                    let next = val.clamp(0, 10) as u8;
                    g.pending.spirit_ash_blessing = Some((next, seq));
                    let c = g.snap.telemetry.spirit_ash_blessing != next;
                    g.snap.telemetry.spirit_ash_blessing = next;
                    c
                }
                _ => false,
            }
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Int(val),
                toast_on_ok: None,
            });
        }
    }

    pub fn set_float(&self, id: FeatureId, val: f32) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected || !g.snap.is_feature_available(id) {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            match id {
                ids::PLAYER_SPEED => {
                    let next = if val.is_finite() {
                        val.clamp(0.5, 4.0)
                    } else {
                        1.0
                    };
                    g.pending.player_speed = Some((next, seq));
                    g.snap.telemetry.player_speed = next;
                }
                ids::BUFF_DURATION_MULT => {
                    let next = if !val.is_finite() {
                        1.0
                    } else if val <= 0.01 {
                        0.0
                    } else {
                        val.clamp(1.0, 10.0)
                    };
                    g.pending.buff_duration_mult = Some((next, seq));
                    g.snap.telemetry.buff_duration_mult = next;
                }
                ids::OUTGOING_DAMAGE_MULT => {
                    let next = if val.is_finite() {
                        val.clamp(0.0, 100.0)
                    } else {
                        1.0
                    };
                    g.pending.damage_out_mult = Some((next, seq));
                    g.snap.telemetry.damage_out_mult = next;
                }
                ids::INCOMING_DAMAGE_MULT => {
                    let next = if val.is_finite() {
                        val.clamp(0.0, 100.0)
                    } else {
                        1.0
                    };
                    g.pending.damage_in_mult = Some((next, seq));
                    g.snap.telemetry.damage_in_mult = next;
                }
                ids::AUTO_PICKUP_RANGE => {
                    let next = if val.is_finite() {
                        val.clamp(1.0, 10.0)
                    } else {
                        2.0
                    };
                    g.pending.auto_pickup_range = Some((next, seq));
                    g.snap.telemetry.auto_pickup_range = next;
                }
                _ => return false,
            }
            true
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::SetFeature {
                seq,
                id,
                value: FeatureValue::Float(val),
                toast_on_ok: None,
            });
        }
    }

    pub fn show_toast(&self, msg: impl Into<String>) {
        let text = msg.into();
        update_shared(&self.state, &self.version, |g| {
            g.snap.toast = Some(text);
            g.toast_until = Some(Instant::now() + Duration::from_millis(2500));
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

    pub fn run_action(&self, cmd: ActionCommand) {
        self.send_action(cmd, None);
    }

    pub fn run_action_with_toast(&self, cmd: ActionCommand, toast: impl Into<String>) {
        self.send_action(cmd, Some(toast.into()));
    }

    fn send_action(&self, cmd: ActionCommand, toast_on_ok: Option<String>) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if !g.snap.connected {
                return false;
            }
            let seq = g.pending.alloc_seq();
            seq_out = Some(seq);
            if matches!(cmd, ActionCommand::RollbackAll) {
                g.pending.clear_all();
                g.pending.rollback_seq = Some(seq);
                g.snap.telemetry.active_toggles.clear();
                g.snap.telemetry.player_speed = 1.0;
                g.snap.telemetry.light_mode = 0;
                g.snap.telemetry.buff_duration_mult = 1.0;
                g.snap.telemetry.damage_out_mult = 1.0;
                g.snap.telemetry.damage_in_mult = 1.0;
                g.snap.telemetry.auto_pickup_range = 2.0;
                g.snap.telemetry.auto_pickup_mask = pickup_mask::DEFAULT;
                return true;
            }
            false
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::RunAction {
                seq,
                cmd,
                toast_on_ok,
            });
        }
    }

    pub fn refresh_bosses(&self) {
        let _ = self.tx.send(UiCommand::RefreshBosses);
    }

    pub fn shutdown_and_rollback(&self, timeout: Duration) {
        if !self.snapshot().connected {
            return;
        }
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        if self.tx.send(UiCommand::Shutdown(done_tx)).is_ok() {
            let _ = done_rx.recv_timeout(timeout);
        }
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

struct LazySaveGuard {
    adapter: Mutex<Option<RollingFileSaveAdapter>>,
}

impl LazySaveGuard {
    fn new() -> Self {
        Self {
            adapter: Mutex::new(RollingFileSaveAdapter::discover_default()),
        }
    }
}

impl SaveGuard for LazySaveGuard {
    fn backup_before_mutation(
        &self,
        reason: &str,
    ) -> Result<String, er_trainer_core::GuardError> {
        let mut guard = self.adapter.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = RollingFileSaveAdapter::discover_default();
        }
        match guard.as_ref() {
            Some(r) => r.backup_before_mutation(reason),
            None => NoopSaveAdapter.backup_before_mutation(reason),
        }
    }
}

fn set_toast_locked(g: &mut SharedState, text: String) {
    g.snap.toast = Some(text);
    g.toast_until = Some(Instant::now() + Duration::from_millis(2500));
}

fn has_cjk(name: &str) -> bool {
    name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

fn clear_target_locked(g: &mut SharedState, target_version: &AtomicU64) {
    if g.target.take().is_some() {
        target_version.fetch_add(1, Ordering::Release);
    }
}

#[allow(clippy::too_many_arguments)]
fn worker_loop(
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    target_version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    boss_tab_active: Arc<AtomicBool>,
    item_tab_enabled: Arc<AtomicBool>,
    hud_active: Arc<AtomicBool>,
    hud_poll_ms: Arc<AtomicU64>,
    catalogs: Arc<SharedCatalogs>,
    rx: mpsc::Receiver<UiCommand>,
) {
    let service = TrainerService::new(NamedPipeTransport::new(), LazySaveGuard::new());
    let mut boss_flags: Option<Vec<u32>> = None;
    let mut all_item_ids: Option<Vec<u32>> = None;
    let mut name_sync_done = false;
    let mut attempted_name_ids: HashSet<u32> = HashSet::new();
    let mut empty_name_batches: u8 = 0;

    loop {
        if !service.transport().try_connect() {
            update_shared(&state, &version, |g| {
                let mut changed = g.snap.connected
                    || !g.snap.defeated_flags.is_empty()
                    || !g.snap.capabilities.is_empty()
                    || g.snap.telemetry != TelemetrySnapshot::default();
                g.snap.connected = false;
                g.snap.telemetry = TelemetrySnapshot::default();
                g.snap.defeated_flags.clear();
                g.snap.capabilities.clear();
                clear_target_locked(g, &target_version);
                g.pending.clear_all();
                if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                    g.toast_until = None;
                    g.snap.toast = None;
                    changed = true;
                }
                changed
            });
            while let Ok(cmd) = rx.try_recv() {
                if let UiCommand::Shutdown(done_tx) = cmd {
                    let _ = done_tx.send(());
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(1500));
            continue;
        }

        // Do NOT mark `connected = true` until the first telemetry snapshot arrives.
        let mut last_boss_poll = Instant::now() - Duration::from_secs(10);
        let mut last_telemetry_poll = Instant::now() - Duration::from_secs(10);
        let mut last_target_poll = Instant::now() - Duration::from_secs(10);
        let mut pending_cmd: Option<UiCommand> = None;
        let mut last_name_sync_try: Option<Instant> = None;
        let mut last_session_id: u64 = 0;
        let mut prev_in_world = false;
        let mut caps_fetched_in_world = false;

        loop {
            while let Some(cmd) = pending_cmd.take().or_else(|| rx.try_recv().ok()) {
                match cmd {
                    UiCommand::RefreshBosses => {
                        last_boss_poll = Instant::now() - Duration::from_secs(10);
                    }
                    UiCommand::Shutdown(done_tx) => {
                        let _ = service.run_action(ActionCommand::RollbackAll);
                        service.transport().disconnect();
                        let _ = done_tx.send(());
                        return;
                    }
                    UiCommand::SetFeature {
                        seq,
                        id,
                        value,
                        toast_on_ok,
                    } => {
                        if let Err(err) = service.set_feature(id, value) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice = Some(msg);
                                if disconnected {
                                    g.pending.clear_all();
                                    g.snap.connected = false;
                                    g.snap.telemetry = TelemetrySnapshot::default();
                                    g.snap.defeated_flags.clear();
                                    g.snap.capabilities.clear();
                                    clear_target_locked(g, &target_version);
                                } else {
                                    g.pending.clear_up_to(seq);
                                }
                                true
                            });
                            if disconnected {
                                service.transport().disconnect();
                                break;
                            }
                        } else {
                            update_shared(&state, &version, |g| {
                                g.pending.clear_up_to(seq);
                                let mut changed = g.snap.last_notice.take().is_some();
                                if let Some(toast) = toast_on_ok {
                                    set_toast_locked(g, toast);
                                    changed = true;
                                }
                                changed
                            });
                        }
                    }
                    UiCommand::RunAction {
                        seq,
                        cmd: action,
                        toast_on_ok,
                    } => {
                        let is_reset = matches!(action, ActionCommand::ResetEventFlags { .. });
                        if let Err(err) = service.run_action(action) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice = Some(msg);
                                if disconnected {
                                    g.pending.clear_all();
                                    g.snap.connected = false;
                                    g.snap.telemetry = TelemetrySnapshot::default();
                                    g.snap.defeated_flags.clear();
                                    g.snap.capabilities.clear();
                                    clear_target_locked(g, &target_version);
                                } else {
                                    g.pending.clear_up_to(seq);
                                }
                                true
                            });
                            if disconnected {
                                service.transport().disconnect();
                                break;
                            }
                        } else {
                            update_shared(&state, &version, |g| {
                                g.pending.clear_up_to(seq);
                                let mut changed = g.snap.last_notice.take().is_some();
                                if let Some(toast) = toast_on_ok {
                                    set_toast_locked(g, toast);
                                    changed = true;
                                }
                                changed
                            });
                            if is_reset {
                                last_boss_poll = Instant::now() - Duration::from_secs(10);
                            }
                        }
                    }
                }
            }

            if !service.transport().is_connected() {
                break;
            }

            if last_telemetry_poll.elapsed() >= Duration::from_millis(250) {
                last_telemetry_poll = Instant::now();
                match service.telemetry() {
                    Ok(mut snap) => {
                        let in_world = snap.in_world;
                        let switched_char = in_world
                            && snap.session_id != 0
                            && last_session_id != 0
                            && snap.session_id != last_session_id;
                        if in_world && snap.session_id != 0 {
                            last_session_id = snap.session_id;
                        }
                        let left_world = !in_world && prev_in_world;
                        let entered_world = in_world && !prev_in_world;
                        prev_in_world = in_world;

                        if switched_char || entered_world {
                            last_boss_poll = Instant::now() - Duration::from_secs(10);
                        }

                        update_shared(&state, &version, |g| {
                            let mut changed = !g.snap.connected;
                            if switched_char || left_world {
                                if !g.snap.defeated_flags.is_empty() {
                                    g.snap.defeated_flags.clear();
                                    changed = true;
                                }
                                clear_target_locked(g, &target_version);
                            }
                            g.pending.apply_to(&mut snap);
                            if g.snap.telemetry != snap {
                                changed = true;
                            }
                            if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                                g.toast_until = None;
                                g.snap.toast = None;
                                changed = true;
                            }
                            g.snap.connected = true;
                            g.snap.telemetry = snap;
                            changed
                        });

                        if in_world
                            && !caps_fetched_in_world
                            && let Ok(caps) = service.capabilities()
                        {
                            caps_fetched_in_world = true;
                            let map: HashMap<FeatureId, FeatureCapability> =
                                caps.into_iter().map(|c| (c.id, c)).collect();
                            update_shared(&state, &version, |g| {
                                let changed = g.snap.capabilities != map;
                                g.snap.capabilities = map;
                                changed
                            });
                        }

                        // Batched zhoCN item name sync (only when ItemSpawner is visible) with CJK filtering.
                        if in_world
                            && item_tab_enabled.load(Ordering::Acquire)
                            && !name_sync_done
                            && last_name_sync_try
                                .is_none_or(|t| t.elapsed() >= Duration::from_millis(600))
                        {
                            last_name_sync_try = Some(Instant::now());
                            let ids_ref = all_item_ids.get_or_insert_with(|| {
                                catalogs.items().all().iter().map(|i| i.id).collect()
                            });
                            let batch: Vec<u32> = state
                                .lock()
                                .map(|g| {
                                    ids_ref
                                        .iter()
                                        .copied()
                                        .filter(|id| {
                                            !g.localized_names.contains_key(id)
                                                && !attempted_name_ids.contains(id)
                                        })
                                        .take(NAME_SYNC_BATCH_SIZE)
                                        .collect()
                                })
                                .unwrap_or_default();
                            if batch.is_empty() {
                                name_sync_done = true;
                            } else if let Ok(HookResponse::LocalizedNames(pairs)) = service
                                .transport()
                                .send(HookRequest::FetchLocalizedNames(batch.clone()))
                            {
                                if pairs.is_empty() {
                                    empty_name_batches = empty_name_batches.saturating_add(1);
                                    if empty_name_batches >= 3 {
                                        name_sync_done = true;
                                    }
                                } else {
                                    empty_name_batches = 0;
                                    for id in batch {
                                        attempted_name_ids.insert(id);
                                    }
                                    let cjk_pairs: Vec<(u32, String)> = pairs
                                        .into_iter()
                                        .filter(|(_, name)| has_cjk(name))
                                        .collect();
                                    if !cjk_pairs.is_empty() {
                                        let saved_map = state.lock().ok().map(|mut g| {
                                            for (id, name) in cjk_pairs {
                                                g.localized_names.insert(id, name);
                                            }
                                            g.localized_names.clone()
                                        });
                                        if let Some(m) = saved_map {
                                            config::save_zhocn_cache(&m);
                                            names_version.fetch_add(1, Ordering::Release);
                                        }
                                    }
                                }
                            }
                        }

                        // Only poll the 208 boss flags while the user is viewing the Boss tab.
                        if in_world
                            && boss_tab_active.load(Ordering::Acquire)
                            && last_boss_poll.elapsed() >= Duration::from_secs(2)
                        {
                            last_boss_poll = Instant::now();
                            let flags_ref = boss_flags
                                .get_or_insert_with(|| catalogs.bosses().defeat_flags());
                            if let Ok(flags) = service.query_event_flags(flags_ref.clone()) {
                                let defeated: HashSet<u32> = flags
                                    .into_iter()
                                    .filter_map(|(f, set)| if set { Some(f) } else { None })
                                    .collect();
                                update_shared(&state, &version, |g| {
                                    let changed = g.snap.defeated_flags != defeated;
                                    g.snap.defeated_flags = defeated;
                                    changed
                                });
                            }
                        }
                    }
                    Err(_) => {
                        service.transport().disconnect();
                        update_shared(&state, &version, |g| {
                            let changed = g.snap.connected
                                || !g.snap.defeated_flags.is_empty()
                                || !g.snap.capabilities.is_empty()
                                || g.snap.telemetry != TelemetrySnapshot::default();
                            g.snap.connected = false;
                            g.snap.telemetry = TelemetrySnapshot::default();
                            g.snap.defeated_flags.clear();
                            g.snap.capabilities.clear();
                            clear_target_locked(g, &target_version);
                            g.pending.clear_all();
                            changed
                        });
                        break;
                    }
                }
            }

            let wait_dur = if prev_in_world && hud_active.load(Ordering::Acquire) {
                let poll_dur =
                    Duration::from_millis(hud_poll_ms.load(Ordering::Acquire).clamp(33, 100));
                if last_target_poll.elapsed() >= poll_dur {
                    last_target_poll = Instant::now();
                    match service.transport().send(HookRequest::GetTargetSnapshot) {
                        Ok(HookResponse::Target(next_target)) => {
                            if let Ok(mut g) = state.lock()
                                && g.target != next_target
                            {
                                g.target = next_target;
                                target_version.fetch_add(1, Ordering::Release);
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            service.transport().disconnect();
                            update_shared(&state, &version, |g| {
                                let changed = g.snap.connected
                                    || !g.snap.defeated_flags.is_empty()
                                    || !g.snap.capabilities.is_empty()
                                    || g.snap.telemetry != TelemetrySnapshot::default();
                                g.snap.connected = false;
                                g.snap.telemetry = TelemetrySnapshot::default();
                                g.snap.defeated_flags.clear();
                                g.snap.capabilities.clear();
                                clear_target_locked(g, &target_version);
                                g.pending.clear_all();
                                changed
                            });
                            break;
                        }
                    }
                }
                let tel_rem =
                    Duration::from_millis(250).saturating_sub(last_telemetry_poll.elapsed());
                let tgt_rem = poll_dur.saturating_sub(last_target_poll.elapsed());
                tel_rem.min(tgt_rem).max(Duration::from_millis(5))
            } else {
                if let Ok(mut g) = state.lock() {
                    clear_target_locked(&mut g, &target_version);
                }
                Duration::from_millis(250)
                    .saturating_sub(last_telemetry_poll.elapsed())
                    .max(Duration::from_millis(10))
            };

            match rx.recv_timeout(wait_dur) {
                Ok(cmd) => pending_cmd = Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }

        std::thread::sleep(Duration::from_millis(1500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
