use er_protocol::{ActionCommand, FeatureId, ids};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::win32;

use super::AppShell;
use super::ui::{Palette, action_btn, icon, is_valid_pos, seg_item, segmented_shell, warp_to_saved_slot};

pub(super) const MINI_WIDTH: f32 = 306.0;
pub(super) const MINI_TOP_H: f32 = 24.0;
pub(super) const MINI_ROW_H: f32 = 24.0;
pub(super) const MINI_SPEED_H: f32 = 28.0;
pub(super) const MINI_DAMAGE_H: f32 = 28.0;
pub(super) const MINI_SLOTS_H: f32 = 28.0;
pub(super) const MINI_EDGE_MARGIN: f32 = 16.0;

pub(super) fn opacity_to_alpha(pct: u8) -> u8 {
    ((pct.clamp(40, 100) as u16 * 255) / 100) as u8
}

/// Exact dynamic size formula from UI v3 spec:
/// `height = 24 + max(1, ceil(N / 3)) * 24 + bars + 2 (outer border)`
pub fn mini_window_size(
    toggle_count: usize,
    show_speed: bool,
    show_damage: bool,
    show_slots: bool,
) -> (f32, f32) {
    let rows = toggle_count.div_ceil(3).max(1) as f32;
    let h = MINI_TOP_H
        + rows * MINI_ROW_H
        + if show_speed { MINI_SPEED_H } else { 0.0 }
        + if show_damage { MINI_DAMAGE_H } else { 0.0 }
        + if show_slots { MINI_SLOTS_H } else { 0.0 }
        + 2.0;
    (MINI_WIDTH, h)
}

