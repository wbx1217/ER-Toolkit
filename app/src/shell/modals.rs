use std::time::Duration;

use er_protocol::ActionCommand;
use er_trainer_core::FeatureRegistry;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::theme::ThemeMode;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::config::HUD_LAYOUT_FIELDS;

use crate::hotkeys::HotkeyMode;
use crate::launcher::{self, LaunchMode};
use crate::win32;

use super::mini::mini_window_size;
use super::ui::{Palette, action_btn, icon, seg_item, segmented_shell};
use super::{AppShell, ModuleId};

impl AppShell {
    #[allow(clippy::too_many_arguments)]
    fn modal_backdrop(
        &self,
        id_prefix: &'static str,
        width: f32,
        header_icon: IconName,
        icon_color: Hsla,
        title: &'static str,
        body: impl IntoElement,
        p: Palette,
        on_close: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on_close_x = std::rc::Rc::new(on_close);
        let on_close_bg = std::rc::Rc::clone(&on_close_x);
        let card = div()
            .id((id_prefix, 1usize))
            .w(px(width))
            .max_w(relative(0.92))
            .rounded(px(8.0))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .rounded_tl(px(7.0))
                    .rounded_tr(px(7.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.sidebar)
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
                            .child(icon(header_icon, 14.0, icon_color))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .id((id_prefix, 2usize))
                            .p_1()
                            .rounded_sm()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_close_x(this, cx);
                                cx.notify();
                            }))
                            .child(icon(IconName::X, 13.0, p.muted)),
                    ),
            )
            .child(body);

        let card_el: AnyElement = if win32::animations_enabled() {
            let seq = self.modal_seq;
            card.with_animation(
                (id_prefix, seq),
                Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                |el, delta| el.opacity(0.6 + 0.4 * delta),
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        div()
            .id((id_prefix, 0usize))
            .absolute()
            .inset_0()
            .occlude()
            .bg(p.backdrop)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    on_close_bg(this, cx);
                    cx.notify();
                }),
            )
            .child(card_el)
    }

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
                if selected {
                    right = right.child(icon(IconName::Check, 14.0, p.accent));
                }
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
                    .when(is_last, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
                    .bg(if selected {
                        p.surface_hover
                    } else {
                        p.popover
                    })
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

        self.modal_backdrop(
            "launch-modal",
            440.0,
            IconName::Gamepad2,
            p.text_secondary,
            "启动与切换游戏",
            rows,
            p,
            |this, _| this.show_launch_modal = false,
            cx,
        )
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
                    .py(px(7.5))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.hidden_modules.contains(&module) {
                            this.hidden_modules.remove(&module);
                            this.ensure_module_cache(module);
                        } else {
                            this.hidden_modules.insert(module);
                            if this.active_module == module {
                                this.active_module = ModuleId::Trainer;
                                this.client.set_boss_tab_active(false);
                            }
                        }
                        if module == ModuleId::ItemSpawner {
                            this.client
                                .set_item_tab_enabled(!this.hidden_modules.contains(&module));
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

        let mut theme_seg = segmented_shell(p);
        for (idx, (lbl, mode)) in [("深色", ThemeMode::Dark), ("浅色", ThemeMode::Light)]
            .into_iter()
            .enumerate()
        {
            let ent = cx.entity().clone();
            theme_seg = theme_seg.child(seg_item(
                ("theme-mode-opt", idx),
                lbl,
                self.theme_mode == mode,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| this.set_theme_mode(mode, cx));
                },
            ));
        }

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
            "Alt+Backspace 还原 · Alt+M 显隐"
        };
        let mini_count = self
            .trainer_view
            .registry
            .resolve_mini_toggles(&self.mini_toggles)
            .len();

        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_4()
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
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
                            .child(div().text_sm().text_color(p.text).child("外观主题")),
                    )
                    .child(theme_seg),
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
                    .py(px(7.5))
                    .border_b_1()
                    .border_color(p.border_subtle)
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
                    .id("open-mini-cfg-row")
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_4()
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings_modal = false;
                        this.open_mini_cfg_modal(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::Settings, 13.0, p.muted))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.text)
                                    .child("自定义迷你窗功能…"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_xs()
                            .text_color(p.muted)
                            .child(format!("已选 {mini_count} 项"))
                            .child(icon(IconName::ChevronRight, 13.0, p.muted)),
                    ),
            )
            .child(
                div()
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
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

        self.modal_backdrop(
            "settings-modal",
            440.0,
            IconName::Settings2,
            p.text_secondary,
            "设置",
            body,
            p,
            |this, _| this.show_settings_modal = false,
            cx,
        )
    }

    pub(super) fn mini_config_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let candidates = self.trainer_view.registry.all_mini_candidates();
        let selected_count = self
            .trainer_view
            .registry
            .resolve_mini_toggles(&self.mini_toggles)
            .len();
        let (est_w, est_h) = mini_window_size(
            selected_count,
            self.mini_show_speed,
            self.mini_show_damage,
            self.mini_show_slots,
        );

        let ent_p6 = cx.entity().clone();
        let ent_p12 = cx.entity().clone();
        let ent_p15 = cx.entity().clone();
        let presets = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(action_btn("mini-pre-6", None, "精简 6", true, p, move |cx| {
                ent_p6.update(cx, |this, cx| {
                    this.mini_toggles = vec![1, 2, 3, 4, 7, 24];
                    this.mini_show_speed = false;
                    this.mini_show_damage = false;
                    this.mini_show_slots = true;
                    this.persist_config();
                    cx.notify();
                });
            }))
            .child(action_btn("mini-pre-12", None, "推荐 12", true, p, move |cx| {
                ent_p12.update(cx, |this, cx| {
                    this.mini_toggles = FeatureRegistry::default_mini_ids();
                    this.mini_show_speed = true;
                    this.mini_show_damage = true;
                    this.mini_show_slots = true;
                    this.persist_config();
                    cx.notify();
                });
            }))
            .child(action_btn("mini-pre-15", None, "全功能 15", true, p, move |cx| {
                ent_p15.update(cx, |this, cx| {
                    this.mini_toggles =
                        vec![1, 2, 3, 4, 7, 10, 9, 24, 25, 16, 33, 15, 8, 5, 11];
                    this.mini_show_speed = true;
                    this.mini_show_damage = true;
                    this.mini_show_slots = true;
                    this.persist_config();
                    cx.notify();
                });
            }));

        let mut grid = div().flex().flex_col().gap(px(5.0));
        for chunk in candidates.chunks(3) {
            let mut row = div().flex().gap(px(5.0));
            for c_idx in 0..3 {
                if let Some(spec) = chunk.get(c_idx) {
                    let raw_id = spec.id.0;
                    let checked = self.mini_toggles.contains(&raw_id);
                    let lbl = spec.mini_label.unwrap_or(spec.title);
                    row = row.child(
                        div()
                            .id(("mcfg-item", raw_id as usize))
                            .flex_1()
                            .min_w_0()
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded_md()
                            .border_1()
                            .border_color(if checked {
                                rgba(0x00000000).into()
                            } else {
                                p.border
                            })
                            .bg(if checked {
                                p.active_cell_bg
                            } else {
                                p.surface
                            })
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .hover(|s| {
                                s.bg(if checked {
                                    p.active_cell_hover
                                } else {
                                    p.surface_hover
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pos) =
                                    this.mini_toggles.iter().position(|&id| id == raw_id)
                                {
                                    this.mini_toggles.remove(pos);
                                } else {
                                    this.mini_toggles.push(raw_id);
                                }
                                this.persist_config();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(7.0))
                                    .rounded_full()
                                    .bg(if checked { p.green } else { p.border_strong }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if checked {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if checked { p.text } else { p.text_secondary })
                                    .truncate()
                                    .child(lbl),
                            ),
                    );
                } else {
                    row = row.child(div().flex_1());
                }
            }
            grid = grid.child(row);
        }

        let bar_chip = |id: &'static str,
                        lbl: &'static str,
                        checked: bool,
                        on_tap: fn(&mut AppShell)| {
            div()
                .id(id)
                .px(px(9.0))
                .py(px(5.0))
                .rounded_md()
                .border_1()
                .border_color(if checked {
                    rgba(0x00000000).into()
                } else {
                    p.border
                })
                .bg(if checked {
                    p.active_cell_bg
                } else {
                    p.surface
                })
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_xs()
                .font_weight(if checked {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if checked { p.text } else { p.text_secondary })
                .hover(|s| {
                    s.bg(if checked {
                        p.active_cell_hover
                    } else {
                        p.surface_hover
                    })
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_tap(this);
                    this.persist_config();
                    cx.notify();
                }))
                .child(
                    div()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(if checked { p.green } else { p.border_strong }),
                )
                .child(lbl)
        };

        let ent_done = cx.entity().clone();
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .max_h(px(400.0))
                    .overflow_y_scrollbar()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child("勾选快捷开关（3 列排布，自动计算高度）"),
                            )
                            .child(presets),
                    )
                    .child(grid)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .pt_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child("快捷栏显示"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(bar_chip(
                                        "mcfg-bar-spd",
                                        "移速条 (+28px)",
                                        self.mini_show_speed,
                                        |s| s.mini_show_speed = !s.mini_show_speed,
                                    ))
                                    .child(bar_chip(
                                        "mcfg-bar-dmg",
                                        "伤害条 (+28px)",
                                        self.mini_show_damage,
                                        |s| s.mini_show_damage = !s.mini_show_damage,
                                    ))
                                    .child(bar_chip(
                                        "mcfg-bar-slots",
                                        "传送/还原栏 (+28px)",
                                        self.mini_show_slots,
                                        |s| s.mini_show_slots = !s.mini_show_slots,
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .px_4()
                    .py(px(9.0))
                    .bg(p.sidebar)
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted)
                            .child(format!(
                                "预计尺寸：{:.0}×{:.0}（{selected_count} 项开关）",
                                est_w, est_h
                            )),
                    )
                    .child(
                        div()
                            .id("mcfg-done-btn")
                            .px(px(12.0))
                            .py(px(4.0))
                            .rounded_md()
                            .bg(p.accent)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.primary_fg)
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(move |_, _, cx| {
                                ent_done.update(cx, |this, cx| {
                                    this.show_mini_cfg_modal = false;
                                    cx.notify();
                                });
                            })
                            .child("完成"),
                    ),
            );

        self.modal_backdrop(
            "mini-cfg-modal",
            520.0,
            IconName::Settings,
            p.accent,
            "自定义迷你窗功能",
            body,
            p,
            |this, _| this.show_mini_cfg_modal = false,
            cx,
        )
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

        let body = div()
            .flex()
            .flex_col()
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
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .px_4()
                    .py(px(10.0))
                    .bg(p.sidebar)
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(action_btn(
                        "night-boss-cancel",
                        Some(IconName::X),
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
                            .text_color(p.primary_fg)
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(move |_, _, cx| {
                                ent_confirm.update(cx, |this, cx| {
                                    this.pending_night_boss = None;
                                    if !this.snap.connected || !this.snap.telemetry.in_world {
                                        cx.notify();
                                        return;
                                    }
                                    this.client
                                        .run_action(ActionCommand::SetTime { hour: 22, minute: 0 });
                                    this.client.run_action_with_toast(
                                        ActionCommand::ResetEventFlags {
                                            flags: flags.clone(),
                                            reload_world: true,
                                            warp_target: Some(warp_target),
                                        },
                                        format!("已将锁定时间调至夜晚并复活前往 {name} 雾门"),
                                    );
                                    cx.notify();
                                });
                            })
                            .child(icon(IconName::Moon, 12.0, p.primary_fg))
                            .child("调整为夜晚并复活"),
                    ),
            );

        self.modal_backdrop(
            "night-boss-modal",
            400.0,
            IconName::Moon,
            p.night_badge,
            "需要夜晚时间",
            body,
            p,
            |this, _| this.pending_night_boss = None,
            cx,
        )
    }

    pub(super) fn hud_config_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = &self.hud_cfg;
        let drag_mode = self.hud_drag_mode;

        let mut op_seg = segmented_shell(p);
        for pct in [100u8, 90, 80, 70, 60, 50] {
            let ent = cx.entity().clone();
            op_seg = op_seg.child(seg_item(
                ("hud-op", pct as usize),
                match pct {
                    100 => "100%",
                    90 => "90%",
                    80 => "80%",
                    70 => "70%",
                    60 => "60%",
                    _ => "50%",
                },
                cfg.opacity == pct,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hud_cfg.opacity = pct;
                        this.sync_hud(cx);
                        this.persist_config();
                        cx.notify();
                    });
                },
            ));
        }

        let mut scale_seg = segmented_shell(p);
        for sc in [80u8, 90, 100, 115, 130] {
            let ent = cx.entity().clone();
            scale_seg = scale_seg.child(seg_item(
                ("hud-sc", sc as usize),
                match sc {
                    80 => "80%",
                    90 => "90%",
                    100 => "100%",
                    115 => "115%",
                    _ => "130%",
                },
                cfg.scale == sc,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hud_cfg.scale = sc;
                        this.sync_hud(cx);
                        this.persist_config();
                        cx.notify();
                    });
                },
            ));
        }

        let mut hz_seg = segmented_shell(p);
        for (hz, lbl) in [(15u8, "15Hz"), (20, "20Hz"), (30, "30Hz")] {
            let ent = cx.entity().clone();
            hz_seg = hz_seg.child(seg_item(
                ("hud-hz", hz as usize),
                lbl,
                cfg.poll_hz == hz,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hud_cfg.poll_hz = hz;
                        this.client.set_hud_poll_hz(hz);
                        this.sync_hud(cx);
                        this.persist_config();
                        cx.notify();
                    });
                },
            ));
        }

        let flag_chip = |id: &'static str,
                         lbl: &'static str,
                         checked: bool,
                         on_tap: fn(&mut AppShell)| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .h(px(28.0))
                .px(px(8.0))
                .rounded_md()
                .border_1()
                .border_color(if checked {
                    rgba(0x00000000).into()
                } else {
                    p.border
                })
                .bg(if checked {
                    p.active_cell_bg
                } else {
                    p.surface
                })
                .flex()
                .items_center()
                .gap(px(6.0))
                .hover(|s| {
                    s.bg(if checked {
                        p.active_cell_hover
                    } else {
                        p.surface_hover
                    })
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_tap(this);
                    this.sync_hud(cx);
                    this.persist_config();
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_shrink_0()
                        .size(px(7.0))
                        .rounded_full()
                        .bg(if checked { p.green } else { p.border_strong }),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(if checked {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if checked { p.text } else { p.text_secondary })
                        .truncate()
                        .child(lbl),
                )
        };

        let flag_pair = |a: AnyElement, b: AnyElement| {
            div().w_full().flex().gap(px(5.0)).child(a).child(b)
        };

        let ent_drag = cx.entity().clone();
        let ent_reset = cx.entity().clone();
        let ent_done = cx.entity().clone();

        let pos_label = match cfg.pos_rel {
            Some((rx, ry)) => format!("自定义位置 ({:.0}%, {:.0}%)", rx * 100.0, ry * 100.0),
            None => "默认右上角".to_string(),
        };

        let mut tab_seg = segmented_shell(p);
        for (tab_idx, lbl) in [(0u8, "常规与开关"), (1u8, "参数微调")] {
            let ent = cx.entity().clone();
            tab_seg = tab_seg.child(seg_item(
                ("hud-cfg-tab", tab_idx as usize),
                lbl,
                self.hud_cfg_tab == tab_idx,
                true,
                p,
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hud_cfg_tab = tab_idx;
                        cx.notify();
                    });
                },
            ));
        }

        let pos_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py(px(8.0))
            .rounded_md()
            .bg(p.bg)
            .border_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child("悬浮窗定位"),
                    )
                    .child(div().text_xs().text_color(p.muted).child(pos_label)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(action_btn(
                        "hud-reset-pos",
                        Some(IconName::RotateCcw),
                        "重置右上角",
                        cfg.pos_rel.is_some(),
                        p,
                        move |cx| {
                            ent_reset.update(cx, |this, cx| {
                                this.hud_cfg.pos_rel = None;
                                this.sync_hud(cx);
                                this.persist_config();
                                this.client.show_toast("已重置敌情面板到右上角");
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        div()
                            .id("hud-drag-toggle-btn")
                            .px(px(10.0))
                            .py(px(4.5))
                            .rounded_md()
                            .bg(if drag_mode { p.accent } else { p.surface })
                            .border_1()
                            .border_color(if drag_mode { p.accent } else { p.border })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if drag_mode { p.primary_fg } else { p.text })
                            .hover(|s| {
                                s.bg(if drag_mode {
                                    p.accent_hover
                                } else {
                                    p.surface_hover
                                })
                            })
                            .on_click(move |_, _, cx| {
                                ent_drag.update(cx, |this, cx| {
                                    this.set_hud_drag_mode(!this.hud_drag_mode, cx);
                                });
                            })
                            .child(if drag_mode {
                                "锁定位置"
                            } else {
                                "解锁拖拽定位"
                            }),
                    ),
            );

        let tab_content: AnyElement = if self.hud_cfg_tab == 0 {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div().text_xs().text_color(p.text_secondary).child("透明度"),
                                )
                                .child(op_seg),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .child("缩放比例"),
                                )
                                .child(scale_seg),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .child("采样频率"),
                                )
                                .child(hz_seg),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .child("状态条"),
                        )
                        .child(flag_pair(
                            flag_chip("hcfg-hp", "生命条 (HP)", cfg.show_hp, |s| {
                                s.hud_cfg.show_hp = !s.hud_cfg.show_hp;
                            })
                            .into_any_element(),
                            flag_chip("hcfg-fp", "专注条 (FP)", cfg.show_fp, |s| {
                                s.hud_cfg.show_fp = !s.hud_cfg.show_fp;
                            })
                            .into_any_element(),
                        ))
                        .child(flag_pair(
                            flag_chip("hcfg-stamina", "精力条 (SP)", cfg.show_stamina, |s| {
                                s.hud_cfg.show_stamina = !s.hud_cfg.show_stamina;
                            })
                            .into_any_element(),
                            flag_chip("hcfg-stagger", "失衡韧性条", cfg.show_stagger, |s| {
                                s.hud_cfg.show_stagger = !s.hud_cfg.show_stagger;
                            })
                            .into_any_element(),
                        ))
                        .child(flag_pair(
                            flag_chip(
                                "hcfg-stagger-tmr",
                                "回韧倒计时",
                                cfg.show_stagger_timer,
                                |s| s.hud_cfg.show_stagger_timer = !s.hud_cfg.show_stagger_timer,
                            )
                            .into_any_element(),
                            flag_chip("hcfg-hide-txt", "隐藏条内数字", cfg.hide_bar_text, |s| {
                                s.hud_cfg.hide_bar_text = !s.hud_cfg.hide_bar_text;
                            })
                            .into_any_element(),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .child("抗性与异常"),
                        )
                        .child(flag_pair(
                            flag_chip("hcfg-dmg", "8 项抗性网格", cfg.show_dmg_grid, |s| {
                                s.hud_cfg.show_dmg_grid = !s.hud_cfg.show_dmg_grid;
                            })
                            .into_any_element(),
                            flag_chip(
                                "hcfg-dyn",
                                "实时修正抗性",
                                cfg.use_dynamic_mults,
                                |s| s.hud_cfg.use_dynamic_mults = !s.hud_cfg.use_dynamic_mults,
                            )
                            .into_any_element(),
                        ))
                        .child(flag_pair(
                            flag_chip(
                                "hcfg-best",
                                "推荐异常图标",
                                cfg.show_best_effects,
                                |s| s.hud_cfg.show_best_effects = !s.hud_cfg.show_best_effects,
                            )
                            .into_any_element(),
                            flag_chip(
                                "hcfg-imm",
                                "免疫异常图标",
                                cfg.show_immune_effects,
                                |s| {
                                    s.hud_cfg.show_immune_effects =
                                        !s.hud_cfg.show_immune_effects;
                                },
                            )
                            .into_any_element(),
                        ))
                        .child(flag_pair(
                            flag_chip(
                                "hcfg-eff-bars",
                                "实时异常积累条",
                                cfg.show_effect_bars,
                                |s| s.hud_cfg.show_effect_bars = !s.hud_cfg.show_effect_bars,
                            )
                            .into_any_element(),
                            flag_chip(
                                "hcfg-hide-bm",
                                "小怪隐藏咒死/发狂",
                                cfg.hide_blight_madness,
                                |s| {
                                    s.hud_cfg.hide_blight_madness =
                                        !s.hud_cfg.hide_blight_madness;
                                },
                            )
                            .into_any_element(),
                        )),
                )
                .into_any_element()
        } else {
            let mut param_rows = div().flex().flex_col().gap(px(5.0));
            for chunk_idx in (0..HUD_LAYOUT_FIELDS.len()).step_by(2) {
                let mut row = div().w_full().flex().gap(px(8.0));
                for offset in 0..2 {
                    let f_idx = chunk_idx + offset;
                    if let (Some(spec), Some(inp)) = (
                        HUD_LAYOUT_FIELDS.get(f_idx),
                        self.hud_layout_inputs.get(f_idx),
                    ) {
                        let step = spec.step;
                        row = row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(4.0))
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded_md()
                                .bg(p.bg)
                                .border_1()
                                .border_color(p.border_subtle)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .truncate()
                                        .child(spec.label),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(3.0))
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .id(("hlay-dec", f_idx))
                                                .w(px(20.0))
                                                .h(px(22.0))
                                                .rounded_sm()
                                                .bg(p.surface)
                                                .border_1()
                                                .border_color(p.border)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .text_color(p.text)
                                                .hover(|s| s.bg(p.surface_hover))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.step_hud_layout_field(
                                                            f_idx, -step, window, cx,
                                                        );
                                                    },
                                                ))
                                                .child("−"),
                                        )
                                        .child(
                                            div()
                                                .w(px(52.0))
                                                .child(Input::new(inp).with_size(Size::Small)),
                                        )
                                        .child(
                                            div()
                                                .id(("hlay-inc", f_idx))
                                                .w(px(20.0))
                                                .h(px(22.0))
                                                .rounded_sm()
                                                .bg(p.surface)
                                                .border_1()
                                                .border_color(p.border)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .text_color(p.text)
                                                .hover(|s| s.bg(p.surface_hover))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.step_hud_layout_field(
                                                            f_idx, step, window, cx,
                                                        );
                                                    },
                                                ))
                                                .child("+"),
                                        ),
                                ),
                        );
                    } else {
                        row = row.child(div().flex_1());
                    }
                }
                param_rows = param_rows.child(row);
            }

            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.muted)
                                .child("修改立即生效（建议先点上方解锁拖拽预览）"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .id("hlay-copy-btn")
                                        .px(px(8.0))
                                        .py(px(3.5))
                                        .rounded_md()
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .text_xs()
                                        .text_color(p.text)
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let summary = this.hud_cfg.layout.summary_text(
                                                this.hud_cfg.scale,
                                                this.hud_cfg.opacity,
                                            );
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                summary,
                                            ));
                                            this.client.show_toast("已复制当前参数到剪贴板");
                                            cx.notify();
                                        }))
                                        .child("复制参数"),
                                )
                                .child(
                                    div()
                                        .id("hlay-reset-btn")
                                        .px(px(8.0))
                                        .py(px(3.5))
                                        .rounded_md()
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .text_xs()
                                        .text_color(p.text)
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_hud_layout(window, cx);
                                        }))
                                        .child("恢复默认"),
                                ),
                        ),
                )
                .child(param_rows)
                .into_any_element()
        };

        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .max_h(px(460.0))
                    .overflow_y_scrollbar()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(pos_bar)
                    .child(div().flex().items_center().child(tab_seg))
                    .child(tab_content),
            )
            .child(
                div()
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .px_4()
                    .py(px(9.0))
                    .bg(p.sidebar)
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted)
                            .child("无锁定、切屏或回到主界面时自动隐藏"),
                    )
                    .child(
                        div()
                            .id("hcfg-done-btn")
                            .px(px(12.0))
                            .py(px(4.0))
                            .rounded_md()
                            .bg(p.accent)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.primary_fg)
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(move |_, _, cx| {
                                ent_done.update(cx, |this, cx| {
                                    if this.hud_drag_mode {
                                        this.set_hud_drag_mode(false, cx);
                                    }
                                    this.show_hud_cfg_modal = false;
                                    cx.notify();
                                });
                            })
                            .child("完成"),
                    ),
            );

        self.modal_backdrop(
            "hud-cfg-modal",
            560.0,
            IconName::Settings,
            p.accent,
            "敌情面板设置",
            body,
            p,
            |this, cx| {
                if this.hud_drag_mode {
                    this.set_hud_drag_mode(false, cx);
                }
                this.show_hud_cfg_modal = false;
            },
            cx,
        )
    }
}
