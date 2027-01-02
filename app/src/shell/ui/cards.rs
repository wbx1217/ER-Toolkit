use super::{MAX_VISIBLE_ROWS, feature_help, two_line_tooltip};
use super::{Palette, icon, kbd_badge, type_scale, unavailable_badge};
use crate::ipc::TrainerClient;
use er_protocol::FeatureId;
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Clone, Copy)]
pub struct CellEdges {
    pub half: bool,
    pub right: bool,
    pub bottom: bool,
}

impl CellEdges {
    fn bottom_corners(&self) -> (bool, bool) {
        (
            !self.bottom && (!self.half || self.right),
            !self.bottom && (!self.half || !self.right),
        )
    }
}

pub fn settings_section(label: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .px_4()
        .h(px(32.0))
        .flex()
        .items_center()
        .text_size(px(type_scale::SECTION))
        .font_weight(FontWeight::NORMAL)
        .text_color(p.text)
        .child(label.into())
}

/// Standard settings form row: full-width label/control pair with a bottom
/// divider. Callers chain their own `track_focus`, `anchor_scroll`,
/// `on_click`/`on_key_down`, or height overrides.
pub fn setting_row(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .px_4()
        .py(px(8.0))
        .border_b_1()
        .border_color(p.border_subtle)
}

/// Settings row that hosts a segmented or other compact control pair.
pub fn control_row(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    setting_row(id, p).py(px(7.5)).gap_2()
}

/// Shared hover/focus surface for a whole-row setting control.
pub fn setting_row_interactive(row: Stateful<Div>, p: Palette) -> Stateful<Div> {
    row.hover(|s| s.bg(p.surface_hover))
        .focus_visible(|s| s.bg(p.surface_hover))
}

pub fn toggle_row_layout(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(12.0))
        .min_h(px(36.0))
}

pub fn list_row(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    list_row_bordered(id, p, true)
}

pub fn list_row_bordered(id: impl Into<ElementId>, p: Palette, bottom: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .px(px(12.0))
        .min_h(px(36.0))
        .py(px(3.0))
        .border_color(p.border_subtle)
        .when(bottom, |d| d.border_b_1())
        .when(!bottom, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
        .hover(|s| s.bg(p.surface_hover))
}

/// Whole-cell clickable toggle with B×C active emerald background tint.
pub fn whole_cell_toggle(
    spec: (&'static str, FeatureId, &'static str, Option<&str>),
    checked: bool,
    enabled: bool,
    badge_kind: Option<ToggleBadge>,
    client: TrainerClient,
    p: Palette,
    edges: CellEdges,
) -> impl IntoElement {
    configurable_toggle(spec, checked, enabled, badge_kind, client, p, edges, None)
}

#[allow(clippy::too_many_arguments)]
pub fn configurable_toggle(
    spec: (&'static str, FeatureId, &'static str, Option<&str>),
    checked: bool,
    enabled: bool,
    badge_kind: Option<ToggleBadge>,
    client: TrainerClient,
    p: Palette,
    edges: CellEdges,
    settings: Option<AnyElement>,
) -> impl IntoElement {
    let (id_str, feature_id, label, hotkey) = spec;
    let is_active = checked && enabled;
    let mut left = div().flex().items_center().gap(px(8.0)).min_w_0().child(
        div()
            .text_size(px(type_scale::CONTROL))
            .text_color(if enabled || is_active {
                p.text
            } else {
                p.muted
            })
            .truncate()
            .child(label),
    );
    if let Some(ToggleBadge::Unavailable) = badge_kind {
        left = left.child(unavailable_badge("不可用", p));
    }
    if let Some(hk) = hotkey {
        left = left.child(kbd_badge(hk.to_string(), p));
    }

    let tip = client.memory_tip(feature_id);
    let mut cell = toggle_row_layout(("tog-cell", feature_id.0 as usize))
        .tooltip(move |w, cx| two_line_tooltip(feature_help(feature_id).into(), tip.into(), w, cx))
        .border_color(p.border_subtle)
        .child(left)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(settings)
                .child(
                    Switch::new(id_str)
                        .with_size(Size::Medium)
                        .tab_stop(false)
                        .checked(checked)
                        .disabled(!enabled)
                        .color(p.green),
                ),
        );

    cell = if edges.half {
        cell.w(relative(0.5))
    } else {
        cell.w_full()
    };
    if edges.right {
        cell = cell.border_r_1();
    }
    if edges.bottom {
        cell = cell.border_b_1();
    } else {
        let (left, right) = edges.bottom_corners();
        if left {
            cell = cell.rounded_bl(px(7.0));
        }
        if right {
            cell = cell.rounded_br(px(7.0));
        }
    }
    if enabled {
        cell = cell
            .hover(|s| s.bg(p.surface_hover))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, _, cx| {
                client.toggle_bool(feature_id, None);
                cx.refresh_windows();
            });
    }
    cell
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToggleBadge {
    Unavailable,
}

