use er_protocol::{ActionCommand, FeatureId, ids};
use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::panels::trainer::{CellEdges, whole_cell_toggle};
use crate::win32;

use super::AppShell;
use super::ui::{Palette, action_btn, icon, seg_item, segmented_shell, warp_to_saved_slot};

pub(super) const MINI_SIZE: (f32, f32) = (292.0, 246.0);
pub(super) const MINI_EDGE_MARGIN: f32 = 16.0;

pub(super) fn opacity_to_alpha(pct: u8) -> u8 {
    ((pct.clamp(40, 100) as u16 * 255) / 100) as u8
}

impl AppShell {
    /// Ultra-compact title-free Always-On-Top Mini Mode: exact vertical budget, zero bottom gap.
    pub(super) fn render_mini(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.snap.telemetry;
        let connected = self.snap.connected;
        let in_world = connected && t.in_world;
        let is_on = |id: FeatureId| in_world && t.active_toggles.contains(&id);

        let opacity_trigger = div()
            .id("mini-op-trigger")
            .flex()
            .items_center()
            .gap(px(3.0))
            .px(px(6.0))
            .py(px(1.5))
            .rounded_md()
            .bg(if self.mini_opacity_menu_open {
                p.surface
            } else {
                p.track
            })
            .border_1()
            .border_color(if self.mini_opacity_menu_open {
                p.accent
            } else {
                p.border
            })
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if self.mini_opacity < 100 {
                p.accent
            } else {
                p.text
            })
            .cursor_pointer()
            .hover(|s| s.bg(p.surface).border_color(p.border_strong))
            .on_click(cx.listener(|this, _, _, cx| {
                this.mini_opacity_menu_open = !this.mini_opacity_menu_open;
                cx.notify();
            }))
            .child(format!("{}%", self.mini_opacity))
            .child(icon(IconName::ChevronDown, 11.0, p.muted));

