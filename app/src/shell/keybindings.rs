use gpui_kit::*;
use gpui_kit::component::theme::ThemeMode;
use er_protocol::parry_display as flags;
use er_trainer_core::{BossRegion, BossStatusFilter};
use gracevault_core::desktop::CloseBehavior;

use crate::launcher::LaunchMode;
use crate::hotkeys::parse_binding;

use super::saves_ops::{INTERVAL_OPTIONS, KEEP_OPTIONS};
use super::mini::{MINI_OPACITY_OPTIONS, mini_opacity_next_index, mini_opacity_option_index};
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
    let has_mod = ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt || ks.modifiers.shift;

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

    let key_part = normalize_gpui_key(&key);
    let Some(key_part) = key_part else {
        return KeystrokeCapture::Invalid(format!("不支持该按键：{}", ks.key));
    };

    let mut parts = Vec::new();
    if ks.modifiers.control {
        parts.push("Ctrl");
    }
    if ks.modifiers.alt {
        parts.push("Alt");
    }
    if ks.modifiers.shift {
        parts.push("Shift");
    }
    if ks.modifiers.platform {
        parts.push("Win");
    }
    parts.push(&key_part);
    let raw = parts.join("+");
    match parse_binding(&raw) {
        Ok(parsed) => KeystrokeCapture::Binding(parsed.canonical),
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

fn normalize_gpui_key(lower: &str) -> Option<String> {
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(n) = rest.parse::<u8>()
        && (1..=12).contains(&n)
    {
        return Some(format!("F{n}"));
    }
    if let Some(rest) = lower
        .strip_prefix("numpad")
        .or_else(|| lower.strip_prefix("kp_"))
        .or_else(|| lower.strip_prefix("num"))
        && rest.len() == 1
        && rest.as_bytes()[0].is_ascii_digit()
    {
        return Some(format!("Num{rest}"));
    }
    if lower.len() == 1 && lower.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(lower.to_ascii_uppercase());
    }
    match lower {
        "home" => Some("Home".into()),
        "end" => Some("End".into()),
        "insert" => Some("Insert".into()),
        "delete" => Some("Delete".into()),
        "pageup" => Some("PageUp".into()),
        "pagedown" => Some("PageDown".into()),
        "backspace" => Some("Backspace".into()),
        "space" => Some("Space".into()),
        "tab" => Some("Tab".into()),
        "enter" | "return" => Some("Enter".into()),
        "up" | "arrowup" => Some("Up".into()),
        "down" | "arrowdown" => Some("Down".into()),
        "left" | "arrowleft" => Some("Left".into()),
        "right" | "arrowright" => Some("Right".into()),
        _ => None,
    }
}

