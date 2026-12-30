use er_protocol::{ActionCommand, BlockWarpTarget, FeatureId, ids, pickup_mask};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::scroll::{ScrollableElement, ScrollbarMode};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::theme::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable, Icon, Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::ipc::{ClientSnapshot, TrainerClient};

pub const MAX_VISIBLE_ROWS: usize = 120;

pub fn parse_theme_mode(s: &str) -> ThemeMode {
    if s.eq_ignore_ascii_case("light") {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

pub fn theme_mode_str(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    }
}

/// Apply the locked UI v3 B×C (Precision Workbench × Active Emerald Tint) tokens
/// into `gpui_kit::component::theme::Theme` so built-in and custom controls stay unified.
pub fn apply_app_theme(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        theme.scrollbar_mode = ScrollbarMode::Always;
        theme.radius = px(5.0);
        theme.radius_lg = px(8.0);
        theme.window_radius = px(6.0);
        theme.focus_ring = true;

        match mode {
            ThemeMode::Dark => {
                theme.colors.sidebar = rgb(0x0f1115).into();
                theme.colors.sidebar_border = rgb(0x232833).into();
                theme.colors.sidebar_accent = rgb(0x232a36).into();
                theme.colors.sidebar_accent_foreground = rgb(0xe8ecf2).into();
                theme.colors.sidebar_foreground = rgb(0xa7b0bf).into();
                theme.colors.background = rgb(0x14171c).into();
                theme.colors.group_box = rgb(0x1b1f26).into();
                theme.colors.group_box_foreground = rgb(0xe8ecf2).into();
                theme.colors.popover = rgb(0x20252e).into();
                theme.colors.popover_foreground = rgb(0xe8ecf2).into();
                theme.colors.accent = rgb(0x242933).into();
                theme.colors.accent_foreground = rgb(0xe8ecf2).into();
                theme.colors.muted = rgb(0x222731).into();
                theme.colors.muted_foreground = rgb(0x7e8899).into();
                theme.colors.secondary = rgb(0x222731).into();
                theme.colors.secondary_foreground = rgb(0xa7b0bf).into();
                theme.colors.border = rgb(0x2a303c).into();
                theme.colors.input = rgb(0x3b4352).into();
                theme.colors.table = rgb(0x1b1f26).into();
                theme.colors.table_head = rgb(0x14171c).into();
                theme.colors.table_head_foreground = rgb(0x7e8899).into();
                theme.colors.table_row_border = rgb(0x232833).into();
                theme.colors.table_hover = rgb(0x242933).into();
                theme.colors.foreground = rgb(0xe8ecf2).into();
                theme.colors.primary = rgb(0x5b9bff).into();
                theme.colors.primary_hover = rgb(0x74abff).into();
                theme.colors.primary_active = rgb(0x4186f5).into();
                theme.colors.primary_foreground = rgb(0x0b1220).into();
                theme.colors.ring = rgb(0x5b9bff).into();
                theme.colors.success = rgb(0x22c55e).into();
                theme.colors.success_foreground = rgb(0x0b1220).into();
                theme.colors.warning = rgb(0xf59e0b).into();
                theme.colors.warning_foreground = rgb(0x14171c).into();
                theme.colors.danger = rgb(0xf87171).into();
                theme.colors.danger_foreground = rgb(0x0b1220).into();
                theme.colors.scrollbar = rgba(0x00000000).into();
                theme.colors.scrollbar_thumb = rgba(0x7e889966).into();
                theme.colors.scrollbar_thumb_hover = rgba(0xa7b0bf99).into();
            }
            ThemeMode::Light => {
                theme.colors.sidebar = rgb(0xf3f4f6).into();
                theme.colors.sidebar_border = rgb(0xe2e5ec).into();
                theme.colors.sidebar_accent = rgb(0xe4e8f0).into();
                theme.colors.sidebar_accent_foreground = rgb(0x111827).into();
                theme.colors.sidebar_foreground = rgb(0x4b5563).into();
                theme.colors.background = rgb(0xfafafb).into();
                theme.colors.group_box = rgb(0xffffff).into();
                theme.colors.group_box_foreground = rgb(0x111827).into();
                theme.colors.popover = rgb(0xffffff).into();
                theme.colors.popover_foreground = rgb(0x111827).into();
                theme.colors.accent = rgb(0xeef0f4).into();
                theme.colors.accent_foreground = rgb(0x111827).into();
                theme.colors.muted = rgb(0xeaecef).into();
                theme.colors.muted_foreground = rgb(0x64748b).into();
                theme.colors.secondary = rgb(0xeaecef).into();
                theme.colors.secondary_foreground = rgb(0x4b5563).into();
                theme.colors.border = rgb(0xe2e5ec).into();
                theme.colors.input = rgb(0xcbd2de).into();
                theme.colors.table = rgb(0xffffff).into();
                theme.colors.table_head = rgb(0xfafafb).into();
                theme.colors.table_head_foreground = rgb(0x64748b).into();
                theme.colors.table_row_border = rgb(0xeef0f4).into();
                theme.colors.table_hover = rgb(0xeef0f4).into();
                theme.colors.foreground = rgb(0x111827).into();
                theme.colors.primary = rgb(0x2563eb).into();
                theme.colors.primary_hover = rgb(0x1d4ed8).into();
                theme.colors.primary_active = rgb(0x1e40af).into();
                theme.colors.primary_foreground = rgb(0xffffff).into();
                theme.colors.ring = rgb(0x2563eb).into();
                theme.colors.success = rgb(0x16a34a).into();
                theme.colors.success_foreground = rgb(0xffffff).into();
                theme.colors.warning = rgb(0xb45309).into();
                theme.colors.warning_foreground = rgb(0xffffff).into();
                theme.colors.danger = rgb(0xdc2626).into();
                theme.colors.danger_foreground = rgb(0xffffff).into();
                theme.colors.scrollbar = rgba(0x00000000).into();
                theme.colors.scrollbar_thumb = rgba(0x64748b58).into();
                theme.colors.scrollbar_thumb_hover = rgba(0x4b55638c).into();
            }
        }
    });
}

