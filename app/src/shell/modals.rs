use crate::shell::type_scale;
use gpui_kit::assets::IconName;
use gpui_kit::KeyDownEvent;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::theme::ThemeMode;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use gracevault_core::desktop::CloseBehavior;

use crate::launcher::{self, LaunchMode};

use super::ui::{
    DialogTone, ModalSize, Palette, action_btn_focus, checkbox_mark, control_row, dialog_btn, icon,
    icon_button, modal_card_backdrop, modal_footer, seg_item_focus, seg_tab_focus,
    segmented_shell, setting_row, setting_row_interactive, settings_section, simple_tooltip,
};
use super::{AppShell, ModuleId, SettingsTab};

impl AppShell {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn modal_backdrop(
        &self,
        id_prefix: &'static str,
        size: ModalSize,
        header_icon: IconName,
        icon_color: Hsla,
        title: impl Into<SharedString>,
        body: impl IntoElement,
        p: Palette,
        on_close: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ent = cx.entity().clone();
        modal_card_backdrop(
            id_prefix,
            size,
            header_icon,
            icon_color,
            title,
            body,
            Some(self.modal_seq),
            p,
            move |cx| {
                ent.update(cx, |this, cx| {
                    on_close(this, cx);
                    cx.notify();
                });
            },
        )
    }

    pub(super) fn launch_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = div().flex().flex_col();
        let ent_done = cx.entity().clone();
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
            let mode_focus_click = self.launch_mode_focus[idx].clone();
            let mut right = div().flex().items_center().gap_2();
            if mode == LaunchMode::Custom {
                let ent_pick = cx.entity().clone();
                right = right.child(action_btn_focus(
                    "pick-custom-launcher",
                    Some(IconName::FolderOpen),
                    "选择文件",
                    true,
                    p,
                    &self.launch_pick_focus,
                    move |cx| {
                        ent_pick.update(cx, |this, cx| this.pick_custom_launcher(cx));
                    },
                ));
                if selected {
                    right = right.child(icon(IconName::Check, 14.0, p.accent));
                }
            } else if selected {
                right = right.child(icon(IconName::Check, 14.0, p.accent));
            }

