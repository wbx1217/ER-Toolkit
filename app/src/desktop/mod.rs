pub mod autostart;
pub mod instance;
pub mod save_hud;
pub mod thumbnail;
pub mod tray;

use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopEvent {
    SecondInstance,
    TrayLeftClick,
    TrayToggle,
    TrayRollbackAll,
    TrayQuit,
    HotkeySave,
    HotkeyStarSave,
    HotkeyRestore,
    HotkeyToggleMini,
    HotkeyToggleHud,
}

pub type DesktopEventSender = Sender<DesktopEvent>;
pub type DesktopEventReceiver = Receiver<DesktopEvent>;

pub fn channel() -> (DesktopEventSender, DesktopEventReceiver) {
    mpsc::channel()
}