pub(super) fn setup_keystroke_interceptor(cx: &mut Context<AppShell>) -> Subscription {
    let weak_self = cx.entity().downgrade();
    cx.intercept_keystrokes(move |event, window, cx| {
        let ks = &event.keystroke;
        let mut consume = false;
        let _ = weak_self.update(cx, |shell, cx| {
            if shell
                .desktop
                .allow_close
                .load(std::sync::atomic::Ordering::Acquire)
                || shell.saves.switching
            {
                consume = true;
                return;
            }
            // 1. Hotkey recording modal captures all keystrokes cleanly.
            if let Some(action) = shell.capturing_hotkey {
                consume = true;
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
                return;
            }

            if shell.saves.empty_bin.is_some() {
                if ks.key == "escape" {
                    shell.saves.empty_bin = None;
                    cx.notify();
                    consume = true;
                    return;
                }
                let key = ks.key.to_ascii_lowercase();
                if !ks.modifiers.control && !ks.modifiers.alt && key == "tab" {
                    consume = true;
                    if shell.modal_primary_focus.is_focused(window) {
                        window.focus(&shell.modal_confirm_focus, cx);
                    } else {
                        window.focus(&shell.modal_primary_focus, cx);
                    }
                    cx.notify();
                    return;
                }
                if !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.shift
                    && (key == "enter" || key == "space")
                    && (shell.modal_primary_focus.is_focused(window)
                        || shell.modal_confirm_focus.is_focused(window))
                {
                    return;
                }
                consume = true;
                return;
            }
            // Close-confirm dialog: Enter/Space triggers the safe primary action (tray),
            // and Tab is contained inside the dialog so focus never leaks to the page behind.
            if shell.desktop.show_close_confirm_modal
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let key = ks.key.to_ascii_lowercase();
                if !ks.modifiers.shift && (key == "enter" || key == "space") {
                    if shell.close_confirm_primary_focus.is_focused(window)
                        || shell.close_confirm_exit_focus.is_focused(window)
                    {
                        return;
                    }
                    consume = true;
                    if shell.desktop.close_confirm_remember {
                        shell.desktop.close_behavior = CloseBehavior::Tray;
                        shell.persist_config();
                    }
                    shell.desktop.show_close_confirm_modal = false;
                    shell.hide_to_tray();
                    cx.notify();
                    return;
                }
                if key == "tab" {
                    consume = true;
                    if shell.close_confirm_primary_focus.is_focused(window) {
                        window.focus(&shell.close_confirm_exit_focus, cx);
                    } else {
                        window.focus(&shell.close_confirm_primary_focus, cx);
                    }
                    cx.notify();
                    return;
                }
            }
            // Settings page secondary navigation: arrow keys/Home/End switch tabs and move
            // focus; Tab/Shift+Tab cycle among the four settings tabs so focus never leaks
            // out of the settings navigation while one of its handles is focused.
            if shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                // The inline max-keep prune confirmation lives inside the
                // vault settings modal, so `has_blocking_overlay()` is true
                // while it is shown. Keep the Saves form keyboard handler
                // active for that one prompt so Cancel/Confirm stay reachable.
                let prune_prompt = shell.saves.pending_max_keep_prune.is_some()
                    && shell.saves.save_model.as_ref().is_some_and(|m| {
                        m.state
                            .settings_modal
                            .as_ref()
                            .is_some_and(|modal| modal.confirm_prune.is_some())
                    });
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay())
                    && !prune_prompt;
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || saves_blocking;
                let nav_focused = shell
                    .settings_nav_focus
                    .iter()
                    .any(|handle| handle.is_focused(window));
                let general_active = shell.settings_tab == SettingsTab::General;
                let general_order = if general_active {
                    shell.general_settings_focus_order()
                } else {
                    Vec::new()
                };
                let general_focused = if general_active {
                    general_order
                        .iter()
                        .position(|handle| handle.is_focused(window))
                } else {
                    None
                };
                if !modal_open
                    && general_active
                    && nav_focused
                    && ks.key.eq_ignore_ascii_case("tab")
                {
                    consume = true;
                    let target = if ks.modifiers.shift {
                        general_order.len() - 1
                    } else {
                        0
                    };
                    window.focus(&general_order[target], cx);
                    if let Some(anchor) = shell.settings_scroll_anchor(false, target) {
                        scroll_settings_anchor(anchor, window, cx);
                    }
                    cx.notify();
                    return;
                }
                if !modal_open && general_active {
                    if let Some(index) = general_focused {
                        let key = ks.key.to_ascii_lowercase();
                        if key == "tab" {
                            consume = true;
                            if (index == 0 && ks.modifiers.shift)
                                || (index + 1 == general_order.len() && !ks.modifiers.shift)
                            {
                                window.focus(&shell.settings_nav_focus[0], cx);
                            } else {
                                let next = if ks.modifiers.shift {
                                    (index + general_order.len() - 1) % general_order.len()
                                } else {
                                    (index + 1) % general_order.len()
                                };
                                window.focus(&general_order[next], cx);
                                if let Some(anchor) = shell.settings_scroll_anchor(false, next) {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                            }
                            cx.notify();
                            return;
                        }
                        if index <= 1 && !ks.modifiers.shift {
                            let activate = match key.as_str() {
                                "left" | "up" | "home" => Some(0),
                                "right" | "down" | "end" => Some(1),
                                "enter" | "space" => Some(index),
                                _ => None,
                            };
                            if let Some(option) = activate {
                                consume = true;
                                let mode = if option == 0 {
                                    ThemeMode::Dark
                                } else {
                                    ThemeMode::Light
                                };
                                shell.set_theme_mode(mode, cx);
                                window.focus(&general_order[option], cx);
                                if let Some(anchor) = shell.settings_scroll_anchor(false, option) {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                                cx.notify();
                                return;
                            }
                        }
                        if (6..=8).contains(&index) && !ks.modifiers.shift {
                            let current = index - 6;
                            let activate = match key.as_str() {
                                "left" | "up" => Some((current + 2) % 3),
                                "right" | "down" => Some((current + 1) % 3),
                                "home" => Some(0),
                                "end" => Some(2),
                                "enter" | "space" => Some(current),
                                _ => None,
                            };
                            if let Some(option) = activate {
                                consume = true;
                                shell.select_close_behavior(CloseBehavior::ALL[option], cx);
                                window.focus(&general_order[6 + option], cx);
                                if let Some(anchor) =
                                    shell.settings_scroll_anchor(false, 6 + option)
                                {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                                cx.notify();
                                return;
                            }
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            match index {
                                2 => {
                                    consume = true;
                                    shell.open_launch_modal(cx);
                                    shell.modal_return_focus =
                                        Some(shell.launch_row_focus.clone());
                                    window.focus(&shell.launch_row_focus, cx);
                                    cx.notify();
                                    return;
                                }
                                3 => {
                                    consume = true;
                                    shell.toggle_settings_module(ModuleId::ItemSpawner, cx);
                                    return;
                                }
                                4 => {
                                    consume = true;
                                    shell.toggle_settings_module(ModuleId::BossRespawn, cx);
                                    return;
                                }
                                5 => {
                                    consume = true;
                                    shell.toggle_autostart(cx);
                                    return;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                let trainer_active = shell.settings_tab == SettingsTab::Trainer;
                let trainer_order = if trainer_active {
                    shell.trainer_settings_focus_order()
                } else {
                    Vec::new()
                };
                let trainer_focused = if trainer_active {
                    trainer_order
                        .iter()
                        .position(|handle| handle.is_focused(window))
                } else {
                    None
                };
                if !modal_open
                    && trainer_active
                    && nav_focused
                    && ks.key.eq_ignore_ascii_case("tab")
                {
                    consume = true;
                    let target = if ks.modifiers.shift {
                        trainer_order.len() - 1
                    } else {
                        0
                    };
                    window.focus(&trainer_order[target], cx);
                    if let Some(anchor) = shell.settings_scroll_anchor(true, target) {
                        scroll_settings_anchor(anchor, window, cx);
                    }
                    cx.notify();
                    return;
                }
                if !modal_open && trainer_active {
                    if let Some(index) = trainer_focused {
                        let key = ks.key.to_ascii_lowercase();
                        if key == "tab" {
                            consume = true;
                            if (index == 0 && ks.modifiers.shift)
                                || (index + 1 == trainer_order.len() && !ks.modifiers.shift)
                            {
                                window.focus(&shell.settings_nav_focus[1], cx);
                            } else {
                                let next = if ks.modifiers.shift {
                                    (index + trainer_order.len() - 1) % trainer_order.len()
                                } else {
                                    (index + 1) % trainer_order.len()
                                };
                                window.focus(&trainer_order[next], cx);
                                if let Some(anchor) = shell.settings_scroll_anchor(true, next) {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                            }
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            let Some(target) = shell.trainer_settings_target_at(index) else {
                                cx.notify();
                                return;
                            };
                            consume = true;
                            match target {
                                SettingsTrainerTarget::MemoryReset => {
                                    shell.reset_memory_defaults(cx);
                                }
                                SettingsTrainerTarget::MemoryGroup { page, on } => {
                                    shell.toggle_memory_group(page, on, cx);
                                }
                                SettingsTrainerTarget::MemoryFeature(id) => {
                                    shell.toggle_memory_feature(id, cx);
                                }
                                SettingsTrainerTarget::AutoMini => {
                                    shell.toggle_auto_mini_in_world(cx);
                                }
                                SettingsTrainerTarget::MiniQuickSave => {
                                    shell.toggle_mini_quick_save(cx);
                                }
                                SettingsTrainerTarget::MiniConfig => {
                                    shell.open_mini_cfg_modal(cx);
                                    shell.modal_return_focus =
                                        Some(shell.mini_cfg_row_focus.clone());
                                    window.focus(&shell.mini_cfg_row_focus, cx);
                                    cx.notify();
                                }
                                SettingsTrainerTarget::HudConfig => {
                                    shell.open_hud_cfg_modal(cx);
                                    shell.modal_return_focus =
                                        Some(shell.hud_cfg_row_focus.clone());
                                    window.focus(&shell.hud_cfg_row_focus, cx);
                                    cx.notify();
                                }
                            }
                            return;
                        }
                    }
                }
                let hotkeys_active = shell.settings_tab == SettingsTab::Hotkeys;
                let hotkeys_items = if hotkeys_active {
                    shell.hotkeys_settings_items()
                } else {
                    Vec::new()
                };
                let hotkeys_focused = if hotkeys_active {
                    hotkeys_items
                        .iter()
                        .position(|(_, handle)| handle.is_focused(window))
                } else {
                    None
                };
                if !modal_open
                    && hotkeys_active
                    && nav_focused
                    && ks.key.eq_ignore_ascii_case("tab")
                {
                    consume = true;
                    let target_index = if ks.modifiers.shift {
                        hotkeys_items.len().saturating_sub(1)
                    } else {
                        0
                    };
                    if let Some((target, focus)) = hotkeys_items.get(target_index) {
                        window.focus(focus, cx);
                        if let Some(anchor) = shell.hotkeys_scroll_anchor(*target) {
                            scroll_settings_anchor(anchor, window, cx);
                        }
                    }
                    cx.notify();
                    return;
                }
                if !modal_open && hotkeys_active {
                    if let Some(index) = hotkeys_focused {
                        let (target, _) = &hotkeys_items[index];
                        let key = ks.key.to_ascii_lowercase();
                        if key == "tab" {
                            consume = true;
                            if (index == 0 && ks.modifiers.shift)
                                || (index + 1 == hotkeys_items.len() && !ks.modifiers.shift)
                            {
                                window.focus(&shell.settings_nav_focus[2], cx);
                            } else {
                                let next = if ks.modifiers.shift {
                                    (index + hotkeys_items.len() - 1) % hotkeys_items.len()
                                } else {
                                    (index + 1) % hotkeys_items.len()
                                };
                                let (next_target, next_focus) = &hotkeys_items[next];
                                window.focus(next_focus, cx);
                                if let Some(anchor) = shell.hotkeys_scroll_anchor(*next_target) {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                            }
                            cx.notify();
                            return;
                        }
                        if *target != SettingsHotkeyTarget::Search
                            && !ks.modifiers.shift
                            && (key == "enter" || key == "space")
                        {
                            consume = true;
                            match *target {
                                SettingsHotkeyTarget::Master => shell.toggle_hotkey_master(cx),
                                SettingsHotkeyTarget::Preset(0) => {
                                    shell.apply_hotkey_numpad_preset(cx)
                                }
                                SettingsHotkeyTarget::Preset(1) => {
                                    shell.reset_hotkey_defaults(cx)
                                }
                                SettingsHotkeyTarget::Preset(2) => {
                                    shell.clear_hotkey_trainer_bindings(cx)
                                }
                                SettingsHotkeyTarget::BoundOnly => {
                                    shell.toggle_bound_only_filter(cx)
                                }
                                SettingsHotkeyTarget::Binding(action) => {
                                    shell.begin_hotkey_capture(action, cx);
                                }
                                SettingsHotkeyTarget::Clear(action) => {
                                    shell.clear_hotkey_binding(action, cx);
                                    if let Some(focus) = shell
                                        .settings_hotkey_action_focus
                                        .iter()
                                        .find(|focus| focus.action == action)
                                        .map(|focus| focus.binding.clone())
                                    {
                                        window.focus(&focus, cx);
                                    }
                                }
                                SettingsHotkeyTarget::Search => {}
                                SettingsHotkeyTarget::Preset(_) => {}
                            }
                            cx.notify();
                            return;
                        }
                    } else if ks.key.eq_ignore_ascii_case("tab")
                        && shell.hotkeys_settings_orphaned_focus(window)
                    {
                        consume = true;
                        let target_index = if ks.modifiers.shift {
                            hotkeys_items.len().saturating_sub(1)
                        } else {
                            0
                        };
                        if let Some((target, focus)) = hotkeys_items.get(target_index) {
                            window.focus(focus, cx);
                            if let Some(anchor) = shell.hotkeys_scroll_anchor(*target) {
                                scroll_settings_anchor(anchor, window, cx);
                            }
                        }
                        cx.notify();
                        return;
                    }
                }
                let saves_active = shell.settings_tab == SettingsTab::Saves;
                let saves_items = if saves_active {
                    shell.saves_settings_items()
                } else {
                    Vec::new()
                };
                let saves_focused = if saves_active {
                    saves_items
                        .iter()
                        .position(|(_, handle)| handle.is_focused(window))
                } else {
                    None
                };
                if !modal_open
                    && saves_active
                    && nav_focused
                    && ks.key.eq_ignore_ascii_case("tab")
                {
                    consume = true;
                    let target_index = if ks.modifiers.shift {
                        saves_items.len().saturating_sub(1)
                    } else {
                        0
                    };
                    if let Some((target, focus)) = saves_items.get(target_index) {
                        window.focus(focus, cx);
                        if let Some(anchor) = shell.saves_scroll_anchor(*target) {
                            scroll_settings_anchor(anchor, window, cx);
                        }
                    }
                    cx.notify();
                    return;
                }
                if !modal_open && saves_active {
                    if let Some(index) = saves_focused {
                        let target = saves_items[index].0;
                        let key = ks.key.to_ascii_lowercase();
                        if key == "tab" {
                            consume = true;
                            if (index == 0 && ks.modifiers.shift)
                                || (index + 1 == saves_items.len() && !ks.modifiers.shift)
                            {
                                window.focus(&shell.settings_nav_focus[3], cx);
                            } else {
                                let next = if ks.modifiers.shift {
                                    (index + saves_items.len() - 1) % saves_items.len()
                                } else {
                                    (index + 1) % saves_items.len()
                                };
                                let (next_target, next_focus) = &saves_items[next];
                                window.focus(next_focus, cx);
                                if let Some(anchor) = shell.saves_scroll_anchor(*next_target) {
                                    scroll_settings_anchor(anchor, window, cx);
                                }
                            }
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift {
                            match target {
                                SettingsSavesTarget::Keep(current) => {
                                    let option = match key.as_str() {
                                        "left" | "up" => Some(
                                            (current + KEEP_OPTIONS.len() - 1) % KEEP_OPTIONS.len(),
                                        ),
                                        "right" | "down" => {
                                            Some((current + 1) % KEEP_OPTIONS.len())
                                        }
                                        "home" => Some(0),
                                        "end" => Some(KEEP_OPTIONS.len() - 1),
                                        _ => None,
                                    };
                                    if let Some(option) = option {
                                        consume = true;
                                        shell.apply_max_keep(KEEP_OPTIONS[option], cx);
                                        window.focus(&shell.settings_keep_focus[option], cx);
                                        if let Some(anchor) = shell
                                            .saves_scroll_anchor(SettingsSavesTarget::Keep(option))
                                        {
                                            scroll_settings_anchor(anchor, window, cx);
                                        }
                                        cx.notify();
                                        return;
                                    }
                                }
                                SettingsSavesTarget::Interval(current) => {
                                    let option = match key.as_str() {
                                        "left" | "up" => Some(
                                            (current + INTERVAL_OPTIONS.len() - 1)
                                                % INTERVAL_OPTIONS.len(),
                                        ),
                                        "right" | "down" => {
                                            Some((current + 1) % INTERVAL_OPTIONS.len())
                                        }
                                        "home" => Some(0),
                                        "end" => Some(INTERVAL_OPTIONS.len() - 1),
                                        _ => None,
                                    };
                                    if let Some(option) = option {
                                        consume = true;
                                        shell.apply_auto_backup_settings(
                                            true,
                                            INTERVAL_OPTIONS[option],
                                            cx,
                                        );
                                        window.focus(&shell.settings_interval_focus[option], cx);
                                        if let Some(anchor) = shell.saves_scroll_anchor(
                                            SettingsSavesTarget::Interval(option),
                                        ) {
                                            scroll_settings_anchor(anchor, window, cx);
                                        }
                                        cx.notify();
                                        return;
                                    }
                                }
                                _ => {}
                            }
                            if key == "enter" || key == "space" {
                                consume = true;
                                match target {
                                    SettingsSavesTarget::VaultPick => {
                                        shell.pick_and_switch_vault_dir(cx);
                                    }
                                    SettingsSavesTarget::VaultOpen => {
                                        shell.open_current_vault_dir(cx);
                                    }
                                    SettingsSavesTarget::VaultReset => {
                                        shell.apply_vault_dir_switch(None, true, cx);
                                        window.focus(&shell.settings_vault_open_focus, cx);
                                    }
                                    SettingsSavesTarget::Keep(option) => {
                                        shell.apply_max_keep(KEEP_OPTIONS[option], cx);
                                        window.focus(&shell.settings_keep_focus[option], cx);
                                    }
                                    SettingsSavesTarget::PruneCancel => {
                                        shell.cancel_max_keep_prune(cx);
                                        let keep = shell.current_keep_focus_index();
                                        window.focus(&shell.settings_keep_focus[keep], cx);
                                    }
                                    SettingsSavesTarget::PruneOk => {
                                        shell.confirm_max_keep_prune(cx);
                                        let keep = shell.current_keep_focus_index();
                                        window.focus(&shell.settings_keep_focus[keep], cx);
                                    }
                                    SettingsSavesTarget::AutoBackup => {
                                        let (enabled, interval) = shell
                                            .saves
                                            .save_model
                                            .as_ref()
                                            .map(|m| {
                                                (
                                                    m.state.settings.auto_backup_enabled,
                                                    m.state.settings.interval_minutes,
                                                )
                                            })
                                            .unwrap_or((false, 10));
                                        shell.apply_auto_backup_settings(!enabled, interval, cx);
                                    }
                                    SettingsSavesTarget::Interval(option) => {
                                        shell.apply_auto_backup_settings(
                                            true,
                                            INTERVAL_OPTIONS[option],
                                            cx,
                                        );
                                        window.focus(&shell.settings_interval_focus[option], cx);
                                    }
                                    SettingsSavesTarget::OpenHotkeys => {
                                        shell.open_hotkeys_modal(cx);
                                    }
                                    SettingsSavesTarget::StatsRefresh => {
                                        shell.refresh_vault_stats(cx);
                                        if shell.saves.save_model.is_some() {
                                            window.focus(&shell.settings_cleanup_expired_focus, cx);
                                        } else {
                                            window.focus(&shell.settings_saves_hotkeys_focus, cx);
                                        }
                                    }
                                    SettingsSavesTarget::CleanupExpired => {
                                        shell.trigger_cleanup_expired(cx);
                                    }
                                }
                                cx.notify();
                                return;
                            }
                        }
                    } else if ks.key.eq_ignore_ascii_case("tab")
                        && shell.saves_settings_orphaned_focus(window)
                    {
                        consume = true;
                        let target_index = if ks.modifiers.shift {
                            saves_items.len().saturating_sub(1)
                        } else {
                            0
                        };
                        if let Some((target, focus)) = saves_items.get(target_index) {
                            window.focus(focus, cx);
                            if let Some(anchor) = shell.saves_scroll_anchor(*target) {
                                scroll_settings_anchor(anchor, window, cx);
                            }
                        }
                        cx.notify();
                        return;
                    }
                }
                if !modal_open && nav_focused {
                    let key = ks.key.to_ascii_lowercase();
                    let index = shell.settings_tab_index();
                    let target = match key.as_str() {
                        "tab" => Some(if ks.modifiers.shift {
                            (index + 3) % 4
                        } else {
                            (index + 1) % 4
                        }),
                        "left" | "up" if !ks.modifiers.shift => Some((index + 3) % 4),
                        "right" | "down" if !ks.modifiers.shift => Some((index + 1) % 4),
                        "home" if !ks.modifiers.shift => Some(0),
                        "end" if !ks.modifiers.shift => Some(3),
                        _ => None,
                    };
                    if let Some(next) = target {
                        consume = true;
                        shell.select_settings_tab_index(next, cx);
                        window.focus(&shell.settings_nav_focus[next], cx);
                        cx.notify();
                        return;
                    }
                }
            }
            // SaveVault toolbar keyboard: five view tabs + profile trigger +
            // recycle/import/backup controls form one focus cycle. Arrow keys
            // stay inside the view-tabs group; Tab/Shift+Tab traverse all
            // enabled toolbar controls and the profile menu uses a roving
            // highlighted action while focus remains on its trigger.
            if shell.active_module == ModuleId::SaveVault
                && !shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let base_modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || shell.saves.empty_bin.is_some()
                    || saves_blocking;
                let key = ks.key.to_ascii_lowercase();
                if shell.saves.profile_menu_open
                    && shell.save_profile_focus.is_focused(window)
                    && !base_modal_open
                {
                    let menu_len = shell.save_profile_menu_len();
                    if menu_len > 0 {
                        let current = shell.saves.profile_menu_index.min(menu_len - 1);
                        let target = match key.as_str() {
                            "up" if !ks.modifiers.shift => {
                                Some((current + menu_len - 1) % menu_len)
                            }
                            "down" if !ks.modifiers.shift => Some((current + 1) % menu_len),
                            "home" if !ks.modifiers.shift => Some(0),
                            "end" if !ks.modifiers.shift => Some(menu_len - 1),
                            _ => None,
                        };
                        if let Some(next) = target {
                            shell.saves.profile_menu_index = next;
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            shell.activate_save_profile_menu_index(current, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if key == "tab" {
                            shell.saves.profile_menu_open = false;
                            if let Some(next) =
                                shell.next_save_toolbar_focus(5, !ks.modifiers.shift)
                            {
                                shell.focus_save_toolbar_control(next, window, cx);
                            }
                            consume = true;
                            cx.notify();
                            return;
                        }
                    }
                }
                if !base_modal_open
                    && !shell.saves.profile_menu_open
                    && let Some(index) = shell.save_toolbar_focus_index(window)
                {
                    if key == "tab" {
                        if let Some(next) =
                            shell.next_save_toolbar_focus(index, !ks.modifiers.shift)
                        {
                            shell.focus_save_toolbar_control(next, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                    }
                    if index == 5
                        && !ks.modifiers.shift
                        && (key == "enter" || key == "space")
                    {
                        shell.saves.profile_menu_open = true;
                        shell.saves.profile_menu_index = shell
                            .saves
                            .save_model
                            .as_ref()
                            .and_then(|m| m.state.profiles.iter().position(|pr| pr.is_active))
                            .unwrap_or(0);
                        consume = true;
                        cx.notify();
                        return;
                    }
                }
                if let Some(index) = shell
                    .save_view_tabs_focus
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    && !base_modal_open
                    && !shell.saves.profile_menu_open
                {
                    let target = match key.as_str() {
                        "left" | "up" if !ks.modifiers.shift => Some((index + 4) % 5),
                        "right" | "down" if !ks.modifiers.shift => Some((index + 1) % 5),
                        "home" if !ks.modifiers.shift => Some(0),
                        "end" if !ks.modifiers.shift => Some(4),
                        _ => None,
                    };
                    if let Some(next) = target {
                        consume = true;
                        shell.select_save_view_tab_index(next, cx);
                        window.focus(&shell.save_view_tabs_focus[next], cx);
                        cx.notify();
                        return;
                    }
                }
            }
            // Item Spawner category rail + contextual toolbar: one continuous
            // focus order. Category Tab/Shift+Tab keeps the existing immediate
            // selection behavior; at the rail edges focus leaves into the
            // contextual toolbar. Grouped controls use arrows/Home/End and
            // Enter/Space, with panels entering the order only while open.
            if shell.active_module == ModuleId::ItemSpawner
                && !shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || saves_blocking;
                if !modal_open
                    && let Some(target) = shell.item_focused_target(window)
                {
                    let key = ks.key.to_ascii_lowercase();
                    if key == "tab" && matches!(target, ItemFocusTarget::Category(_)) {
                        let order = shell.item_focus_order();
                        let next_index = if ks.modifiers.shift {
                            if order.len() > 12 { order.len() - 1 } else { 11 }
                        } else if order.len() > 12 {
                            12
                        } else {
                            0
                        };
                        if let Some((next, _)) = order.get(next_index) {
                            let next = *next;
                            shell.focus_item_target(next, window, cx);
                        }
                        consume = true;
                        cx.notify();
                        return;
                    }
                    match target {
                        ItemFocusTarget::Category(index) => {
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((index + 11) % 12)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((index + 1) % 12)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(11),
                                "enter" | "space" if !ks.modifiers.shift => Some(index),
                                _ => None,
                            };
                            if let Some(next) = next {
                                consume = true;
                                shell.select_item_category_index(next, cx);
                                window.focus(&shell.item_category_focus[next], cx);
                                cx.notify();
                                return;
                            }
                        }
                        ItemFocusTarget::Upgrade(index) => {
                            let count = shell.item_upgrade_focus.len();
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((index + count - 1) % count)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((index + 1) % count)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(count - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                consume = true;
                                let target = ItemFocusTarget::Upgrade(next);
                                shell.activate_item_focus(target, window, cx);
                                shell.focus_item_target(target, window, cx);
                                cx.notify();
                                return;
                            }
                        }
                        ItemFocusTarget::Quantity(index) => {
                            let count = shell.item_quantity_focus.len();
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((index + count - 1) % count)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((index + 1) % count)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(count - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                consume = true;
                                let target = ItemFocusTarget::Quantity(next);
                                shell.activate_item_focus(target, window, cx);
                                shell.focus_item_target(target, window, cx);
                                cx.notify();
                                return;
                            }
                        }
                        ItemFocusTarget::Infusion(index) => {
                            let count = shell.item_infusion_focus.len();
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((index + count - 1) % count)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((index + 1) % count)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(count - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                consume = true;
                                let target = ItemFocusTarget::Infusion(next);
                                shell.activate_item_focus(target, window, cx);
                                shell.focus_item_target(target, window, cx);
                                cx.notify();
                                return;
                            }
                        }
                        ItemFocusTarget::WeaponChip(index) => {
                            let count = shell.item_weapon_chip_focus.len();
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((index + count - 1) % count)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((index + 1) % count)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(count - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                consume = true;
                                shell.focus_item_target(
                                    ItemFocusTarget::WeaponChip(next),
                                    window,
                                    cx,
                                );
                                cx.notify();
                                return;
                            }
                        }
                        ItemFocusTarget::WeaponTrigger
                        | ItemFocusTarget::WeaponClear
                        | ItemFocusTarget::InfusionTrigger => {}
                    }
                    if key == "tab" {
                        if let Some(next) = shell.next_item_focus(target, !ks.modifiers.shift) {
                            shell.focus_item_target(next, window, cx);
                        }
                        consume = true;
                        cx.notify();
                        return;
                    }
                    if !ks.modifiers.shift && (key == "enter" || key == "space") {
                        consume = true;
                        shell.activate_item_focus(target, window, cx);
                        cx.notify();
                        return;
                    }
                }
            }
            // Boss Respawn top toolbar: status group -> region toggle ->
            // region options (when open) -> refresh -> back to status.
            if shell.active_module == ModuleId::BossRespawn
                && !shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || saves_blocking;
                let key = ks.key.to_ascii_lowercase();
                let refresh_enabled = shell.snap.connected
                    && shell.snap.telemetry.in_world
                    && !shell.snap.boss_busy;
                let status_index = match shell.boss_view.status {
                    BossStatusFilter::All => 0,
                    BossStatusFilter::Defeated => 1,
                    BossStatusFilter::Alive => 2,
                };
                let region_index = match shell.boss_view.region {
                    Some(region) => BossRegion::ALL
                        .iter()
                        .position(|candidate| *candidate == region)
                        .map(|index| index + 1)
                        .unwrap_or(0),
                    None => 0,
                };
                if let Some(index) = shell
                    .boss_status_focus
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    && !modal_open
                {
                    let target = match key.as_str() {
                        "left" | "up" if !ks.modifiers.shift => Some((index + 2) % 3),
                        "right" | "down" if !ks.modifiers.shift => Some((index + 1) % 3),
                        "home" if !ks.modifiers.shift => Some(0),
                        "end" if !ks.modifiers.shift => Some(2),
                        "enter" | "space" if !ks.modifiers.shift => Some(index),
                        _ => None,
                    };
                    if let Some(next) = target {
                        consume = true;
                        shell.select_boss_status_index(next, cx);
                        window.focus(&shell.boss_status_focus[next], cx);
                        cx.notify();
                        return;
                    }
                    if key == "tab" {
                        consume = true;
                        if ks.modifiers.shift {
                            if refresh_enabled {
                                window.focus(&shell.boss_refresh_focus, cx);
                            } else if shell.boss_view.region_open {
                                window.focus(&shell.boss_region_focus[7], cx);
                            } else {
                                window.focus(&shell.boss_region_toggle_focus, cx);
                            }
                        } else {
                            window.focus(&shell.boss_region_toggle_focus, cx);
                        }
                        cx.notify();
                        return;
                    }
                }
                if shell.boss_region_toggle_focus.is_focused(window) && !modal_open {
                    if !ks.modifiers.shift && (key == "enter" || key == "space") {
                        consume = true;
                        let opening = !shell.boss_view.region_open;
                        shell.boss_view.region_open = opening;
                        if opening {
                            let target = shell.boss_region_focus[region_index].clone();
                            window.focus(&target, cx);
                        }
                        cx.notify();
                        return;
                    }
                    if key == "tab" {
                        consume = true;
                        if ks.modifiers.shift {
                            let target = shell.boss_status_focus[status_index].clone();
                            window.focus(&target, cx);
                        } else if shell.boss_view.region_open {
                            let target = shell.boss_region_focus[region_index].clone();
                            window.focus(&target, cx);
                        } else if refresh_enabled {
                            window.focus(&shell.boss_refresh_focus, cx);
                        } else {
                            let target = shell.boss_status_focus[status_index].clone();
                            window.focus(&target, cx);
                        }
                        cx.notify();
                        return;
                    }
                    if !ks.modifiers.shift
                        && matches!(key.as_str(), "right" | "down")
                        && shell.boss_view.region_open
                    {
                        consume = true;
                        let target = shell.boss_region_focus[region_index].clone();
                        window.focus(&target, cx);
                        cx.notify();
                        return;
                    }
                }
                if let Some(index) = shell
                    .boss_region_focus
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    && !modal_open
                {
                    if key == "escape" && shell.boss_view.region_open {
                        consume = true;
                        shell.boss_view.region_open = false;
                        window.focus(&shell.boss_region_toggle_focus, cx);
                        cx.notify();
                        return;
                    }
                    let target = match key.as_str() {
                        "left" | "up" if !ks.modifiers.shift => Some((index + 7) % 8),
                        "right" | "down" if !ks.modifiers.shift => Some((index + 1) % 8),
                        "home" if !ks.modifiers.shift => Some(0),
                        "end" if !ks.modifiers.shift => Some(7),
                        "enter" | "space" if !ks.modifiers.shift => Some(index),
                        _ => None,
                    };
                    if let Some(next) = target {
                        consume = true;
                        shell.select_boss_region_index(next, cx);
                        window.focus(&shell.boss_region_focus[next], cx);
                        cx.notify();
                        return;
                    }
                    if key == "tab" {
                        consume = true;
                        if ks.modifiers.shift {
                            window.focus(&shell.boss_region_toggle_focus, cx);
                        } else if refresh_enabled {
                            window.focus(&shell.boss_refresh_focus, cx);
                        } else {
                            let target = shell.boss_status_focus[status_index].clone();
                            window.focus(&target, cx);
                        }
                        cx.notify();
                        return;
                    }
                }
                if shell.boss_refresh_focus.is_focused(window) && !modal_open {
                    if key == "tab" {
                        consume = true;
                        if ks.modifiers.shift {
                            let target = shell.boss_region_focus[region_index].clone();
                            if shell.boss_view.region_open {
                                window.focus(&target, cx);
                            } else {
                                window.focus(&shell.boss_region_toggle_focus, cx);
                            }
                        } else {
                            let target = shell.boss_status_focus[status_index].clone();
                            window.focus(&target, cx);
                        }
                        cx.notify();
                        return;
                    }
                    if !ks.modifiers.shift
                        && (key == "enter" || key == "space")
                    {
                        // Let action_btn_focus run its own Enter/Space handler.
                        return;
                    }
                }
            }
            // Trainer global top-bar actions: once the filter toggle has focus,
            // Tab/Shift+Tab cycles to the enabled "还原全部" action and back.
            if shell.active_module == ModuleId::Trainer
                && !shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || saves_blocking;
                let focused_index = shell
                    .trainer_actions_focus
                    .iter()
                    .position(|handle| handle.is_focused(window));
                if let Some(index) = focused_index
                    && !modal_open
                {
                    let key = ks.key.to_ascii_lowercase();
                    if key == "tab" {
                        let next = if index == 0 && count_active_mods(&shell.snap) > 0 {
                            1
                        } else {
                            0
                        };
                        consume = true;
                        window.focus(&shell.trainer_actions_focus[next], cx);
                        cx.notify();
                        return;
                    }
                    if index == 0
                        && !ks.modifiers.shift
                        && (key == "enter" || key == "space")
                    {
                        consume = true;
                        shell.trainer_view.active_only = !shell.trainer_view.active_only;
                        shell.trainer_view.active_collapsed.clear();
                        cx.notify();
                        return;
                    }
                }
            }
            // Trainer card controls: segmented value groups and pickup chips
            // share one focus order across the visible, expanded cards.
            // Tab/Shift+Tab moves between stops; arrows select inside a
            // segmented group (chips only move focus until Enter/Space).
            if shell.active_module == ModuleId::Trainer
                && !shell.show_settings_modal
                && !shell.mini_mode
                && !ks.modifiers.control
                && !ks.modifiers.alt
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || shell.desktop.show_close_confirm_modal
                    || saves_blocking;
                if !modal_open {
                    let key = ks.key.to_ascii_lowercase();
                    if key == "tab"
                        && let Some(target) = shell.trainer_focused_target(window)
                    {
                        if let Some(next) = shell.next_trainer_focus(target, !ks.modifiers.shift) {
                            shell.focus_trainer_target(next, window, cx);
                        }
                        consume = true;
                        cx.notify();
                        return;
                    }
                    if key == "tab" && shell.trainer_focus_orphaned(window) {
                        let order = shell.trainer_focus_order();
                        let next = if ks.modifiers.shift {
                            order.last()
                        } else {
                            order.first()
                        };
                        if let Some((_, handle)) = next {
                            window.focus(handle, cx);
                        }
                        consume = true;
                        cx.notify();
                        return;
                    }
                    if let Some(target) = shell.trainer_focused_target(window)
                        && !ks.modifiers.shift
                        && matches!(
                            key.as_str(),
                            "left" | "up" | "right" | "down" | "home" | "end"
                        )
                    {
                        let next = match key.as_str() {
                            "left" | "up" => shell.step_trainer_focus(target, false),
                            "right" | "down" => shell.step_trainer_focus(target, true),
                            "home" => shell.edge_trainer_focus(target, false),
                            "end" => shell.edge_trainer_focus(target, true),
                            _ => None,
                        };
                        if let Some(next) = next {
                            if !matches!(next, TrainerFocusTarget::PickupMask(_)) {
                                shell.activate_trainer_focus(next, cx);
                            }
                            shell.focus_trainer_target(next, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                    }
                    if let Some(target) = shell.trainer_focused_target(window)
                        && !ks.modifiers.shift
                        && (key == "enter" || key == "space")
                    {
                        consume = true;
                        shell.activate_trainer_focus(target, cx);
                        cx.notify();
                        return;
                    }
                }
            }
            // Multi-control config dialogs: launch mode, mini-window options and
            // parry-display settings each expose an explicit content order ending
            // at their safe primary action. Tab cycles through the whole dialog;
            // Enter/Space activates the focused row or chip without closing the
            // dialog; Done is the only action that dismisses it.
            if !ks.modifiers.control && !ks.modifiers.alt {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let key = ks.key.to_ascii_lowercase();
                if !saves_blocking && shell.show_launch_modal {
                    let order = shell.launch_modal_focus_order();
                    if let Some((index, (target, _))) = order
                        .iter()
                        .enumerate()
                        .find(|(_, (_, handle))| handle.is_focused(window))
                    {
                        if key == "tab" {
                            let next = if ks.modifiers.shift {
                                (index + order.len() - 1) % order.len()
                            } else {
                                (index + 1) % order.len()
                            };
                            shell.focus_launch_modal_target(order[next].0, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            consume = true;
                            match *target {
                                LaunchModalTarget::Mode(index) => {
                                    if let Some(mode) = LaunchMode::ALL.get(index).copied() {
                                        shell.select_launch_mode(mode, cx);
                                    }
                                }
                                LaunchModalTarget::Pick => shell.pick_custom_launcher(cx),
                                LaunchModalTarget::Done => {
                                    shell.show_launch_modal = false;
                                    cx.notify();
                                }
                            }
                            cx.notify();
                            return;
                        }
                    }
                }
                if !saves_blocking && shell.show_mini_cfg_modal {
                    let order = shell.mini_config_focus_order();
                    if let Some((index, (target, _))) = order
                        .iter()
                        .enumerate()
                        .find(|(_, (_, handle))| handle.is_focused(window))
                    {
                        if key == "tab" {
                            let next = if ks.modifiers.shift {
                                (index + order.len() - 1) % order.len()
                            } else {
                                (index + 1) % order.len()
                            };
                            shell.focus_mini_config_target(order[next].0, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            consume = true;
                            match *target {
                                MiniConfigTarget::Preset(index) => {
                                    shell.apply_mini_preset(index, cx)
                                }
                                MiniConfigTarget::Item(index) => {
                                    if let Some(raw_id) = shell.mini_candidate_raw_id(index) {
                                        shell.toggle_mini_feature(raw_id, cx);
                                    }
                                }
                                MiniConfigTarget::Bar(index) => shell.toggle_mini_bar(index, cx),
                                MiniConfigTarget::Done => {
                                    shell.show_mini_cfg_modal = false;
                                    cx.notify();
                                }
                            }
                            cx.notify();
                            return;
                        }
                    }
                }
                if !saves_blocking && shell.show_parry_cfg_modal {
                    let order = shell.parry_modal_focus_order();
                    if let Some((index, (target, _))) = order
                        .iter()
                        .enumerate()
                        .find(|(_, (_, handle))| handle.is_focused(window))
                    {
                        if key == "tab" {
                            let next = if ks.modifiers.shift {
                                (index + order.len() - 1) % order.len()
                            } else {
                                (index + 1) % order.len()
                            };
                            shell.focus_parry_modal_target(order[next].0, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            consume = true;
                            match *target {
                                ParryModalTarget::Mode(index) => {
                                    let value = if index == 0 {
                                        flags::PRACTICE
                                    } else {
                                        flags::ANALYSIS
                                    };
                                    shell.set_parry_preset(value, cx);
                                }
                                ParryModalTarget::Bit(index) => {
                                    if let Some(bit) = AppShell::parry_bit_flag(index) {
                                        shell.toggle_parry_display_bit(bit, cx);
                                    }
                                }
                                ParryModalTarget::Records => shell.open_parry_records(),
                                ParryModalTarget::Done => {
                                    shell.show_parry_cfg_modal = false;
                                    cx.notify();
                                }
                            }
                            cx.notify();
                            return;
                        }
                    }
                }
                if !saves_blocking && shell.show_hud_cfg_modal {
                    let order = shell.hud_modal_focus_order();
                    if let Some((index, (target, _))) = order
                        .iter()
                        .enumerate()
                        .find(|(_, (_, handle))| handle.is_focused(window))
                    {
                        if key == "tab" {
                            let next = if ks.modifiers.shift {
                                (index + order.len() - 1) % order.len()
                            } else {
                                (index + 1) % order.len()
                            };
                            shell.focus_hud_modal_target(order[next].0, window, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        let group = match *target {
                            HudModalTarget::Tab(index) => Some((index, 2, 0)),
                            HudModalTarget::Opacity(index) => Some((index, 6, 1)),
                            HudModalTarget::Scale(index) => Some((index, 5, 2)),
                            _ => None,
                        };
                        if let Some((group_index, group_len, group_kind)) = group {
                            let next = match key.as_str() {
                                "left" | "up" if !ks.modifiers.shift => {
                                    Some((group_index + group_len - 1) % group_len)
                                }
                                "right" | "down" if !ks.modifiers.shift => {
                                    Some((group_index + 1) % group_len)
                                }
                                "home" if !ks.modifiers.shift => Some(0),
                                "end" if !ks.modifiers.shift => Some(group_len - 1),
                                _ => None,
                            };
                            if let Some(next) = next {
                                let next_target = match group_kind {
                                    0 => HudModalTarget::Tab(next),
                                    1 => HudModalTarget::Opacity(next),
                                    _ => HudModalTarget::Scale(next),
                                };
                                consume = true;
                                shell.activate_hud_modal_target(next_target, window, cx);
                                shell.focus_hud_modal_target(next_target, window, cx);
                                cx.notify();
                                return;
                            }
                        }
                        if matches!(target, HudModalTarget::Input(_))
                            && (key == "enter" || key == "space")
                        {
                            // Numeric inputs keep native editing and commit on Enter.
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            consume = true;
                            shell.activate_hud_modal_target(*target, window, cx);
                            cx.notify();
                            return;
                        }
                    }
                }
            }
            // Generic modal focus containment: Tab/Shift+Tab never leaks to the page
            // behind an overlay. Two-button dialogs cycle between the safe primary
            // action and the explicit confirm action; single-button dialogs keep
            // focus on their primary action.
            if !ks.modifiers.control
                && !ks.modifiers.alt
                && ks.key.eq_ignore_ascii_case("tab")
            {
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || saves_blocking;
                if modal_open {
                    consume = true;
                    let saves_two_button = shell.saves.empty_bin.is_some()
                        || (shell.active_module == ModuleId::SaveVault
                            && shell.saves.save_model.as_ref().is_some_and(|m| {
                                m.state.purge_confirm.is_some()
                                    || m.state.export_confirm.is_some()
                            }));
                    let two_button = shell.pending_night_boss.is_some() || saves_two_button;
                    if two_button {
                        if shell.modal_primary_focus.is_focused(window) {
                            window.focus(&shell.modal_confirm_focus, cx);
                        } else if shell.modal_confirm_focus.is_focused(window) {
                            window.focus(&shell.modal_primary_focus, cx);
                        } else {
                            window.focus(&shell.modal_primary_focus, cx);
                        }
                    } else {
                        window.focus(&shell.modal_primary_focus, cx);
                    }
                    cx.notify();
                    return;
                }
            }
            // Generic modal keyboard rules: Tab never leaks to the page behind an overlay,
            // Enter confirms the safe action for config/info dialogs and cancels destructive
            // confirmations. Close-confirm is handled above with its own safe primary action.
            let plain_modal_key =
                !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.shift;
            if plain_modal_key {
                let key = ks.key.to_ascii_lowercase();
                let saves_blocking = shell
                    .saves
                    .save_model
                    .as_ref()
                    .is_some_and(|m| m.state.has_blocking_overlay());
                let modal_open = shell.show_launch_modal
                    || shell.show_mini_cfg_modal
                    || shell.show_hud_cfg_modal
                    || shell.show_parry_cfg_modal
                    || shell.pending_night_boss.is_some()
                    || saves_blocking;
                if modal_open {
                    if key == "enter" {
                        if shell.modal_primary_focus.is_focused(window)
                            || shell.modal_confirm_focus.is_focused(window)
                        {
                            return;
                        }
                        if shell.show_hud_cfg_modal {
                            let typing = shell.hud_layout_inputs.iter().any(|inp| {
                                inp.read(cx).focus_handle(cx).is_focused(window)
                            });
                            if !typing {
                                if shell.hud_drag_mode {
                                    shell.set_hud_drag_mode(false, cx);
                                }
                                shell.show_hud_cfg_modal = false;
                                consume = true;
                                cx.notify();
                                return;
                            }
                        } else if shell.show_launch_modal
                            || shell.show_mini_cfg_modal
                            || shell.show_parry_cfg_modal
                        {
                            shell.show_launch_modal = false;
                            shell.show_mini_cfg_modal = false;
                            shell.show_parry_cfg_modal = false;
                            consume = true;
                            cx.notify();
                            return;
                        } else if shell.pending_night_boss.is_some() {
                            // Enter is the safe default here: cancel rather than force night.
                            shell.pending_night_boss = None;
                            consume = true;
                            cx.notify();
                            return;
                        } else if let Some(m) = shell.saves.save_model.as_mut() {
                            if m.state.purge_confirm.is_some() {
                                m.cancel_purge_confirm();
                            } else if m.state.export_confirm.is_some() {
                                m.cancel_export_confirm();
                            } else if m.state.journal.is_some() {
                                m.close_journal();
                            } else if m.state.lightbox.is_some() {
                                m.close_lightbox();
                            }
                            consume = true;
                            cx.notify();
                            return;
                        }
                    }
                }
            }
            // 2. Ctrl+F focuses search bar.
            if is_search_shortcut(ks) {
                consume = true;
                if !shell.mini_mode && !shell.show_settings_modal && !shell.show_launch_modal
                    && !shell.show_mini_cfg_modal && !shell.show_hud_cfg_modal
                    && !shell.show_parry_cfg_modal && shell.pending_night_boss.is_none()
                    && !shell.desktop.show_close_confirm_modal
                    && !shell.saves.save_model.as_ref().is_some_and(|m| m.state.has_blocking_overlay())
                {
                    shell
                        .search_input
                        .update(cx, |input, cx| input.focus(window, cx));
                }
                return;
            }

            // 2b. Mini opacity popover: Tab/arrows move between the seven
            // options; Enter/Space commits and returns focus to the trigger.
            if !ks.modifiers.control && !ks.modifiers.alt && shell.mini_mode {
                let key = ks.key.to_ascii_lowercase();
                if shell.mini_opacity_menu_open {
                    if let Some(index) = shell
                        .mini_opacity_option_focus
                        .iter()
                        .position(|handle| handle.is_focused(window))
                    {
                        if let Some(next) =
                            mini_opacity_next_index(index, &key, ks.modifiers.shift)
                        {
                            let focus = shell.mini_opacity_option_focus[next].clone();
                            window.focus(&focus, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                        if !ks.modifiers.shift && (key == "enter" || key == "space") {
                            let pct = MINI_OPACITY_OPTIONS[index];
                            shell.select_mini_opacity(pct, cx);
                            let focus = shell.mini_opacity_trigger_focus.clone();
                            window.focus(&focus, cx);
                            consume = true;
                            cx.notify();
                            return;
                        }
                    } else if key == "tab" {
                        let index = mini_opacity_option_index(shell.mini_opacity);
                        let next = mini_opacity_next_index(index, &key, ks.modifiers.shift)
                            .unwrap_or(index);
                        let focus = shell.mini_opacity_option_focus[next].clone();
                        window.focus(&focus, cx);
                        consume = true;
                        cx.notify();
                        return;
                    }
                } else if shell.mini_opacity_trigger_focus.is_focused(window)
                    && !ks.modifiers.shift
                    && (key == "enter" || key == "space")
                {
                    shell.mini_opacity_menu_open = true;
                    let index = mini_opacity_option_index(shell.mini_opacity);
                    let focus = shell.mini_opacity_option_focus[index].clone();
                    window.focus(&focus, cx);
                    consume = true;
                    cx.notify();
                    return;
                }
            }

            // 3. Escape dismisses strictly topmost active surface.
            if ks.key == "escape" {
                let is_saves = shell.active_module == ModuleId::SaveVault;
                if is_saves && let Some(m) = shell.saves.save_model.as_mut() {
                    if m.state.purge_confirm.is_some() {
                        m.cancel_purge_confirm();
                        cx.notify();
                        return;
                    }
                    if m.state.export_confirm.is_some() {
                        m.cancel_export_confirm();
                        cx.notify();
                        return;
                    }
                    if m.state.journal.is_some() {
                        m.close_journal();
                        cx.notify();
                        return;
                    }
                    if m.state.lightbox.is_some() {
                        m.close_lightbox();
                        cx.notify();
                        return;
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
                    consume = true;
                    cx.notify();
                    return;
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
                return;
            }

            // 4. SaveVault list keyboard navigation (Up/Down/Home/End).
            if !shell.mini_mode
                && shell.active_module == ModuleId::SaveVault
                && !ks.modifiers.control
                && !ks.modifiers.alt
                && !ks.modifiers.shift
                && !shell.show_settings_modal
                && !shell.show_launch_modal
                && !shell.show_mini_cfg_modal
                && !shell.show_hud_cfg_modal
                && !shell.show_parry_cfg_modal
                && !shell.desktop.show_close_confirm_modal
                && shell.pending_night_boss.is_none()
                && !shell.saves.profile_menu_open
                && !shell
                    .search_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
                && !shell
                    .saves
                    .note_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
                && let Some(m) = shell.saves.save_model.as_mut()
                && !m.state.has_blocking_overlay()
                && m.state.note_editing.is_none()
            {
                let moved = match ks.key.as_str() {
                    "up" => m.select_adjacent(-1),
                    "down" => m.select_adjacent(1),
                    "home" => m.select_adjacent(-(m.state.output.page_info.total as isize)),
                    "end" => m.select_adjacent(m.state.output.page_info.total as isize),
                    _ => false,
                };
                if moved {
                    consume = true;
                    shell.ensure_selected_thumb_loaded(cx);
                    cx.notify();
                }
            }
        });
        if consume {
            cx.stop_propagation();
        }
    })
}

fn scroll_settings_anchor(anchor: ScrollAnchor, window: &mut Window, cx: &mut App) {
    anchor.scroll_to(window, cx);
    // ScrollAnchor writes the offset after the next frame; request one more
    // frame so the new offset is painted.
    window.on_next_frame(|_, cx| cx.refresh_windows());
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
        assert_eq!(classify_capture_keystroke(&win), KeystrokeCapture::Binding("Win+F5".into()));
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
        assert_eq!(
            search_escape_action(true, false),
            SearchEscapeAction::Clear
        );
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
}