        let top_bar = div()
            .flex_shrink_0()
            .h(px(30.0))
            .px_2()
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
                    .gap(px(6.0))
                    .child(div().size(px(7.0)).rounded_full().bg(if in_world {
                        p.green
                    } else {
                        p.amber
                    }))
                    .child(opacity_trigger),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("mini-pin-btn")
                            .p(px(3.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mini_pinned = !this.mini_pinned;
                                let hwnd = this.ensure_hwnd();
                                win32::set_window_topmost(hwnd, this.mini_pinned);
                                this.client.show_toast(if this.mini_pinned {
                                    "已开启置顶"
                                } else {
                                    "已取消置顶"
                                });
                                cx.notify();
                            }))
                            .child(icon(
                                if self.mini_pinned {
                                    IconName::Pin
                                } else {
                                    IconName::PinOff
                                },
                                13.0,
                                if self.mini_pinned { p.accent } else { p.muted },
                            )),
                    )
                    .child(
                        div()
                            .id("mini-expand-btn")
                            .p(px(3.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_active))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_mini_mode(false, window, cx);
                            }))
                            .child(icon(IconName::Maximize2, 13.0, p.text_secondary)),
                    ),
            );

        let pairs = [
            [
                ("m-god", ids::GOD_MODE, "无敌模式", None),
                ("m-hp", ids::INF_HP, "无限生命", None),
            ],
            [
                ("m-fp", ids::INF_FP, "无限专注", None),
                ("m-sp", ids::INF_STAMINA, "无限精力", None),
            ],
            [
                ("m-ohk", ids::ONE_HIT_KILL, "一击必杀", None),
                ("m-imm", ids::IMMUNE_STATUS, "免疫异常", None),
            ],
            [
                ("m-ai", ids::DISABLE_ENEMY_AI, "禁敌 AI", None),
                ("m-ft", ids::FORCE_FAST_TRAVEL, "随时传送", None),
            ],
        ];
        let mut grid = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border);
        for (r_idx, pair) in pairs.into_iter().enumerate() {
            let bottom = r_idx < 3;
            grid = grid.child(
                div()
                    .w_full()
                    .h(px(29.0))
                    .flex()
                    .items_center()
                    .child(whole_cell_toggle(
                        pair[0],
                        is_on(pair[0].1),
                        in_world,
                        self.client.clone(),
                        p,
                        CellEdges {
                            half: true,
                            right: true,
                            bottom,
                        },
                    ))
                    .child(whole_cell_toggle(
                        pair[1],
                        is_on(pair[1].1),
                        in_world,
                        self.client.clone(),
                        p,
                        CellEdges {
                            half: true,
                            right: false,
                            bottom,
                        },
                    )),
            );
        }

        let mut spd_seg = segmented_shell(p);
        for (bid, spd, lbl) in [
            ("m-spd-1", 1.0f32, "1x"),
            ("m-spd-15", 1.5, "1.5x"),
            ("m-spd-2", 2.0, "2x"),
            ("m-spd-3", 3.0, "3x"),
        ] {
            let c = self.client.clone();
            let sel = (t.player_speed - spd).abs() < 0.05;
            spd_seg = spd_seg.child(seg_item(bid, lbl, sel, in_world, p, move |_| {
                c.set_float(ids::PLAYER_SPEED, spd);
            }));
        }

        let mut dmg_seg = segmented_shell(p);
        for (bid, mult, lbl) in [
            ("m-dmg-1", 1.0f32, "1x"),
            ("m-dmg-2", 2.0, "2x"),
            ("m-dmg-5", 5.0, "5x"),
        ] {
            let c = self.client.clone();
            let sel = (t.damage_out_mult - mult).abs() < 0.05;
            dmg_seg = dmg_seg.child(seg_item(bid, lbl, sel, in_world, p, move |_| {
                c.set_float(ids::OUTGOING_DAMAGE_MULT, mult);
            }));
        }

        let quick_rows = div()
            .flex_shrink_0()
            .w_full()
            .h(px(62.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(6.0))
            .px_3()
            .py(px(6.0))
            .bg(p.bg)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_xs().text_color(p.text_secondary).child("移速"))
                    .child(spd_seg),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_xs().text_color(p.text_secondary).child("伤害"))
                    .child(dmg_seg),
            );

        let cur_pos = t.pos;
        let cur_block = t.block_id;
        let mut slot_bar = div()
            .flex_1()
            .min_h(px(38.0))
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .bg(p.sidebar);
        for idx in 0..3 {
            let slot = self.trainer_view.saved_slots[idx];
            let ent = cx.entity().clone();
            let c_warp = self.client.clone();
            let (ic, lbl) = if slot.is_some() {
                (IconName::Zap, format!("传{}", idx + 1))
            } else {
                (IconName::MapPin, format!("存{}", idx + 1))
            };
            slot_bar = slot_bar.child(div().flex_1().child(action_btn(
                ("mini-slot", idx),
                Some(ic),
                lbl,
                in_world,
                p,
                move |cx| {
                    if let Some(saved) = slot {
                        warp_to_saved_slot(&c_warp, saved, cur_block, idx);
                    } else {
                        ent.update(cx, |this, cx| {
                            this.trainer_view.saved_slots[idx] = Some((cur_pos, cur_block));
                            this.persist_config();
                            this.client.show_toast(format!("已保存到槽 {}", idx + 1));
                            cx.notify();
                        });
                    }
                },
            )));
        }
        let c_reset = self.client.clone();
        slot_bar = slot_bar.child(action_btn(
            "mini-reset",
            Some(IconName::RotateCcw),
            "还原",
            connected,
            p,
            move |_| {
                c_reset.run_action(ActionCommand::RollbackAll);
                c_reset.show_toast("已还原全部修改");
            },
        ));

        let mut root = div()
            .id("mini-shell-root")
            .relative()
            .size_full()
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(top_bar)
            .child(grid)
            .child(quick_rows)
            .child(slot_bar);
        if self.mini_opacity_menu_open {
            let mut menu = div()
                .id("mini-op-menu")
                .absolute()
                .top(px(32.0))
                .left(px(18.0))
                .w(px(92.0))
                .py(px(3.0))
                .rounded_md()
                .bg(p.surface)
                .border_1()
                .border_color(p.border_strong)
                .shadow_md()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            for pct in [100u8, 90, 80, 70, 60, 50, 40] {
                let selected = self.mini_opacity == pct;
                let mut row = div()
                    .id(("mini-op-opt", pct as usize))
                    .h(px(25.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if selected { p.accent } else { p.text })
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mini_opacity = pct;
                        this.mini_opacity_menu_open = false;
                        let hwnd = this.ensure_hwnd();
                        win32::set_window_opacity(hwnd, opacity_to_alpha(pct));
                        this.persist_config();
                        cx.notify();
                    }))
                    .child(format!("{pct}%"));
                if selected {
                    row = row.child(icon(IconName::Check, 12.0, p.accent));
                }
                menu = menu.child(row);
            }
            root = root.child(
                div()
                    .id("mini-op-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.mini_opacity_menu_open = false;
                            cx.notify();
                        }),
                    )
                    .child(menu),
            );
        }
        if let Some(toast) = self.toast_overlay(p) {
            root = root.child(toast);
        }
        root
    }
}