/// Resolved semantic snapshot from `cx.theme()` plus the 4 app-specific extension tokens.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub sidebar_border: Hsla,
    pub sidebar_accent: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub popover: Hsla,
    pub track: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_soft: Hsla,
    pub primary_fg: Hsla,
    pub green: Hsla,
    pub green_soft: Hsla,
    pub green_border: Hsla,
    pub amber: Hsla,
    pub amber_soft: Hsla,
    pub amber_border: Hsla,
    pub red: Hsla,
    pub danger_soft: Hsla,
    pub danger_border: Hsla,
    pub backdrop: Hsla,
    pub toast_bg: Hsla,
    pub toast_text: Hsla,
    // Extension tokens beyond gpui_kit::ThemeColor
    pub active_cell_bg: Hsla,
    pub active_cell_hover: Hsla,
    pub night_badge: Hsla,
    pub night_badge_soft: Hsla,
}

impl Palette {
    pub fn from_theme(theme: &Theme) -> Self {
        let c = &theme.colors;
        let is_dark = theme.mode == ThemeMode::Dark;
        Self {
            bg: c.background,
            sidebar: c.sidebar,
            sidebar_border: c.sidebar_border,
            sidebar_accent: c.sidebar_accent,
            surface: c.group_box,
            surface_hover: c.accent,
            surface_active: c.sidebar_accent,
            popover: c.popover,
            track: c.muted,
            border: c.border,
            border_subtle: c.table_row_border,
            border_strong: c.input,
            text: c.foreground,
            text_secondary: c.secondary_foreground,
            muted: c.muted_foreground,
            accent: c.primary,
            accent_hover: c.primary_hover,
            accent_active: c.primary_active,
            accent_soft: if is_dark {
                rgba(0x5b9bff24).into()
            } else {
                rgba(0x2563eb1a).into()
            },
            primary_fg: c.primary_foreground,
            green: c.success,
            green_soft: if is_dark {
                rgb(0x11281b).into()
            } else {
                rgb(0xf0fdf4).into()
            },
            green_border: if is_dark {
                rgb(0x1d4a31).into()
            } else {
                rgb(0xbbf7d0).into()
            },
            amber: c.warning,
            amber_soft: if is_dark {
                rgb(0x2b2110).into()
            } else {
                rgb(0xfffbeb).into()
            },
            amber_border: if is_dark {
                rgb(0x6b4e16).into()
            } else {
                rgb(0xfde68a).into()
            },
            red: c.danger,
            danger_soft: if is_dark {
                rgb(0x2e1619).into()
            } else {
                rgb(0xfef2f2).into()
            },
            danger_border: if is_dark {
                rgb(0x6b2830).into()
            } else {
                rgb(0xfecaca).into()
            },
            backdrop: if is_dark {
                rgba(0x00000088).into()
            } else {
                rgba(0x11182748).into()
            },
            toast_bg: if is_dark {
                rgb(0x242933).into()
            } else {
                rgb(0x111827).into()
            },
            toast_text: if is_dark {
                rgb(0xe8ecf2).into()
            } else {
                rgb(0xf9fafb).into()
            },
            active_cell_bg: if is_dark {
                rgba(0x22c55e1a).into()
            } else {
                rgba(0x16a34a14).into()
            },
            active_cell_hover: if is_dark {
                rgba(0x22c55e29).into()
            } else {
                rgba(0x16a34a21).into()
            },
            night_badge: if is_dark {
                rgb(0x818cf8).into()
            } else {
                rgb(0x4f46e5).into()
            },
            night_badge_soft: if is_dark {
                rgba(0x818cf824).into()
            } else {
                rgba(0x4f46e51a).into()
            },
        }
    }
}

