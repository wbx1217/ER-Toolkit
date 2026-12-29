use std::time::Duration;

use er_protocol::ActionCommand;
use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::hotkeys::HotkeyMode;
use crate::launcher::{self, LaunchMode};
use crate::win32;

use super::ui::{Palette, action_btn, icon, seg_item, segmented_shell};
use super::{AppShell, ModuleId};

impl AppShell {
    pub(super) fn launch_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = div().flex().flex_col();
        let last_mode_idx = LaunchMode::ALL.len() - 1;
        for (idx, mode) in LaunchMode::ALL.into_iter().enumerate() {
            let is_last = idx == last_mode_idx;
            let selected = self.launch_mode == mode;
            let path_text = match launcher::resolve_launch_target(mode, &self.launch_custom_path) {
                Ok(path) => path,
                Err(_) if mode == LaunchMode::Custom => "尚未选择启动文件".to_string(),
                Err(_) => "未检测到对应程序".to_string(),
            };
            let ent_select = cx.entity().clone();
            let mut right = div().flex().items_center().gap_2();
            if mode == LaunchMode::Custom {
                let ent_pick = cx.entity().clone();
                right = right.child(action_btn(
                    "pick-custom-launcher",
                    Some(IconName::FolderOpen),
                    "选择文件",
                    true,
                    p,
                    move |cx| {
                        ent_pick.update(cx, |this, cx| this.pick_custom_launcher(cx));
                    },
                ));
            } else if selected {
                right = right.child(icon(IconName::Check, 14.0, p.accent));
            }

            rows = rows.child(
                div()
                    .id(("launch-mode-row", mode as usize))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_4()
                    .py(px(10.0))
                    .border_color(p.border_subtle)
                    .when(!is_last, |d| d.border_b_1())
                    .when(is_last, |d| d.rounded_bl(px(9.0)).rounded_br(px(9.0)))
                    .bg(if selected {
                        p.surface_hover
                    } else {
                        p.surface
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(move |_, _, cx| {
                        ent_select.update(cx, |this, cx| {
                            this.launch_mode = mode;
                            this.persist_config();
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .flex_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .size(px(7.0))
                                            .rounded_full()
                                            .bg(if selected { p.accent } else { p.border_strong }),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(if selected {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(p.text)
                                            .child(mode.title()),
                                    ),
                            )
                            .child(
                                div()
                                    .pl(px(15.0))
                                    .text_xs()
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(path_text),
                            ),
                    )
                    .child(right),
            );
        }

        let card = div()
            .id("launch-modal-card")
            .w(px(440.0))
            .max_w(relative(0.92))
            .rounded(px(10.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .rounded_tl(px(9.0))
                    .rounded_tr(px(9.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.bg)
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::Gamepad2, 14.0, p.text_secondary))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child("启动与切换游戏"),
                            ),
                    )
                    .child(
                        div()
                            .id("launch-modal-x")
                            .p_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_launch_modal = false;
                                cx.notify();
                            }))
                            .child(icon(IconName::X, 13.0, p.muted)),
                    ),
            )
            .child(rows);