impl AppShell {
    /// Borderless Always-On-Top 3-column ultra-compact Mini Mode.
    /// Strictly mirrors the main window theme; active chips use background color only (zero border).
    pub(super) fn render_mini(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.snap.telemetry;
        let connected = self.snap.connected;
        let in_world = connected && t.in_world;
        let is_on = |id: FeatureId| connected && t.active_toggles.contains(&id);
        let can = |id: FeatureId| in_world && self.snap.is_feature_available(id);

        let opacity_trigger = div()
            .id("mini-op-trigger")
            .flex()
            .items_center()
            .gap(px(2.0))
            .px(px(5.0))
            .py(px(1.0))
            .rounded_sm()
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
            .hover(|s| s.bg(p.surface).border_color(p.border_strong))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.mini_opacity_menu_open = !this.mini_opacity_menu_open;
                cx.notify();
            }))
            .child(format!("{}%", self.mini_opacity))
            .child(icon(IconName::ChevronDown, 10.0, p.muted));

        let drag_hwnd_bar = self.ensure_hwnd();
        let drag_hwnd_btn = drag_hwnd_bar;
        let top_bar = div()
            .id("mini-drag-bar")
            .flex_shrink_0()
            .h(px(MINI_TOP_H))
            .px(px(6.0))
            .bg(p.sidebar)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                win32::start_window_drag(drag_hwnd_bar);
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(div().size(px(6.0)).rounded_full().bg(if in_world {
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
                    .gap(px(1.0))
                    .child(
                        div()
                            .id("mini-move-btn")
                            .size(px(19.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_grab()
                            .hover(|s| s.bg(p.surface_active))
                            .tooltip(|w, cx| {
                                super::ui::two_line_tooltip(
                                    "按住拖动迷你窗".into(),
                                    "松开即可停靠在当前位置".into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                cx.stop_propagation();
                                win32::start_window_drag(drag_hwnd_btn);
                            })
                            .child(icon(IconName::Move, 11.5, p.text_secondary)),
                    )
                    .child(
                        div()
                            .id("mini-cfg-btn")
                            .size(px(19.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.surface_active))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_mini_mode(false, window, cx);
                                this.open_mini_cfg_modal(cx);
                            }))
                            .child(icon(IconName::Settings, 11.5, p.accent)),
                    )
                    .child(
                        div()
                            .id("mini-pin-btn")
                            .size(px(19.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.surface_active))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                11.5,
                                if self.mini_pinned { p.accent } else { p.muted },
                            )),
                    )
                    .child(
                        div()
                            .id("mini-expand-btn")
                            .size(px(19.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.surface_active))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_mini_mode(false, window, cx);
                            }))
                            .child(icon(IconName::Maximize2, 11.5, p.text_secondary)),
                    ),
            );

        let selected = self
            .trainer_view
            .registry
            .resolve_mini_toggles(&self.mini_toggles);
        let has_bottom_bar = self.mini_show_speed || self.mini_show_damage || self.mini_show_slots;
        let mut grid = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .bg(p.surface)
            .when(has_bottom_bar, |d| d.border_b_1().border_color(p.border));

        if selected.is_empty() {
            grid = grid.child(
                div()
                    .w_full()
                    .h(px(MINI_ROW_H))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.muted)
                    .child("点击右上角齿轮添加快捷开关"),
            );
        } else {
            let total_rows = selected.len().div_ceil(3);
            for (r_idx, chunk) in selected.chunks(3).enumerate() {
                let row_bottom = r_idx + 1 < total_rows;
                let mut row = div().w_full().h(px(MINI_ROW_H)).flex().items_center();
                for c_idx in 0..3 {
                    if let Some(spec) = chunk.get(c_idx) {
                        let fid = spec.id;
                        let is_hud = fid == ids::TARGET_HUD;
                        let active = if is_hud {
                            self.hud_cfg.enabled
                        } else {
                            is_on(fid)
                        };
                        let enabled = if is_hud { true } else { can(fid) };
                        let is_lit = active && enabled;
                        let label = spec.mini_label.unwrap_or(spec.title);
                        let c_toggle = self.client.clone();
                        let ent_hud = cx.entity().clone();
                        let mut cell = div()
                            .id(("m-chip", fid.0 as usize))
                            .w(relative(1.0 / 3.0))
                            .min_w_0()
                            .h_full()
                            .px(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .border_color(p.border_subtle)
                            .when(c_idx < 2, |d| d.border_r_1())
                            .when(row_bottom, |d| d.border_b_1())
                            .bg(if is_lit {
                                p.active_cell_bg
                            } else {
                                rgba(0x00000000).into()
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(if is_lit {
                                        p.green
                                    } else if enabled {
                                        p.border_strong
                                    } else {
                                        p.track
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if is_lit {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_lit {
                                        p.text
                                    } else if enabled {
                                        p.text_secondary
                                    } else {
                                        p.muted
                                    })
                                    .truncate()
                                    .child(label),
                            );
                        if enabled {
                            cell = cell
                                .hover(|s| {
                                    s.bg(if is_lit {
                                        p.active_cell_hover
                                    } else {
                                        p.surface_hover
                                    })
                                    .text_color(p.text)
                                })
                                .active(|s| s.bg(p.surface_active))
                                .on_click(move |_, _, cx| {
                                    if is_hud {
                                        ent_hud.update(cx, |this, cx| this.toggle_hud(cx));
                                    } else {
                                        c_toggle.toggle_bool(fid, None);
                                        cx.refresh_windows();
                                    }
                                });
                        }
                        row = row.child(cell);
                    } else {
                        row = row.child(
                            div()
                                .w(relative(1.0 / 3.0))
                                .h_full()
                                .border_color(p.border_subtle)
                                .when(c_idx < 2, |d| d.border_r_1())
                                .when(row_bottom, |d| d.border_b_1()),
                        );
                    }
                }
                grid = grid.child(row);
            }
        }

        let mut root = div()
            .id("mini-shell-root")
            .relative()
            .size_full()
            .rounded(px(6.0))
            .border_1()
            .border_color(p.border)
            .bg(p.surface)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(top_bar)
            .child(grid);

        if self.mini_show_speed {
            let can_spd = can(ids::PLAYER_SPEED);
            let mut spd_seg = segmented_shell(p);
            for (bid, spd, lbl) in [
                ("m-spd-05", 0.5f32, "0.5"),
                ("m-spd-1", 1.0, "1x"),
                ("m-spd-15", 1.5, "1.5"),
                ("m-spd-2", 2.0, "2x"),
                ("m-spd-3", 3.0, "3x"),
            ] {
                let c = self.client.clone();
                let sel = (t.player_speed - spd).abs() < 0.05;
                spd_seg = spd_seg.child(seg_item(bid, lbl, sel, can_spd, p, move |_| {
                    c.set_float(ids::PLAYER_SPEED, spd);
                }));
            }
            root = root.child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .h(px(MINI_SPEED_H))
                    .px(px(6.0))
                    .bg(p.bg)
                    .when(self.mini_show_damage || self.mini_show_slots, |d| {
                        d.border_b_1().border_color(p.border)
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_xs().text_color(p.text_secondary).child("移速"))
                    .child(spd_seg),
            );
        }

        if self.mini_show_damage {
            let can_dmg = can(ids::OUTGOING_DAMAGE_MULT);
            let mut dmg_seg = segmented_shell(p);
            for (bid, mult, lbl) in [
                ("m-dmg-1", 1.0f32, "1x"),
                ("m-dmg-2", 2.0, "2x"),
                ("m-dmg-5", 5.0, "5x"),
                ("m-dmg-10", 10.0, "10x"),
            ] {
                let c = self.client.clone();
                let sel = (t.damage_out_mult - mult).abs() < 0.05;
                dmg_seg = dmg_seg.child(seg_item(bid, lbl, sel, can_dmg, p, move |_| {
                    c.set_float(ids::OUTGOING_DAMAGE_MULT, mult);
                }));
            }
            root = root.child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .h(px(MINI_DAMAGE_H))
                    .px(px(6.0))
                    .bg(p.bg)
                    .when(self.mini_show_slots, |d| {
                        d.border_b_1().border_color(p.border)
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_xs().text_color(p.text_secondary).child("伤害"))
                    .child(dmg_seg),
            );
        }

        if self.mini_show_slots {
            let cur_pos = t.pos;
            let cur_block = t.block_id;
            let mut slot_bar = div()
                .flex_1()
                .min_h(px(MINI_SLOTS_H))
                .w_full()
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .bg(p.sidebar);
            for idx in 0..3 {
                let slot = self.trainer_view.saved_slots[idx];
                let ent = cx.entity().clone();
                let c_warp = self.client.clone();
                let lbl = if slot.is_some() {
                    format!("传{}", idx + 1)
                } else {
                    format!("存{}", idx + 1)
                };
                slot_bar = slot_bar.child(div().flex_1().child(action_btn(
                    ("mini-slot", idx),
                    None,
                    lbl,
                    in_world,
                    p,
                    move |cx| {
                        if let Some(saved) = slot {
                            warp_to_saved_slot(&c_warp, saved, idx);
                        } else if !is_valid_pos(cur_pos) {
                            c_warp.show_toast("当前坐标尚未就绪");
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
                None,
                "还原",
                connected,
                p,
                move |_| {
                    c_reset.run_action_with_toast(ActionCommand::RollbackAll, "已还原全部修改");
                },
            ));
            root = root.child(slot_bar);
        }

        if self.mini_opacity_menu_open {
            let mut menu = div()
                .id("mini-op-menu")
                .absolute()
                .top(px(24.0))
                .left(px(6.0))
                .right(px(6.0))
                .p(px(1.0))
                .gap(px(2.0))
                .rounded_md()
                .bg(p.popover)
                .border_1()
                .border_color(p.border_strong)
                .shadow_md()
                .flex()
                .items_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            for pct in [100u8, 90, 80, 70, 60, 50, 40] {
                let selected = self.mini_opacity == pct;
                let opt = div()
                    .id(("mini-op-opt", pct as usize))
                    .flex_1()
                    .h(px(20.0))
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .bg(if selected {
                        p.active_cell_bg
                    } else {
                        rgba(0x00000000).into()
                    })
                    .text_color(if selected {
                        p.accent
                    } else {
                        p.text_secondary
                    })
                    .hover(|s| {
                        s.bg(if selected {
                            p.active_cell_hover
                        } else {
                            p.surface_hover
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mini_opacity = pct;
                        this.mini_opacity_menu_open = false;
                        let hwnd = this.ensure_hwnd();
                        win32::set_window_opacity(hwnd, opacity_to_alpha(pct));
                        this.persist_config();
                        cx.notify();
                    }))
                    .child(format!("{pct}%"));
                menu = menu.child(opt);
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

        if let Some(notice) = self.snap.last_notice.clone() {
            let c_dismiss = self.client.clone();
            root = root.child(
                div()
                    .absolute()
                    .top(px(26.0))
                    .left(px(6.0))
                    .right(px(6.0))
                    .px_2()
                    .py(px(3.0))
                    .rounded_sm()
                    .bg(p.danger_soft)
                    .border_1()
                    .border_color(p.danger_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .text_xs()
                    .text_color(p.red)
                    .child(div().flex_1().min_w_0().truncate().child(notice))
                    .child(
                        div()
                            .id("mini-notice-dismiss")
                            .flex_shrink_0()
                            .on_click(move |_, _, cx| {
                                c_dismiss.dismiss_notice();
                                cx.refresh_windows();
                            })
                            .child(icon(IconName::X, 11.0, p.red)),
                    ),
            );
        }

        if let Some(toast) = self.toast_overlay(p) {
            root = root.child(toast);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::mini_window_size;

    #[test]
    fn dynamic_mini_size_matches_v3_spec_formula() {
        assert_eq!(mini_window_size(0, false, false, false), (306.0, 50.0));
        assert_eq!(mini_window_size(6, false, false, true), (306.0, 102.0));
        assert_eq!(mini_window_size(12, true, true, true), (306.0, 206.0));
        assert_eq!(mini_window_size(15, true, true, true), (306.0, 230.0));
        assert_eq!(mini_window_size(22, true, true, true), (306.0, 302.0));
    }
}