pub fn icon(name: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    Icon::new(name).size(px(size_px)).text_color(color)
}

pub fn is_valid_pos(pos: [f32; 3]) -> bool {
    pos.iter().all(|v| v.is_finite())
        && !(pos[0].abs() < 0.001 && pos[1].abs() < 0.001 && pos[2].abs() < 0.001)
}

pub fn simple_tooltip(text: &'static str, window: &mut Window, cx: &mut App) -> AnyView {
    Tooltip::new(text).build(window, cx)
}

pub fn two_line_tooltip(
    line1: String,
    line2: String,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    Tooltip::element(move |_, cx| {
        let p = Palette::from_theme(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(line1.clone()),
            )
            .child(div().text_xs().text_color(p.text_secondary).child(line2.clone()))
    })
    .build(window, cx)
}

pub fn action_btn(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let fg = if enabled { p.text } else { p.muted };
    let icon_fg = if enabled { p.text_secondary } else { p.muted };
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(7.0))
        .py(px(3.0))
        .rounded_md()
        .border_1()
        .border_color(if enabled { p.border_strong } else { p.border })
        .bg(if enabled { p.surface } else { p.bg })
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg);

    if let Some(ic) = leading {
        el = el.child(icon(ic, 12.0, icon_fg));
    }
    el = el.child(label.into());

    if enabled {
        el = el
            .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, _, cx| {
                on_click(cx);
                cx.refresh_windows();
            });
    }
    el
}

pub fn action_btn_warning(
    id: impl Into<ElementId>,
    leading: IconName,
    label: &'static str,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(7.0))
        .py(px(3.0))
        .rounded_md()
        .border_1()
        .border_color(p.amber_border)
        .bg(p.amber_soft)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.amber)
        .hover(|s| s.bg(p.surface_hover))
        .active(|s| s.bg(p.surface_active))
        .on_click(move |_, _, cx| {
            on_click(cx);
            cx.refresh_windows();
        })
        .child(icon(leading, 12.0, p.amber))
        .child(label)
}

pub fn tab_pill(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(3.5))
        .rounded_md()
        .border_1()
        .border_color(if active {
            p.border
        } else {
            rgba(0x00000000).into()
        })
        .bg(if active {
            p.surface
        } else {
            rgba(0x00000000).into()
        })
        .text_xs()
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if active { p.text } else { p.text_secondary })
        .hover(|s| s.bg(p.surface_active).text_color(p.text))
        .active(|s| s.bg(p.border_strong))
        .on_click(move |_, _, cx| on_click(cx))
        .child(label)
}

pub fn seg_item(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .px(px(6.5))
        .py(px(1.5))
        .rounded_sm()
        .border_1()
        .border_color(if selected && enabled {
            p.border_strong
        } else {
            rgba(0x00000000).into()
        })
        .bg(if selected && enabled {
            p.surface
        } else {
            rgba(0x00000000).into()
        })
        .text_xs()
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if !enabled {
            p.muted
        } else if selected {
            p.text
        } else {
            p.text_secondary
        })
        .child(label);

    if enabled {
        el = el
            .hover(|s| s.text_color(p.text))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, _, cx| {
                on_click(cx);
                cx.refresh_windows();
            });
    }
    el
}

pub fn segmented_shell(p: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded_md()
        .bg(p.track)
        .border_1()
        .border_color(p.border)
}

pub fn kbd_badge(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(3.5))
        .py(px(0.5))
        .rounded_sm()
        .bg(p.track)
        .border_1()
        .border_color(p.border)
        .text_xs()
        .text_color(p.muted)
        .child(label)
}

