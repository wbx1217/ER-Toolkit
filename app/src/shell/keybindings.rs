use er_protocol::parry_display as flags;
use er_trainer_core::{BossRegion, BossStatusFilter};
use gpui_kit::component::theme::ThemeMode;
use gpui_kit::*;
use gracevault_core::desktop::CloseBehavior;

use crate::hotkeys::{BindingModifiers, captured_binding};
use crate::launcher::LaunchMode;

use super::mini::{MINI_OPACITY_OPTIONS, mini_opacity_next_index, mini_opacity_option_index};
use super::saves_ops::{INTERVAL_OPTIONS, KEEP_OPTIONS};
use super::{
    AppShell, HudModalTarget, ItemFocusTarget, LaunchModalTarget, MiniConfigTarget, ModuleId,
    ParryModalTarget, SettingsHotkeyTarget, SettingsSavesTarget, SettingsTab,
    SettingsTrainerTarget, TrainerFocusTarget, count_active_mods,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum KeystrokeCapture {
    Cancel,
    Clear,
    IgnoreModifier,
    Binding(String),
    Invalid(String),
}

pub(super) fn classify_capture_keystroke(ks: &Keystroke) -> KeystrokeCapture {
    let key = ks.key.trim().to_ascii_lowercase();
    let has_mod =
        ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt || ks.modifiers.shift;

    if key == "escape" {
        return KeystrokeCapture::Cancel;
    }
    if !has_mod && matches!(key.as_str(), "backspace" | "delete") {
        return KeystrokeCapture::Clear;
    }
    if matches!(
        key.as_str(),
        "control" | "ctrl" | "alt" | "shift" | "platform" | "meta" | "super"
    ) {
        return KeystrokeCapture::IgnoreModifier;
    }

    let modifiers = BindingModifiers {
        ctrl: ks.modifiers.control,
        alt: ks.modifiers.alt,
        shift: ks.modifiers.shift,
        win: ks.modifiers.platform,
    };
    match captured_binding(&ks.key, modifiers) {
        Ok(binding) => KeystrokeCapture::Binding(binding),
        Err(err) => KeystrokeCapture::Invalid(err),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchEscapeAction {
    Clear,
    Exit,
    Ignore,
}

fn is_search_shortcut(ks: &Keystroke) -> bool {
    ks.modifiers.control
        && !ks.modifiers.shift
        && !ks.modifiers.alt
        && !ks.modifiers.platform
        && ks.key.eq_ignore_ascii_case("f")
}

/// Escape on a focused global search clears a non-empty query first and exits
/// search only once the query is already empty. Escape outside search keeps
/// its existing modal/page dismissal behavior.
fn search_escape_action(focused: bool, query_empty: bool) -> SearchEscapeAction {
    if !focused {
        SearchEscapeAction::Ignore
    } else if query_empty {
        SearchEscapeAction::Exit
    } else {
        SearchEscapeAction::Clear
    }
}

mod dialogs;
mod pages;
mod settings;

use KeyDisposition::{Consume, Propagate};
use std::ops::ControlFlow::{self, Break, Continue};

// Propagate ends shell routing but leaves the event to the focused GPUI control.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KeyDisposition {
    Consume,
    Propagate,
}
type KeyFlow = ControlFlow<KeyDisposition>;

pub(super) fn setup_keystroke_interceptor(cx: &mut Context<AppShell>) -> Subscription {
    let weak_self = cx.entity().downgrade();
    cx.intercept_keystrokes(move |event, window, cx| {
        let outcome = weak_self.update(cx, |shell, cx| {
            dispatch(shell, &event.keystroke, window, cx)
        });
        if matches!(outcome, Ok(Break(Consume))) {
            cx.stop_propagation();
        }
    })
}

fn dispatch(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    if shell
        .desktop
        .allow_close
        .load(std::sync::atomic::Ordering::Acquire)
        || shell.saves.switching
    {
        return Break(Consume);
    }
    capture(shell, ks, cx)?;
    dialogs::confirmations(shell, ks, window, cx)?;
    if !ks.modifiers.control && !ks.modifiers.alt {
        if !shell.mini_mode {
            if shell.show_settings_modal {
                settings::handle(shell, ks, window, cx)?;
            } else if !shell.desktop.show_close_confirm_modal && !modal_open(shell) {
                match shell.active_module {
                    ModuleId::Trainer => pages::trainer(shell, ks, window, cx),
                    ModuleId::ItemSpawner => pages::items(shell, ks, window, cx),
                    ModuleId::BossRespawn => pages::bosses(shell, ks, window, cx),
                    ModuleId::SaveVault => pages::save_toolbar(shell, ks, window, cx),
                }?;
            }
        }
        dialogs::handle(shell, ks, window, cx)?;
    }
    if is_search_shortcut(ks) {
        if !shell.mini_mode
            && !shell.show_settings_modal
            && !shell.desktop.show_close_confirm_modal
            && !modal_open(shell)
        {
            shell
                .search_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        return Break(Consume);
    }
    mini_opacity(shell, ks, window, cx)?;
    if ks.key == "escape" {
        return escape(shell, window, cx);
    }
    pages::save_list(shell, ks, window, cx)
}

fn saves_blocking(shell: &AppShell) -> bool {
    shell
        .saves
        .save_model
        .as_ref()
        .is_some_and(|m| m.state.has_blocking_overlay())
}

fn modal_open(shell: &AppShell) -> bool {
    shell.config_open() || saves_blocking(shell)
}

fn cycle(index: usize, len: usize, reverse: bool) -> usize {
    if reverse {
        (index + len - 1) % len
    } else {
        (index + 1) % len
    }
}

fn group_index(key: &str, shift: bool, index: usize, len: usize) -> Option<usize> {
    if shift || len == 0 {
        return None;
    }
    match key {
        "left" | "up" => Some(cycle(index, len, true)),
        "right" | "down" => Some(cycle(index, len, false)),
        "home" => Some(0),
        "end" => Some(len - 1),
        _ => None,
    }
}

fn select_index(key: &str, shift: bool, index: usize, len: usize) -> Option<usize> {
    if !shift && matches!(key, "enter" | "space") {
        Some(index)
    } else {
        group_index(key, shift, index, len)
    }
}

fn capture(shell: &mut AppShell, ks: &Keystroke, cx: &mut Context<AppShell>) -> KeyFlow {
    if let Some(action) = shell.capturing_hotkey {
        match classify_capture_keystroke(ks) {
            KeystrokeCapture::Cancel => {
                shell.capturing_hotkey = None;
                shell.hotkey_capture_error = None;
                cx.notify();
            }
            KeystrokeCapture::Clear => {
                shell.hotkey_map.clear_binding(action);
                shell.capturing_hotkey = None;
                shell.hotkey_capture_error = None;
                shell.apply_hotkey_map(cx);
            }
            KeystrokeCapture::IgnoreModifier => {}
            KeystrokeCapture::Binding(raw) => {
                let mut next = shell.hotkey_map.clone();
                match next.set_binding(action, &raw, &shell.trainer_view.registry) {
                    Ok(_) => {
                        shell.hotkey_map = next;
                        shell.capturing_hotkey = None;
                        shell.hotkey_capture_error = None;
                        shell.apply_hotkey_map(cx);
                    }
                    Err(msg) => {
                        shell.hotkey_capture_error = Some(msg);
                        cx.notify();
                    }
                }
            }
            KeystrokeCapture::Invalid(msg) => {
                shell.hotkey_capture_error = Some(msg);
                cx.notify();
            }
        }
        return Break(Consume);
    }
    Continue(())
}

fn mini_opacity(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    if !ks.modifiers.control && !ks.modifiers.alt && shell.mini_mode {
        let key = ks.key.to_ascii_lowercase();
        if shell.mini_opacity_menu_open {
            if let Some(index) = shell
                .mini_opacity_option_focus
                .iter()
                .position(|handle| handle.is_focused(window))
            {
                if let Some(next) = mini_opacity_next_index(index, &key, ks.modifiers.shift) {
                    let focus = shell.mini_opacity_option_focus[next].clone();
                    window.focus(&focus, cx);
                    cx.notify();
                    return Break(Consume);
                }
                if !ks.modifiers.shift && (key == "enter" || key == "space") {
                    let pct = MINI_OPACITY_OPTIONS[index];
                    shell.select_mini_opacity(pct, cx);
                    let focus = shell.mini_opacity_trigger_focus.clone();
                    window.focus(&focus, cx);
                    cx.notify();
                    return Break(Consume);
                }
            } else if key == "tab" {
                let index = mini_opacity_option_index(shell.mini_opacity);
                let next =
                    mini_opacity_next_index(index, &key, ks.modifiers.shift).unwrap_or(index);
                let focus = shell.mini_opacity_option_focus[next].clone();
                window.focus(&focus, cx);
                cx.notify();
                return Break(Consume);
            }
        } else if shell.mini_opacity_trigger_focus.is_focused(window)
            && !ks.modifiers.shift
            && (key == "enter" || key == "space")
        {
            shell.mini_opacity_menu_open = true;
            let index = mini_opacity_option_index(shell.mini_opacity);
            let focus = shell.mini_opacity_option_focus[index].clone();
            window.focus(&focus, cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

fn escape(shell: &mut AppShell, window: &mut Window, cx: &mut Context<AppShell>) -> KeyFlow {
    let is_saves = shell.active_module == ModuleId::SaveVault;
    if is_saves && let Some(m) = shell.saves.save_model.as_mut() {
        if m.state.purge_confirm.is_some() {
            m.cancel_purge_confirm();
            cx.notify();
            return Break(Propagate);
        }
        if m.state.export_confirm.is_some() {
            m.cancel_export_confirm();
            cx.notify();
            return Break(Propagate);
        }
        if m.state.journal.is_some() {
            m.close_journal();
            cx.notify();
            return Break(Propagate);
        }
        if m.state.lightbox.is_some() {
            m.close_lightbox();
            cx.notify();
            return Break(Propagate);
        }
    }
    let search_escape = if shell
        .search_input
        .read(cx)
        .focus_handle(cx)
        .is_focused(window)
    {
        search_escape_action(true, shell.search_query.is_empty())
    } else {
        SearchEscapeAction::Ignore
    };
    if shell.desktop.show_close_confirm_modal {
        shell.desktop.show_close_confirm_modal = false;
        cx.notify();
    } else if shell.pending_night_boss.is_some() {
        shell.pending_night_boss = None;
        cx.notify();
    } else if shell.show_hud_cfg_modal {
        if shell.hud_drag_mode {
            shell.set_hud_drag_mode(false, cx);
        }
        shell.show_hud_cfg_modal = false;
        cx.notify();
    } else if shell.show_parry_cfg_modal {
        shell.show_parry_cfg_modal = false;
        cx.notify();
    } else if shell.show_launch_modal {
        shell.show_launch_modal = false;
        cx.notify();
    } else if shell.show_mini_cfg_modal {
        shell.show_mini_cfg_modal = false;
        cx.notify();
    } else if search_escape != SearchEscapeAction::Ignore {
        match search_escape {
            SearchEscapeAction::Clear => shell.clear_global_search(window, cx),
            SearchEscapeAction::Exit => window.blur(cx),
            SearchEscapeAction::Ignore => {}
        }
        cx.notify();
        return Break(Consume);
    } else if shell.show_settings_modal {
        shell.close_settings(cx);
    } else if shell.saves.profile_menu_open {
        shell.saves.profile_menu_open = false;
        cx.notify();
    } else if shell.mini_opacity_menu_open {
        shell.mini_opacity_menu_open = false;
        let focus = shell.mini_opacity_trigger_focus.clone();
        window.focus(&focus, cx);
        cx.notify();
    } else if shell.item_view.weapon_menu_open {
        shell.item_view.weapon_menu_open = false;
        window.focus(&shell.item_weapon_type_focus, cx);
        cx.notify();
    } else if shell.item_view.infusion_open {
        shell.item_view.infusion_open = false;
        window.focus(&shell.item_infusion_trigger_focus, cx);
        cx.notify();
    } else if is_saves && let Some(m) = shell.saves.save_model.as_mut() {
        if m.state.note_editing.is_some() {
            m.cancel_note_edit();
            cx.notify();
        } else if m.state.confirm_state().is_some() {
            m.cancel_confirm();
            cx.notify();
        } else if m.state.success_state().is_some() {
            m.success_done();
            cx.notify();
        } else if m.state.error_state().is_some() {
            m.back_to_detail();
            cx.notify();
        }
    }
    Break(Propagate)
}
#[cfg(test)]
mod tests {
    use gpui_kit::{Keystroke, Modifiers};

    use super::{
        KeystrokeCapture, SearchEscapeAction, classify_capture_keystroke, search_escape_action,
    };

    fn ks(key: &str, ctrl: bool, alt: bool, shift: bool) -> Keystroke {
        Keystroke {
            modifiers: Modifiers {
                control: ctrl,
                alt,
                shift,
                platform: false,
                function: false,
            },
            key: key.to_string(),
            key_char: None,
        }
    }

    #[test]
    fn search_shortcut_requires_ctrl_f_alone() {
        assert!(super::is_search_shortcut(&ks("f", true, false, false)));
        assert!(!super::is_search_shortcut(&ks("k", true, false, false)));
        assert!(!super::is_search_shortcut(&ks("f", false, false, false)));
        assert!(!super::is_search_shortcut(&ks("f", true, true, false)));
        assert!(!super::is_search_shortcut(&ks("f", true, false, true)));
    }

    #[test]
    fn capture_keeps_config_aliases_and_shortcut_strings_out_of_key_events() {
        for (alias, name) in [
            ("ins", "Insert"),
            ("del", "Delete"),
            ("pgup", "PageUp"),
            ("pgdn", "PageDown"),
        ] {
            assert_eq!(
                crate::hotkeys::parse_binding(alias).unwrap().canonical,
                name
            );
            assert!(matches!(
                classify_capture_keystroke(&ks(alias, false, false, false)),
                KeystrokeCapture::Invalid(_)
            ));
        }
        for key in ["Ctrl+F1", "f13", "num10", "+", "win"] {
            assert!(matches!(
                classify_capture_keystroke(&ks(key, true, false, false)),
                KeystrokeCapture::Invalid(_)
            ));
        }
        for key in ["delete", "kp_0", "ArrowLeft", "Return", "F12", "a", "9"] {
            let binding = crate::hotkeys::parse_binding(&format!("Ctrl+Alt+Shift+{key}")).unwrap();
            assert_eq!(
                classify_capture_keystroke(&ks(key, true, true, true)),
                KeystrokeCapture::Binding(binding.canonical)
            );
        }
    }

    #[test]
    fn classifies_gpui_keystrokes_safely() {
        assert_eq!(
            classify_capture_keystroke(&ks("escape", false, false, false)),
            KeystrokeCapture::Cancel
        );
        assert_eq!(
            classify_capture_keystroke(&ks("backspace", false, false, false)),
            KeystrokeCapture::Clear
        );
        assert_eq!(
            classify_capture_keystroke(&ks("delete", false, false, false)),
            KeystrokeCapture::Clear
        );
        let mut win = ks("f5", false, false, false);
        win.modifiers.platform = true;
        assert_eq!(
            classify_capture_keystroke(&win),
            KeystrokeCapture::Binding("Win+F5".into())
        );
        assert_eq!(
            classify_capture_keystroke(&ks("numpad1", false, false, false)),
            KeystrokeCapture::Binding("Num1".into())
        );
        assert_eq!(
            classify_capture_keystroke(&ks("1", false, true, false)),
            KeystrokeCapture::Binding("Alt+1".into())
        );
        assert_eq!(
            classify_capture_keystroke(&ks("backspace", false, true, false)),
            KeystrokeCapture::Binding("Alt+Backspace".into())
        );
        assert!(matches!(
            classify_capture_keystroke(&ks("w", false, false, false)),
            KeystrokeCapture::Invalid(_)
        ));
    }

    #[test]
    fn search_escape_clears_then_exits_and_ignores_unfocused_search() {
        assert_eq!(search_escape_action(true, false), SearchEscapeAction::Clear);
        assert_eq!(search_escape_action(true, true), SearchEscapeAction::Exit);
        assert_eq!(
            search_escape_action(false, false),
            SearchEscapeAction::Ignore
        );
        assert_eq!(
            search_escape_action(false, true),
            SearchEscapeAction::Ignore
        );
    }

    #[test]
    fn group_navigation_wraps_without_stealing_modified_or_editing_keys() {
        use super::{group_index, select_index};
        for len in [1, 2, 3, 5, 6, 8, 12, 13] {
            assert_eq!(group_index("up", false, 0, len), Some(len - 1));
            assert_eq!(group_index("right", false, len - 1, len), Some(0));
            assert_eq!(group_index("home", false, len - 1, len), Some(0));
            assert_eq!(group_index("end", false, 0, len), Some(len - 1));
            for key in [
                "left", "right", "up", "down", "home", "end", "enter", "space",
            ] {
                assert_eq!(select_index(key, true, 0, len), None);
            }
            for key in ["enter", "space"] {
                assert_eq!(group_index(key, false, 0, len), None);
                assert_eq!(select_index(key, false, 0, len), Some(0));
            }
        }
        assert_eq!(group_index("end", false, 0, 0), None);
        assert_eq!(group_index("tab", false, 0, 4), None);
    }
}
