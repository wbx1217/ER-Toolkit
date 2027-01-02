use crate::shell::type_scale;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::*;

use crate::config::HUD_LAYOUT_FIELDS;

use super::ui::{
    DialogTone, ModalSize, ModalSpec, Palette, action_btn_focus, check_chip_focus, dialog_btn, modal_footer,
    row_action_btn_focus, seg_item_focus, segmented_shell, step_btn_focus, toggle_action_btn_focus,
    toggle_chip_focus,
};
use super::{
    AppShell, HUD_ANCHOR_ACTIONS, HUD_ANCHOR_FIELDS, HUD_ANCHOR_FLAGS, HUD_ANCHOR_OPACITY,
    HUD_ANCHOR_POS, HUD_ANCHOR_SCALE, HUD_ANCHOR_TABS, HUD_OPACITY_VALUES, HUD_SCALE_VALUES,
};
use super::mini::mini_window_size;

impl AppShell {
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

        let mut presets = div().flex().items_center().gap(px(4.0));
        for (idx, (id, label)) in [
            ("mini-pre-6", "精简 6"),
            ("mini-pre-12", "推荐 12"),
            ("mini-pre-15", "扩展 15"),
        ]
        .into_iter()
        .enumerate()
        {
            let ent = cx.entity().clone();
            presets = presets.child(action_btn_focus(
                id,
                None,
                label,
                true,
                p,
                &self.mini_preset_focus[idx],
                move |cx| {
                    ent.update(cx, |this, cx| this.apply_mini_preset(idx, cx));
                },
            ));
        }