        let card_el: AnyElement = if win32::animations_enabled() {
            let seq = self.modal_seq;
            card.with_animation(
                ("launch-modal-in", seq),
                Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                |el, delta| el.opacity(0.6 + 0.4 * delta),
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        div()
            .id("launch-modal-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x1f1e1c48))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_launch_modal = false;
                    cx.notify();
                }),
            )
            .child(card_el)
    }

    pub(super) fn settings_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle_row =
            |id: &'static str, label: &'static str, module: ModuleId, cx: &mut Context<Self>| {
                let visible = !self.hidden_modules.contains(&module);
                div()
                    .id(("mod-row", module as usize))
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_4()
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.hidden_modules.contains(&module) {
                            this.hidden_modules.remove(&module);
                        } else {
                            this.hidden_modules.insert(module);
                            if this.active_module == module {
                                this.active_module = ModuleId::Trainer;
                                this.client.set_boss_tab_active(false);
                            }
                        }
                        this.persist_config();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(module.icon(), 13.0, p.muted))
                            .child(div().text_sm().text_color(p.text).child(label)),
                    )
                    .child(
                        Switch::new(id)
                            .with_size(Size::Small)
                            .tab_stop(false)
                            .checked(visible)
                            .color(p.green),
                    )
            };

        let mut hk_seg = segmented_shell(p);
        for (idx, mode) in HotkeyMode::ALL.into_iter().enumerate() {
            let ent = cx.entity().clone();
            hk_seg = hk_seg.child(seg_item(
                ("hk-mode", idx),
                mode.label(),
                self.hotkey_mode == mode,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hotkey_mode = mode;
                        this.trainer_view.hotkey_mode = mode;
                        this.hotkeys.set_mode(mode);
                        this.persist_config();
                        cx.notify();
                    });
                },
            ));
        }

        let hk_hint = if self.hotkey_mode == HotkeyMode::Off {
            "热键已停用（含 Alt+M）"
        } else {
            "Alt+M 显隐窗口"
        };

        let card = div()
            .id("settings-modal-card")
            .w(px(420.0))
            .max_w(relative(0.92))
            .rounded(px(10.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .rounded_tl(px(9.0))
                    .rounded_tr(px(9.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.bg)
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::Settings2, 14.0, p.text_secondary))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child("设置"),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-modal-x")
                            .p_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings_modal = false;
                                cx.notify();
                            }))
                            .child(icon(IconName::X, 13.0, p.muted)),
                    ),
            )
            .child(toggle_row("vis-items", "物品生成", ModuleId::ItemSpawner, cx))
            .child(toggle_row("vis-boss", "Boss 挑战", ModuleId::BossRespawn, cx))
            .child(toggle_row("vis-saves", "存档", ModuleId::SaveVault, cx))
            .child(toggle_row("vis-mods", "Mod", ModuleId::ModManager, cx))
            .child(toggle_row("vis-comp", "抗性", ModuleId::Compendium, cx))
            .child(
                div()
                    .id("auto-mini-row")
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_4()
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.auto_mini_in_world = !this.auto_mini_in_world;
                        this.persist_config();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::PictureInPicture2, 13.0, p.muted))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.text)
                                    .child("进入游戏自动切迷你窗"),
                            ),
                    )
                    .child(
                        Switch::new("sw-auto-mini")
                            .with_size(Size::Small)
                            .tab_stop(false)
                            .checked(self.auto_mini_in_world)
                            .color(p.green),
                    ),
            )
            .child(
                div()
                    .rounded_bl(px(9.0))
                    .rounded_br(px(9.0))
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::Keyboard, 13.0, p.muted))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_sm().text_color(p.text).child("热键方案"))
                                    .child(div().text_xs().text_color(p.muted).child(hk_hint)),
                            ),
                    )
                    .child(hk_seg),
            );

        let card_el: AnyElement = if win32::animations_enabled() {
            let seq = self.modal_seq;
            card.with_animation(
                ("settings-modal-in", seq),
                Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                |el, delta| el.opacity(0.6 + 0.4 * delta),
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        div()
            .id("settings-modal-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x1f1e1c48))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_settings_modal = false;
                    cx.notify();
                }),
            )
            .child(card_el)
    }

    pub(super) fn night_boss_modal(
        &self,
        pending: &crate::panels::bosses::PendingNightBoss,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = &self.snap.telemetry;
        let name = pending.name.clone();
        let flags = pending.reset_flags.clone();
        let warp_target = pending.warp_target;
        let ent_cancel = cx.entity().clone();
        let ent_confirm = cx.entity().clone();

        let card = div()
            .id("night-boss-modal-card")
            .w(px(400.0))
            .max_w(relative(0.92))
            .rounded(px(10.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .rounded_tl(px(9.0))
                    .rounded_tr(px(9.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.bg)
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::Moon, 14.0, p.accent))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child("需要夜晚时间"),
                            ),
                    )
                    .child(
                        div()
                            .id("night-boss-modal-x")
                            .p_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pending_night_boss = None;
                                cx.notify();
                            }))
                            .child(icon(IconName::X, 13.0, p.muted)),
                    ),
            )
            .child(
                div()
                    .px_4()
                    .py(px(14.0))
                    .text_sm()
                    .text_color(p.text_secondary)
                    .child(format!(
                        "「{name}」仅在夜晚出现，当前已锁定时间为 {:02}:{:02}。需要将锁定时间调整为夜晚（22:00）才能出现该 Boss，后续可手动调回其他时间。",
                        t.time_hour, t.time_minute
                    )),
            )
            .child(
                div()
                    .rounded_bl(px(9.0))
                    .rounded_br(px(9.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.bg)
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(action_btn(
                        "night-boss-cancel",
                        None,
                        "取消",
                        true,
                        p,
                        move |cx| {
                            ent_cancel.update(cx, |this, cx| {
                                this.pending_night_boss = None;
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        div()
                            .id("night-boss-confirm")
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(10.0))
                            .py(px(4.5))
                            .rounded_md()
                            .bg(p.accent)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.surface)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(move |_, _, cx| {
                                ent_confirm.update(cx, |this, cx| {
                                    this.pending_night_boss = None;
                                    this.client
                                        .run_action(ActionCommand::SetTime { hour: 22, minute: 0 });
                                    this.client.run_action(ActionCommand::ResetEventFlags {
                                        flags: flags.clone(),
                                        reload_world: true,
                                        warp_target: Some(warp_target),
                                    });
                                    this.client.show_toast(format!(
                                        "已将锁定时间调至夜晚并复活前往 {name} 雾门"
                                    ));
                                    cx.notify();
                                });
                            })
                            .child(icon(IconName::Moon, 12.0, p.surface))
                            .child("调整为夜晚并复活"),
                    ),
            );

        let card_el: AnyElement = if win32::animations_enabled() {
            let seq = self.modal_seq;
            card.with_animation(
                ("night-boss-modal-in", seq),
                Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                |el, delta| el.opacity(0.6 + 0.4 * delta),
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        div()
            .id("night-boss-modal-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x1f1e1c48))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pending_night_boss = None;
                    cx.notify();
                }),
            )
            .child(card_el)
    }
}
