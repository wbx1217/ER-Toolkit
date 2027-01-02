use std::sync::{Mutex, OnceLock};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{DesktopEvent, DesktopEventSender};

pub const TRAY_TOOLTIP: &str = crate::APP_TITLE;
pub const TRAY_ICON_ID: &str = "er-toolkit.tray.v1";
pub const ID_TOGGLE: &str = "ert.toggle";
pub const ID_MINI: &str = "ert.mini";
pub const ID_ROLLBACK: &str = "ert.rollback";
pub const ID_QUIT: &str = "ert.quit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppTrayState {
    pub window_visible: bool,
    pub mini_mode: bool,
    pub can_rollback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlannedEntry {
    Separator,
    Item {
        id: &'static str,
        label: &'static str,
        enabled: bool,
    },
}

pub fn plan_menu(state: AppTrayState) -> Vec<PlannedEntry> {
    vec![
        PlannedEntry::Item {
            id: ID_TOGGLE,
            label: if state.window_visible {
                "隐藏主窗口"
            } else {
                "显示主窗口"
            },
            enabled: true,
        },
        PlannedEntry::Item {
            id: ID_MINI,
            label: if state.mini_mode {
                "退出迷你窗"
            } else {
                "切换迷你窗"
            },
            enabled: true,
        },
        PlannedEntry::Item {
            id: ID_ROLLBACK,
            label: "还原全部修改",
            enabled: state.can_rollback,
        },
        PlannedEntry::Separator,
        PlannedEntry::Item {
            id: ID_QUIT,
            label: "退出程序",
            enabled: true,
        },
    ]
}

struct RouterState {
    tx: Option<DesktopEventSender>,
}

static ROUTER: OnceLock<Mutex<RouterState>> = OnceLock::new();

fn install_router(tx: DesktopEventSender) {
    let cell = ROUTER.get_or_init(|| {
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |ev: MenuEvent| {
            let tx = {
                let Some(cell) = ROUTER.get() else {
                    return;
                };
                cell.lock().unwrap_or_else(|e| e.into_inner()).tx.clone()
            };
            let Some(tx) = tx else {
                return;
            };
            match ev.id.0.as_str() {
                ID_TOGGLE => {
                    let _ = tx.send(DesktopEvent::TrayToggle);
                }
                ID_MINI => {
                    let _ = tx.send(DesktopEvent::HotkeyToggleMini);
                }
                ID_ROLLBACK => {
                    let _ = tx.send(DesktopEvent::TrayRollbackAll);
                }
                ID_QUIT => {
                    let _ = tx.send(DesktopEvent::TrayQuit);
                }
                _ => {}
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let TrayIconEvent::Click {
                id,
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
                && id.0 == TRAY_ICON_ID
                && let Some(cell) = ROUTER.get()
                && let Some(tx) = cell.lock().unwrap_or_else(|e| e.into_inner()).tx.clone()
            {
                let _ = tx.send(DesktopEvent::TrayLeftClick);
            }
        }));
        Mutex::new(RouterState { tx: None })
    });
    cell.lock().unwrap_or_else(|e| e.into_inner()).tx = Some(tx);
}

fn detach_router() {
    if let Some(cell) = ROUTER.get() {
        cell.lock().unwrap_or_else(|e| e.into_inner()).tx = None;
    }
}

pub struct TrayController {
    tray: TrayIcon,
    last_state: Option<AppTrayState>,
}

impl TrayController {
    pub fn new(tx: DesktopEventSender, tooltip: &str) -> Result<Self, String> {
        let icon = Icon::from_resource(1, None)
            .or_else(|_| {
                let rgba = include_bytes!("../../assets/app-tray-32.rgba");
                Icon::from_rgba(rgba.to_vec(), 32, 32)
            })
            .map_err(|e| format!("创建托盘图标失败：{e}"))?;
        let menu = Menu::new();
        let tray = TrayIconBuilder::new()
            .with_id(TRAY_ICON_ID)
            .with_tooltip(tooltip)
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| format!("初始化系统托盘失败：{e}"))?;

        install_router(tx);
        Ok(Self {
            tray,
            last_state: None,
        })
    }

    pub fn update(&mut self, state: AppTrayState) -> Result<(), String> {
        if self.last_state == Some(state) {
            return Ok(());
        }
        let entries = plan_menu(state);
        let menu = Menu::new();
        for entry in &entries {
            match entry {
                PlannedEntry::Separator => {
                    menu.append(&PredefinedMenuItem::separator())
                        .map_err(|e| format!("构建托盘分隔线失败：{e}"))?;
                }
                PlannedEntry::Item { id, label, enabled } => {
                    let item = MenuItem::with_id(*id, *label, *enabled, None);
                    menu.append(&item)
                        .map_err(|e| format!("构建托盘菜单项失败：{e}"))?;
                }
            }
        }
        self.tray.set_menu(Some(Box::new(menu)));
        self.last_state = Some(state);
        Ok(())
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        detach_router();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_menu_renders_four_suite_items_with_accurate_states() {
        let hidden_idle = plan_menu(AppTrayState {
            window_visible: false,
            mini_mode: false,
            can_rollback: false,
        });
        assert_eq!(hidden_idle.len(), 5);
        assert_eq!(
            hidden_idle[0],
            PlannedEntry::Item {
                id: ID_TOGGLE,
                label: "显示主窗口",
                enabled: true,
            }
        );
        assert_eq!(
            hidden_idle[1],
            PlannedEntry::Item {
                id: ID_MINI,
                label: "切换迷你窗",
                enabled: true,
            }
        );
        assert_eq!(
            hidden_idle[2],
            PlannedEntry::Item {
                id: ID_ROLLBACK,
                label: "还原全部修改",
                enabled: false,
            }
        );
        assert_eq!(hidden_idle[3], PlannedEntry::Separator);
        assert_eq!(
            hidden_idle[4],
            PlannedEntry::Item {
                id: ID_QUIT,
                label: "退出程序",
                enabled: true,
            }
        );

        let visible_mini_active = plan_menu(AppTrayState {
            window_visible: true,
            mini_mode: true,
            can_rollback: true,
        });
        assert_eq!(
            visible_mini_active[0],
            PlannedEntry::Item {
                id: ID_TOGGLE,
                label: "隐藏主窗口",
                enabled: true,
            }
        );
        assert_eq!(
            visible_mini_active[1],
            PlannedEntry::Item {
                id: ID_MINI,
                label: "退出迷你窗",
                enabled: true,
            }
        );
        assert_eq!(
            visible_mini_active[2],
            PlannedEntry::Item {
                id: ID_ROLLBACK,
                label: "还原全部修改",
                enabled: true,
            }
        );
    }
}
