use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use er_protocol::{ActionCommand, FeatureId};
use er_trainer_core::FeatureRegistry;

use crate::ipc::TrainerClient;

const WM_HOTKEY: u32 = 0x0312;
const WM_QUIT: u32 = 0x0012;
const MOD_ALT: u32 = 0x0001;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_M: u32 = 0x4D;

const HOTKEY_RESET: i32 = 20;
const HOTKEY_TOGGLE_WINDOW: i32 = 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyMode {
    Off,
    Alt,
    Fn,
    Numpad,
}

impl HotkeyMode {
    pub const ALL: [HotkeyMode; 4] = [
        HotkeyMode::Off,
        HotkeyMode::Alt,
        HotkeyMode::Fn,
        HotkeyMode::Numpad,
    ];

    pub fn parse(s: &str) -> Self {
        match s {
            "off" | "0" | "false" => HotkeyMode::Off,
            "fn" => HotkeyMode::Fn,
            "numpad" => HotkeyMode::Numpad,
            _ => HotkeyMode::Alt,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            HotkeyMode::Off => "off",
            HotkeyMode::Alt => "alt",
            HotkeyMode::Fn => "fn",
            HotkeyMode::Numpad => "numpad",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HotkeyMode::Off => "关闭",
            HotkeyMode::Alt => "Alt+1~0",
            HotkeyMode::Fn => "F1~F10",
            HotkeyMode::Numpad => "Num1~0",
        }
    }