pub fn unavailable_badge(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(4.0))
        .py(px(0.5))
        .rounded_sm()
        .bg(p.amber_soft)
        .border_1()
        .border_color(p.amber_border)
        .text_xs()
        .text_color(p.amber)
        .child(label)
}

pub fn reserved_badge(p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(4.0))
        .py(px(0.5))
        .rounded_sm()
        .bg(p.track)
        .text_xs()
        .text_color(p.muted)
        .child("预留")
}

#[derive(Clone, Copy)]
pub struct CellEdges {
    pub half: bool,
    pub right: bool,
    pub bottom: bool,
}

pub fn toggle_chip(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(7.0))
        .py(px(2.0))
        .rounded_sm()
        .border_1()
        .border_color(if enabled && selected {
            rgba(0x00000000).into()
        } else {
            p.border
        })
        .bg(if !enabled {
            p.bg
        } else if selected {
            p.active_cell_bg
        } else {
            p.bg
        })
        .text_xs()
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if !enabled {
            p.muted
        } else if selected {
            p.text
        } else {
            p.text_secondary
        })
        .child(
            div()
                .size(px(5.0))
                .rounded_full()
                .bg(if enabled && selected {
                    p.green
                } else {
                    p.border_strong
                }),
        )
        .child(label);
    if enabled {
        el = el
            .hover(|s| {
                s.bg(if selected {
                    p.active_cell_hover
                } else {
                    p.surface_hover
                })
                .text_color(p.text)
            })
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, _, cx| {
                on_click(cx);
                cx.refresh_windows();
            });
    }
    el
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
        .px(px(10.0))
        .py(px(6.0))
        .border_color(p.border_subtle)
        .when(bottom, |d| d.border_b_1())
        .hover(|s| s.bg(p.surface_hover))
}

