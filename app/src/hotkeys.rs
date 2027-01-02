use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use er_protocol::{ActionCommand, FeatureId, ids};
use er_trainer_core::{ControlKind, FeatureCategory, FeatureRegistry};

use crate::desktop::{DesktopEvent, DesktopEventSender};
use crate::ipc::TrainerClient;

const WM_HOTKEY: u32 = 0x0312;
const WM_QUIT: u32 = 0x0012;
const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HotkeyAction {
    ToggleWindow,
    ToggleMiniMode,
    RollbackAll,
    SaveCurrent,
    StarSave,
    QuickRestore,
    Feature(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyGroup {
    SystemAndSaves,
    CombatCore,
    CombatAdvancedAndPickup,
    StatsAndTravel,
}

impl HotkeyGroup {
    pub const ALL: [HotkeyGroup; 4] = [
        HotkeyGroup::SystemAndSaves,
        HotkeyGroup::CombatCore,
        HotkeyGroup::CombatAdvancedAndPickup,
        HotkeyGroup::StatsAndTravel,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HotkeyGroup::SystemAndSaves => "系统与存档",
            HotkeyGroup::CombatCore => "核心战斗",
            HotkeyGroup::CombatAdvancedAndPickup => "战斗进阶与拾取",
            HotkeyGroup::StatsAndTravel => "状态与探索",
        }
    }
}

impl HotkeyAction {
    pub fn key(self) -> String {
        match self {
            HotkeyAction::ToggleWindow => "toggle_window".to_string(),
            HotkeyAction::ToggleMiniMode => "toggle_mini".to_string(),
            HotkeyAction::RollbackAll => "rollback_all".to_string(),
            HotkeyAction::SaveCurrent => "save_current".to_string(),
            HotkeyAction::StarSave => "star_save".to_string(),
            HotkeyAction::QuickRestore => "quick_restore".to_string(),
            HotkeyAction::Feature(id) => format!("feat:{id}"),
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim() {
            "toggle_window" => Some(HotkeyAction::ToggleWindow),
            "toggle_mini" => Some(HotkeyAction::ToggleMiniMode),
            "rollback_all" => Some(HotkeyAction::RollbackAll),
            "save_current" => Some(HotkeyAction::SaveCurrent),
            "star_save" => Some(HotkeyAction::StarSave),
            "quick_restore" => Some(HotkeyAction::QuickRestore),
            other => other
                .strip_prefix("feat:")
                .and_then(|v| v.parse::<u16>().ok())
                .map(HotkeyAction::Feature),
        }
    }

    pub fn label(self, registry: &FeatureRegistry) -> &'static str {
        match self {
            HotkeyAction::ToggleWindow => "显示/隐藏窗口",
            HotkeyAction::ToggleMiniMode => "切换迷你窗",
            HotkeyAction::RollbackAll => "还原全部修改",
            HotkeyAction::SaveCurrent => "保存当前存档",
            HotkeyAction::StarSave => "收藏保存",
            HotkeyAction::QuickRestore => "双击打开还原确认",
            HotkeyAction::Feature(id) => registry
                .get(FeatureId(id))
                .map(|s| s.title)
                .unwrap_or("未知功能"),
        }
    }

    pub fn group(self, registry: &FeatureRegistry) -> HotkeyGroup {
        match self {
            HotkeyAction::ToggleWindow
            | HotkeyAction::ToggleMiniMode
            | HotkeyAction::RollbackAll
            | HotkeyAction::SaveCurrent
            | HotkeyAction::StarSave
            | HotkeyAction::QuickRestore => HotkeyGroup::SystemAndSaves,
            HotkeyAction::Feature(id) => match registry.get(FeatureId(id)).map(|s| s.category) {
                Some(FeatureCategory::CombatCore) => HotkeyGroup::CombatCore,
                Some(FeatureCategory::CombatAssist | FeatureCategory::AutoPickup) => {
                    HotkeyGroup::CombatAdvancedAndPickup
                }
                _ => HotkeyGroup::StatsAndTravel,
            },
        }
    }

    pub fn all_actions(registry: &FeatureRegistry) -> Vec<HotkeyAction> {
        let mut out = vec![
            HotkeyAction::ToggleWindow,
            HotkeyAction::ToggleMiniMode,
            HotkeyAction::RollbackAll,
            HotkeyAction::SaveCurrent,
            HotkeyAction::StarSave,
            HotkeyAction::QuickRestore,
        ];
        for spec in registry.all() {
            if matches!(spec.control, ControlKind::Toggle) {
                out.push(HotkeyAction::Feature(spec.id.0));
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedBinding {
    pub canonical: String,
    pub mods: u32,
    pub vk: u32,
}

#[derive(Default)]
pub(crate) struct BindingModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

pub fn parse_binding(raw: &str) -> Result<ParsedBinding, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }
    let mut modifiers = BindingModifiers::default();
    let mut key = None;
    for tok in trimmed.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        let lower = tok.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "alt" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            "win" | "super" | "meta" => modifiers.win = true,
            token => {
                if key.is_some() {
                    return Err(format!("无效的快捷键组合：{trimmed}"));
                }
                let name = match token {
                    "ins" => "insert",
                    "del" => "delete",
                    "pgup" => "pageup",
                    "pgdn" => "pagedown",
                    other => other,
                };
                key = Some(parse_key_token(name).ok_or_else(|| format!("不支持该按键：{tok}"))?);
            }
        }
    }
    let key = key.ok_or_else(|| "请按下有效按键（不能只有修饰键）".to_string())?;
    finish_binding(key, modifiers)
}

pub(crate) fn captured_binding(key: &str, modifiers: BindingModifiers) -> Result<String, String> {
    let token = parse_key_token(&key.trim().to_ascii_lowercase())
        .ok_or_else(|| format!("不支持该按键：{key}"))?;
    finish_binding(token, modifiers).map(|binding| binding.canonical)
}

fn finish_binding(
    (key_name, vk, bare_safe): (String, u32, bool),
    BindingModifiers { ctrl, alt, shift, win }: BindingModifiers,
) -> Result<ParsedBinding, String> {
    if !bare_safe && !(ctrl || alt || shift || win) {
        return Err("字母和主键盘数字请搭配 Ctrl / Alt / Shift 使用".to_string());
    }

    let mut mods = MOD_NOREPEAT;
    let mut parts = Vec::new();
    if ctrl {
        mods |= MOD_CONTROL;
        parts.push("Ctrl");
    }
    if alt {
        mods |= MOD_ALT;
        parts.push("Alt");
    }
    if shift {
        mods |= MOD_SHIFT;
        parts.push("Shift");
    }
    if win {
        mods |= MOD_WIN;
        parts.push("Win");
    }
    parts.push(&key_name);
    Ok(ParsedBinding {
        canonical: parts.join("+"),
        mods,
        vk,
    })
}

fn parse_key_token(lower: &str) -> Option<(String, u32, bool)> {
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(n) = rest.parse::<u32>()
        && (1..=12).contains(&n)
    {
        return Some((format!("F{n}"), 0x6F + n, true));
    }
    if let Some(rest) = lower
        .strip_prefix("numpad")
        .or_else(|| lower.strip_prefix("kp_"))
        .or_else(|| lower.strip_prefix("num"))
        && rest.len() == 1
        && rest.as_bytes()[0].is_ascii_digit()
    {
        let n = (rest.as_bytes()[0] - b'0') as u32;
        return Some((format!("Num{n}"), 0x60 + n, true));
    }
    if lower.len() == 1 {
        let ch = lower.as_bytes()[0];
        if ch.is_ascii_lowercase() {
            let up = ch.to_ascii_uppercase();
            return Some(((up as char).to_string(), u32::from(up), false));
        }
        if ch.is_ascii_digit() {
            return Some(((ch as char).to_string(), u32::from(ch), false));
        }
    }
    match lower {
        "home" => Some(("Home".into(), 0x24, true)),
        "end" => Some(("End".into(), 0x23, true)),
        "insert" => Some(("Insert".into(), 0x2D, true)),
        "delete" => Some(("Delete".into(), 0x2E, true)),
        "pageup" => Some(("PageUp".into(), 0x21, true)),
        "pagedown" => Some(("PageDown".into(), 0x22, true)),
        "backspace" => Some(("Backspace".into(), 0x08, false)),
        "space" => Some(("Space".into(), 0x20, false)),
        "tab" => Some(("Tab".into(), 0x09, false)),
        "enter" | "return" => Some(("Enter".into(), 0x0D, false)),
        "up" | "arrowup" => Some(("Up".into(), 0x26, false)),
        "down" | "arrowdown" => Some(("Down".into(), 0x28, false)),
        "left" | "arrowleft" => Some(("Left".into(), 0x25, false)),
        "right" | "arrowright" => Some(("Right".into(), 0x27, false)),
        _ => None,
    }
}

pub fn parse_binding_to_win32(raw: &str) -> Option<(u32, u32)> {
    parse_binding(raw).ok().map(|p| (p.mods, p.vk))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyMap {
    pub migration_issues: Vec<String>,
    pub enabled: bool,
    pub bindings: BTreeMap<HotkeyAction, String>,
}

impl Default for HotkeyMap {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        bindings.insert(HotkeyAction::ToggleWindow, "Alt+M".to_string());
        bindings.insert(HotkeyAction::RollbackAll, "Alt+Backspace".to_string());
        bindings.insert(HotkeyAction::SaveCurrent, "F8".to_string());
        bindings.insert(HotkeyAction::StarSave, "Shift+F8".to_string());
        bindings.insert(HotkeyAction::QuickRestore, "F9".to_string());

        let alt_keys = [
            "Alt+1", "Alt+2", "Alt+3", "Alt+4", "Alt+5", "Alt+6", "Alt+7", "Alt+8", "Alt+9",
            "Alt+0",
        ];
        for (slot, spec) in FeatureRegistry::new().hotkey_toggles() {
            if let Some(&k) = alt_keys.get(slot) {
                bindings.insert(HotkeyAction::Feature(spec.id.0), k.to_string());
            }
        }
        Self {
            migration_issues: vec![],
            enabled: true,
            bindings,
        }
    }
}

impl HotkeyMap {
    pub fn binding(&self, action: HotkeyAction) -> Option<&str> {
        self.bindings.get(&action).map(String::as_str)
    }

    pub fn active_binding(&self, action: HotkeyAction) -> Option<&str> {
        self.enabled.then(|| self.binding(action)).flatten()
    }

    pub fn set_binding(
        &mut self,
        action: HotkeyAction,
        raw: &str,
        registry: &FeatureRegistry,
    ) -> Result<String, String> {
        let parsed = parse_binding(raw)?;
        let target_combo = (parsed.mods, parsed.vk);
        for (&other, existing) in &self.bindings {
            if other == action {
                continue;
            }
            if parse_binding_to_win32(existing) == Some(target_combo) {
                return Err(format!("该按键已被「{}」占用", other.label(registry)));
            }
        }
        self.bindings.insert(action, parsed.canonical.clone());
        Ok(parsed.canonical)
    }

    pub fn clear_binding(&mut self, action: HotkeyAction) {
        self.bindings.remove(&action);
    }

    pub fn apply_numpad_preset(&mut self, registry: &FeatureRegistry) -> Result<(), String> {
        const NUM_KEYS: [&str; 10] = [
            "Num1", "Num2", "Num3", "Num4", "Num5", "Num6", "Num7", "Num8", "Num9", "Num0",
        ];
        let mut staged = self.clone();
        for (slot, spec) in registry.hotkey_toggles() {
            if slot < NUM_KEYS.len() {
                staged.clear_binding(HotkeyAction::Feature(spec.id.0));
            }
        }
        for (slot, spec) in registry.hotkey_toggles() {
            if let Some(key) = NUM_KEYS.get(slot) {
                staged
                    .set_binding(HotkeyAction::Feature(spec.id.0), key, registry)
                    .map_err(|e| format!("{key}：{e}，原设置已保留"))?;
            }
        }
        *self = staged;
        Ok(())
    }

    pub fn clear_trainer_bindings(&mut self) {
        self.bindings
            .retain(|act, _| !matches!(act, HotkeyAction::Feature(_)));
    }

    pub fn reset_defaults(&mut self) {
        self.bindings = Self::default().bindings;
    }

    pub fn serialize_bindings(&self) -> String {
        self.bindings
            .iter()
            .map(|(act, b)| format!("{}={b}", act.key()))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn parse_bindings(raw: &str) -> BTreeMap<HotkeyAction, String> {
        let mut out = BTreeMap::new();
        let mut seen = HashSet::new();
        for tok in raw.split(',').filter(|s| !s.trim().is_empty()) {
            let Some((k, v)) = tok.split_once('=') else {
                continue;
            };
            let Some(act) = HotkeyAction::from_key(k) else {
                continue;
            };
            if let Ok(parsed) = parse_binding(v)
                && seen.insert((parsed.mods, parsed.vk))
            {
                out.insert(act, parsed.canonical);
            }
        }
        out
    }

    /// One-time migration from legacy `HotkeyMode` + `SaveHotkeyConfig` keys.
    pub fn from_legacy(
        hotkey_mode: &str,
        save_enabled: bool,
        save: &str,
        star: &str,
        restore: &str,
    ) -> Self {
        let registry = FeatureRegistry::new();
        let mut map = Self {
            migration_issues: vec![],
            enabled: hotkey_mode != "off" || save_enabled,
            bindings: BTreeMap::new(),
        };
        let mut migrate = |action: HotkeyAction, key: &str| {
            if let Err(e) = map.set_binding(action, key, &registry) {
                map.migration_issues
                    .push(format!("{}（{key}）未绑定：{e}", action.label(&registry)));
            }
        };
        if save_enabled {
            migrate(HotkeyAction::SaveCurrent, save);
            migrate(HotkeyAction::StarSave, star);
            migrate(HotkeyAction::QuickRestore, restore);
        }
        migrate(HotkeyAction::ToggleWindow, "Alt+M");
        if hotkey_mode != "off" {
            migrate(HotkeyAction::RollbackAll, "Alt+Backspace");
            let preset: Option<[&str; 10]> = match hotkey_mode {
                "fn" => Some(["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"]),
                "numpad" => Some([
                    "Num1", "Num2", "Num3", "Num4", "Num5", "Num6", "Num7", "Num8", "Num9", "Num0",
                ]),
                _ => Some([
                    "Alt+1", "Alt+2", "Alt+3", "Alt+4", "Alt+5", "Alt+6", "Alt+7", "Alt+8",
                    "Alt+9", "Alt+0",
                ]),
            };
            if let Some(keys) = preset {
                for (slot, spec) in registry.hotkey_toggles() {
                    if let Some(&k) = keys.get(slot) {
                        migrate(HotkeyAction::Feature(spec.id.0), k);
                    }
                }
            }
        }
        map
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: isize, msg_min: u32, msg_max: u32, remove_msg: u32)
    -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, msg_min: u32, msg_max: u32) -> i32;
    fn PostThreadMessageW(id_thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    lprivate: u32,
}

pub struct HotkeyListener {
    client: TrainerClient,
    desktop_tx: DesktopEventSender,
    map: HotkeyMap,
    pub failed: Vec<HotkeyAction>,
    paused: bool,
    running: Option<(u32, JoinHandle<()>)>,
}

impl HotkeyListener {
    pub fn new(client: TrainerClient, map: HotkeyMap, desktop_tx: DesktopEventSender) -> Self {
        let mut listener = Self {
            client,
            desktop_tx,
            map,
            paused: false,
            failed: vec![],
            running: None,
        };
        listener.restart();
        listener
    }

    pub fn set_map(&mut self, map: HotkeyMap) {
        if self.map == map && self.failed.is_empty() {
            return;
        }
        self.map = map;
        self.restart();
    }

    pub fn set_paused(&mut self, paused: bool) -> bool {
        if self.paused == paused {
            return false;
        }
        self.paused = paused;
        self.restart();
        true
    }

    pub fn effective_map(&self) -> HotkeyMap {
        let mut active = self.map.clone();
        for &action in &self.failed {
            active.clear_binding(action);
        }
        active
    }

    fn restart(&mut self) {
        self.stop();
        self.failed.clear();
        if !self.paused && self.map.enabled && !self.map.bindings.is_empty() {
            self.start();
        }
    }

    fn start(&mut self) {
        let client = self.client.clone();
        let desktop_tx = self.desktop_tx.clone();
        let map = self.map.clone();
        let (tid_tx, tid_rx) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("er-hotkeys".into())
            .spawn(move || hotkey_thread(client, desktop_tx, map, tid_tx));
        if let Ok(join) = handle
            && let Ok((tid, failed)) = tid_rx.recv()
        {
            self.failed = failed;
            self.running = Some((tid, join));
        } else {
            self.failed.extend(self.map.bindings.keys().copied());
        }
    }

    fn stop(&mut self) {
        if let Some((tid, join)) = self.running.take() {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            let _ = join.join();
        }
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.stop();
    }
}

fn register_bindings(
    map: &HotkeyMap,
    mut register: impl FnMut(i32, u32, u32) -> bool,
) -> (Vec<(i32, HotkeyAction)>, Vec<HotkeyAction>) {
    let mut table: Vec<(i32, HotkeyAction)> = Vec::with_capacity(map.bindings.len());
    let mut failed = vec![];
    let mut seen_combos = HashSet::new();
    let mut next_id: i32 = 1;

    for (&action, raw) in &map.bindings {
        if let Ok(parsed) = parse_binding(raw)
            && seen_combos.insert((parsed.mods, parsed.vk))
            && register(next_id, parsed.mods, parsed.vk)
        {
            table.push((next_id, action));
            next_id += 1;
        } else {
            failed.push(action);
        }
    }

    (table, failed)
}

fn hotkey_thread(
    client: TrainerClient,
    desktop_tx: DesktopEventSender,
    map: HotkeyMap,
    tid_tx: mpsc::SyncSender<(u32, Vec<HotkeyAction>)>,
) {
    let registry = FeatureRegistry::new();
    let (table, failed) = register_bindings(&map, |id, mods, vk| unsafe {
        RegisterHotKey(0, id, mods, vk) != 0
    });

    let mut msg = Msg {
        hwnd: 0,
        message: 0,
        wparam: 0,
        lparam: 0,
        time: 0,
        pt: Point { x: 0, y: 0 },
        lprivate: 0,
    };

    unsafe {
        let _ = PeekMessageW(&mut msg, 0, 0, 0, 0);
    }
    let tid = unsafe { GetCurrentThreadId() };
    let _ = tid_tx.send((tid, failed));

    loop {
        let ret = unsafe { GetMessageW(&mut msg, 0, 0, 0) };
        if ret <= 0 || msg.message == WM_QUIT {
            break;
        }
        if msg.message == WM_HOTKEY {
            let hk_id = msg.wparam as i32;
            let Some(&(_, action)) = table.iter().find(|&&(id, _)| id == hk_id) else {
                continue;
            };
            match action {
                HotkeyAction::ToggleWindow => {
                    let _ = desktop_tx.send(DesktopEvent::TrayToggle);
                }
                HotkeyAction::ToggleMiniMode => {
                    let _ = desktop_tx.send(DesktopEvent::HotkeyToggleMini);
                }
                HotkeyAction::RollbackAll => {
                    client.run_action_with_toast(ActionCommand::RollbackAll, "已还原全部修改");
                }
                HotkeyAction::SaveCurrent => {
                    let _ = desktop_tx.send(DesktopEvent::HotkeySave);
                }
                HotkeyAction::StarSave => {
                    let _ = desktop_tx.send(DesktopEvent::HotkeyStarSave);
                }
                HotkeyAction::QuickRestore => {
                    let _ = desktop_tx.send(DesktopEvent::HotkeyRestore);
                }
                HotkeyAction::Feature(id) => {
                    if id == ids::TARGET_HUD.0 {
                        let _ = desktop_tx.send(DesktopEvent::HotkeyToggleHud);
                    } else {
                        let fid = FeatureId(id);
                        let label = action.label(&registry);
                        if client.toggle_bool(fid, Some(label)).is_none() {
                            let msg = client
                                .feature_unavailable_reason(fid)
                                .unwrap_or_else(|| "请先进入游戏世界".into());
                            client.show_toast(msg);
                        }
                    }
                }
            }
        }
    }

    for (id, _) in table {
        unsafe {
            let _ = UnregisterHotKey(0, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_map_has_expected_bindings_and_full_labels() {
        let map = HotkeyMap::default();
        assert!(map.enabled);
        assert_eq!(map.bindings.len(), 15);
        assert_eq!(map.binding(HotkeyAction::ToggleWindow), Some("Alt+M"));
        assert_eq!(
            map.binding(HotkeyAction::RollbackAll),
            Some("Alt+Backspace")
        );
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));
        assert_eq!(map.binding(HotkeyAction::StarSave), Some("Shift+F8"));
        assert_eq!(map.binding(HotkeyAction::QuickRestore), Some("F9"));
        assert_eq!(
            map.binding(HotkeyAction::Feature(ids::GOD_MODE.0)),
            Some("Alt+1")
        );
        assert_eq!(
            map.binding(HotkeyAction::Feature(ids::ONE_HIT_KILL.0)),
            Some("Alt+0")
        );
        assert!(!map.bindings.values().any(|v| v == "A1"));
    }

    #[test]
    fn bare_key_safety_rules() {
        assert!(parse_binding("F8").is_ok());
        assert!(parse_binding("Num1").is_ok());
        assert!(parse_binding("Home").is_ok());
        assert!(parse_binding("Ctrl+W").is_ok());
        assert!(parse_binding("Alt+1").is_ok());
        assert!(parse_binding("Alt+Backspace").is_ok());

        for unsafe_bare in ["W", "1", "Space", "Backspace", "Up", ""] {
            assert!(
                parse_binding(unsafe_bare).is_err(),
                "expected bare {unsafe_bare:?} to be rejected"
            );
        }
    }

    #[test]
    fn conflict_rejection_preserves_existing_binding() {
        let reg = FeatureRegistry::new();
        let mut map = HotkeyMap::default();
        let err = map
            .set_binding(HotkeyAction::ToggleMiniMode, "F8", &reg)
            .unwrap_err();
        assert!(err.contains("保存当前存档"));
        assert_eq!(map.binding(HotkeyAction::ToggleMiniMode), None);
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));

        assert_eq!(
            map.set_binding(HotkeyAction::ToggleMiniMode, "Ctrl+Shift+m", &reg)
                .unwrap(),
            "Ctrl+Shift+M"
        );
    }

    #[test]
    fn registration_failures_preserve_the_requested_map() {
        let map = HotkeyMap::default();
        let rejected = parse_binding("F8").unwrap();
        let (active, failed) = register_bindings(&map, |_, mods, vk| {
            (mods, vk) != (rejected.mods, rejected.vk)
        });
        assert_eq!(failed, vec![HotkeyAction::SaveCurrent]);
        assert!(
            !active
                .iter()
                .any(|(_, action)| *action == HotkeyAction::SaveCurrent)
        );
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));
        assert_eq!(active.len() + failed.len(), map.bindings.len());
    }

    #[test]
    fn legacy_fn_keeps_saves_and_reports_displaced_slots() {
        let mut map = HotkeyMap::from_legacy("fn", true, "F8", "Shift+F8", "F9");
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));
        assert_eq!(map.binding(HotkeyAction::QuickRestore), Some("F9"));
        assert_eq!(map.migration_issues.len(), 2);
        let reg = FeatureRegistry::new();
        map.set_binding(HotkeyAction::QuickRestore, "Num1", &reg)
            .unwrap();
        let before = map.clone();
        assert!(map.apply_numpad_preset(&reg).is_err());
        assert_eq!(map, before);
    }

    #[test]
    fn presets_clear_reset_and_legacy_migration() {
        let reg = FeatureRegistry::new();
        let mut map = HotkeyMap::default();
        map.apply_numpad_preset(&reg).unwrap();
        assert_eq!(
            map.binding(HotkeyAction::Feature(ids::GOD_MODE.0)),
            Some("Num1")
        );
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));

        map.clear_trainer_bindings();
        assert_eq!(map.binding(HotkeyAction::Feature(ids::GOD_MODE.0)), None);
        assert_eq!(map.binding(HotkeyAction::SaveCurrent), Some("F8"));

        map.reset_defaults();
        assert_eq!(
            map.binding(HotkeyAction::Feature(ids::GOD_MODE.0)),
            Some("Alt+1")
        );

        let migrated = HotkeyMap::from_legacy("fn", true, "Ctrl+F8", "Ctrl+Shift+F8", "Ctrl+F9");
        assert_eq!(
            migrated.binding(HotkeyAction::Feature(ids::GOD_MODE.0)),
            Some("F1")
        );
        assert_eq!(migrated.binding(HotkeyAction::SaveCurrent), Some("Ctrl+F8"));
    }
}