    pub fn footer_label(self) -> &'static str {
        match self {
            HotkeyMode::Off => "热键已关闭",
            HotkeyMode::Alt => "Alt+1~0",
            HotkeyMode::Fn => "F1~F10",
            HotkeyMode::Numpad => "Num1~0",
        }
    }

    pub fn badge(self, idx: usize) -> Option<&'static str> {
        const ALT: [&str; 10] = ["A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9", "A0"];
        const FN: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"];
        const NUM: [&str; 10] = ["N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N0"];
        match self {
            HotkeyMode::Off => None,
            HotkeyMode::Alt => ALT.get(idx).copied(),
            HotkeyMode::Fn => FN.get(idx).copied(),
            HotkeyMode::Numpad => NUM.get(idx).copied(),
        }
    }

    fn bindings(self) -> Option<(u32, [u32; 10], u32)> {
        match self {
            HotkeyMode::Off => None,
            HotkeyMode::Alt => Some((
                MOD_ALT | MOD_NOREPEAT,
                [0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30],
                0x08, // VK_BACK (Alt+Backspace)
            )),
            HotkeyMode::Fn => Some((
                MOD_NOREPEAT,
                [0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79],
                0x7A, // VK_F11
            )),
            HotkeyMode::Numpad => Some((
                MOD_NOREPEAT,
                [0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x60],
                0x6E, // VK_DECIMAL (Num.)
            )),
        }
    }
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

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, filter_min: u32, filter_max: u32) -> i32;
    fn PeekMessageW(
        msg: *mut Msg,
        hwnd: isize,
        filter_min: u32,
        filter_max: u32,
        remove_msg: u32,
    ) -> i32;
    fn PostThreadMessageW(id_thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

pub struct HotkeyListener {
    client: TrainerClient,
    app_hwnd: Arc<AtomicIsize>,
    mode: HotkeyMode,
    running: Option<(u32, JoinHandle<()>)>,
}

impl HotkeyListener {
    pub fn new(client: TrainerClient, mode: HotkeyMode, app_hwnd: Arc<AtomicIsize>) -> Self {
        let mut listener = Self {
            client,
            app_hwnd,
            mode: HotkeyMode::Off,
            running: None,
        };
        listener.set_mode(mode);
        listener
    }

    pub fn set_mode(&mut self, mode: HotkeyMode) {
        if self.mode == mode {
            return;
        }
        self.stop();
        self.mode = mode;
        if mode != HotkeyMode::Off {
            self.start(mode);
        }
    }

    fn start(&mut self, mode: HotkeyMode) {
        let client = self.client.clone();
        let app_hwnd = Arc::clone(&self.app_hwnd);
        let (tid_tx, tid_rx) = mpsc::sync_channel::<u32>(1);
        let handle = thread::Builder::new()
            .name("er-hotkeys".into())
            .spawn(move || hotkey_thread(client, app_hwnd, mode, tid_tx));
        if let Ok(join) = handle
            && let Ok(tid) = tid_rx.recv()
        {
            self.running = Some((tid, join));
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

fn hotkey_thread(
    client: TrainerClient,
    app_hwnd: Arc<AtomicIsize>,
    mode: HotkeyMode,
    tid_tx: mpsc::SyncSender<u32>,
) {
    let Some((mods, toggle_vks, reset_vk)) = mode.bindings() else {
        let _ = tid_tx.send(unsafe { GetCurrentThreadId() });
        return;
    };

    let registry = FeatureRegistry::new();
    let hotkey_toggles: Vec<(i32, FeatureId, &'static str)> = registry
        .hotkey_toggles()
        .into_iter()
        .map(|(slot, spec)| ((slot as i32) + 1, spec.id, spec.title))
        .collect();

    let mut registered = Vec::with_capacity(hotkey_toggles.len() + 2);
    for (idx, &(id, _, _)) in hotkey_toggles.iter().enumerate() {
        if let Some(&vk) = toggle_vks.get(idx)
            && unsafe { RegisterHotKey(0, id, mods, vk) } != 0
        {
            registered.push(id);
        }
    }
    if unsafe { RegisterHotKey(0, HOTKEY_RESET, mods, reset_vk) } != 0 {
        registered.push(HOTKEY_RESET);
    }
    if unsafe { RegisterHotKey(0, HOTKEY_TOGGLE_WINDOW, MOD_ALT | MOD_NOREPEAT, VK_M) } != 0 {
        registered.push(HOTKEY_TOGGLE_WINDOW);
    }

    let mut msg = Msg {
        hwnd: 0,
        message: 0,
        wparam: 0,
        lparam: 0,
        time: 0,
        pt: Point { x: 0, y: 0 },
        lprivate: 0,
    };

    // Force thread message queue creation before publishing tid so WM_QUIT cannot be dropped.
    unsafe {
        let _ = PeekMessageW(&mut msg, 0, 0, 0, 0);
    }
    let tid = unsafe { GetCurrentThreadId() };
    let _ = tid_tx.send(tid);

    loop {
        let ret = unsafe { GetMessageW(&mut msg, 0, 0, 0) };
        if ret <= 0 || msg.message == WM_QUIT {
            break;
        }
        if msg.message == WM_HOTKEY {
            let hk_id = msg.wparam as i32;
            if hk_id == HOTKEY_TOGGLE_WINDOW {
                let hwnd = app_hwnd.load(Ordering::Acquire);
                if hwnd != 0 {
                    crate::win32::toggle_window_visibility(hwnd);
                }
                continue;
            }
            if hk_id == HOTKEY_RESET {
                if client.snapshot().connected {
                    client.run_action_with_toast(ActionCommand::RollbackAll, "已还原全部修改");
                }
            } else if let Some(&(_, fid, label)) =
                hotkey_toggles.iter().find(|&&(id, _, _)| id == hk_id)
                && client.toggle_bool(fid, Some(label)).is_none()
            {
                let msg = client
                    .feature_unavailable_reason(fid)
                    .unwrap_or_else(|| "请先进入游戏世界".into());
                client.show_toast(msg);
            }
        }
    }

    for id in registered {
        unsafe {
            let _ = UnregisterHotKey(0, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_modes_have_expected_10_plus_1_bindings_and_badges() {
        assert_eq!(HotkeyMode::Off.bindings(), None);
        assert_eq!(HotkeyMode::Off.badge(0), None);

        let (alt_mods, alt_vks, alt_reset) = HotkeyMode::Alt.bindings().unwrap();
        assert_eq!(alt_mods, MOD_ALT | MOD_NOREPEAT);
        assert_eq!(
            alt_vks,
            [0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30]
        );
        assert_eq!(alt_reset, 0x08);
        assert_eq!(HotkeyMode::Alt.badge(0), Some("A1"));
        assert_eq!(HotkeyMode::Alt.badge(8), Some("A9"));
        assert_eq!(HotkeyMode::Alt.badge(9), Some("A0"));
        assert_eq!(HotkeyMode::Alt.badge(10), None);

        let (fn_mods, fn_vks, fn_reset) = HotkeyMode::Fn.bindings().unwrap();
        assert_eq!(fn_mods, MOD_NOREPEAT);
        assert_eq!(
            fn_vks,
            [0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79]
        );
        assert_eq!(fn_reset, 0x7A);
        assert_eq!(HotkeyMode::Fn.badge(0), Some("F1"));
        assert_eq!(HotkeyMode::Fn.badge(9), Some("F10"));
        assert_eq!(HotkeyMode::Fn.badge(10), None);

        let (num_mods, num_vks, num_reset) = HotkeyMode::Numpad.bindings().unwrap();
        assert_eq!(num_mods, MOD_NOREPEAT);
        assert_eq!(
            num_vks,
            [0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x60]
        );
        assert_eq!(num_reset, 0x6E);
        assert_eq!(HotkeyMode::Numpad.badge(0), Some("N1"));
        assert_eq!(HotkeyMode::Numpad.badge(9), Some("N0"));
        assert_eq!(HotkeyMode::Numpad.badge(10), None);
    }
}
