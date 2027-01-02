use crate::shell::type_scale;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::theme::ThemeMode;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::ui::{Palette, count_active_mods, icon, simple_tooltip, topbar_btn, topbar_icon_btn};
use super::{AppShell, ModuleId};

impl AppShell {
    pub(super) fn nav_item(
        &self,
        id: &'static str,
        module: ModuleId,
        compact: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.active_module == module;
        let mut el = div()
            .id(id)
            .flex()
            .items_center()
            .rounded(px(6.0))
            .border_1()
            .border_color(if active {
                p.border
            } else {
                rgba(0x00000000).into()
            })
            .bg(if active {
                p.sidebar_accent
            } else {
                rgba(0x00000000).into()
            })
            .text_color(if active { p.text } else { p.text_secondary })
            .hover(|s| s.text_color(p.text))
            .active(|s| s.bg(if active {
                p.sidebar_accent.blend(rgba(0x0000000d).into())
            } else {
                rgba(0x00000010).into()
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.show_settings_modal {
                    this.close_settings(cx);
                    this.settings_return_to_gear = false;
                }
                this.navigate(module);
                cx.notify();
            }));

        if compact {
            el = el
                .justify_center()
                .size(px(34.0))
                .tooltip(move |w, cx| simple_tooltip(module.title(), w, cx))
                .child(icon(
                    module.icon(),
                    15.0,
                    if active { p.accent_ink } else { p.muted },
                ));
        } else {
            el = el
                .h(px(36.0))
                .gap(px(9.0))
                .px(px(10.0))
                .child(icon(
                    module.icon(),
                    15.0,
                    if active { p.accent_ink } else { p.muted },
                ))
                .child(
                    div()
                        .text_size(px(type_scale::BODY))
                        .whitespace_nowrap()
                        .font_weight(FontWeight::NORMAL)
                        .child(module.title()),
                );
        }
        el
    }

