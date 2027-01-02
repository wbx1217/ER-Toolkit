use crate::shell::type_scale;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::hotkeys::{HotkeyAction, HotkeyGroup};

use super::AppShell;
use super::ui::{Palette, action_btn_focus, empty_state, icon};

impl AppShell {
    pub(super) fn open_hotkeys_modal(&mut self, cx: &mut Context<Self>) {
        self.open_settings_modal_tab(super::SettingsTab::Hotkeys, cx);
    }

    pub(super) fn apply_hotkey_map(&mut self, cx: &mut Context<Self>) {
        self.hotkey_map.migration_issues.clear();
        self.hotkeys.set_map(self.hotkey_map.clone());
        self.hotkeys.set_paused(self.capturing_hotkey.is_some());
        self.trainer_view.hotkeys = self.hotkeys.effective_map();
        self.sync_tray();
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_hotkey_master(&mut self, cx: &mut Context<Self>) {
        self.hotkey_map.enabled = !self.hotkey_map.enabled;
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.apply_hotkey_map(cx);
    }

    pub(super) fn toggle_bound_only_filter(&mut self, cx: &mut Context<Self>) {
        self.bound_only = !self.bound_only;
        self.capturing_hotkey = None;
        cx.notify();
    }

    pub(super) fn apply_hotkey_numpad_preset(&mut self, cx: &mut Context<Self>) {
        let registry = er_trainer_core::FeatureRegistry::new();
        if let Err(e) = self.hotkey_map.apply_numpad_preset(&registry) {
            self.hotkey_capture_error = Some(e);
            cx.notify();
            return;
        }
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.apply_hotkey_map(cx);
        if self.hotkeys.failed.is_empty() {
            self.client.show_toast("已套用小键盘预设 (Num1~0)");
        } else {
            self.client
                .show_error_toast("部分快捷键未生效，请检查标记的按键");
        }
    }

    pub(super) fn reset_hotkey_defaults(&mut self, cx: &mut Context<Self>) {
        self.hotkey_map.reset_defaults();
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.apply_hotkey_map(cx);
        if self.hotkeys.failed.is_empty() {
            self.client.show_toast("已恢复默认快捷键");
        } else {
            self.client
                .show_error_toast("部分快捷键未生效，请检查标记的按键");
        }
    }

    pub(super) fn clear_hotkey_trainer_bindings(&mut self, cx: &mut Context<Self>) {
        self.hotkey_map.clear_trainer_bindings();
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.apply_hotkey_map(cx);
        if self.hotkeys.failed.is_empty() {
            self.client.show_toast("已清空全部修改器快捷键");
        } else {
            self.client
                .show_error_toast("部分快捷键未生效，请检查标记的按键");
        }
    }

    pub(super) fn begin_hotkey_capture(
        &mut self,
        action: HotkeyAction,
        cx: &mut Context<Self>,
    ) {
        self.hotkey_capture_error = None;
        self.capturing_hotkey = if self.capturing_hotkey == Some(action) {
            None
        } else {
            Some(action)
        };
        cx.notify();
    }

    pub(super) fn clear_hotkey_binding(
        &mut self,
        action: HotkeyAction,
        cx: &mut Context<Self>,
    ) {
        self.hotkey_map.clear_binding(action);
        if self.capturing_hotkey == Some(action) {
            self.capturing_hotkey = None;
        }
        self.hotkey_capture_error = None;
        self.apply_hotkey_map(cx);
    }

    pub(super) fn hotkeys_pane(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let registry = &self.trainer_view.registry;
        let all_actions = HotkeyAction::all_actions(registry);

        let ent_num = cx.entity().clone();
        let ent_def = cx.entity().clone();
        let ent_clr = cx.entity().clone();
        let master_focus = self.settings_hotkey_master_focus.clone();

        let top_bar = div()
            .flex_shrink_0()
            .px_4()
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .id("hk-master-toggle-row")
                    .track_focus(&self.settings_hotkey_master_focus)
                    .anchor_scroll(Some(self.settings_hotkey_header_anchors[0].clone()))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgba(0x00000000))
                    .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&master_focus, cx);
                        this.toggle_hotkey_master(cx);
                    }))
                    .child(
                        Switch::new("sw-hotkeys-master")
                            .with_size(Size::Medium)
                            .tab_stop(false)
                            .checked(self.hotkey_map.enabled)
                            .color(p.green),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text)
                            .child("启用全局快捷键"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .id("hk-preset-num-wrap")
                            .anchor_scroll(Some(
                                self.settings_hotkey_header_anchors[1].clone(),
                            ))
                            .child(action_btn_focus(
                                "hk-preset-num",
                                None,
                                "小键盘预设",
                                true,
                                p,
                                &self.settings_hotkey_preset_focus[0],
                                move |cx| {
                                    ent_num.update(cx, |this, cx| {
                                        this.apply_hotkey_numpad_preset(cx);
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("hk-preset-def-wrap")
                            .anchor_scroll(Some(
                                self.settings_hotkey_header_anchors[2].clone(),
                            ))
                            .child(action_btn_focus(
                                "hk-preset-def",
                                None,
                                "恢复默认",
                                true,
                                p,
                                &self.settings_hotkey_preset_focus[1],
                                move |cx| {
                                    ent_def.update(cx, |this, cx| {
                                        this.reset_hotkey_defaults(cx);
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("hk-clear-trainer-wrap")
                            .anchor_scroll(Some(
                                self.settings_hotkey_header_anchors[3].clone(),
                            ))
                            .child(action_btn_focus(
                                "hk-clear-trainer",
                                None,
                                "清空修改器键",
                                true,
                                p,
                                &self.settings_hotkey_preset_focus[2],
                                move |cx| {
                                    ent_clr.update(cx, |this, cx| {
                                        this.clear_hotkey_trainer_bindings(cx);
                                    });
                                },
                            )),
                    ),
            );

        let bound_only_focus = self.settings_hotkey_bound_only_focus.clone();
        let search_row = div()
            .flex_shrink_0()
            .px_4()
            .py(px(7.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("hk-search-wrap")
                    .on_mouse_down_out(super::ui::blur_input_on_outside_press(&self.hotkey_search_input))
                    .flex_1()
                    .min_w_0()
                    .anchor_scroll(Some(self.settings_hotkey_header_anchors[4].clone()))
                    .child(
                        Input::new(&self.hotkey_search_input)
                            .with_size(Size::Medium)
                            .cleanable(true),
                    ),
            )
            .child(
                div()
                    .id("bound-only")
                    .track_focus(&self.settings_hotkey_bound_only_focus)
                    .anchor_scroll(Some(self.settings_hotkey_header_anchors[5].clone()))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgba(0x00000000))
                    .text_size(px(type_scale::CONTROL))
                    .text_color(if self.bound_only {
                        p.accent
                    } else {
                        p.text_secondary
                    })
                    .when(self.bound_only, |d| d.bg(p.accent_soft))
                    .hover(|d| d.bg(p.surface_hover))
                    .focus(|d| d.bg(p.surface_hover).border_color(p.accent_ink))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&bound_only_focus, cx);
                        this.toggle_bound_only_filter(cx);
                    }))
                    .child("仅看已绑定"),
            );

        let mut list = div().flex().flex_col();
        let mut total_shown = 0usize;

        for group in HotkeyGroup::ALL {
            let group_items: Vec<HotkeyAction> = all_actions
                .iter()
                .copied()
                .filter(|act| act.group(registry) == group)
                .filter(|act| self.hotkey_action_visible(*act))
                .collect();
            if group_items.is_empty() {
                continue;
            }
            total_shown += group_items.len();

            list = list.child(
                div()
                    .px_4()
                    .py(px(5.0))
                    .bg(p.sidebar)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .text_size(px(type_scale::SECTION))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.muted)
                    .child(group.label()),
            );

            for (idx, action) in group_items.into_iter().enumerate() {
                let row_id = (group as usize) * 100 + idx;
                let capturing = self.capturing_hotkey == Some(action);
                let bound = self.hotkey_map.binding(action).map(str::to_string);
                let label = if self.hotkeys.failed.contains(&action) {
                    format!("{}（未生效）", action.label(registry))
                } else {
                    action.label(registry).to_string()
                };
                let chip_text = if capturing {
                    "请按下快捷键".to_string()
                } else {
                    bound.clone().unwrap_or_else(|| "点击绑定".to_string())
                };
                let ent_cap = cx.entity().clone();
                let ent_clr = cx.entity().clone();
                let has_bound = bound.is_some();
                let focus = self
                    .settings_hotkey_action_focus
                    .iter()
                    .find(|focus| focus.action == action)
                    .expect("hotkey action focus handles initialized from the same registry");
                let bind_focus = focus.binding.clone();
                let clear_focus = focus.clear.clone();
                let bind_click_focus = bind_focus.clone();
                let clear_click_focus = bind_focus.clone();

                list = list.child(
                    div()
                        .id(("hk-row", row_id))
                        .anchor_scroll(Some(focus.anchor.clone()))
                        .px_4()
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .hover(|s| s.bg(p.surface_hover))
                        .child(
                            div()
                                .text_size(px(type_scale::BODY))
                                .text_color(if self.hotkey_map.enabled {
                                    p.text
                                } else {
                                    p.muted
                                })
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .id(("hk-chip", row_id))
                                        .track_focus(&bind_focus)
                                        .w(px(140.0))
                                        .h(px(32.0))
                                        .flex_shrink_0()
                                        .px_2()
                                        .rounded_sm()
                                        .bg(if capturing { p.accent_soft } else { p.bg })
                                        .border_1()
                                        .border_color(if capturing {
                                            p.accent
                                        } else if has_bound {
                                            p.border_strong
                                        } else {
                                            p.border_subtle
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(type_scale::META))
                                        .text_color(if capturing {
                                            p.accent
                                        } else if has_bound && self.hotkey_map.enabled {
                                            p.text
                                        } else {
                                            p.muted
                                        })
                                        .hover(|s| s.border_color(p.accent))
                                        .focus(|s| {
                                            s.bg(p.surface_hover).border_color(p.accent_ink)
                                        })
                                        .on_click(move |_, window, cx| {
                                            window.focus(&bind_click_focus, cx);
                                            ent_cap.update(cx, |this, cx| {
                                                this.begin_hotkey_capture(action, cx);
                                            });
                                        })
                                        .child(chip_text),
                                )
                                .when(!has_bound, |d| {
                                    d.child(div().size(px(22.0)).flex_shrink_0())
                                })
                                .when(has_bound, |d| {
                                    d.child(
                                        div()
                                            .id(("hk-clear", row_id))
                                            .track_focus(&clear_focus)
                                            .size(px(22.0))
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(rgba(0x00000000))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .tooltip(|w, cx| {
                                                super::ui::simple_tooltip("清除绑定", w, cx)
                                            })
                                            .hover(|s| s.bg(p.surface_active))
                                            .focus(|s| {
                                                s.bg(p.surface_hover)
                                                    .border_color(p.accent_ink)
                                            })
                                            .on_click(move |_, window, cx| {
                                                ent_clr.update(cx, |this, cx| {
                                                    this.clear_hotkey_binding(action, cx);
                                                });
                                                window.focus(&clear_click_focus, cx);
                                            })
                                            .child(icon(IconName::X, 11.0, p.muted)),
                                    )
                                }),
                        ),
                );
            }
        }

        if total_shown == 0 {
            list = list.child(empty_state(
                IconName::Search,
                "没有匹配的快捷键项",
                Some("试试清空搜索关键词，或关闭「仅看已绑定」。"),
                p,
            ));
        }

        div()
            .flex()
            .flex_col()
            .child(top_bar)
            .child(search_row)
            .when_some(self.hotkey_capture_error.clone().or_else(|| {
                let mut issues = self.hotkey_map.migration_issues.clone();
                for &action in &self.hotkeys.failed {
                    issues.push(format!("{}（{}）注册失败，请换键",action.label(registry),self.hotkey_map.binding(action).unwrap_or_default()));
                }
                (!issues.is_empty()).then(||issues.join("　"))
            }), |d, err| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py(px(6.0))
                        .bg(p.danger_soft)
                        .border_b_1()
                        .border_color(p.danger_border)
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .text_size(px(type_scale::META))
                        .text_color(p.red)
                        .child(icon(IconName::TriangleAlert, 12.0, p.red))
                        .child(err),
                )
            })
            .child(list)
            .child(
                div()
                    .flex_shrink_0()
                    .px_4()
                    .py(px(7.0))
                    .bg(p.sidebar)
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("点击按键开始录制 · F1~F12/小键盘/导航键支持单键 · Backspace 清空 · Esc 取消"),
            )
    }
}
