use super::*;

pub(super) fn confirmations(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    if shell.saves.empty_bin.is_some() {
        if ks.key == "escape" {
            shell.saves.empty_bin = None;
            cx.notify();
            return Break(Consume);
        }
        let key = ks.key.to_ascii_lowercase();
        if !ks.modifiers.control && !ks.modifiers.alt && key == "tab" {
            if shell.modal_primary_focus.is_focused(window) {
                window.focus(&shell.modal_confirm_focus, cx);
            } else {
                window.focus(&shell.modal_primary_focus, cx);
            }
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.control
            && !ks.modifiers.alt
            && !ks.modifiers.shift
            && (key == "enter" || key == "space")
            && (shell.modal_primary_focus.is_focused(window)
                || shell.modal_confirm_focus.is_focused(window))
        {
            return Break(Propagate);
        }
        return Break(Consume);
    }
    // Close-confirm dialog: Enter/Space triggers the safe primary action (tray),
    // and Tab is contained inside the dialog so focus never leaks to the page behind.
    if shell.desktop.show_close_confirm_modal && !ks.modifiers.control && !ks.modifiers.alt {
        let key = ks.key.to_ascii_lowercase();
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            if shell.close_confirm_primary_focus.is_focused(window)
                || shell.close_confirm_exit_focus.is_focused(window)
            {
                return Break(Propagate);
            }
            if shell.desktop.close_confirm_remember {
                shell.desktop.close_behavior = CloseBehavior::Tray;
                shell.persist_config();
            }
            shell.desktop.show_close_confirm_modal = false;
            shell.hide_to_tray();
            cx.notify();
            return Break(Consume);
        }
        if key == "tab" {
            if shell.close_confirm_primary_focus.is_focused(window) {
                window.focus(&shell.close_confirm_exit_focus, cx);
            } else {
                window.focus(&shell.close_confirm_primary_focus, cx);
            }
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

pub(super) fn handle(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
) -> KeyFlow {
    let key = ks.key.to_ascii_lowercase();
    if !saves_blocking(shell) {
        if shell.show_launch_modal {
            launch(shell, ks, window, cx, &key)?;
        }
        if shell.show_mini_cfg_modal {
            mini_cfg(shell, ks, window, cx, &key)?;
        }
        if shell.show_parry_cfg_modal {
            parry_cfg(shell, ks, window, cx, &key)?;
        }
        if shell.show_hud_cfg_modal {
            hud_cfg(shell, ks, window, cx, &key)?;
        }
    }
    if !modal_open(shell) {
        return Continue(());
    }
    if key == "tab" {
        let saves_two_button = shell.saves.empty_bin.is_some()
            || (shell.active_module == ModuleId::SaveVault
                && shell.saves.save_model.as_ref().is_some_and(|m| {
                    m.state.purge_confirm.is_some() || m.state.export_confirm.is_some()
                }));
        let two_button = shell.pending_night_boss.is_some() || saves_two_button;
        if two_button && shell.modal_primary_focus.is_focused(window) {
            window.focus(&shell.modal_confirm_focus, cx);
        } else {
            window.focus(&shell.modal_primary_focus, cx);
        }
        cx.notify();
        return Break(Consume);
    }
    if !ks.modifiers.shift && key == "enter" {
        if shell.modal_primary_focus.is_focused(window)
            || shell.modal_confirm_focus.is_focused(window)
        {
            return Break(Propagate);
        }
        if shell.show_hud_cfg_modal {
            let typing = shell
                .hud_layout_inputs
                .iter()
                .any(|inp| inp.read(cx).focus_handle(cx).is_focused(window));
            if !typing {
                if shell.hud_drag_mode {
                    shell.set_hud_drag_mode(false, cx);
                }
                shell.show_hud_cfg_modal = false;
                cx.notify();
                return Break(Consume);
            }
        } else if shell.show_launch_modal || shell.show_mini_cfg_modal || shell.show_parry_cfg_modal
        {
            shell.show_launch_modal = false;
            shell.show_mini_cfg_modal = false;
            shell.show_parry_cfg_modal = false;
            cx.notify();
            return Break(Consume);
        } else if shell.pending_night_boss.is_some() {
            // Enter is the safe default here: cancel rather than force night.
            shell.pending_night_boss = None;
            cx.notify();
            return Break(Consume);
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
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

fn launch(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    key: &str,
) -> KeyFlow {
    let order = shell.launch_modal_focus_order();
    if let Some((index, (target, _))) = order
        .iter()
        .enumerate()
        .find(|(_, (_, handle))| handle.is_focused(window))
    {
        if key == "tab" {
            let next = cycle(index, order.len(), ks.modifiers.shift);
            shell.focus_launch_modal_target(order[next].0, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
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
            return Break(Consume);
        }
    }
    Continue(())
}

fn mini_cfg(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    key: &str,
) -> KeyFlow {
    let order = shell.mini_config_focus_order();
    if let Some((index, (target, _))) = order
        .iter()
        .enumerate()
        .find(|(_, (_, handle))| handle.is_focused(window))
    {
        if key == "tab" {
            let next = cycle(index, order.len(), ks.modifiers.shift);
            shell.focus_mini_config_target(order[next].0, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            match *target {
                MiniConfigTarget::Preset(index) => shell.apply_mini_preset(index, cx),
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
            return Break(Consume);
        }
    }
    Continue(())
}

fn parry_cfg(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    key: &str,
) -> KeyFlow {
    let order = shell.parry_modal_focus_order();
    if let Some((index, (target, _))) = order
        .iter()
        .enumerate()
        .find(|(_, (_, handle))| handle.is_focused(window))
    {
        if key == "tab" {
            let next = cycle(index, order.len(), ks.modifiers.shift);
            shell.focus_parry_modal_target(order[next].0, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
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
            return Break(Consume);
        }
    }
    Continue(())
}

fn hud_selection(target: HudModalTarget, key: &str, shift: bool) -> Option<HudModalTarget> {
    use crate::shell::{HUD_OPACITY_VALUES, HUD_SCALE_VALUES};
    use HudModalTarget::{Opacity, Scale, Tab};

    let next = |index, len| group_index(key, shift, index, len);
    match target {
        Tab(i) => next(i, 2).map(Tab),
        Opacity(i) => next(i, HUD_OPACITY_VALUES.len()).map(Opacity),
        Scale(i) => next(i, HUD_SCALE_VALUES.len()).map(Scale),
        _ => None,
    }
}

fn hud_cfg(
    shell: &mut AppShell,
    ks: &Keystroke,
    window: &mut Window,
    cx: &mut Context<AppShell>,
    key: &str,
) -> KeyFlow {
    let order = shell.hud_modal_focus_order();
    if let Some((index, (target, _))) = order
        .iter()
        .enumerate()
        .find(|(_, (_, handle))| handle.is_focused(window))
    {
        if key == "tab" {
            let next = cycle(index, order.len(), ks.modifiers.shift);
            shell.focus_hud_modal_target(order[next].0, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if let Some(next) = hud_selection(*target, key, ks.modifiers.shift) {
            shell.activate_hud_modal_target(next, window, cx);
            shell.focus_hud_modal_target(next, window, cx);
            cx.notify();
            return Break(Consume);
        }
        if matches!(target, HudModalTarget::Input(_)) && (key == "enter" || key == "space") {
            // Numeric inputs keep native editing and commit on Enter.
            return Break(Propagate);
        }
        if !ks.modifiers.shift && (key == "enter" || key == "space") {
            shell.activate_hud_modal_target(*target, window, cx);
            cx.notify();
            return Break(Consume);
        }
    }
    Continue(())
}

#[cfg(test)]
mod tests {
    use super::{HudModalTarget, hud_selection};
    #[test]
    fn hud_navigation_respects_group_edges_and_text_editing() {
        use crate::shell::{HUD_OPACITY_VALUES, HUD_SCALE_VALUES};
        use HudModalTarget::{Input, Opacity, Scale, Tab};
        assert!(matches!(
            hud_selection(Tab(1), "right", false),
            Some(Tab(0))
        ));
        assert!(
            matches!(hud_selection(Opacity(0), "left", false), Some(Opacity(i)) if i + 1 == HUD_OPACITY_VALUES.len())
        );
        assert!(
            matches!(hud_selection(Scale(0), "end", false), Some(Scale(i)) if i + 1 == HUD_SCALE_VALUES.len())
        );
        assert!(hud_selection(Scale(0), "right", true).is_none());
        for key in ["left", "end", "enter", "space"] {
            assert!(hud_selection(Input(0), key, false).is_none());
        }
    }
}