        let mut grid = div().flex().flex_col().gap(px(5.0));
        for (chunk_idx, chunk) in candidates.chunks(3).enumerate() {
            let mut row = div().flex().gap(px(5.0));
            for c_idx in 0..3 {
                if let Some(spec) = chunk.get(c_idx) {
                    let raw_id = spec.id.0;
                    let item_idx = chunk_idx * 3 + c_idx;
                    let checked = self.mini_toggles.contains(&raw_id);
                    let lbl = spec.mini_label.unwrap_or(spec.title);
                    let ent = cx.entity().clone();
                    row = row.child(
                        check_chip_focus(
                            ("mcfg-item", raw_id as usize),
                            lbl,
                            checked,
                            p,
                            &self.mini_item_focus[item_idx],
                            move |cx| {
                                ent.update(cx, |this, cx| this.toggle_mini_feature(raw_id, cx));
                            },
                        )
                            .flex_1()
                            .min_w_0()
                            .w_full(),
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
                        focus: &FocusHandle,
                        index: usize| {
                let ent = cx.entity().clone();
                check_chip_focus(id, lbl, checked, p, focus, move |cx| {
                    ent.update(cx, |this, cx| this.toggle_mini_bar(index, cx));
                })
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
                                    .text_size(px(type_scale::META))
                                    .font_weight(FontWeight::NORMAL)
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
                                    .text_size(px(type_scale::META))
                                    .font_weight(FontWeight::NORMAL)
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
                                        "速度条 (+28px)",
                                        self.mini_show_speed,
                                        &self.mini_bar_focus[0],
                                        0,
                                    ))
                                    .child(bar_chip(
                                        "mcfg-bar-dmg",
                                        "伤害条 (+28px)",
                                        self.mini_show_damage,
                                        &self.mini_bar_focus[1],
                                        1,
                                    ))
                                    .child(bar_chip(
                                        "mcfg-bar-slots",
                                        "传送/还原栏 (+28px)",
                                        self.mini_show_slots,
                                        &self.mini_bar_focus[2],
                                        2,
                                    )),
                            ),
                    ),
            )
            .child(
                modal_footer(p)
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child(format!(
                                "预计尺寸：{:.0}×{:.0}（{selected_count} 项开关）",
                                est_w, est_h
                            )),
                    )
                    .child(
                        dialog_btn(
                            "mcfg-done-btn",
                            "完成",
                            DialogTone::Primary,
                            true,
                            p,
                            move |cx| {
                                ent_done.update(cx, |this, cx| {
                                    this.show_mini_cfg_modal = false;
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_primary_focus),
                    ),
            );

        self.modal_backdrop(
            ModalSpec::new(
                "mini-cfg-modal",
                ModalSize::Standard,
                IconName::Settings,
                "自定义迷你窗功能",
            ),
            body,
            p,
            |this, _| this.show_mini_cfg_modal = false,
            cx,
        )
    }

    pub(super) fn parry_config_modal(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use er_protocol::{ids::PARRY_DISPLAY, parry_display as flags};
        let mask = self.snap.telemetry.parry_display;
        let ready = !self.snap.ready() || self.snap.is_feature_available(PARRY_DISPLAY);
        let ent_close = cx.entity().clone();
        let mut presets = segmented_shell(p);
        for (idx, (value, label)) in
            [(flags::PRACTICE, "练习"), (flags::ANALYSIS, "分析")]
                .into_iter()
                .enumerate()
        {
            let ent = cx.entity().clone();
            presets = presets.child(seg_item_focus(
                ("parry-mode", value as usize),
                label,
                mask & flags::TRACE == value & flags::TRACE,
                ready,
                p,
                &self.parry_mode_focus[idx],
                move |cx| {
                    ent.update(cx, |this, cx| this.set_parry_preset(value, cx));
                },
            ));
        }
        let mut content = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .text_size(px(type_scale::CONTROL))
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_h(px(34.0))
                    .child("显示预设")
                    .child(presets),
            );
        for (idx, (bit, label, color)) in [
            (flags::PLAYER, "近战弹反", 0x19dfee),
            (flags::INTERCEPT, "远程拦截", 0xb861ff),
            (flags::ENEMY, "敌方可弹反攻击", 0xe9b928),
            (flags::BLOCKED, "敌方不可弹反攻击", 0xf05454),
            (flags::WINDOW, "敌人弹反时机提示", 0x35cb85),
            (flags::UNKNOWN, "判定不明", 0x989da6),
        ]
        .into_iter()
        .enumerate()
        {
            let ent = cx.entity().clone();
            content = content.child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .min_h(px(34.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(9.)).rounded_full().bg(rgb(color)))
                            .child(label),
                    )
                    .child(toggle_chip_focus(
                        ("parry-bit", bit as usize),
                        "显示",
                        mask & bit != 0,
                        ready,
                        p,
                        &self.parry_bit_focus[idx],
                        move |cx| {
                            ent.update(cx, |this, cx| {
                                this.toggle_parry_display_bit(bit, cx);
                            });
                        },
                    )),
            );
        }
        let ent_records = cx.entity().clone();
        content = content.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .min_h(px(34.0))
                .child("逐帧记录")
                .child(action_btn_focus(
                    "parry-records",
                    None,
                    "查看记录文件",
                    true,
                    p,
                    &self.parry_records_focus,
                    move |cx| {
                        ent_records.update(cx, |this, _| {
                            this.open_parry_records();
                        });
                    },
                )),
        );
        content = content.child(
            div()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child(if !ready {
                    "请连接配套版本并进入游戏后设置"
                } else if mask & flags::TRACE != 0 {
                    "开启判定框后自动记录，切回练习即可停止。"
                } else {
                    "青色表示近战弹反，紫色表示远程拦截。绿色仅提示时机。"
                }),
        );
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(content)
            .child(
                modal_footer(p)
                    .justify_end()
                    .child(
                        dialog_btn(
                            "parry-close-btn",
                            "关闭",
                            DialogTone::Secondary,
                            true,
                            p,
                            move |cx| {
                                ent_close.update(cx, |this, cx| {
                                    this.show_parry_cfg_modal = false;
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_primary_focus),
                    ),
            );
        self.modal_backdrop(
            ModalSpec::new(
                "parry-cfg-modal",
                ModalSize::Compact,
                IconName::Settings,
                "弹反判定框设置",
            ),
            body,
            p,
            |this, _| this.show_parry_cfg_modal = false,
            cx,
        )
    }

    pub(super) fn hud_config_modal(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = &self.hud_cfg;
        let drag_mode = self.hud_drag_mode;

        let mut op_seg = segmented_shell(p);
        for (index, pct) in HUD_OPACITY_VALUES.iter().copied().enumerate() {
            let ent = cx.entity().clone();
            op_seg = op_seg.child(seg_item_focus(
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
                &self.hud_opacity_focus[index],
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
        for (index, sc) in HUD_SCALE_VALUES.iter().copied().enumerate() {
            let ent = cx.entity().clone();
            scale_seg = scale_seg.child(seg_item_focus(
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
                &self.hud_scale_focus[index],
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

        let flag_index = std::cell::Cell::new(0usize);
        let flag_chip = |id: &'static str,
                         lbl: &'static str,
                         checked: bool,
                         on_tap: fn(&mut AppShell)| {
            let index = flag_index.get();
            flag_index.set(index + 1);
            let ent = cx.entity().clone();
            check_chip_focus(
                id,
                lbl,
                checked,
                p,
                &self.hud_flag_focus[index],
                move |cx| {
                    ent.update(cx, |this, cx| {
                        on_tap(this);
                        this.sync_hud(cx);
                        this.persist_config();
                        cx.notify();
                    });
                },
            )
            .anchor_scroll(Some(
                self.hud_modal_anchors[HUD_ANCHOR_FLAGS + index / 2].clone(),
            ))
            .flex_1()
            .min_w_0()
            .w_full()
        };

        let flag_pair =
            |a: AnyElement, b: AnyElement| div().w_full().flex().gap(px(5.0)).child(a).child(b);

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
            tab_seg = tab_seg.child(seg_item_focus(
                ("hud-cfg-tab", tab_idx as usize),
                lbl,
                self.hud_cfg_tab == tab_idx,
                true,
                p,
                &self.hud_tab_focus[tab_idx as usize],
                move |cx| {
                    ent.update(cx, |this, cx| {
                        this.hud_cfg_tab = tab_idx;
                        cx.notify();
                    });
                },
            ));
        }

        let pos_bar = div()
            .id("hud-pos-bar")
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
            .anchor_scroll(Some(self.hud_modal_anchors[HUD_ANCHOR_POS].clone()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text)
                            .child("悬浮窗定位"),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child(pos_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(action_btn_focus(
                        "hud-reset-pos",
                        Some(IconName::RotateCcw),
                        "重置右上角",
                        cfg.pos_rel.is_some(),
                        p,
                        &self.hud_reset_pos_focus,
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
                        toggle_action_btn_focus(
                            "hud-drag-toggle-btn",
                            None,
                            if drag_mode {
                                "锁定位置"
                            } else {
                                "解锁拖拽定位"
                            },
                            drag_mode,
                            true,
                            p,
                            &self.hud_drag_toggle_focus,
                            move |_, cx| {
                                ent_drag.update(cx, |this, cx| {
                                    this.set_hud_drag_mode(!this.hud_drag_mode, cx);
                                });
                            },
                        ),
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
                                    div()
                                        .id("hud-opacity-row")
                                        .text_size(px(type_scale::META))
                                        .text_color(p.text_secondary)
                                        .child("透明度")
                                        .anchor_scroll(Some(
                                            self.hud_modal_anchors[HUD_ANCHOR_OPACITY].clone(),
                                        )),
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
                                        .id("hud-scale-row")
                                        .text_size(px(type_scale::META))
                                        .text_color(p.text_secondary)
                                        .child("缩放比例")
                                        .anchor_scroll(Some(
                                            self.hud_modal_anchors[HUD_ANCHOR_SCALE].clone(),
                                        )),
                                )
                                .child(scale_seg),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_size(px(type_scale::META))
                                .font_weight(FontWeight::NORMAL)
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
                            flag_chip(
                                "hcfg-hide-txt",
                                "隐藏条内数字",
                                cfg.hide_bar_text,
                                |s| {
                                    s.hud_cfg.hide_bar_text = !s.hud_cfg.hide_bar_text;
                                },
                            )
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
                                .text_size(px(type_scale::META))
                                .font_weight(FontWeight::NORMAL)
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
                                    s.hud_cfg.show_immune_effects = !s.hud_cfg.show_immune_effects;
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
                                    s.hud_cfg.hide_blight_madness = !s.hud_cfg.hide_blight_madness;
                                },
                            )
                            .into_any_element(),
                        )),
                )
                .into_any_element()
        } else {
            let mut param_rows = div().flex().flex_col().gap(px(5.0));
            for chunk_idx in (0..HUD_LAYOUT_FIELDS.len()).step_by(2) {
                let mut row = div()
                    .id(("hud-param-row", chunk_idx / 2))
                    .w_full()
                    .flex()
                    .gap(px(8.0))
                    .anchor_scroll(Some(
                        self.hud_modal_anchors[HUD_ANCHOR_FIELDS + chunk_idx / 2].clone(),
                    ));
                for offset in 0..2 {
                    let f_idx = chunk_idx + offset;
                    if let (Some(spec), Some(inp)) = (
                        HUD_LAYOUT_FIELDS.get(f_idx),
                        self.hud_layout_inputs.get(f_idx),
                    ) {
                        let step = spec.step;
                        let ent_dec = cx.entity().clone();
                        let ent_inc = cx.entity().clone();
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
                                        .text_size(px(type_scale::META))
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
                                            step_btn_focus(
                                                ("hlay-dec", f_idx),
                                                "−",
                                                true,
                                                p,
                                                &self.hud_step_dec_focus[f_idx],
                                                move |window, cx| {
                                                    ent_dec.update(cx, |this, cx| {
                                                        this.step_hud_layout_field(
                                                            f_idx, -step, window, cx,
                                                        );
                                                    });
                                                },
                                            ),
                                        )
                                        .child(
                                            div()
                                                .w(px(52.0))
                                                .on_mouse_down_out(super::ui::blur_input_on_outside_press(inp))
                                                .child(Input::new(inp).with_size(Size::Small)),
                                        )
                                        .child(
                                            step_btn_focus(
                                                ("hlay-inc", f_idx),
                                                "+",
                                                true,
                                                p,
                                                &self.hud_step_inc_focus[f_idx],
                                                move |window, cx| {
                                                    ent_inc.update(cx, |this, cx| {
                                                        this.step_hud_layout_field(
                                                            f_idx, step, window, cx,
                                                        );
                                                    });
                                                },
                                            ),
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
                        .id("hud-param-actions")
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .anchor_scroll(Some(
                            self.hud_modal_anchors[HUD_ANCHOR_ACTIONS].clone(),
                        ))
                        .child(
                            div()
                                .text_size(px(type_scale::META))
                                .text_color(p.muted)
                                .child("修改立即生效（建议先点上方解锁拖拽预览）"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child({
                                    let ent = cx.entity().clone();
                                    row_action_btn_focus(
                                        "hlay-copy-btn",
                                        None,
                                        "复制参数",
                                        true,
                                        p,
                                        &self.hud_copy_params_focus,
                                        move |_, cx| {
                                            ent.update(cx, |this, cx| {
                                                let summary = this.hud_cfg.layout.summary_text(
                                                    this.hud_cfg.scale,
                                                    this.hud_cfg.opacity,
                                                );
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    summary,
                                                ));
                                                this.client.show_toast("已复制当前参数到剪贴板");
                                                cx.notify();
                                            });
                                        },
                                    )
                                })
                                .child({
                                    let ent_reset_layout = cx.entity().clone();
                                    row_action_btn_focus(
                                        "hlay-reset-btn",
                                        None,
                                        "恢复默认",
                                        true,
                                        p,
                                        &self.hud_reset_layout_focus,
                                        move |window, cx| {
                                            ent_reset_layout.update(cx, |this, cx| {
                                                this.reset_hud_layout(window, cx);
                                            });
                                        },
                                    )
                                }),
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
                    .id("hud-cfg-scroll")
                    .track_scroll(&self.hud_cfg_scroll_handle)
                    .max_h(px(460.0))
                    .overflow_y_scroll()
                    .vertical_scrollbar(&self.hud_cfg_scroll_handle)
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(pos_bar)
                    .child(
                        div()
                            .id("hud-tabs-row")
                            .flex()
                            .items_center()
                            .anchor_scroll(Some(
                                self.hud_modal_anchors[HUD_ANCHOR_TABS].clone(),
                            ))
                            .child(tab_seg),
                    )
                    .child(tab_content),
            )
            .child(
                modal_footer(p)
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child("无锁定、切屏或回到主界面时自动隐藏"),
                    )
                    .child(
                        dialog_btn(
                            "hcfg-done-btn",
                            "完成",
                            DialogTone::Primary,
                            true,
                            p,
                            move |cx| {
                                ent_done.update(cx, |this, cx| {
                                    if this.hud_drag_mode {
                                        this.set_hud_drag_mode(false, cx);
                                    }
                                    this.show_hud_cfg_modal = false;
                                    cx.notify();
                                });
                            },
                        )
                        .track_focus(&self.modal_primary_focus),
                    ),
            );

        self.modal_backdrop(
            ModalSpec::new(
                "hud-cfg-modal",
                ModalSize::Standard,
                IconName::Settings,
                "敌情面板设置",
            ),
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