/// Whole-cell clickable toggle with B×C active emerald background tint.
pub fn whole_cell_toggle(
    spec: (&'static str, FeatureId, &'static str, Option<&'static str>),
    checked: bool,
    enabled: bool,
    badge_kind: Option<ToggleBadge>,
    client: TrainerClient,
    p: Palette,
    edges: CellEdges,
) -> impl IntoElement {
    let (id_str, feature_id, label, hotkey) = spec;
    let is_active = checked && enabled;
    let mut left = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .min_w_0()
        .child(
            div()
                .text_xs()
                .font_weight(if is_active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if enabled || is_active { p.text } else { p.muted })
                .truncate()
                .child(label),
        );
    match badge_kind {
        Some(ToggleBadge::Unavailable) => left = left.child(unavailable_badge("不可用", p)),
        Some(ToggleBadge::Reserved) => left = left.child(reserved_badge(p)),
        None => {}
    }
    if let Some(hk) = hotkey {
        left = left.child(kbd_badge(hk, p));
    }

    let mut cell = div()
        .id(("tog-cell", feature_id.0 as usize))
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .px(px(9.0))
        .py(px(5.5))
        .border_color(p.border_subtle)
        .bg(if is_active {
            p.active_cell_bg
        } else {
            rgba(0x00000000).into()
        })
        .child(left)
        .child(
            Switch::new(id_str)
                .with_size(Size::Small)
                .tab_stop(false)
                .checked(checked)
                .disabled(!enabled)
                .color(p.green),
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
    }
    if enabled {
        cell = cell
            .hover(|s| {
                s.bg(if is_active {
                    p.active_cell_hover
                } else {
                    p.surface_hover
                })
            })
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
    Reserved,
}

pub fn toggle_row(
    spec: (&'static str, FeatureId, &'static str, Option<&'static str>),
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
    badge: Option<String>,
    header_active_bg: bool,
    right_slot: Option<AnyElement>,
    open: bool,
    p: Palette,
    body: impl IntoElement,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let mut header_left = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .child(icon(ic, 13.0, p.accent))
        .child(
            div()
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(title),
        );
    if let Some(b) = badge {
        header_left = header_left.child(
            div()
                .h(px(17.0))
                .px(px(6.0))
                .rounded_full()
                .bg(if header_active_bg {
                    p.green_soft
                } else if open {
                    p.track
                } else {
                    p.accent_soft
                })
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if header_active_bg {
                    p.green
                } else if open {
                    p.text_secondary
                } else {
                    p.accent
                })
                .child(b),
        );
    }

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
        13.0,
        p.muted,
    ));

    let header = div()
        .id(("card-hdr", id_idx))
        .w_full()
        .h(px(33.0))
        .rounded_tl(px(7.0))
        .rounded_tr(px(7.0))
        .when(!open, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px(px(10.0))
        .bg(if header_active_bg {
            p.active_cell_bg
        } else {
            p.surface
        })
        .border_b_1()
        .border_color(if open {
            p.border_subtle
        } else {
            rgba(0x00000000).into()
        })
        .hover(|s| {
            s.bg(if header_active_bg {
                p.active_cell_hover
            } else {
                p.surface_hover
            })
        })
        .active(|s| s.bg(p.surface_active))
        .on_click(move |_, _, cx| on_toggle(cx))
        .child(header_left)
        .child(header_right);

    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .child(
            Collapsible::new()
                .w_full()
                .motion_id(("card-motion", id_idx))
                .open(open)
                .child(header)
                .content(div().w_full().flex().flex_col().child(body)),
        )
}

#[allow(clippy::too_many_arguments)]
pub fn collapsible_card(
    id_idx: usize,
    ic: IconName,
    title: &'static str,
    badge: Option<String>,
    open: bool,
    p: Palette,
    body: impl IntoElement,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    collapsible_card_with_right(id_idx, ic, title, badge, false, None, open, p, body, on_toggle)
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
        .p(px(2.0))
        .rounded_sm()
        .hover(|s| s.bg(p.surface_active))
        .on_click(move |_, _, cx| on_click(cx))
        .child(icon(
            if fav {
                IconName::StarFill
            } else {
                IconName::Star
            },
            13.0,
            if fav { p.amber } else { p.muted },
        ))
}

#[allow(clippy::too_many_arguments)]
pub fn table_card_shell(
    scroll_id: &'static str,
    pad: f32,
    min_table_w: f32,
    content_w: f32,
    total_filtered: usize,
    thead: impl IntoElement,
    rows: impl IntoElement,
    p: Palette,
) -> impl IntoElement {
    let mut table_card = div()
        .flex_1()
        .min_h_0()
        .mx(px(pad))
        .mb_3()
        .rounded_lg()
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

    if total_filtered > MAX_VISIBLE_ROWS {
        table_card = table_card.child(
            div()
                .flex_shrink_0()
                .w_full()
                .rounded_bl(px(7.0))
                .rounded_br(px(7.0))
                .px_3()
                .py(px(6.0))
                .bg(p.bg)
                .border_t_1()
                .border_color(p.border)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_xs()
                .text_color(p.muted)
                .child(
                    div()
                        .whitespace_nowrap()
                        .child(format!("已显示前 {MAX_VISIBLE_ROWS} 项（共 {total_filtered} 项）")),
                )
                .when(content_w >= 460.0, |d| {
                    d.child(div().whitespace_nowrap().child("输入关键词缩小范围"))
                }),
        );
    }

    table_card
}

pub fn count_pickup_mods(snap: &ClientSnapshot) -> usize {
    if !snap.connected {
        return 0;
    }
    let t = &snap.telemetry;
    let pickup_on = t.active_toggles.contains(&ids::AUTO_PICKUP);
    usize::from(pickup_on)
        + usize::from(t.active_toggles.contains(&ids::AUTO_PICKUP_SKIP_MINE_STONES))
        + usize::from(pickup_on && t.auto_pickup_mask != pickup_mask::DEFAULT)
        + usize::from(pickup_on && (t.auto_pickup_range - 2.0).abs() >= 0.05)
}

pub fn count_light_mods(snap: &ClientSnapshot) -> usize {
    if !snap.connected {
        return 0;
    }
    let t = &snap.telemetry;
    usize::from(t.light_mode != 0)
        + usize::from(t.active_toggles.contains(&ids::SENTRY_TORCH_REVEAL))
        + usize::from((t.buff_duration_mult - 1.0).abs() >= 0.05)
}

pub fn count_active_mods(snap: &ClientSnapshot) -> usize {
    if !snap.connected {
        return 0;
    }
    let t = &snap.telemetry;
    let pickup_on = t.active_toggles.contains(&ids::AUTO_PICKUP);
    t.active_toggles.len()
        + usize::from((t.damage_out_mult - 1.0).abs() >= 0.05)
        + usize::from((t.damage_in_mult - 1.0).abs() >= 0.05)
        + usize::from((t.player_speed - 1.0).abs() >= 0.05)
        + usize::from(pickup_on && t.auto_pickup_mask != pickup_mask::DEFAULT)
        + usize::from(pickup_on && (t.auto_pickup_range - 2.0).abs() >= 0.05)
        + usize::from(t.light_mode != 0)
        + usize::from((t.buff_duration_mult - 1.0).abs() >= 0.05)
}

pub fn warp_to_saved_slot(client: &TrainerClient, slot: ([f32; 3], i32), slot_idx: usize) {
    let (sp, saved_block) = slot;
    let toast = format!("已传送至槽 {}", slot_idx + 1);
    // Delegate distance & overworld-grid delta check to agent using live BlockPosition.
    if saved_block != 0 {
        client.run_action_with_toast(
            ActionCommand::WarpBlock(BlockWarpTarget {
                block_id: saved_block as u32,
                pos: sp,
                angle: 0.0,
            }),
            toast,
        );
    } else {
        client.run_action_with_toast(ActionCommand::WarpCoords { pos: sp }, toast);
    }
}

pub fn placeholder_panel(
    ic: IconName,
    title: &'static str,
    subtitle: &'static str,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .bg(p.bg)
        .p_6()
        .child(
            div()
                .px_8()
                .py_6()
                .rounded_lg()
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(icon(ic, 22.0, p.muted))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(title),
                )
                .child(div().text_xs().text_color(p.muted).child(subtitle)),
        )
}