            rows = rows.child(
                div()
                    .id(("launch-mode-row", mode as usize))
                    .track_focus(&self.launch_mode_focus[idx])
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_4()
                    .py(px(10.0))
                    .border_color(p.border_subtle)
                    .when(!is_last, |d| d.border_b_1())
                    .when(is_last, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
                    .bg(if selected { p.surface_hover } else { p.popover })
                    .hover(|s| s.text_color(p.text))
                    .focus_visible(|s| s.border_1().border_color(p.accent_ink))
                    .on_click(move |_, window, cx| {
                        window.focus(&mode_focus_click, cx);
                        ent_select.update(cx, |this, cx| {
                            this.select_launch_mode(mode, cx);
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
                                    .child(div().size(px(7.0)).rounded_full().bg(if selected {
                                        p.accent
                                    } else {
                                        p.border_strong
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(p.text)
                                            .child(mode.title()),
                                    ),
                            )
                            .child(
                                div()
                                    .pl(px(15.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(path_text),
                            ),
                    )
                    .child(right),
            );
        }

        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(rows)
            .child(
                modal_footer(p)
                    .justify_end()
                    .child(
                        dialog_btn(
                            "launch-done-btn",
                            "完成",
                            DialogTone::Primary,
                            true,
                            p,
                            move |cx| {
                                ent_done.update(cx, |this, cx| {
                                    this.show_launch_modal = false;
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_primary_focus),
                    ),
            );

        self.modal_backdrop(
            "launch-modal",
            ModalSize::Standard,
            IconName::Gamepad2,
            p.text_secondary,
            "启动与切换游戏",
            body,
            p,
            |this, _| this.show_launch_modal = false,
            cx,
        )
    }

    fn memory_settings(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let memory = &self.snap.memory;
        let reset_click_focus = self.settings_memory_reset_focus.clone();
        let mut content = div()
            .flex()
            .flex_col()
            .px_4()
            .py_2()
            .gap_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(type_scale::BODY))
                            .text_color(p.text)
                            .child("记住开关状态"),
                    )
                    .child(
                        div()
                            .id("memory-defaults")
                            .track_focus(&self.settings_memory_reset_focus)
                            .anchor_scroll(Some(self.settings_trainer_anchors[0].clone()))
                            .rounded(px(4.0))
                            .px_1()
                            .py(px(2.0))
                            .text_size(px(type_scale::META))
                            .text_color(p.accent)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .focus(|s| s.bg(p.surface_hover).text_color(p.accent_ink))
                            .tooltip(|w, cx| {
                                super::simple_tooltip(
                                    "仅恢复默认记忆设置，不影响当前已开启的功能",
                                    w,
                                    cx,
                                )
                            })
                            .child("恢复默认记忆设置")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&reset_click_focus, cx);
                                this.reset_memory_defaults(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("勾选后，下次进入游戏时会恢复上次的开关状态。"),
            );
        for (page_index, page) in crate::trainer_memory::PAGES.into_iter().enumerate() {
            let mut heading = div().flex().items_center().gap_3().pt_2().child(
                div()
                    .flex_1()
                    .text_size(px(type_scale::SECTION))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text_secondary)
                    .child(page.title()),
            );
            for (label, on) in [("全选", true), ("清空", false)] {
                let group_index = page_index * 2 + usize::from(!on);
                let group_focus = &self.settings_memory_group_focus[group_index];
                let group_click_focus = group_focus.clone();
                heading = heading.child(
                    div()
                        .id(("memory-group", page as usize * 2 + on as usize))
                        .track_focus(group_focus)
                        .anchor_scroll(Some(
                            self.settings_trainer_anchors[1 + group_index].clone(),
                        ))
                        .rounded(px(4.0))
                        .px_1()
                        .py(px(2.0))
                        .text_size(px(type_scale::META))
                        .text_color(p.accent)
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_hover))
                        .focus(|s| s.bg(p.surface_hover).text_color(p.accent_ink))
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&group_click_focus, cx);
                            this.toggle_memory_group(page_index, on, cx);
                        })),
                );
            }
            content = content.child(heading);
            for pair in page.features().chunks(2) {
                let mut row = div().flex().w_full();
                for &id in pair {
                    let Some(spec) = self.trainer_view.registry.get(id) else {
                        continue;
                    };
                    let feature_index = crate::trainer_memory::features()
                        .position(|feature| feature == id)
                        .unwrap_or_default();
                    let cell_focus = &self.settings_memory_feature_focus[feature_index];
                    let cell_click_focus = cell_focus.clone();
                    let checked = memory.remembers(id);
                    row = row.child(
                        div()
                            .id(("memory-cell", id.0 as usize))
                            .track_focus(cell_focus)
                            .anchor_scroll(Some(
                                self.settings_trainer_anchors[5 + feature_index].clone(),
                            ))
                            .w(relative(0.5))
                            .flex()
                            .items_center()
                            .gap_2()
                            .h(px(26.))
                            .rounded_md()
                            .px_1()
                            .border_1()
                            .border_color(rgba(0x00000000))
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .focus(|s| s.bg(p.accent_soft).border_color(p.accent_ink))
                            .child(checkbox_mark(checked, p))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .text_color(p.text)
                                    .child(spec.title),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&cell_click_focus, cx);
                                this.toggle_memory_feature(id, cx);
                            })),
                    );
                }
                content = content.child(row);
            }
        }
        content
    }

    pub(super) fn settings_page(
        &self,
        main_w: f32,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let wide = main_w >= 760.0;
        let items = [
            (SettingsTab::General, IconName::Settings2, "通用设置", "通用"),
            (SettingsTab::Trainer, IconName::Gamepad2, "修改器", "修改器"),
            (SettingsTab::Hotkeys, IconName::Keyboard, "快捷键", "快捷键"),
            (SettingsTab::Saves, IconName::Archive, "存档与备份", "存档"),
        ];
        let mut nav = div()
            .w(px(200.0))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p_3()
            .border_r_1()
            .border_color(p.border_subtle);
        for (idx, (tab, glyph, label, _short)) in items.iter().enumerate() {
            let tab = *tab;
            let glyph = *glyph;
            let active = self.settings_tab == tab;
            let color = if active { p.text } else { p.text_secondary };
            let icon_color = if active { p.accent_ink } else { p.muted };
            nav = nav.child(
                div()
                    .id(("settings-nav", idx))
                    .track_focus(&self.settings_nav_focus[idx])
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .h(px(36.0))
                    .rounded(px(6.0))
                    .text_size(px(type_scale::BODY))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(color)
                    .when(active, |s| s.bg(p.sidebar_accent))
                    .hover(|s| s.text_color(p.text))
                    .focus_visible(|s| s.border_1().border_color(p.accent_ink))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_settings_tab(tab, cx);
                        this.settings_focus_ready = true;
                        window.focus(&this.settings_nav_focus[idx], cx);
                    }))
                    .child(icon(glyph, 14.0, icon_color))
                    .child(*label),
            );
        }

        let toggle_row = |id: &'static str,
                          label: &'static str,
                          module: ModuleId,
                          focus: &FocusHandle,
                          cx: &mut Context<Self>| {
                let visible = !self.hidden_modules.contains(&module);
                let focus_click = focus.clone();
                let focus_key = focus.clone();
                setting_row_interactive(
                    setting_row(("mod-row", module as usize), p)
                        .track_focus(focus)
                        .py(px(7.0)),
                    p,
                )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&focus_click, cx);
                        this.toggle_settings_module(module, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                            cx.stop_propagation();
                            window.focus(&focus_key, cx);
                            this.toggle_settings_module(module, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(module.icon(), 13.0, p.muted))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .text_color(p.text)
                                    .child(label),
                            ),
                    )
                    .child(
                        Switch::new(id)
                            .with_size(Size::Medium)
                            .tab_stop(false)
                            .checked(visible)
                            .color(p.green),
                    )
            };

        let content: AnyElement = match self.settings_tab {
            SettingsTab::General => {
                let mut theme_seg = segmented_shell(p);
                for (idx, (lbl, mode)) in [("深色", ThemeMode::Dark), ("浅色", ThemeMode::Light)]
                    .into_iter()
                    .enumerate()
                {
                    let ent = cx.entity().clone();
                    theme_seg = theme_seg.child(seg_item_focus(
                        ("theme-mode-opt", idx),
                        lbl,
                        self.theme_mode == mode,
                        true,
                        p,
                        &self.settings_theme_focus[idx],
                        move |cx| {
                            ent.update(cx, |this, cx| this.set_theme_mode(mode, cx));
                        },
                    ));
                }
                div()
                    .flex()
                    .flex_col()
                    .child(settings_section("外观与游戏", p))
                    .child(
                        setting_row("settings-theme-row", p)
                            .anchor_scroll(Some(self.settings_general_anchors[0].clone()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(
                                        if self.theme_mode == ThemeMode::Dark {
                                            IconName::Moon
                                        } else {
                                            IconName::Sun
                                        },
                                        13.0,
                                        p.muted,
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("外观主题"),
                                    ),
                            )
                            .child(theme_seg),
                    )
                    .child(
                        setting_row_interactive(
                            setting_row("open-launch-from-settings", p)
                                .track_focus(&self.launch_row_focus)
                                .anchor_scroll(Some(self.settings_general_anchors[1].clone())),
                            p,
                        )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_launch_modal(cx);
                                this.modal_return_focus = Some(this.launch_row_focus.clone());
                                window.focus(&this.launch_row_focus, cx);
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    this.open_launch_modal(cx);
                                    this.modal_return_focus =
                                        Some(this.launch_row_focus.clone());
                                    window.focus(&this.launch_row_focus, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Gamepad2, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("游戏启动方式"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child(self.launch_mode.short_label())
                                    .child(icon(IconName::ChevronRight, 13.0, p.muted)),
                            ),
                    )
                    .child(settings_section("侧栏显示", p))
                    .child(
                        setting_row("settings-archive-row", p)
                            .py(px(7.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Archive, 13.0, p.accent))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("存档管理"),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded_sm()
                                    .bg(p.track)
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child("基础保障 · 始终开启"),
                            ),
                    )
                    .child(toggle_row(
                        "vis-items",
                        "物品生成",
                        ModuleId::ItemSpawner,
                        &self.settings_vis_items_focus,
                        cx,
                    )
                    .anchor_scroll(Some(self.settings_general_anchors[2].clone())))
                    .child(toggle_row(
                        "vis-boss",
                        "Boss 挑战",
                        ModuleId::BossRespawn,
                        &self.settings_vis_boss_focus,
                        cx,
                    )
                    .anchor_scroll(Some(self.settings_general_anchors[3].clone())))
                    .child(settings_section("桌面行为", p))
                    .child(
                        setting_row_interactive(
                            setting_row("autostart-row", p)
                                .track_focus(&self.settings_autostart_focus)
                                .anchor_scroll(Some(self.settings_general_anchors[4].clone()))
                                .py(px(7.0)),
                            p,
                        )
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.settings_autostart_focus, cx);
                                this.toggle_autostart(cx);
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    window.focus(&this.settings_autostart_focus, cx);
                                    this.toggle_autostart(cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Play, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("开机自启动"),
                                    ),
                            )
                            .child(
                                Switch::new("sw-autostart")
                                    .with_size(Size::Medium)
                                    .tab_stop(false)
                                    .checked(self.desktop.autostart_enabled)
                                    .color(p.green),
                            ),
                    )
                    .child({
                        let mut close_seg = segmented_shell(p);
                        for (idx, beh) in CloseBehavior::ALL.into_iter().enumerate() {
                            let ent = cx.entity().clone();
                            close_seg = close_seg.child(seg_item_focus(
                                ("close-beh-opt", idx),
                                beh.label(),
                                self.desktop.close_behavior == beh,
                                true,
                                p,
                                &self.settings_close_behavior_focus[idx],
                                move |cx| {
                                    ent.update(cx, |this, cx| {
                                        this.select_close_behavior(beh, cx);
                                    });
                                },
                            ));
                        }
                        control_row("settings-close-behavior-row", p)
                            .anchor_scroll(Some(self.settings_general_anchors[5].clone()))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .text_color(p.text)
                                    .child("关闭窗口时"),
                            )
                            .child(close_seg)
                    })
                    .child(
                        div()
                            .px_4()
                            .py(px(8.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child("窗口显隐快捷键")
                            .child(
                                self.hotkey_map
                                    .active_binding(crate::hotkeys::HotkeyAction::ToggleWindow)
                                    .unwrap_or("未绑定")
                                    .to_string(),
                            ),
                    )
                    .into_any_element()
            }
            SettingsTab::Trainer => {
                let mini_count = self
                    .trainer_view
                    .registry
                    .resolve_mini_toggles(&self.mini_toggles)
                    .len();
                let auto_mini_click_focus = self.settings_auto_mini_focus.clone();
                let mini_qsave_click_focus = self.settings_mini_qsave_focus.clone();

                div()
                    .flex()
                    .flex_col()
                    .child(self.memory_settings(p, cx))
                    .child(settings_section("迷你窗", p))
                    .child(
                        setting_row_interactive(
                            setting_row("auto-mini-row", p)
                                .track_focus(&self.settings_auto_mini_focus)
                                .anchor_scroll(Some(
                                    self.settings_trainer_anchors
                                        [5 + self.settings_memory_feature_focus.len()]
                                        .clone(),
                                ))
                                .min_h(px(62.0)),
                            p,
                        )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&auto_mini_click_focus, cx);
                                this.toggle_auto_mini_in_world(cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::PictureInPicture2, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("进入游戏自动切迷你窗"),
                                    ),
                            )
                            .child(
                                Switch::new("sw-auto-mini")
                                    .with_size(Size::Medium)
                                    .tab_stop(false)
                                    .checked(self.auto_mini_in_world)
                                    .color(p.green),
                            ),
                    )
                    .child(
                        setting_row_interactive(
                            setting_row("mini-qsave-row", p)
                                .track_focus(&self.settings_mini_qsave_focus)
                                .anchor_scroll(Some(
                                    self.settings_trainer_anchors
                                        [6 + self.settings_memory_feature_focus.len()]
                                        .clone(),
                                ))
                                .min_h(px(62.0)),
                            p,
                        )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&mini_qsave_click_focus, cx);
                                this.toggle_mini_quick_save(cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Save, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("迷你窗显示快捷保存图标"),
                                    ),
                            )
                            .child(
                                Switch::new("sw-mini-qsave")
                                    .with_size(Size::Medium)
                                    .tab_stop(false)
                                    .checked(self.mini_show_quick_save)
                                    .color(p.green),
                            ),
                    )
                    .child(
                        setting_row_interactive(
                            setting_row("open-mini-cfg-row", p)
                                .track_focus(&self.mini_cfg_row_focus)
                                .anchor_scroll(Some(
                                    self.settings_trainer_anchors
                                        [7 + self.settings_memory_feature_focus.len()]
                                        .clone(),
                                ))
                                .min_h(px(62.0)),
                            p,
                        )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_mini_cfg_modal(cx);
                                this.modal_return_focus = Some(this.mini_cfg_row_focus.clone());
                                window.focus(&this.mini_cfg_row_focus, cx);
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    this.open_mini_cfg_modal(cx);
                                    this.modal_return_focus =
                                        Some(this.mini_cfg_row_focus.clone());
                                    window.focus(&this.mini_cfg_row_focus, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Settings, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("自定义迷你窗功能"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child(format!("已选 {mini_count} 项"))
                                    .child(icon(IconName::ChevronRight, 13.0, p.muted)),
                            ),
                    )
                    .child(settings_section("敌情面板", p))
                    .child(
                        setting_row_interactive(
                            setting_row("open-hud-cfg-row", p)
                                .border_b_0()
                                .track_focus(&self.hud_cfg_row_focus)
                                .anchor_scroll(Some(
                                    self.settings_trainer_anchors
                                        [8 + self.settings_memory_feature_focus.len()]
                                        .clone(),
                                ))
                                .min_h(px(62.0)),
                            p,
                        )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_hud_cfg_modal(cx);
                                this.modal_return_focus = Some(this.hud_cfg_row_focus.clone());
                                window.focus(&this.hud_cfg_row_focus, cx);
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    this.open_hud_cfg_modal(cx);
                                    this.modal_return_focus =
                                        Some(this.hud_cfg_row_focus.clone());
                                    window.focus(&this.hud_cfg_row_focus, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(IconName::Swords, 13.0, p.muted))
                                    .child(
                                        div()
                                            .text_size(px(type_scale::BODY))
                                            .text_color(p.text)
                                            .child("敌情面板设置"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(type_scale::META))
                                    .text_color(p.muted)
                                    .child(if self.hud_cfg.enabled {
                                        "已开启"
                                    } else {
                                        "已关闭"
                                    })
                                    .child(icon(IconName::ChevronRight, 13.0, p.muted)),
                            ),
                    )
                    .into_any_element()
            }
            SettingsTab::Hotkeys => self.hotkeys_pane(p, cx).into_any_element(),
            SettingsTab::Saves => self.settings_saves_tab(p, cx),
        };

        let mut top_tabs = segmented_shell(p).flex_wrap().items_center();
        for (idx, (tab, _glyph, _label, short)) in items.iter().enumerate() {
            let tab = *tab;
            let ent = cx.entity().clone();
            top_tabs = top_tabs.child(seg_tab_focus(
                ("settings-top-tab", idx),
                *short,
                self.settings_tab == tab,
                true,
                p,
                &self.settings_nav_focus[idx],
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.select_settings_tab(tab, cx);
                        this.settings_focus_ready = false;
                        cx.refresh_windows();
                    });
                },
            ));
        }

        let page_header = div()
            .h(px(52.0))
            .flex_shrink_0()
            .px(px(20.0))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon(IconName::Settings2, 16.0, p.text_secondary))
                    .child(
                        div()
                            .text_size(px(type_scale::SECTION))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text)
                            .child("设置"),
                    ),
            )
            .child(
                icon_button("settings-page-close", IconName::X, p)
                    .tooltip(|w, cx| simple_tooltip("关闭设置", w, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.close_settings(cx))),
            );

        let scroll_handle = self.settings_scroll_handles[self.settings_tab as usize].clone();
        let content_pane = div()
            .id(("settings-pane", self.settings_tab as usize))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(("settings-scroll", self.settings_tab as usize))
                    .track_scroll(&scroll_handle)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .vertical_scrollbar(&scroll_handle)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(920.0))
                            .mx_auto()
                            .px(px(if wide { 12.0 } else { 4.0 }))
                            .pt(px(6.0))
                            .pb(px(18.0))
                            .child(content),
                    ),
            );

        let inner = if wide {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(nav)
                .child(content_pane)
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(12.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(p.border_subtle)
                        .child(top_tabs),
                )
                .child(content_pane)
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(p.bg)
            .child(page_header)
            .child(inner)
    }

    pub(super) fn night_boss_modal(
        &self,
        pending: &crate::panels::bosses::PendingNightBoss,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = &self.snap.telemetry;
        let name = pending.name.clone();
        let (session, boss, rematch) = (pending.session, pending.boss, pending.rematch);
        let ent_cancel = cx.entity().clone();
        let ent_confirm = cx.entity().clone();

        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_4()
                    .py(px(14.0))
                    .text_size(px(type_scale::CONTROL))
                    .text_color(p.text_secondary)
                    .child(format!(
                        "「{name}」仅在夜晚出现，当前已锁定时间为 {:02}:{:02}。需要将锁定时间调整为夜晚（22:00）才能出现该 Boss，后续可手动调回其他时间。",
                        t.time_hour, t.time_minute
                    )),
            )
            .child(
                modal_footer(p)
                    .justify_end()
                    .child(
                        dialog_btn(
                            "night-boss-cancel",
                            "取消",
                            DialogTone::Secondary,
                            true,
                            p,
                            move |cx| {
                                ent_cancel.update(cx, |this, cx| {
                                    this.pending_night_boss = None;
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_primary_focus),
                    )
                    .child(
                        dialog_btn(
                            "night-boss-confirm",
                            "调整为夜晚并继续",
                            DialogTone::Primary,
                            true,
                            p,
                            move |cx| {
                                ent_confirm.update(cx, |this, cx| {
                                    this.pending_night_boss = None;
                                    if !this.snap.connected || !this.snap.telemetry.in_world {
                                        cx.notify();
                                        return;
                                    }
                                    this.client.challenge(session,boss,rematch,true);
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_confirm_focus),
                    ),
            );

        self.modal_backdrop(
            "night-boss-modal",
            ModalSize::Compact,
            IconName::Moon,
            p.night_badge,
            "需要夜晚时间",
            body,
            p,
            |this, _| this.pending_night_boss = None,
            cx,
        )
    }
}