    pub(super) fn render_sidebar(
        &self,
        sidebar_w: f32,
        compact_sidebar: bool,
        connected: bool,
        in_world: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (dot_color, status_text) = if !connected {
            (p.amber, "等待游戏启动")
        } else if in_world {
            (p.green, "已连接 · 游戏中")
        } else {
            (p.amber, "已连接 · 读取中")
        };

        let mut primary_nav = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(compact_sidebar, |d| d.items_center());
        primary_nav = primary_nav.child(self.nav_item(
            "nav-trainer",
            ModuleId::Trainer,
            compact_sidebar,
            p,
            cx,
        ));

        if !self.hidden_modules.contains(&ModuleId::ItemSpawner) {
            primary_nav = primary_nav.child(self.nav_item(
                "nav-items",
                ModuleId::ItemSpawner,
                compact_sidebar,
                p,
                cx,
            ));
        }
        if !self.hidden_modules.contains(&ModuleId::BossRespawn) {
            primary_nav = primary_nav.child(self.nav_item(
                "nav-boss",
                ModuleId::BossRespawn,
                compact_sidebar,
                p,
                cx,
            ));
        }
        // SaveVault is a non-hideable foundational module in the primary group.
        primary_nav = primary_nav.child(self.nav_item(
            "nav-saves",
            ModuleId::SaveVault,
            compact_sidebar,
            p,
            cx,
        ));

        if compact_sidebar {
            return div()
                .w(px(sidebar_w))
                .flex_shrink_0()
                .h_full()
                .bg(p.sidebar)
                .border_r_1()
                .border_color(p.sidebar_border)
                .py_3()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(primary_nav)
                .child(div().flex_1())
                .child({
                    let mut btn = div()
                        .id("btn-start-game-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .tooltip(move |w, cx| {
                            simple_tooltip(
                                if connected { "游戏运行中" } else { "开始游戏" },
                                w,
                                cx,
                            )
                        });
                    if connected {
                        btn = btn
                            .bg(p.green_soft)
                            .border_1()
                            .border_color(p.green_border)
                            .child(div().size(px(7.0)).rounded_full().bg(p.green));
                    } else {
                        btn = btn
                            .bg(p.accent)
                            .border_1()
                            .border_color(rgba(0x00000000))
                            .track_focus(&self.start_game_focus)
                            .focus_visible(|s| s.border_color(p.primary_fg))
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.start_game(cx)))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if event.keystroke.key == "enter" || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    this.start_game(cx);
                                }
                            }))
                            .child(icon(IconName::Play, 13.0, p.primary_fg));
                    }
                    btn
                })
                .child(
                    div()
                        .id("footer-launch-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(rgba(0x00000000))
                        .track_focus(&self.launch_switcher_focus)
                        .focus_visible(|s| s.border_color(p.accent_ink))
                        .tooltip(|w, cx| simple_tooltip("切换启动方式", w, cx))
                        .hover(|s| s.bg(p.sidebar_accent))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_launch_modal(cx);
                            this.modal_return_focus = Some(this.launch_switcher_focus.clone());
                        }))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                                cx.stop_propagation();
                                this.open_launch_modal(cx);
                                this.modal_return_focus = Some(this.launch_switcher_focus.clone());
                            }
                        }))
                        .child(icon(IconName::ArrowLeftRight, 15.0, p.text_secondary)),
                );
        }

        div()
            .w(px(sidebar_w))
            .flex_shrink_0()
            .h_full()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.sidebar_border)
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(primary_nav)
            .child(div().flex_1())
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("sidebar-launch-switcher")
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px(px(5.0))
                            .py(px(4.0))
                            .rounded_md()
                            .border_1()
                            .border_color(rgba(0x00000000))
                            .track_focus(&self.launch_switcher_focus)
                            .focus_visible(|s| s.border_color(p.accent_ink))
                            .hover(|s| s.bg(p.surface_hover))
                            .active(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_launch_modal(cx);
                                this.modal_return_focus = Some(this.launch_switcher_focus.clone());
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if event.keystroke.key == "enter" || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    this.open_launch_modal(cx);
                                    this.modal_return_focus =
                                        Some(this.launch_switcher_focus.clone());
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(div().size(px(6.0)).rounded_full().bg(dot_color))
                                            .child(
                                                div()
                                                    .text_size(px(type_scale::CONTROL))
                                                    .whitespace_nowrap()
                                                    .font_weight(FontWeight::NORMAL)
                                                    .text_color(p.text)
                                                    .child(self.launch_mode.short_label()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .pl(px(12.0))
                                            .text_size(px(type_scale::CONTROL))
                                            .whitespace_nowrap()
                                            .text_color(p.muted)
                                            .child(status_text),
                                    ),
                            )
                            .child(icon(IconName::ArrowLeftRight, 13.0, p.muted)),
                    )
                    .child({
                        let mut btn = div()
                            .id("btn-start-game")
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .h(px(30.0))
                            .rounded(px(6.0))
                            .text_size(px(type_scale::CONTROL))
                            .whitespace_nowrap()
                            .font_weight(FontWeight::NORMAL);

                        if connected {
                            btn = btn
                                .bg(p.green_soft)
                                .border_1()
                                .border_color(p.green_border)
                                .text_color(p.green)
                                .child(div().size(px(6.0)).rounded_full().bg(p.green))
                                .child("游戏运行中");
                        } else if self.launching {
                            btn = btn
                                .bg(p.surface_active)
                                .text_color(p.text_secondary)
                                .child("正在启动…");
                        } else {
                            btn = btn
                                .bg(p.accent)
                                .text_color(p.primary_fg)
                                .border_1()
                                .border_color(rgba(0x00000000))
                                .track_focus(&self.start_game_focus)
                                .focus_visible(|s| s.border_color(p.primary_fg))
                                .hover(|s| s.bg(p.accent_hover))
                                .active(|s| s.bg(p.accent_active))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_game(cx);
                                }))
                                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                    if event.keystroke.key == "enter"
                                        || event.keystroke.key == "space"
                                    {
                                        cx.stop_propagation();
                                        this.start_game(cx);
                                    }
                                }))
                                .child(icon(IconName::Play, 12.0, p.primary_fg))
                                .child("开始游戏");
                        }
                        btn
                    }),
            )
    }

    pub(super) fn render_header(
        &self,
        width: f32,
        maximized: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = div()
            .id("sidebar-theme-btn")
            .size(px(28.))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgba(0x00000000))
            .flex()
            .items_center()
            .justify_center()
            .tooltip(|w, cx| simple_tooltip("切换主题", w, cx))
            .hover(|s| s.bg(p.surface_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                let next = if this.theme_mode == ThemeMode::Dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                this.set_theme_mode(next, cx);
            }))
            .child(icon(
                if self.theme_mode == ThemeMode::Dark {
                    IconName::Sun
                } else {
                    IconName::Moon
                },
                15.,
                p.muted,
            ));
        let settings = div()
            .id("settings-btn")
            .size(px(28.))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgba(0x00000000))
            .flex()
            .items_center()
            .justify_center()
            .tooltip(|w, cx| simple_tooltip("设置", w, cx))
            .track_focus(&self.settings_gear_focus)
            .when(self.show_settings_modal, |s| s.bg(p.sidebar_accent))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                if this.settings_gear_hovered != *hovered {
                    this.settings_gear_hovered = *hovered;
                    cx.notify();
                }
            }))
            .hover(|s| s.bg(p.surface_hover))
            .focus_visible(|s| s.border_color(p.accent_ink))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.show_settings_modal {
                    this.close_settings(cx);
                } else {
                    this.open_settings_modal(cx);
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                    cx.stop_propagation();
                    if this.show_settings_modal {
                        this.close_settings(cx);
                    } else {
                        this.open_settings_modal(cx);
                    }
                }
            }))
            .child(icon(
                IconName::Settings2,
                15.,
                if self.show_settings_modal {
                    p.accent_ink
                } else {
                    p.muted
                },
            ));
        let mini = super::ui::icon_button("btn-enter-mini", IconName::PictureInPicture2, p)
            .tooltip(|w, cx| simple_tooltip("迷你窗", w, cx))
            .on_click(cx.listener(|this, _, window, cx| this.set_mini_mode(true, window, cx)));
        let search_w = search_width(width);
        let query_empty = self.search_query.is_empty();
        let drag = || {
            div()
                .h_full()
                .flex_1()
                .window_control_area(WindowControlArea::Drag)
        };
        div()
            .flex()
            .items_center()
            .h(px(48.))
            .flex_shrink_0()
            .bg(p.topbar)
            .border_b_1()
            .border_color(p.border)
            .child(
                drag()
                    .flex()
                    .items_center()
                    .child(div().w(px(8.)))
                    .gap(px(8.))
                    .child(img("app.png").size(px(24.)))
                    .child(crate::APP_TITLE),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(search_w))
                    .on_mouse_down_out(super::ui::blur_input_on_outside_press(&self.search_input))
                    .flex()
                    .items_center()
                    .child(
                        Input::new(&self.search_input)
                            .with_size(Size::Medium)
                            .h(px(32.))
                            .cleanable(true)
                            .when(query_empty, |input| {
                                input.suffix(
                                    div()
                                        .h(px(20.))
                                        .px(px(4.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(p.border_strong)
                                        .bg(p.raised)
                                        .flex()
                                        .items_center()
                                        .text_size(px(type_scale::META))
                                        .line_height(px(18.))
                                        .whitespace_nowrap()
                                        .text_color(p.muted)
                                        .child("Ctrl+F"),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(drag())
                    .child(theme)
                    .child(settings)
                    .child(mini)
                    .child(
                        div()
                            .w(px(12.))
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(caption_button(
                        "minimize",
                        WindowControlArea::Min,
                        "\u{e921}",
                        p,
                    ))
                    .child(caption_button(
                        "maximize",
                        WindowControlArea::Max,
                        if maximized { "\u{e923}" } else { "\u{e922}" },
                        p,
                    ))
                    .child(caption_button(
                        "close",
                        WindowControlArea::Close,
                        "\u{e8bb}",
                        p,
                    )),
            )
    }

    pub(super) fn trainer_toolbar(
        &self,
        main_w: f32,
        pad_x: f32,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let compact_actions = main_w < 520.0;
        let mut header = div()
            .flex_shrink_0()
            .h(px(40.0))
            .px(px(pad_x))
            .bg(p.topbar)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().min_w(px(4.0)));
        let only = self.trainer_view.active_only;
        let active_count = count_active_mods(&self.snap);
        let filter_label = if main_w < 680.0 {
            "仅看已开启".to_string()
        } else {
            format!("仅看已开启 ({active_count})")
        };
        let mut filter = div()
            .id("only-active")
            .flex_shrink_0()
            .whitespace_nowrap()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(px(32.0))
            .px(px(if compact_actions { 0.0 } else { 9.0 }))
            .when(compact_actions, |d| d.w(px(32.0)))
            .rounded(px(6.0))
            .border_1()
            .border_color(if only {
                p.accent_border
            } else {
                rgba(0x00000000).into()
            })
            .bg(if only {
                p.accent_soft
            } else {
                rgba(0x00000000).into()
            })
            .text_size(px(type_scale::CONTROL))
            .font_weight(FontWeight::NORMAL)
            .text_color(if only { p.accent_ink } else { p.text_secondary })
            .track_focus(&self.trainer_actions_focus[0])
            .focus_visible(|s| s.border_color(p.accent_ink))
            .tooltip(|w, cx| simple_tooltip("仅看已开启", w, cx))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                if this.trainer_filter_hovered != *hovered {
                    this.trainer_filter_hovered = *hovered;
                    cx.notify();
                }
            }))
            .hover(move |s| {
                s.bg(if only {
                    p.active_cell_hover
                } else {
                    p.surface_hover
                })
            })
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.trainer_actions_focus[0], cx);
                this.trainer_view.active_only = !this.trainer_view.active_only;
                this.trainer_view.active_collapsed.clear();
                cx.notify();
            }))
            .child(icon(
                IconName::ListFilter,
                14.0,
                if only { p.accent_ink } else { p.muted },
            ));
        if !compact_actions {
            filter = filter.child(filter_label);
        }
        header = header.child(filter);

        let reset_label = if active_count > 0 {
            format!("还原全部 ({active_count})")
        } else {
            "还原全部".to_string()
        };
        let ent_reset = cx.entity().clone();
        let reset_btn = if compact_actions {
            topbar_icon_btn(
                "btn-reset-page",
                IconName::RotateCcw,
                active_count > 0,
                p,
                &self.trainer_actions_focus[1],
                move |cx| {
                    ent_reset.update(cx, |this, cx| {
                        this.client.run_action_with_toast(
                            er_protocol::ActionCommand::RollbackAll,
                            "已还原全部修改",
                        );
                        cx.notify();
                    });
                },
            )
            .into_any_element()
        } else {
            topbar_btn(
                "btn-reset-page",
                Some(IconName::RotateCcw),
                reset_label,
                active_count > 0,
                p,
                &self.trainer_actions_focus[1],
                move |cx| {
                    ent_reset.update(cx, |this, cx| {
                        this.client.run_action_with_toast(
                            er_protocol::ActionCommand::RollbackAll,
                            "已还原全部修改",
                        );
                        cx.notify();
                    });
                },
            )
            .into_any_element()
        };
        header = header.child(
            div()
                .id("reset-page-tip")
                .flex_shrink_0()
                .on_hover(cx.listener(|this, hovered, _, cx| {
                    if this.trainer_reset_hovered != *hovered {
                        this.trainer_reset_hovered = *hovered;
                        cx.notify();
                    }
                }))
                .tooltip(|w, cx| simple_tooltip("还原全部临时修改，保留存档和设置", w, cx))
                .child(reset_btn),
        );
        header
    }
}

// Keep both sides equally wide, including the three system controls.
fn search_width(width: f32) -> f32 {
    (width - 2. * (3. * 28. + 12. + 3. * 46. + 12.)).clamp(96., 320.)
}

fn caption_button(
    id: &'static str,
    area: WindowControlArea,
    glyph: &'static str,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(46.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .window_control_area(area)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .font_family("Segoe MDL2 Assets")
        .text_size(px(10.))
        .text_color(p.text)
        .hover(move |s| {
            if id == "close" {
                s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
            } else {
                s.bg(p.surface_hover)
            }
        })
        .child(glyph)
}

#[cfg(test)]
mod tests {
    #[test]
    fn centered_search_leaves_room_for_all_window_controls() {
        for w in [760., 800., 1060., 1440.] {
            let search = super::search_width(w);
            assert!((w - search) / 2. >= 3. * 28. + 12. + 3. * 46.);
            assert!((260.0..=320.0).contains(&search));
        }
        assert_eq!(super::search_width(1060.), 320.);
    }
}
