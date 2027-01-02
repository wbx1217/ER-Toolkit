use super::*;

pub(super) fn save_toolbar(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    let key = ks.key.to_ascii_lowercase();
    if shell.saves.profile_menu_open && shell.save_profile_focus.is_focused(window) {
        let menu_len = shell.save_profile_menu_len();
        if menu_len > 0 {
            let current = shell.saves.profile_menu_index.min(menu_len - 1);
            let target = match key.as_str() {
                "up" if !ks.modifiers.shift => Some((current + menu_len - 1) % menu_len),
                "down" if !ks.modifiers.shift => Some((current + 1) % menu_len),
                "home" if !ks.modifiers.shift => Some(0),
                "end" if !ks.modifiers.shift => Some(menu_len - 1),
                _ => None,
            };
            if let Some(next) = target {
                shell.saves.profile_menu_index = next;
                cx.notify();
                return Break(Consume);
            }
            if !ks.modifiers.shift && (key == "enter" || key == "space") {
                shell.activate_save_profile_menu_index(current, cx);
                cx.notify();
                return Break(Consume);
            }
            if key == "tab" {
                shell.saves.profile_menu_open = false;
                if let Some(next) = shell.next_save_toolbar_focus(5, !ks.modifiers.shift) {
                    shell.focus_save_toolbar_control(next, window, cx);
                }
                cx.notify();
                return Break(Consume);
            }
        }
    }
    if !shell.saves.profile_menu_open
        && let Some(index) = shell.save_toolbar_focus_index(window)
    {
        if key == "tab"
            && let Some(next) = shell.next_save_toolbar_focus(index, !ks.modifiers.shift)
        {
            shell.focus_save_toolbar_control(next, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if index == 5 && !ks.modifiers.shift && (key == "enter" || key == "space") {
            shell.saves.profile_menu_open = true;
            shell.saves.profile_menu_index = shell
                .saves
                .save_model
                .as_ref()
                .and_then(|m| m.state.profiles.iter().position(|pr| pr.is_active))
                .unwrap_or(0);
            cx.notify();
            return Break(Consume);
        }
    }
    if let Some(index) = shell
        .save_view_tabs_focus
        .iter()
        .position(|handle| handle.is_focused(window))
        && !shell.saves.profile_menu_open
    {
        let target = group_index(
            &key,
            ks.modifiers.shift,
            index,
            shell.save_view_tabs_focus.len(),
        );
        if let Some(next) = target {
            shell.select_save_view_tab_index(next, cx);
            window.focus(&shell.save_view_tabs_focus[next], cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

pub(super) fn items(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    if let Some(target) = shell.item_focused_target(window) {
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" && matches!(target, ItemFocusTarget::Category(_)) {
            let order = shell.item_focus_order();
            let categories = shell.item_category_focus.len();
            let next_index = if ks.modifiers.shift {
                order.len().max(categories) - 1
            } else if order.len() > categories {
                categories
            } else {
                0
            };
            if let Some((next, _)) = order.get(next_index) {
                let next = *next;
                shell.focus_item_target(next, window, cx);
            }
            cx.notify();
            return Break(Consume);
        }
        match target {
            ItemFocusTarget::Category(index) => {
                let next = select_index(
                    &key,
                    ks.modifiers.shift,
                    index,
                    shell.item_category_focus.len(),
                );
                if let Some(next) = next {
                    shell.select_item_category_index(next, cx);
                    window.focus(&shell.item_category_focus[next], cx);
                    cx.notify();
                    return Break(Consume);
                }
            }
            ItemFocusTarget::Upgrade(index) => {
                let count = shell.item_upgrade_focus.len();
                let next = group_index(&key, ks.modifiers.shift, index, count);
                if let Some(next) = next {
                    let target = ItemFocusTarget::Upgrade(next);
                    shell.activate_item_focus(target, window, cx);
                    shell.focus_item_target(target, window, cx);
                    cx.notify();
                    return Break(Consume);
                }
            }
            ItemFocusTarget::Quantity(index) => {
                let count = shell.item_quantity_focus.len();
                let next = group_index(&key, ks.modifiers.shift, index, count);
                if let Some(next) = next {
                    let target = ItemFocusTarget::Quantity(next);
                    shell.activate_item_focus(target, window, cx);
                    shell.focus_item_target(target, window, cx);
                    cx.notify();
                    return Break(Consume);
                }
            }
            ItemFocusTarget::Infusion(index) => {
                let count = shell.item_infusion_focus.len();
                let next = group_index(&key, ks.modifiers.shift, index, count);
                if let Some(next) = next {
                    let target = ItemFocusTarget::Infusion(next);
                    shell.activate_item_focus(target, window, cx);
                    shell.focus_item_target(target, window, cx);
                    cx.notify();
                    return Break(Consume);
                }
            }
            ItemFocusTarget::WeaponChip(index) => {
                let count = shell.item_weapon_chip_focus.len();
                let next = group_index(&key, ks.modifiers.shift, index, count);
                if let Some(next) = next {
                    shell.focus_item_target(ItemFocusTarget::WeaponChip(next), window, cx);
                    cx.notify();
                    return Break(Consume);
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
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            shell.activate_item_focus(target, window, cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

pub(super) fn bosses(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    let key = ks.key.to_ascii_lowercase();
    let refresh_enabled =
        shell.snap.connected && shell.snap.telemetry.in_world && !shell.snap.boss_busy;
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
        .boss_focus
        .status
        .iter()
        .position(|handle| handle.is_focused(window))
    {
        let target = select_index(
            &key,
            ks.modifiers.shift,
            index,
            shell.boss_focus.status.len(),
        );
        if let Some(next) = target {
            shell.select_boss_status_index(next, cx);
            window.focus(&shell.boss_focus.status[next], cx);
            cx.notify();
            return Break(Consume);
        }
        if key == "tab" {
            if ks.modifiers.shift {
                if refresh_enabled {
                    window.focus(&shell.boss_focus.refresh, cx);
                } else if shell.boss_view.region_open {
                    window.focus(&shell.boss_focus.region[7], cx);
                } else {
                    window.focus(&shell.boss_focus.region_toggle, cx);
                }
            } else {
                window.focus(&shell.boss_focus.region_toggle, cx);
            }
            cx.notify();
            return Break(Consume);
        }
    }
    if shell.boss_focus.region_toggle.is_focused(window) {
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            let opening = !shell.boss_view.region_open;
            shell.boss_view.region_open = opening;
            if opening {
                let target = shell.boss_focus.region[region_index].clone();
                window.focus(&target, cx);
            }
            cx.notify();
            return Break(Consume);
        }
        if key == "tab" {
            if ks.modifiers.shift {
                let target = shell.boss_focus.status[status_index].clone();
                window.focus(&target, cx);
            } else if shell.boss_view.region_open {
                let target = shell.boss_focus.region[region_index].clone();
                window.focus(&target, cx);
            } else if refresh_enabled {
                window.focus(&shell.boss_focus.refresh, cx);
            } else {
                let target = shell.boss_focus.status[status_index].clone();
                window.focus(&target, cx);
            }
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift
            && matches!(key.as_str(), "right" | "down")
            && shell.boss_view.region_open
        {
            let target = shell.boss_focus.region[region_index].clone();
            window.focus(&target, cx);
            cx.notify();
            return Break(Consume);
        }
    }
    if let Some(index) = shell
        .boss_focus
        .region
        .iter()
        .position(|handle| handle.is_focused(window))
    {
        if key == "escape" && shell.boss_view.region_open {
            shell.boss_view.region_open = false;
            window.focus(&shell.boss_focus.region_toggle, cx);
            cx.notify();
            return Break(Consume);
        }
        let target = select_index(
            &key,
            ks.modifiers.shift,
            index,
            shell.boss_focus.region.len(),
        );
        if let Some(next) = target {
            shell.select_boss_region_index(next, cx);
            window.focus(&shell.boss_focus.region[next], cx);
            cx.notify();
            return Break(Consume);
        }
        if key == "tab" {
            if ks.modifiers.shift {
                window.focus(&shell.boss_focus.region_toggle, cx);
            } else if refresh_enabled {
                window.focus(&shell.boss_focus.refresh, cx);
            } else {
                let target = shell.boss_focus.status[status_index].clone();
                window.focus(&target, cx);
            }
            cx.notify();
            return Break(Consume);
        }
    }
    if shell.boss_focus.refresh.is_focused(window) {
        if key == "tab" {
            if ks.modifiers.shift {
                let target = shell.boss_focus.region[region_index].clone();
                if shell.boss_view.region_open {
                    window.focus(&target, cx);
                } else {
                    window.focus(&shell.boss_focus.region_toggle, cx);
                }
            } else {
                let target = shell.boss_focus.status[status_index].clone();
                window.focus(&target, cx);
            }
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            // Let action_btn_focus run its own Enter/Space handler.
            return Break(Propagate);
        }
    }
    Continue(())
}

pub(super) fn trainer(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    let focused_index = shell
        .trainer_actions_focus
        .iter()
        .position(|handle| handle.is_focused(window));
    if let Some(index) = focused_index {
        let key = ks.key.to_ascii_lowercase();
        if key == "tab" {
            let next = if index == 0 && count_active_mods(&shell.snap) > 0 {
                1
            } else {
                0
            };
            window.focus(&shell.trainer_actions_focus[next], cx);
            cx.notify();
            return Break(Consume);
        }
        if index == 0 && !ks.modifiers.shift && (key == "enter" || key == "space") {
            shell.trainer_view.active_only = !shell.trainer_view.active_only;
            shell.trainer_view.active_collapsed.clear();
            cx.notify();
            return Break(Consume);
        }
    }
    let key = ks.key.to_ascii_lowercase();
    if key == "tab"
        && let Some(target) = shell.trainer_focused_target(window)
    {
        if let Some(next) = shell.next_trainer_focus(target, !ks.modifiers.shift) {
            shell.focus_trainer_target(next, window, cx);
        }
        cx.notify();
        return Break(Consume);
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
        cx.notify();
        return Break(Consume);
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
            cx.notify();
            return Break(Consume);
        }
    }
    if let Some(target) = shell.trainer_focused_target(window)
        && !ks.modifiers.shift
        && (key == "enter" || key == "space")
    {
        shell.activate_trainer_focus(target, cx);
        cx.notify();
        return Break(Consume);
    }
    Continue(())
}

pub(super) fn save_list(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    if !shell.mini_mode
        && shell.active_module == ModuleId::SaveVault
        && !ks.modifiers.control
        && !ks.modifiers.alt
        && !ks.modifiers.shift
        && !shell.show_settings_modal
        && !shell.config_open()
        && !shell.desktop.show_close_confirm_modal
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
            shell.ensure_selected_thumb_loaded(cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}