pub fn toggle_row(
    spec: (&'static str, FeatureId, &'static str, Option<&str>),
    checked: bool,
    enabled: bool,
    badge_kind: Option<ToggleBadge>,
    client: TrainerClient,
    p: Palette,
    bottom: bool,
) -> impl IntoElement {
    whole_cell_toggle(
        spec,
        checked,
        enabled,
        badge_kind,
        client,
        p,
        CellEdges {
            half: false,
            right: false,
            bottom,
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub fn collapsible_card_with_right(
    id_idx: usize,
    ic: IconName,
    title: &'static str,

    right_slot: Option<AnyElement>,
    open: bool,
    p: Palette,
    body: impl IntoElement,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let header_left = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_w_0()
        .child(icon(ic, 14.0, p.accent_ink))
        .child(
            div()
                .text_size(px(type_scale::DIALOG))
                .whitespace_nowrap()
                .font_weight(FontWeight::NORMAL)
                .text_color(p.text)
                .child(title),
        );

    let mut header_right = div().flex().items_center().gap(px(8.0)).flex_shrink_0();
    if let Some(slot) = right_slot {
        header_right = header_right.child(slot);
    }
    header_right = header_right.child(icon(
        if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        },
        14.0,
        p.muted,
    ));

    let header = div()
        .id(("card-hdr", id_idx))
        .w_full()
        .h(px(36.0))
        .bg(p.surface)
        .rounded_tl(px(7.0))
        .rounded_tr(px(7.0))
        .when(!open, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
        .border_b_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px(px(12.0))
        .hover(|d| d.bg(p.surface_hover))
        .active(|s| s.bg(p.surface_active))
        .on_click(move |_, _, cx| on_toggle(cx))
        .child(header_left)
        .child(header_right);

    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(px(8.0))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .child(
            Collapsible::new()
                .w_full()
                .motion_id(("card-motion", id_idx))
                .open(open)
                .child(header)
                .content(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .rounded_bl(px(7.0))
                        .rounded_br(px(7.0))
                        .child(body),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
pub fn collapsible_card(
    id_idx: usize,
    ic: IconName,
    title: &'static str,

    open: bool,
    p: Palette,
    body: impl IntoElement,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    collapsible_card_with_right(id_idx, ic, title, None, open, p, body, on_toggle)
}

pub fn fav_star_btn(
    id: impl Into<ElementId>,
    fav: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_shrink_0()
        .p(px(4.0))
        .rounded(px(5.0))
        .hover(|s| s.bg(p.surface_hover))
        .on_click(move |_, _, cx| on_click(cx))
        .child(icon(
            if fav {
                IconName::StarFill
            } else {
                IconName::Star
            },
            14.0,
            if fav { p.amber } else { p.muted },
        ))
}

#[allow(clippy::too_many_arguments)]
pub fn table_card_shell(
    scroll_id: &'static str,
    pad: f32,
    min_table_w: f32,
    content_w: f32,
    truncated_total: Option<usize>,
    thead: impl IntoElement,
    rows: impl IntoElement,
    p: Palette,
) -> impl IntoElement {
    let mut table_card = div()
        .flex_1()
        .min_h_0()
        .mx(px(pad))
        .mb_3()
        .rounded(px(8.0))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .id(scroll_id)
                .overflow_x_scroll()
                .child(thead)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w(px(min_table_w))
                        .overflow_y_scrollbar()
                        .child(rows),
                ),
        );

    if let Some(total_filtered) = truncated_total {
        table_card = table_card.child(
            div()
                .flex_shrink_0()
                .w_full()
                .rounded_bl(px(7.0))
                .rounded_br(px(7.0))
                .px_3()
                .py(px(7.0))
                .bg(p.bg)
                .border_t_1()
                .border_color(p.border)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.muted)
                .child(div().whitespace_nowrap().child(format!(
                    "已显示前 {MAX_VISIBLE_ROWS} 项（共 {total_filtered} 项）"
                )))
                .when(content_w >= 460.0, |d| {
                    d.child(div().whitespace_nowrap().child("输入关键词缩小范围"))
                }),
        );
    }

    table_card
}

#[cfg(test)]
mod tests {
    #[test]
    fn expanded_card_rounds_only_outer_bottom_corners() {
        let corners = |half, right, bottom| {
            super::CellEdges {
                half,
                right,
                bottom,
            }
            .bottom_corners()
        };
        assert_eq!(corners(false, false, false), (true, true));
        assert_eq!(corners(true, true, false), (true, false));
        assert_eq!(corners(true, false, false), (false, true));
        assert_eq!(corners(true, true, true), (false, false));
        assert_eq!(corners(false, false, true), (false, false));
    }
}
