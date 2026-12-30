use er_protocol::ActionCommand;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::theme::ThemeMode;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::ui::{Palette, action_btn, count_active_mods, icon};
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
            .rounded_md()
            .bg(if active {
                p.sidebar_accent
            } else {
                rgba(0x00000000).into()
            })
            .text_color(if active { p.text } else { p.text_secondary })
            .hover(|s| s.bg(p.sidebar_accent).text_color(p.text))
            .active(|s| s.bg(p.surface_active))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_module = module;
                this.ensure_module_cache(module);
                this.client
                    .set_boss_tab_active(module == ModuleId::BossRespawn && !this.mini_mode);
                cx.notify();
            }));

        if compact {
            el = el.justify_center().size(px(34.0)).child(icon(
                module.icon(),
                15.0,
                if active { p.accent } else { p.muted },
            ));
        } else {
            el = el
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(6.0))
                .child(icon(
                    module.icon(),
                    14.0,
                    if active { p.accent } else { p.muted },
                ))
                .child(
                    div()
                        .text_sm()
                        .whitespace_nowrap()
                        .font_weight(if active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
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
        if !compact_sidebar {
            primary_nav = primary_nav.child(
                div()
                    .px(px(10.0))
                    .pb_1()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child("常用"),
            );
        }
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

        let has_ext = !self.hidden_modules.contains(&ModuleId::SaveVault)
            || !self.hidden_modules.contains(&ModuleId::ModManager)
            || !self.hidden_modules.contains(&ModuleId::Compendium);

        let mut ext_nav = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(compact_sidebar, |d| {
                d.items_center().pt_1().border_t_1().border_color(p.border)
            });
        if has_ext {
            if !compact_sidebar {
                ext_nav = ext_nav.child(
                    div()
                        .px(px(10.0))
                        .pt_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .child("工具"),
                );
            }
            if !self.hidden_modules.contains(&ModuleId::SaveVault) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-saves",
                    ModuleId::SaveVault,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
            if !self.hidden_modules.contains(&ModuleId::ModManager) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-mods",
                    ModuleId::ModManager,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
            if !self.hidden_modules.contains(&ModuleId::Compendium) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-comp",
                    ModuleId::Compendium,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
        }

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
                .child(
                    div()
                        .size(px(26.0))
                        .mb_1()
                        .rounded_md()
                        .bg(p.accent_soft)
                        .border_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(IconName::Flame, 14.0, p.accent)),
                )
                .child(primary_nav)
                .child(ext_nav)
                .child(div().flex_1())
                .child({
                    let mut btn = div()
                        .id("btn-start-game-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center();
                    if connected {
                        btn = btn
                            .bg(p.green_soft)
                            .border_1()
                            .border_color(p.green_border)
                            .child(div().size(px(7.0)).rounded_full().bg(p.green));
                    } else {
                        btn = btn
                            .bg(p.accent)
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.start_game(cx)))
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
                        .hover(|s| s.bg(p.sidebar_accent))
                        .on_click(cx.listener(|this, _, _, cx| this.open_launch_modal(cx)))
                        .child(icon(IconName::ArrowLeftRight, 15.0, p.text_secondary)),
                )
                .child(
                    div()
                        .id("footer-settings-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(p.sidebar_accent))
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings_modal(cx)))
                        .child(icon(IconName::Settings2, 15.0, p.text_secondary)),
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(6.0))
                    .py_1()
                    .mb_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .size(px(20.0))
                                    .rounded_md()
                                    .bg(p.accent_soft)
                                    .border_1()
                                    .border_color(p.border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(IconName::Flame, 12.0, p.accent)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child("ER-Toolkit"),
                            ),
                    )
                    .child(
                        div()
                            .id("sidebar-theme-btn")
                            .size(px(22.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.sidebar_accent))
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
                                13.0,
                                p.text_secondary,
                            )),
                    ),
            )
            .child(primary_nav)
            .child(ext_nav)
            .child(div().flex_1())
            .child(
                div()
                    .p(px(8.0))
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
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
                            .hover(|s| s.bg(p.surface_hover))
                            .active(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| this.open_launch_modal(cx)))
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
                                            .child(
                                                div()
                                                    .size(px(6.0))
                                                    .rounded_full()
                                                    .bg(dot_color),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .whitespace_nowrap()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text)
                                                    .child(self.launch_mode.short_label()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .pl(px(12.0))
                                            .text_xs()
                                            .whitespace_nowrap()
                                            .text_color(p.muted)
                                            .child(status_text),
                                    ),
                            )
                            .child(icon(IconName::ArrowLeftRight, 12.0, p.muted)),
                    )
                    .child({
                        let mut btn = div()
                            .id("btn-start-game")
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .h(px(28.0))
                            .rounded_md()
                            .text_xs()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM);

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
                                .hover(|s| s.bg(p.accent_hover))
                                .active(|s| s.bg(p.accent_active))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_game(cx);
                                }))
                                .child(icon(IconName::Play, 11.0, p.primary_fg))
                                .child("开始游戏");
                        }
                        btn
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(2.0))
                            .child(
                                div()
                                    .id("footer-hotkey-chip")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .px(px(4.0))
                                    .py(px(2.0))
                                    .rounded_sm()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_settings_modal(cx)),
                                    )
                                    .child(icon(IconName::Keyboard, 11.0, p.muted))
                                    .child(
                                        div()
                                            .text_xs()
                                            .whitespace_nowrap()
                                            .text_color(p.muted)
                                            .child(self.hotkey_mode.footer_label()),
                                    ),
                            )
                            .child(
                                div()
                                    .id("footer-settings-btn")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .px(px(5.0))
                                    .py(px(2.0))
                                    .rounded_sm()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_settings_modal(cx)),
                                    )
                                    .child(icon(IconName::Settings2, 11.0, p.text_secondary))
                                    .child(
                                        div()
                                            .text_xs()
                                            .whitespace_nowrap()
                                            .text_color(p.text_secondary)
                                            .child("设置"),
                                    ),
                            ),
                    ),
            )
    }

    pub(super) fn render_header(
        &self,
        main_w: f32,
        pad_x: f32,
        connected: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active_count = count_active_mods(&self.snap);
        let reset_label = if active_count > 0 {
            format!("还原 ({active_count})")
        } else {
            "还原".to_string()
        };
        let c_reset = self.client.clone();
        let ent_fold = cx.entity().clone();
        let compact_fold = main_w < 580.0;
        let compact_mini = main_w < 480.0;

        let mut header = div()
            .flex_shrink_0()
            .h(px(46.0))
            .px(px(pad_x))
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(self.active_module.icon(), 14.0, p.accent))
                    .child(
                        div()
                            .text_sm()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(self.active_module.title()),
                    ),
            )
            .child(div().flex_1().min_w(px(6.0)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(110.0))
                    .max_w(px(230.0))
                    .child(
                        Input::new(&self.search_input)
                            .with_size(Size::Small)
                            .cleanable(true),
                    ),
            )
            .child({
                let mut mini_btn = div()
                    .id("btn-enter-mini")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(if compact_mini { 6.0 } else { 8.0 }))
                    .py(px(if compact_mini { 4.5 } else { 3.5 }))
                    .rounded_md()
                    .border_1()
                    .border_color(p.border_strong)
                    .bg(p.surface)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .hover(|s| s.bg(p.surface_hover))
                    .active(|s| s.bg(p.surface_active))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_mini_mode(true, window, cx);
                    }))
                    .child(icon(IconName::PictureInPicture2, 12.0, p.text_secondary));
                if !compact_mini {
                    mini_btn = mini_btn.child("迷你");
                }
                mini_btn
            });

        if self.active_module == ModuleId::Trainer {
            if compact_fold {
                header = header.child(
                    div()
                        .id("btn-fold-all")
                        .flex_shrink_0()
                        .px(px(6.0))
                        .py(px(4.5))
                        .rounded_md()
                        .border_1()
                        .border_color(p.border_strong)
                        .bg(p.surface)
                        .hover(|s| s.bg(p.surface_hover))
                        .active(|s| s.bg(p.surface_active))
                        .on_click(move |_, _, cx| {
                            ent_fold.update(cx, |this, cx| this.toggle_fold_all(cx));
                        })
                        .child(icon(IconName::ChevronsUpDown, 12.0, p.text_secondary)),
                );
            } else {
                header = header.child(action_btn(
                    "btn-fold-all",
                    Some(IconName::ChevronsUpDown),
                    "全部折/展",
                    true,
                    p,
                    move |cx| {
                        ent_fold.update(cx, |this, cx| this.toggle_fold_all(cx));
                    },
                ));
            }
        }

        header.child(action_btn(
            "btn-reset-all",
            Some(IconName::RotateCcw),
            reset_label,
            connected,
            p,
            move |_| {
                c_reset.run_action_with_toast(ActionCommand::RollbackAll, "已还原全部修改");
            },
        ))
    }
}
