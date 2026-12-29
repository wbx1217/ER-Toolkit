use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use er_protocol::{ActionCommand, AgentRequest, AgentResponse, FeatureId, FeatureValue, TelemetrySnapshot, ids};
use er_trainer_core::{
    BossCatalog, ItemCatalog, NamedPipeTransport, NoopSaveAdapter, RollingFileSaveAdapter,
    SaveGuard, TrainerService, TrainerTransport,
};

use crate::config;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientSnapshot {
    pub connected: bool,
    pub last_notice: Option<String>,
    pub toast: Option<String>,
    pub telemetry: TelemetrySnapshot,
    pub defeated_flags: HashSet<u32>,
}

struct SharedState {
    snap: ClientSnapshot,
    optimistic_until: Option<Instant>,
    toast_until: Option<Instant>,
    localized_names: HashMap<u32, String>,
}

pub enum UiCommand {
    SetFeature { id: FeatureId, value: FeatureValue },
    RunAction(ActionCommand),
    RefreshBosses,
}

#[derive(Clone)]
pub struct TrainerClient {
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    boss_tab_active: Arc<AtomicBool>,
    tx: mpsc::Sender<UiCommand>,
}

impl TrainerClient {
    pub fn start(initial_names: HashMap<u32, String>) -> Self {
        let initial_names_ver = if initial_names.is_empty() { 0 } else { 1 };
        let state = Arc::new(Mutex::new(SharedState {
            snap: ClientSnapshot::default(),
            optimistic_until: None,
            toast_until: None,
            localized_names: initial_names,
        }));
        let version = Arc::new(AtomicU64::new(0));
        let names_version = Arc::new(AtomicU64::new(initial_names_ver));
        let boss_tab_active = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        let worker_state = Arc::clone(&state);
        let worker_ver = Arc::clone(&version);
        let worker_names_ver = Arc::clone(&names_version);
        let worker_boss_active = Arc::clone(&boss_tab_active);

        let _ = std::thread::Builder::new()
            .name("er-trainer-ipc".into())
            .spawn(move || {
                worker_loop(
                    worker_state,
                    worker_ver,
                    worker_names_ver,
                    worker_boss_active,
                    rx,
                )
            });

        Self {
            state,
            version,
            names_version,
            boss_tab_active,
            tx,
        }
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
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

    pub fn snapshot(&self) -> ClientSnapshot {
        self.state
            .lock()
            .map(|g| g.snap.clone())
            .unwrap_or_default()
    }

    pub fn set_bool(&self, id: FeatureId, enabled: bool) {
        update_shared(&self.state, &self.version, |g| {
            g.snap.telemetry.active_toggles.retain(|x| *x != id);
            if enabled {
                g.snap.telemetry.active_toggles.push(id);
            }
            g.optimistic_until = Some(Instant::now() + Duration::from_millis(400));
            true
        });
        let _ = self.tx.send(UiCommand::SetFeature {
            id,
            value: FeatureValue::Bool(enabled),
        });
    }

    pub fn set_int(&self, id: FeatureId, val: i64) {
        if matches!(
            id,
            ids::LIGHT_MODE | ids::RUNES | ids::SCADUTREE_BLESSING | ids::SPIRIT_ASH_BLESSING
        ) {
            update_shared(&self.state, &self.version, |g| {
                let changed = match id {
                    ids::LIGHT_MODE => {
                        let next = val.clamp(0, 3) as u8;
                        let c = g.snap.telemetry.light_mode != next;
                        g.snap.telemetry.light_mode = next;
                        c
                    }
                    ids::RUNES => {
                        let next = val.clamp(0, 999_999_999) as u32;
                        let c = g.snap.telemetry.runes != next;
                        g.snap.telemetry.runes = next;
                        c
                    }
                    ids::SCADUTREE_BLESSING => {
                        let next = val.clamp(0, 20) as u8;
                        let c = g.snap.telemetry.scadutree_blessing != next;
                        g.snap.telemetry.scadutree_blessing = next;
                        c
                    }
                    ids::SPIRIT_ASH_BLESSING => {
                        let next = val.clamp(0, 10) as u8;
                        let c = g.snap.telemetry.spirit_ash_blessing != next;
                        g.snap.telemetry.spirit_ash_blessing = next;
                        c
                    }
                    _ => false,
                };
                g.optimistic_until = Some(Instant::now() + Duration::from_millis(400));
                changed
            });
        }
        let _ = self.tx.send(UiCommand::SetFeature {
            id,
            value: FeatureValue::Int(val),
        });
    }

    pub fn set_float(&self, id: FeatureId, val: f32) {
        if matches!(
            id,
            ids::PLAYER_SPEED
                | ids::BUFF_DURATION_MULT
                | ids::OUTGOING_DAMAGE_MULT
                | ids::INCOMING_DAMAGE_MULT
        ) {
            update_shared(&self.state, &self.version, |g| {
                match id {
                    ids::PLAYER_SPEED => g.snap.telemetry.player_speed = val.clamp(0.5, 4.0),
                    ids::BUFF_DURATION_MULT => {
                        g.snap.telemetry.buff_duration_mult =
                            if val <= 0.01 { 0.0 } else { val.clamp(1.0, 10.0) };
                    }
                    ids::OUTGOING_DAMAGE_MULT => {
                        g.snap.telemetry.damage_out_mult = val.clamp(0.0, 100.0);
                    }
                    ids::INCOMING_DAMAGE_MULT => {
                        g.snap.telemetry.damage_in_mult = val.clamp(0.0, 100.0);
                    }
                    _ => {}
                }
                g.optimistic_until = Some(Instant::now() + Duration::from_millis(400));
                true
            });
        }
        let _ = self.tx.send(UiCommand::SetFeature {
            id,
            value: FeatureValue::Float(val),
        });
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
        if matches!(cmd, ActionCommand::RollbackAll) {
            update_shared(&self.state, &self.version, |g| {
                g.snap.telemetry.active_toggles.clear();
                g.snap.telemetry.player_speed = 1.0;
                g.snap.telemetry.light_mode = 0;
                g.snap.telemetry.buff_duration_mult = 1.0;
                g.snap.telemetry.damage_out_mult = 1.0;
                g.snap.telemetry.damage_in_mult = 1.0;
                g.optimistic_until = Some(Instant::now() + Duration::from_millis(400));
                true
            });
        }
        let _ = self.tx.send(UiCommand::RunAction(cmd));
    }

    pub fn refresh_bosses(&self) {
        let _ = self.tx.send(UiCommand::RefreshBosses);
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

enum AnySaveGuard {
    Rolling(RollingFileSaveAdapter),
    Noop(NoopSaveAdapter),
}

impl SaveGuard for AnySaveGuard {
    fn backup_before_mutation(
        &self,
        reason: &str,
    ) -> Result<String, er_trainer_core::GuardError> {
        match self {
            AnySaveGuard::Rolling(r) => r.backup_before_mutation(reason),
            AnySaveGuard::Noop(n) => n.backup_before_mutation(reason),
        }
    }
}

fn worker_loop(
    state: Arc<Mutex<SharedState>>,
    version: Arc<AtomicU64>,
    names_version: Arc<AtomicU64>,
    boss_tab_active: Arc<AtomicBool>,
    rx: mpsc::Receiver<UiCommand>,
) {
    let guard = RollingFileSaveAdapter::discover_default()
        .map(AnySaveGuard::Rolling)
        .unwrap_or(AnySaveGuard::Noop(NoopSaveAdapter));
    let service = TrainerService::new(NamedPipeTransport::new(), guard);
    let boss_flags = BossCatalog::new().defeat_flags();
    let all_item_ids: Vec<u32> = ItemCatalog::new().all().iter().map(|i| i.id).collect();
    let mut name_sync_done = false;

    loop {
        if !service.transport().try_connect() {
            update_shared(&state, &version, |g| {
                let mut changed = g.snap.connected;
                g.snap.connected = false;
                g.optimistic_until = None;
                if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                    g.toast_until = None;
                    g.snap.toast = None;
                    changed = true;
                }
                changed
            });
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(1500));
            continue;
        }

        update_shared(&state, &version, |g| {
            let changed = !g.snap.connected || g.snap.last_notice.is_some();
            g.snap.connected = true;
            g.snap.last_notice = None;
            changed
        });

        let mut last_boss_poll = Instant::now() - Duration::from_secs(10);
        let mut pending: Option<UiCommand> = None;
        let mut name_sync_attempts: u8 = 0;
        let mut last_name_sync_try: Option<Instant> = None;

        loop {
            while let Some(cmd) = pending.take().or_else(|| rx.try_recv().ok()) {
                match cmd {
                    UiCommand::RefreshBosses => {
                        last_boss_poll = Instant::now() - Duration::from_secs(10);
                    }
                    UiCommand::SetFeature { id, value } => {
                        if let Err(err) = service.set_feature(id, value) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice = Some(msg);
                                g.optimistic_until = None;
                                if disconnected {
                                    g.snap.connected = false;
                                }
                                true
                            });
                            if disconnected {
                                service.transport().disconnect();
                                break;
                            }
                        } else {
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice.take().is_some()
                            });
                        }
                    }
                    UiCommand::RunAction(action) => {
                        let is_reset = matches!(action, ActionCommand::ResetEventFlags { .. });
                        if let Err(err) = service.run_action(action) {
                            let msg = err.to_string();
                            let disconnected =
                                matches!(err, er_trainer_core::TrainerError::Transport(_));
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice = Some(msg);
                                g.optimistic_until = None;
                                if disconnected {
                                    g.snap.connected = false;
                                }
                                true
                            });
                            if disconnected {
                                service.transport().disconnect();
                                break;
                            }
                        } else {
                            update_shared(&state, &version, |g| {
                                g.snap.last_notice.take().is_some()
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

            match service.telemetry() {
                Ok(mut snap) => {
                    let in_world = snap.in_world;
                    update_shared(&state, &version, |g| {
                        let keep_optimistic = g
                            .optimistic_until
                            .is_some_and(|until| Instant::now() < until);
                        if keep_optimistic {
                            snap.active_toggles = g.snap.telemetry.active_toggles.clone();
                            snap.player_speed = g.snap.telemetry.player_speed;
                            snap.light_mode = g.snap.telemetry.light_mode;
                            snap.buff_duration_mult = g.snap.telemetry.buff_duration_mult;
                            snap.damage_out_mult = g.snap.telemetry.damage_out_mult;
                            snap.damage_in_mult = g.snap.telemetry.damage_in_mult;
                            snap.runes = g.snap.telemetry.runes;
                            snap.scadutree_blessing = g.snap.telemetry.scadutree_blessing;
                            snap.spirit_ash_blessing = g.snap.telemetry.spirit_ash_blessing;
                        } else {
                            g.optimistic_until = None;
                        }
                        let mut changed = !g.snap.connected || g.snap.telemetry != snap;
                        if g.toast_until.is_some_and(|u| Instant::now() >= u) {
                            g.toast_until = None;
                            g.snap.toast = None;
                            changed = true;
                        }
                        g.snap.connected = true;
                        g.snap.telemetry = snap;
                        changed
                    });

                    // One-shot zhoCN item name sync with 3 spaced retries while MsgRepository warms up.
                    if in_world
                        && !name_sync_done
                        && name_sync_attempts < 3
                        && last_name_sync_try.is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
                    {
                        name_sync_attempts += 1;
                        last_name_sync_try = Some(Instant::now());
                        let missing: Vec<u32> = state
                            .lock()
                            .map(|g| {
                                all_item_ids
                                    .iter()
                                    .copied()
                                    .filter(|id| !g.localized_names.contains_key(id))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if missing.is_empty() {
                            name_sync_done = true;
                        } else if let Ok(AgentResponse::LocalizedNames(pairs)) =
                            service.transport().send(AgentRequest::FetchLocalizedNames(missing))
                            && !pairs.is_empty()
                        {
                            name_sync_done = true;
                            let saved_map = state.lock().ok().map(|mut g| {
                                for (id, name) in pairs {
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

                    // Only poll the 208 boss flags while the user is viewing the Boss tab.
                    if in_world
                        && boss_tab_active.load(Ordering::Acquire)
                        && last_boss_poll.elapsed() >= Duration::from_secs(2)
                    {
                        last_boss_poll = Instant::now();
                        if let Ok(flags) = service.query_event_flags(boss_flags.clone()) {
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
                        let changed = g.snap.connected;
                        g.snap.connected = false;
                        g.optimistic_until = None;
                        changed
                    });
                    break;
                }
            }

            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(cmd) => pending = Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }

        std::thread::sleep(Duration::from_millis(1500));
    }
}
