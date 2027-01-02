use super::*;

pub(super) fn handle(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    // The inline keep-limit confirmation belongs to the Saves form.
    let prune_prompt = shell.saves.pending_max_keep_prune.is_some()
        && shell.saves.save_model.as_ref().is_some_and(|m| {
            m.state
                .settings_modal
                .as_ref()
                .is_some_and(|modal| modal.confirm_prune.is_some())
        });
    if shell.desktop.show_close_confirm_modal
        || shell.config_open()
        || (saves_blocking(shell) && !prune_prompt)
    {
        return Continue(());
    }
    let nav_focused = shell
        .settings_nav_focus
        .iter()
        .any(|handle| handle.is_focused(window));
    match shell.settings_tab {
        SettingsTab::General => general(shell, ks, window, cx, nav_focused),
        SettingsTab::Trainer => trainer(shell, ks, window, cx, nav_focused),
        SettingsTab::Hotkeys => hotkeys(shell, ks, window, cx, nav_focused),
        SettingsTab::Saves => saves(shell, ks, window, cx, nav_focused),
    }?;
    if nav_focused {
        let key = ks.key.to_ascii_lowercase();
        let index = shell.settings_tab_index();
        let len = shell.settings_nav_focus.len();
        let target = if key == "tab" {
            Some(cycle(index, len, ks.modifiers.shift))
        } else {
            group_index(&key, ks.modifiers.shift, index, len)
        };
        if let Some(next) = target {
            shell.select_settings_tab_index(next, cx);
            window.focus(&shell.settings_nav_focus[next], cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

fn general(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    nav_focused: bool,
) -> KeyFlow {
    let general_order = shell.general_settings_focus_order();
    let general_focused = general_order
        .iter()
        .position(|handle| handle.is_focused(window));
    if nav_focused && ks.key.eq_ignore_ascii_case("tab") {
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
        return Break(Consume);
    }
    if let Some(index) = general_focused {
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" {
            if (index == 0 && ks.modifiers.shift)
                || (index + 1 == general_order.len() && !ks.modifiers.shift)
            {
                window.focus(&shell.settings_nav_focus[0], cx);
            } else {
                let next = cycle(index, general_order.len(), ks.modifiers.shift);
                window.focus(&general_order[next], cx);
                if let Some(anchor) = shell.settings_scroll_anchor(false, next) {
                    scroll_settings_anchor(anchor, window, cx);
                }
            }
            cx.notify();
            return Break(Consume);
        }
        if index <= 1 && !ks.modifiers.shift {
            let activate = match key.as_str() {
                "left" | "up" | "home" => Some(0),
                "right" | "down" | "end" => Some(1),
                "enter" | "space" => Some(index),
                _ => None,
            };
            if let Some(option) = activate {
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
                return Break(Consume);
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
                shell.select_close_behavior(CloseBehavior::ALL[option], cx);
                window.focus(&general_order[6 + option], cx);
                if let Some(anchor) = shell.settings_scroll_anchor(false, 6 + option) {
                    scroll_settings_anchor(anchor, window, cx);
                }
                cx.notify();
                return Break(Consume);
            }
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            match index {
                2 => {
                    shell.open_launch_modal(cx);
                    shell.modal_return_focus = Some(shell.launch_row_focus.clone());
                    window.focus(&shell.launch_row_focus, cx);
                    cx.notify();
                    return Break(Consume);
                }
                3 => {
                    shell.toggle_settings_module(ModuleId::ItemSpawner, cx);
                    return Break(Consume);
                }
                4 => {
                    shell.toggle_settings_module(ModuleId::BossRespawn, cx);
                    return Break(Consume);
                }
                5 => {
                    shell.toggle_autostart(cx);
                    return Break(Consume);
                }
                _ => {}
            }
        }
    }
    Continue(())
}

fn trainer(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    nav_focused: bool,
) -> KeyFlow {
    let trainer_order = shell.trainer_settings_focus_order();
    let trainer_focused = trainer_order
        .iter()
        .position(|handle| handle.is_focused(window));
    if nav_focused && ks.key.eq_ignore_ascii_case("tab") {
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
        return Break(Consume);
    }
    if let Some(index) = trainer_focused {
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" {
            if (index == 0 && ks.modifiers.shift)
                || (index + 1 == trainer_order.len() && !ks.modifiers.shift)
            {
                window.focus(&shell.settings_nav_focus[1], cx);
            } else {
                let next = cycle(index, trainer_order.len(), ks.modifiers.shift);
                window.focus(&trainer_order[next], cx);
                if let Some(anchor) = shell.settings_scroll_anchor(true, next) {
                    scroll_settings_anchor(anchor, window, cx);
                }
            }
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            let Some(target) = shell.trainer_settings_target_at(index) else {
                cx.notify();
                return Break(Propagate);
            };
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
                    shell.modal_return_focus = Some(shell.mini_cfg_row_focus.clone());
                    window.focus(&shell.mini_cfg_row_focus, cx);
                    cx.notify();
                }
                SettingsTrainerTarget::HudConfig => {
                    shell.open_hud_cfg_modal(cx);
                    shell.modal_return_focus = Some(shell.hud_cfg_row_focus.clone());
                    window.focus(&shell.hud_cfg_row_focus, cx);
                    cx.notify();
                }
            }
            return Break(Consume);
        }
    }
    Continue(())
}