#[cfg(test)]
mod tests {
    fn rel_lum(hex: u32) -> f64 {
        let lin = |c: u32| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin((hex >> 16) & 0xff)
            + 0.7152 * lin((hex >> 8) & 0xff)
            + 0.0722 * lin(hex & 0xff)
    }

    fn contrast(fg: u32, bg: u32) -> f64 {
        let (l1, l2) = (rel_lum(fg), rel_lum(bg));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    #[test]
    fn precision_workbench_dark_and_light_meet_wcag_aa() {
        // Dark theme text & primary button pairs
        assert!(contrast(0xe8ecf2, 0x14171c) >= 4.5);
        assert!(contrast(0xe8ecf2, 0x1b1f26) >= 4.5);
        assert!(contrast(0xa7b0bf, 0x1b1f26) >= 4.5);
        assert!(contrast(0x7e8899, 0x14171c) >= 4.5);
        assert!(contrast(0x0b1220, 0x5b9bff) >= 4.5);

        // Light theme text & primary button pairs
        assert!(contrast(0x111827, 0xfafafb) >= 4.5);
        assert!(contrast(0x111827, 0xffffff) >= 4.5);
        assert!(contrast(0x4b5563, 0xffffff) >= 4.5);
        assert!(contrast(0x64748b, 0xfafafb) >= 4.5);
        assert!(contrast(0xffffff, 0x2563eb) >= 4.5);
    }

    #[test]
    fn count_active_mods_reflects_connected_state_and_pickup_gating() {
        use super::{ClientSnapshot, count_active_mods, count_light_mods, count_pickup_mods};
        use er_protocol::{TelemetrySnapshot, ids, pickup_mask};

        let mut snap = ClientSnapshot {
            connected: false,
            telemetry: TelemetrySnapshot {
                in_world: false,
                active_toggles: vec![ids::GOD_MODE],
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(count_active_mods(&snap), 0);

        snap.connected = true;
        snap.telemetry.auto_pickup_range = 5.0;
        snap.telemetry.auto_pickup_mask = pickup_mask::ALL;
        assert_eq!(count_active_mods(&snap), 1);
        assert_eq!(count_pickup_mods(&snap), 0);
        assert_eq!(count_light_mods(&snap), 0);

        snap.telemetry.active_toggles.push(ids::AUTO_PICKUP);
        snap.telemetry.light_mode = 2;
        assert_eq!(count_active_mods(&snap), 5);
        assert_eq!(count_pickup_mods(&snap), 3);
        assert_eq!(count_light_mods(&snap), 1);
    }

    #[test]
    fn is_valid_pos_rejects_zero_and_non_finite() {
        use super::is_valid_pos;
        assert!(!is_valid_pos([0.0, 0.0, 0.0]));
        assert!(!is_valid_pos([f32::NAN, 1.0, 2.0]));
        assert!(!is_valid_pos([1.0, f32::INFINITY, 2.0]));
        assert!(is_valid_pos([10.0, 20.0, 30.0]));
    }
}
