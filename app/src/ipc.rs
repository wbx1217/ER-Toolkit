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

    fn session_for_write(&self,seq:u64,global:bool)->Option<u64>{
        if global {return (self.snap.connected && seq>self.disconnected_through).then_some(0)}
        if self.restoring_save{return None}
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
    #[allow(dead_code)]
    RestoreBarrier(mpsc::SyncSender<Result<(),String>>),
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
impl RestorePause{
    #[allow(dead_code)]
    pub fn wait(&self)->Result<(),String>{
        let (tx,rx)=mpsc::sync_channel(1);
        self.0.tx.send(UiCommand::RestoreBarrier(tx)).map_err(|_|"连接线程已停止")?;
        rx.recv_timeout(Duration::from_secs(10)).map_err(|_|"修改器尚未响应，已取消还原".to_string())?
    }
}
impl Drop for RestorePause {
    fn drop(&mut self) {
        update_shared(&self.0.state, &self.0.version, |g| {
            g.restore_count=g.restore_count.saturating_sub(1);g.restoring_save=g.restore_count!=0;
            true
        });
    }
}

impl TrainerClient {
    pub fn pause_for_restore(&self) -> RestorePause {
        update_shared(&self.state, &self.version, |g| {
            g.restore_count+=1;g.restoring_save = true;g.invalidate_commands();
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
            disconnected_through:0, failed_feature:None,restore_count:0,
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

    pub fn toggle_bool(&self, id: FeatureId, toast_label: Option<&str>) -> Option<bool> {
        let mut result: Option<(u64, bool)> = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save
                || !memory::configurable(id)
                || (g.snap.ready() && !g.snap.is_feature_available(id))
            {
                return false;
            }
            let next = if id == ids::AUTO_PICKUP_SKIP_MINE_STONES {
                g.snap.memory.last(id) != Some(1.)
            } else if g.snap.ready() {
                !g.snap.telemetry.active_toggles.contains(&id)
            } else {
                !g.snap.memory.enabled(id)
            };
            g.snap.memory.set(id, next as u8 as f32);
            if !g.snap.ready() {
                result = Some((0, next));
                return true;
            }
            let seq = g.pending.alloc_seq();
            g.pending.bools.insert(id, (next, seq));
            set_toggle_in_vec(&mut g.snap.telemetry.active_toggles, id, next);
            result = Some((seq, next));
            true
        });
        let (seq, next) = result?;
        if seq == 0 {
            if let Some(label) = toast_label {
                self.show_toast(format!(
                    "{label}：{}",
                    if next {
                        "进入游戏后开启"
                    } else {
                        "已关闭"
                    }
                ));
            }
            return Some(next);
        }
        let toast_on_ok =
            toast_label.map(|label| format!("{label}：{}", if next { "已开启" } else { "已关闭" }));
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
            if g.closing || g.restoring_save || (g.snap.ready() && !g.snap.is_feature_available(ids::AUTO_PICKUP_MASK))
            {
                return false;
            }
            let next = (g
                .snap
                .memory
                .last(ids::AUTO_PICKUP_MASK)
                .unwrap_or(pickup_mask::DEFAULT as f32) as u8
                ^ bit)
                & pickup_mask::ALL;
            g.snap.memory.set(ids::AUTO_PICKUP_MASK, next.into());
            if !g.snap.ready() {
                return true;
            }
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
            if g.closing || g.restoring_save
                || !g.snap.connected
                || !g.snap.telemetry.in_world
                || !g.snap.is_feature_available(id)
            {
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

    #[allow(dead_code)]
    pub fn toggle_parry_bit(&self,bit:u8){
        self.update_int(ids::PARRY_DISPLAY,|memory|i64::from(memory.last(ids::PARRY_DISPLAY).unwrap_or(er_protocol::parry_display::PRACTICE as f32) as u8 ^ bit));
    }
    pub fn set_int(&self, id: FeatureId, val: i64) {
        self.update_int(id,|_|val);
    }
    fn update_int(&self,id:FeatureId,value:impl FnOnce(&TrainerMemory)->i64){
        let mut val=0;
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || (g.snap.ready() && !g.snap.is_feature_available(id)) {
                return false;
            }
            val=value(&g.snap.memory);if memory::configurable(id) {
                g.snap.memory.set(id, val as f32);
                if !g.snap.ready() {
                    return true;
                }
            } else if !g.snap.ready() {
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
                ids::PARRY_DISPLAY => {
                    let next = (val as u8) & er_protocol::parry_display::ANALYSIS;
                    g.pending.parry_display = Some((next, seq));
                    let changed = g.snap.telemetry.parry_display != next;
                    g.snap.telemetry.parry_display = next;
                    changed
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
                toast_on_ok: (id==ids::RUNES).then(||format!("卢恩已设为 {val}")),
            });
        }
    }

    pub fn set_float(&self, id: FeatureId, val: f32) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || (g.snap.ready() && !g.snap.is_feature_available(id)) {
                return false;
            }
            if memory::configurable(id) {
                g.snap.memory.set(id, val);
                if !g.snap.ready() {
                    return true;
                }
            } else if !g.snap.ready() {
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

    pub fn run_action(&self, cmd: ActionCommand) {
        self.send_action(cmd, None, false);
    }

    pub fn run_action_with_toast(&self, cmd: ActionCommand, toast: impl Into<String>) {
        self.send_action(cmd, Some(toast.into()), false);
    }

    pub fn challenge(&self, session: u64, boss: u32, rematch: bool, allow_locked_time: bool) {
        let mut seq = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing || g.restoring_save || g.snap.boss_busy {
                return false;
            }
            if !g.snap.can_challenge(session, boss, rematch) {
                g.snap.last_notice = Some("角色或战斗状态已变化，请刷新后重试".into());
                return true;
            }
            seq = Some(g.pending.alloc_seq());
            g.snap.boss_busy = true;
            true
        });
        if let Some(seq) = seq {
            let _ = self.tx.send(UiCommand::RunAction {
                seq,
                cmd: ActionCommand::BossChallenge { boss, rematch },
                night: allow_locked_time,
                toast_on_ok: None,
            });
        }
    }

    fn send_action(&self, cmd: ActionCommand, toast_on_ok: Option<String>, night: bool) {
        let mut seq_out = None;
        update_shared(&self.state, &self.version, |g| {
            if g.closing {
                return false;
            }
            if matches!(cmd, ActionCommand::RollbackAll) {
                g.snap.memory.clear(None);
                if !g.snap.connected {
                    set_toast_locked(g, "未连接游戏，无法确认还原结果".into());
                    return true;
                }
            } else if g.restoring_save || !g.snap.ready() {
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
                g.snap.telemetry.parry_display = er_protocol::parry_display::PRACTICE;
                return true;
            }
            false
        });
        if let Some(seq) = seq_out {
            let _ = self.tx.send(UiCommand::RunAction {
                seq,
                cmd,
                night,
                toast_on_ok,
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
    g.disconnected_through=g.pending.next_seq;g.snap.connected = false;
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

fn worker_loop(ctx: WorkerContext, rx: mpsc::Receiver<UiCommand>) {
    let WorkerContext {
        state,
        version,
        names_version,
        game_pid,
        boss_tab_active,
        item_tab_enabled,
        hud,
        catalogs,
    } = ctx;
    let service = TrainerService::new(NamedPipeTransport::new());
    let mut boss_flags: Option<Vec<u32>> = None;
    let mut all_item_ids: Option<Vec<u32>> = None;
    let mut name_sync_done = false;
    let mut attempted_name_ids: HashSet<u32> = HashSet::new();
    let mut empty_name_batches: u8 = 0;
    // A broken pipe is not proof that the game-side cleanup has run.
    let mut rollback_unconfirmed = false;

    loop {
        if !service.transport().try_connect() {
            game_pid.store(0, Ordering::Release);
            update_shared(&state, &version, |g| {
                let mut changed = reset_disconnected_locked(g, &hud.signal);
                if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                    g.toast_until = None;
                    g.snap.toast = None;
                    changed = true;
                }
                changed
            });
            match rx.recv_timeout(Duration::from_millis(1500)) {
                Ok(UiCommand::RestoreBarrier(reply))=>{
                    let result=if rollback_unconfirmed && gracevault_core::auto_backup::detect_game_running(){Err("连接中断，无法确认修改状态，请关闭游戏后重试".into())}else{Ok(())};
                    let _=reply.send(result);
                }
                Ok(UiCommand::Shutdown(done_tx)) => {
                    if rollback_unconfirmed && gracevault_core::auto_backup::detect_game_running() {
                        let _ = done_tx.send(Err("游戏仍在运行，请等待重新连接或关闭游戏".into()));
                        continue;
                    }
                    let _ = done_tx.send(Ok(()));
                    return;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                _ => {}
            }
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
        let mut ready_for_hud = false;
        let mut caps_fetched_in_world = false;
        let mut first_world = true;
        let server_pid = service.transport().server_pid();
        game_pid.store(server_pid.unwrap_or(0), Ordering::Release);
        let stream = server_pid.and_then(|pid| {
            let state = state.clone();
            let hud = hud.clone();
            er_hud_link::Subscription::open(pid, move |session, target| {
                if let Ok(mut g) = state.lock() {
                    receive_target(&mut g, &hud, session, target);
                }
            })
        });
        let mut challenge_in_flight = None;

        loop {
            while let Some(cmd) = pending_cmd.take().or_else(|| rx.try_recv().ok()) {
                let session = match &cmd {
                    UiCommand::RunAction { seq, .. } | UiCommand::SetFeature { seq, .. } => {
                        let g = state.lock().unwrap_or_else(|e| e.into_inner());
                        let global=matches!(&cmd,UiCommand::RunAction{cmd:ActionCommand::RollbackAll,..});
                        let Some(session)=g.session_for_write(*seq,global) else {
                            drop(g);
                            if matches!(
                                cmd,
                                UiCommand::RunAction {
                                    cmd: ActionCommand::BossChallenge { .. },
                                    ..
                                }
                            ) {
                                update_shared(&state, &version, |g| {
                                    g.snap.boss_busy = false;
                                    true
                                });
                            }
                            continue;
                        };
                        rollback_unconfirmed = true;
                        session
                    }
                    _ => 0,
                };
                match cmd {
                    UiCommand::RestoreBarrier(reply)=>{
                        let result=if challenge_in_flight.is_some(){Err("挑战尚未结束，请稍后重试".into())}else{Ok(())};
                        let _=reply.send(result);
                    }
                    UiCommand::HudChanged => {
                        // Reset the subscription even if a rapid off/on was coalesced.
                        if let Some(stream) = &stream {
                            stream.configure(0, false);
                        }
                        last_target_poll = Instant::now() - Duration::from_secs(1);
                    }
                    UiCommand::RefreshBosses => {
                        last_boss_poll = Instant::now() - Duration::from_secs(10);
                    }
                    UiCommand::Shutdown(done_tx) => {
                        match service.run_action(ActionCommand::RollbackAll) {
                            Ok(()) => {
                                service.transport().disconnect();
                                let _ = done_tx.send(Ok(()));
                                return;
                            }
                            Err(e) => {
                                let _ = done_tx.send(Err(e.to_string()));
                                if !service.transport().is_connected() {
                                    break;
                                }
                            }
                        }
                    }
                    UiCommand::SetFeature {
                        seq,
                        id,
                        value,
                        toast_on_ok,
                    } => {
                        let m = state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .snap
                            .memory
                            .clone();
                        if let Err(err) = apply_feature(&service, session, id, value.clone(), &m) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.failed_feature=Some(id);g.snap.last_notice = Some(msg);
                                if disconnected {
                                    reset_disconnected_locked(g, &hud.signal);
                                } else {
                                    g.pending.clear_up_to(seq);
                                    if !g.pending.bools.contains_key(&id) && g.pending.rollback_seq.is_none() {
                                        g.snap.memory.reject_enable(id, &value);
                                    }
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
                                let mut changed=false;
                                if g.failed_feature==Some(id){g.failed_feature=None;changed=g.snap.last_notice.take().is_some();}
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
                        night,
                        toast_on_ok,
                    } => {
                        let challenge = match &action {
                            ActionCommand::BossChallenge { rematch, .. } => Some(*rematch),
                            _ => None,
                        };
                        let expected =
                            (!matches!(action, ActionCommand::RollbackAll)).then_some(session);
                        if let Err(err) = service.run_action_for_session(action, expected, night) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.failed_feature=None;g.snap.last_notice = Some(msg);
                                if challenge.is_some() {
                                    g.snap.boss_busy = false;
                                    g.snap.defeated_flags = None;
                                }
                                if disconnected {
                                    reset_disconnected_locked(g, &hud.signal);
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
                                let mut changed=false;
                                if let Some(toast) = toast_on_ok {
                                    set_toast_locked(g, toast);
                                    changed = true;
                                }
                                changed
                            });
                            if expected.is_none() {
                                rollback_unconfirmed = false;
                            }
                            if let Some(rematch) = challenge {
                                challenge_in_flight = Some((session, rematch));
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
                        let session_id = snap.session_id;
                        if let Some((expected_session, rematch)) = challenge_in_flight {
                            let response = service.transport().send(HookRequest::BossProgress);
                            if !matches!(response, Ok(HookResponse::BossPending)) {
                                challenge_in_flight = None;
                                last_boss_poll = Instant::now() - Duration::from_secs(10);
                                update_shared(&state, &version, |g| {
                                    g.snap.boss_busy = false;
                                    g.snap.defeated_flags = None;
                                    match response {
                                        Ok(HookResponse::Ack) if session_id == expected_session => {
                                            set_toast_locked(
                                                g,
                                                if rematch {
                                                    "已到达，Boss 已重置"
                                                } else {
                                                    "已到达目标位置"
                                                }
                                                .into(),
                                            )
                                        }
                                        Ok(HookResponse::Error(msg)) => {
                                            g.snap.last_notice = Some(msg)
                                        }
                                        _ => {
                                            g.snap.last_notice =
                                                Some("无法确认传送结果，请检查所在位置".into())
                                        }
                                    }
                                    true
                                });
                            }
                        }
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
                        ready_for_hud = in_world && session_id != 0;

                        if switched_char || entered_world {
                            last_boss_poll = Instant::now() - Duration::from_secs(10);
                        }

                        if switched_char || left_world {
                            if let Some(stream) = &stream {
                                stream.configure(0, false);
                            }
                            caps_fetched_in_world = false;
                        }
                        let mut restore = None;
                        update_shared(&state, &version, |g| {
                            let mut changed = !g.snap.connected;
                            let entering = in_world
                                && session_id != 0
                                && (!g.snap.ready() || g.snap.telemetry.session_id != session_id);
                            if entering && !g.closing && !g.restoring_save {
                                let resume_hud = first_world;
                                first_world = false;
                                if let Some(m) = g.snap.begin_world(session_id) {
                                    let changes = m.changes(&snap);
                                    for &(id, on) in &changes {
                                        m.apply(&mut snap, id, on);
                                    }
                                    restore = Some((m, changes, resume_hud));
                                }
                            }
                            if switched_char || left_world || session_id == 0 {
                                clear_target_locked(g, &hud.signal);
                            }
                            if switched_char
                                || entered_world
                                || left_world
                                || g.snap.telemetry.session_id != snap.session_id
                            {
                                changed |= g.snap.defeated_flags.take().is_some();
                                g.invalidate_commands();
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
                            && session_id != 0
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

                        if let Some((m, changes, resume_hud)) = restore {
                            let mut ok = usize::from(resume_hud && m.enabled(ids::TARGET_HUD));
                            let mut failed = 0;
                            let mut failed_off = 0;
                            for (id, on) in changes {
                                let requested = m.value(id, on);
                                let available = {
                                    let g = state.lock().unwrap_or_else(|e| e.into_inner());
                                    if g.closing
                                        || g.restoring_save
                                        || g.snap.memory.enabled(id) != on
                                        || g.snap.memory.value(id, on) != requested
                                    {
                                        continue;
                                    }
                                    !on || g.snap.is_feature_available(id)
                                };
                                let result = if available {
                                    rollback_unconfirmed = true;
                                    apply_feature(&service, session_id, id, requested.clone(), &m)
                                } else {
                                    Err(er_trainer_core::TrainerError::InvalidInput(
                                        "当前功能不可用",
                                    ))
                                };
                                if result.is_ok() {
                                    ok += usize::from(on);
                                } else if on {
                                    if !matches!(
                                        result,
                                        Err(er_trainer_core::TrainerError::Transport(_))
                                    ) {
                                        update_shared(&state, &version, |g| {
                                            g.snap.memory.reject_enable(id, &requested);
                                            true
                                        });
                                    }
                                    failed += 1;
                                } else {
                                    failed_off += 1;
                                }
                                if !service.transport().is_connected() {
                                    break;
                                }
                            }
                            if ok + failed + failed_off > 0 {
                                update_shared(&state, &version, |g| {
                                    let msg = if failed_off > 0 {
                                        format!(
                                            "已自动开启 {ok} 项，{} 项设置未生效",
                                            failed + failed_off
                                        )
                                    } else if failed == 0 {
                                        format!("已自动开启 {ok} 项功能")
                                    } else {
                                        format!("已自动开启 {ok} 项，{failed} 项开启失败")
                                    };
                                    set_toast_locked(g, msg);
                                    true
                                });
                                last_telemetry_poll = Instant::now() - Duration::from_secs(1);
                            }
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
                            let flags_ref =
                                boss_flags.get_or_insert_with(|| catalogs.bosses().status_flags());
                            let defeated =
                                service.boss_flags(session_id, flags_ref).ok().map(|flags| {
                                    flags
                                        .into_iter()
                                        .filter_map(|(f, set)| set.then_some(f))
                                        .collect()
                                });
                            update_shared(&state, &version, |g| {
                                let changed = g.snap.defeated_flags != defeated;
                                g.snap.defeated_flags = defeated;
                                changed
                            });
                        }
                    }
                    Err(_) => {
                        service.transport().disconnect();
                        update_shared(&state, &version, |g| {
                            reset_disconnected_locked(g, &hud.signal)
                        });
                        break;
                    }
                }
            }

            let active = ready_for_hud && hud.active.load(Ordering::Acquire);
            if let Some(stream) = &stream {
                stream.configure(
                    if active { HUD_POLL_MS } else { 0 },
                    hud.dynamic.load(Ordering::Acquire),
                );
            }
            let wait_dur = if active && stream.is_none() {
                // Older DLLs and fake_hook only implement request/reply.
                let poll_dur = Duration::from_millis(HUD_POLL_MS);
                if last_target_poll.elapsed() >= poll_dur {
                    last_target_poll = Instant::now();
                    match service.transport().send(HookRequest::GetTargetSnapshot) {
                        Ok(HookResponse::Target(next_target)) => {
                            if let Ok(mut g) = state.lock() {
                                receive_target(&mut g, &hud, last_session_id, next_target);
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            service.transport().disconnect();
                            update_shared(&state, &version, |g| {
                                reset_disconnected_locked(g, &hud.signal)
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
                if !active && let Ok(mut g) = state.lock() {
                    clear_target_locked(&mut g, &hud.signal);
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

        drop(stream);
        game_pid.store(0, Ordering::Release);
        update_shared(&state, &version, |g| {
            reset_disconnected_locked(g, &hud.signal)
        });
        std::thread::sleep(Duration::from_millis(1500));
    }
}

#[cfg(test)]
pub(crate) mod tests {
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
        assert_eq!(g.session_for_write(seq,true),Some(0));
        g.disconnected_through=seq;
        assert_eq!(g.session_for_write(seq,true),None);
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
    fn consecutive_parry_changes_merge(){
        use er_protocol::parry_display as p;
        let(c,_rx)=test_client();
        c.toggle_parry_bit(p::PLAYER);c.toggle_parry_bit(p::ENEMY);
        assert_eq!(c.snapshot().telemetry.parry_display,p::PRACTICE^p::PLAYER^p::ENEMY);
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