fn hotkeys(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    nav_focused: bool,
) -> KeyFlow {
    let hotkeys_items = shell.hotkeys_settings_items();
    let hotkeys_focused = hotkeys_items
        .iter()
        .position(|(_, handle)| handle.is_focused(window));
    if nav_focused && ks.key.eq_ignore_ascii_case("tab") {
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
        return Break(Consume);
    }
    if let Some(index) = hotkeys_focused {
        let (target, _) = &hotkeys_items[index];
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" {
            if (index == 0 && ks.modifiers.shift)
                || (index + 1 == hotkeys_items.len() && !ks.modifiers.shift)
            {
                window.focus(&shell.settings_nav_focus[2], cx);
            } else {
                let next = cycle(index, hotkeys_items.len(), ks.modifiers.shift);
                let (next_target, next_focus) = &hotkeys_items[next];
                window.focus(next_focus, cx);
                if let Some(anchor) = shell.hotkeys_scroll_anchor(*next_target) {
                    scroll_settings_anchor(anchor, window, cx);
                }
            }
            cx.notify();
            return Break(Consume);
        }
        if *target != SettingsHotkeyTarget::Search
            && !ks.modifiers.shift
            && (key == "enter" || key == "space")
        {
            match *target {
                SettingsHotkeyTarget::Master => shell.toggle_hotkey_master(cx),
                SettingsHotkeyTarget::Preset(0) => shell.apply_hotkey_numpad_preset(cx),
                SettingsHotkeyTarget::Preset(1) => shell.reset_hotkey_defaults(cx),
                SettingsHotkeyTarget::Preset(2) => shell.clear_hotkey_trainer_bindings(cx),
                SettingsHotkeyTarget::BoundOnly => shell.toggle_bound_only_filter(cx),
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
            return Break(Consume);
        }
    } else if ks.key.eq_ignore_ascii_case("tab") && shell.hotkeys_settings_orphaned_focus(window) {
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
        return Break(Consume);
    }
    Continue(())
}

fn saves(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    nav_focused: bool,
) -> KeyFlow {
    let saves_items = shell.saves_settings_items();
    let saves_focused = saves_items
        .iter()
        .position(|(_, handle)| handle.is_focused(window));
    if nav_focused && ks.key.eq_ignore_ascii_case("tab") {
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
        return Break(Consume);
    }
    if let Some(index) = saves_focused {
        let target = saves_items[index].0;
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" {
            if (index == 0 && ks.modifiers.shift)
                || (index + 1 == saves_items.len() && !ks.modifiers.shift)
            {
                window.focus(&shell.settings_nav_focus[3], cx);
            } else {
                let next = cycle(index, saves_items.len(), ks.modifiers.shift);
                let (next_target, next_focus) = &saves_items[next];
                window.focus(next_focus, cx);
                if let Some(anchor) = shell.saves_scroll_anchor(*next_target) {
                    scroll_settings_anchor(anchor, window, cx);
                }
            }
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift {
            match target {
                SettingsSavesTarget::Keep(current) => {
                    let option = group_index(&key, ks.modifiers.shift, current, KEEP_OPTIONS.len());
                    if let Some(option) = option {
                        shell.apply_max_keep(KEEP_OPTIONS[option], cx);
                        window.focus(&shell.settings_keep_focus[option], cx);
                        if let Some(anchor) =
                            shell.saves_scroll_anchor(SettingsSavesTarget::Keep(option))
                        {
                            scroll_settings_anchor(anchor, window, cx);
                        }
                        cx.notify();
                        return Break(Consume);
                    }
                }
                SettingsSavesTarget::Interval(current) => {
                    let option =
                        group_index(&key, ks.modifiers.shift, current, INTERVAL_OPTIONS.len());
                    if let Some(option) = option {
                        shell.apply_auto_backup_settings(true, INTERVAL_OPTIONS[option], cx);
                        window.focus(&shell.settings_interval_focus[option], cx);
                        if let Some(anchor) =
                            shell.saves_scroll_anchor(SettingsSavesTarget::Interval(option))
                        {
                            scroll_settings_anchor(anchor, window, cx);
                        }
                        cx.notify();
                        return Break(Consume);
                    }
                }
                _ => {}
            }
            if key == "enter" || key == "space" {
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
                        shell.apply_auto_backup_settings(true, INTERVAL_OPTIONS[option], cx);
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
                return Break(Consume);
            }
        }
    } else if ks.key.eq_ignore_ascii_case("tab") && shell.saves_settings_orphaned_focus(window) {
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
        return Break(Consume);
    }
    Continue(())
}
fn scroll_settings_anchor(anchor: ScrollAnchor, window: &mut Window, cx: &mut App) {
    anchor.scroll_to(window, cx);
    // ScrollAnchor writes the offset after the next frame; request one more
    // frame so the new offset is painted.
    window.on_next_frame(|_, cx| cx.refresh_windows());
}
