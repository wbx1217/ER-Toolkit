use er_protocol::{ActionCommand, BlockWarpTarget, FeatureId, ids};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::{ScrollableElement, ScrollbarMode};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::theme::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable, Icon, Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_model::ToastTone;

use crate::ipc::{ClientSnapshot, TrainerClient};

pub mod type_scale {
    pub const DIALOG: f32 = 15.;
    pub const SECTION: f32 = 16.;
    pub const BODY: f32 = 14.;
    pub const CONTROL: f32 = 13.;
    pub const META: f32 = 12.;
}

pub const MAX_VISIBLE_ROWS: usize = 120;

/// Attach to the input frame, including any suffix or clear button. Capture
/// runs before the destination handles the press, so it can still take focus.
pub fn blur_input_on_outside_press(
    input: &Entity<InputState>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
    let input = input.clone();
    move |_event, window, cx| {
        let state = input.read(cx);
        if state.has_selection_focus(window, cx)
            || state.focus_handle(cx).contains_focused(window, cx)
        {
            window.blur(cx);
        }
    }
}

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

/// Apply the approved "Warm Charcoal + Antique Gold" (dark) and
/// "Warm Paper + Antique Gold" (light) tokens
/// into `gpui_kit::component::theme::Theme` so built-in and custom controls stay unified.
pub fn apply_app_theme(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = "Segoe UI".into();
        theme.font_size = px(type_scale::BODY);
        theme.scrollbar_mode = ScrollbarMode::Scrolling;
        theme.radius = px(5.0);
        theme.radius_lg = px(8.0);
        theme.window_radius = px(6.0);
        theme.focus_ring = true;

        match mode {
            ThemeMode::Dark => {
                theme.colors.sidebar = rgb(0x0d0c0a).into();
                theme.colors.sidebar_border = rgb(0x2b2721).into();
                theme.colors.sidebar_accent = rgb(0x221f1b).into();
                theme.colors.sidebar_accent_foreground = rgb(0xeee8dd).into();
                theme.colors.sidebar_foreground = rgb(0xb8b0a2).into();
                theme.colors.background = rgb(0x12110f).into();
                theme.colors.group_box = rgb(0x1a1815).into();
                theme.colors.group_box_foreground = rgb(0xeee8dd).into();
                theme.colors.popover = rgb(0x1f1c18).into();
                theme.colors.popover_foreground = rgb(0xeee8dd).into();
                theme.colors.accent = rgb(0x201e1a).into();
                theme.colors.accent_foreground = rgb(0xeee8dd).into();
                theme.colors.muted = rgb(0x0f0e0c).into();
                theme.colors.muted_foreground = rgb(0x8c8375).into();
                theme.colors.secondary = rgb(0x221f1b).into();
                theme.colors.secondary_foreground = rgb(0xb8b0a2).into();
                theme.colors.border = rgb(0x2b2721).into();
                theme.colors.input = rgb(0x3d362c).into();
                theme.colors.table = rgb(0x1a1815).into();
                theme.colors.table_head = rgb(0x12110f).into();
                theme.colors.table_head_foreground = rgb(0x8c8375).into();
                theme.colors.table_row_border = rgb(0x23201b).into();
                theme.colors.table_hover = rgb(0x201e1a).into();
                theme.colors.foreground = rgb(0xeee8dd).into();
                theme.colors.primary = rgb(0xc9a15a).into();
                theme.colors.primary_hover = rgb(0xd8b26d).into();
                theme.colors.primary_active = rgb(0xb88f4b).into();
                theme.colors.primary_foreground = rgb(0x1a1308).into();
                theme.colors.ring = rgb(0xc9a15a).into();
                theme.colors.success = rgb(0x4cb47f).into();
                theme.colors.success_foreground = rgb(0x0a1f14).into();
                theme.colors.warning = rgb(0xdda24a).into();
                theme.colors.warning_foreground = rgb(0x1e1405).into();
                theme.colors.danger = rgb(0xe06a61).into();
                theme.colors.danger_foreground = rgb(0x2a0c0a).into();
                theme.colors.switch = rgb(0x3b352c).into();
                theme.colors.switch_thumb = rgb(0xf4f7f3).into();
                theme.colors.scrollbar = rgba(0x00000000).into();
                theme.colors.scrollbar_thumb = rgba(0x8c837566).into();
                theme.colors.scrollbar_thumb_hover = rgba(0xb8b0a299).into();
            }
            ThemeMode::Light => {
                theme.colors.sidebar = rgb(0xeee7d8).into();
                theme.colors.sidebar_border = rgb(0xd8ccb7).into();
                theme.colors.sidebar_accent = rgb(0xfffdf7).into();
                theme.colors.sidebar_accent_foreground = rgb(0x2a241a).into();
                theme.colors.sidebar_foreground = rgb(0x544a3a).into();
                theme.colors.background = rgb(0xf4eee2).into();
                theme.colors.group_box = rgb(0xfcf8f0).into();
                theme.colors.group_box_foreground = rgb(0x2a241a).into();
                theme.colors.popover = rgb(0xfffdf7).into();
                theme.colors.popover_foreground = rgb(0x2a241a).into();
                theme.colors.accent = rgb(0xf3eddf).into();
                theme.colors.accent_foreground = rgb(0x2a241a).into();
                theme.colors.muted = rgb(0xe7decc).into();
                theme.colors.muted_foreground = rgb(0x695d4c).into();
                theme.colors.secondary = rgb(0xfffdf7).into();
                theme.colors.secondary_foreground = rgb(0x544a3a).into();
                theme.colors.border = rgb(0xd8ccb7).into();
                theme.colors.input = rgb(0xbfaf8f).into();
                theme.colors.table = rgb(0xfcf8f0).into();
                theme.colors.table_head = rgb(0xf4eee2).into();
                theme.colors.table_head_foreground = rgb(0x695d4c).into();
                theme.colors.table_row_border = rgb(0xe9dfcd).into();
                theme.colors.table_hover = rgb(0xf3eddf).into();
                theme.colors.foreground = rgb(0x2a241a).into();
                theme.colors.primary = rgb(0xd4a65c).into();
                theme.colors.primary_hover = rgb(0xe0b56c).into();
                theme.colors.primary_active = rgb(0xc79a50).into();
                theme.colors.primary_foreground = rgb(0x211604).into();
                theme.colors.ring = rgb(0x8f6420).into();
                theme.colors.success = rgb(0x2f8f62).into();
                theme.colors.success_foreground = rgb(0xffffff).into();
                theme.colors.warning = rgb(0xb87a1f).into();
                theme.colors.warning_foreground = rgb(0xffffff).into();
                theme.colors.danger = rgb(0xb8433b).into();
                theme.colors.danger_foreground = rgb(0xffffff).into();
                theme.colors.switch = rgb(0x93856d).into();
                theme.colors.switch_thumb = rgb(0xffffff).into();
                theme.colors.scrollbar = rgba(0x00000000).into();
                theme.colors.scrollbar_thumb = rgba(0x695d4c58).into();
                theme.colors.scrollbar_thumb_hover = rgba(0x544a3a8c).into();
            }
        }
    });
}

/// Resolved semantic snapshot from `cx.theme()` plus the 4 app-specific extension tokens.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub topbar: Hsla,
    pub sidebar_border: Hsla,
    pub sidebar_accent: Hsla,
    pub surface: Hsla,
    pub raised: Hsla,
    pub segment_selected: Hsla,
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
    pub accent_ink: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,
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
            topbar: if is_dark {
                rgb(0x151412).into()
            } else {
                rgb(0xf8f3ea).into()
            },
            sidebar_border: c.sidebar_border,
            sidebar_accent: c.sidebar_accent,
            surface: c.group_box,
            raised: c.secondary,
            segment_selected: if is_dark { rgb(0x39342c).into() } else { c.secondary },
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
            accent_ink: rgb(if is_dark { 0xc9a15a } else { 0x8f6420 }).into(),
            accent_soft: if is_dark {
                rgba(0xc9a15a1f).into()
            } else {
                rgba(0xa6743821).into()
            },
            accent_border: if is_dark {
                rgba(0xc9a15a57).into()
            } else {
                rgba(0xa6743866).into()
            },
            primary_fg: c.primary_foreground,
            green: c.success,
            green_soft: if is_dark {
                rgba(0x4cb47f21).into()
            } else {
                rgba(0x2f8f6224).into()
            },
            green_border: if is_dark {
                rgba(0x4cb47f4d).into()
            } else {
                rgba(0x2f8f6252).into()
            },
            amber: c.warning,
            amber_soft: if is_dark {
                rgba(0xdda24a1f).into()
            } else {
                rgba(0xb87a1f1f).into()
            },
            amber_border: if is_dark {
                rgba(0xdda24a4d).into()
            } else {
                rgba(0xb87a1f4d).into()
            },
            red: c.danger,
            danger_soft: if is_dark {
                rgba(0xe06a611f).into()
            } else {
                rgba(0xb8433b1a).into()
            },
            danger_border: if is_dark {
                rgba(0xe06a6152).into()
            } else {
                rgba(0xb8433b4d).into()
            },
            backdrop: if is_dark {
                rgba(0x00000099).into()
            } else {
                rgba(0x2a241a66).into()
            },
            active_cell_bg: if is_dark {
                rgba(0xc9a15a1f).into()
            } else {
                rgba(0xa6743821).into()
            },
            active_cell_hover: if is_dark {
                rgba(0xc9a15a38).into()
            } else {
                rgba(0xa6743838).into()
            },
            night_badge: if is_dark {
                rgb(0xa78bfa).into()
            } else {
                rgb(0x6d5bd0).into()
            },
            night_badge_soft: if is_dark {
                rgba(0xa78bfa24).into()
            } else {
                rgba(0x6d5bd01a).into()
            },
        }
    }
}

/// Resolved colours for a neutral interactive control.
#[derive(Clone, Copy, PartialEq)]
pub struct ControlColors {
    pub fg: Hsla,
    pub icon: Hsla,
    pub bg: Hsla,
    pub border: Hsla,
}

/// ST-01 disabled semantics: disabled controls always use muted text/icon,
/// the page background and the quiet border, regardless of their enabled tone.
pub fn control_colors(enabled: bool, p: Palette, enabled_colors: ControlColors) -> ControlColors {
    if enabled {
        enabled_colors
    } else {
        ControlColors {
            fg: p.muted,
            icon: p.muted,
            bg: p.bg,
            border: p.border,
        }
    }
}

pub fn icon(name: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    Icon::new(name).size(px(size_px)).text_color(color)
}

/// Unified empty / no-result surface (ST-01): centered icon, title and optional hint.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StateTone {
    Neutral,
    Loading,
    Error,
}

/// Centered state message shared by area empty/loading/error placeholders.
/// Neutral uses the muted text hierarchy; loading and error add an icon tone
/// while keeping title/hint typography and spacing identical.
pub fn state_message(
    icon_name: IconName,
    title: impl Into<SharedString>,
    hint: Option<&'static str>,
    tone: StateTone,
    p: Palette,
) -> impl IntoElement {
    let title = title.into();
    let icon_color = match tone {
        StateTone::Neutral => p.muted,
        StateTone::Loading => p.accent_ink,
        StateTone::Error => p.red,
    };
    let title_color = match tone {
        StateTone::Neutral => p.text_secondary,
        StateTone::Loading | StateTone::Error => p.text,
    };
    let mut root = div()
        .w_full()
        .py(px(36.0))
        .px_4()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(icon(icon_name, 22.0, icon_color))
        .child(
            div()
                .text_size(px(type_scale::BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(title_color)
                .child(title),
        );
    if let Some(hint) = hint {
        root = root.child(
            div()
                .text_size(px(type_scale::META))
                .font_weight(FontWeight::NORMAL)
                .text_color(p.muted)
                .text_center()
                .child(hint),
        );
    }
    root
}

pub fn empty_state(
    icon_name: IconName,
    title: impl Into<SharedString>,
    hint: Option<&'static str>,
    p: Palette,
) -> impl IntoElement {
    state_message(icon_name, title, hint, StateTone::Neutral, p)
}

/// Shared surface for anchored menus and compact popovers: 8px radius,
/// popover fill, strong border, 6px inset and 2px item rhythm.
pub fn menu_surface(p: Palette) -> Div {
    div()
        .p(px(6.0))
        .gap(px(2.0))
        .rounded_lg()
        .bg(p.popover)
        .border_1()
        .border_color(p.border_strong)
        .shadow_md()
}

pub fn is_valid_pos(pos: [f32; 3]) -> bool {
    pos.iter().all(|v| v.is_finite())
        && !(pos[0].abs() < 0.001 && pos[1].abs() < 0.001 && pos[2].abs() < 0.001)
}

fn style_tooltip(tooltip: Tooltip, p: Palette) -> Tooltip {
    tooltip
        .bg(p.popover)
        .text_color(p.text)
        .border_1()
        .border_color(p.border)
        .rounded(px(6.0))
        .shadow_md()
        .px(px(8.0))
        .py(px(5.0))
        .text_size(px(type_scale::META))
        .font_weight(FontWeight::NORMAL)
}

pub fn simple_tooltip(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> AnyView {
    let p = Palette::from_theme(cx.theme());
    style_tooltip(Tooltip::new(text.into()), p).build(window, cx)
}

/// Keyboard-focus mirror of the two Trainer top-bar action tooltips. Hover
/// tooltips keep their existing 500 ms delay; focus uses the same text and
/// styling immediately, and skips a disabled reset action.
pub fn topbar_focus_tooltip(
    trainer_actions_visible: bool,
    active_count: usize,
    filter_focused: bool,
    filter_hovered: bool,
    reset_focused: bool,
    reset_hovered: bool,
) -> Option<&'static str> {
    if !trainer_actions_visible {
        return None;
    }
    if reset_focused && !reset_hovered && active_count > 0 {
        return Some("还原全部临时修改，保留存档和设置");
    }
    if filter_focused && !filter_hovered {
        return Some("仅看已开启");
    }
    None
}

/// Keyboard-focus mirror for the sidebar settings gear. Hover keeps the
/// native 500 ms tooltip; keyboard focus shows the same text immediately.
pub fn sidebar_focus_tooltip(settings_focused: bool, settings_hovered: bool) -> Option<&'static str> {
    (settings_focused && !settings_hovered).then_some("设置")
}

pub fn two_line_tooltip(
    line1: String,
    line2: String,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let p = Palette::from_theme(cx.theme());
    style_tooltip(
        Tooltip::element(move |_, cx| {
            let p = Palette::from_theme(cx.theme());
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text)
                        .child(line1.clone()),
                )
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text_secondary)
                        .child(line2.clone()),
                )
        }),
        p,
    )
    .build(window, cx)
}

pub fn action_btn(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement + ParentElement {
    action_btn_inner(id, leading, label, enabled, p, None, on_click)
}

/// Same visual language as [`action_btn`] with an explicit focus handle for
/// keyboard traversal (`Tab`/Shift+Tab) and `Enter`/`Space` activation.
pub fn action_btn_focus(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement + ParentElement {
    action_btn_inner(
        id,
        leading,
        label,
        enabled,
        p,
        Some(focus.clone()),
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn action_btn_inner(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    focus: Option<FocusHandle>,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .h(px(34.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg);

    if let Some(ic) = leading {
        el = el.child(icon(ic, 14.0, colors.icon));
    }
    el = el.child(label.into());

    if enabled {
        let action: std::rc::Rc<dyn Fn(&mut App)> = std::rc::Rc::new(on_click);
        if let Some(focus) = focus {
            let focus_click = focus.clone();
            let focus_key = focus.clone();
            let action_click = std::rc::Rc::clone(&action);
            let action_key = std::rc::Rc::clone(&action);
            el = el
                .track_focus(&focus)
                .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    action_click(cx);
                    cx.refresh_windows();
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                        cx.stop_propagation();
                        window.focus(&focus_key, cx);
                        action_key(cx);
                        cx.refresh_windows();
                    }
                });
        } else {
            el = el
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, _, cx| {
                    action(cx);
                    cx.refresh_windows();
                });
        }
    }
    el
}

/// Compact action button for dense table rows (e.g. 添加 / Boss 挑战).
/// Keeps the same visual language as `action_btn` at a smaller row scale.
pub fn row_action_btn(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement + ParentElement {
    row_action_btn_inner(id, leading, label, enabled, p, None, type_scale::CONTROL, on_click)
}

#[allow(clippy::too_many_arguments)]
pub fn row_action_btn_focus(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement + ParentElement {
    row_action_btn_inner(
        id,
        leading,
        label,
        enabled,
        p,
        Some(focus.clone()),
        type_scale::CONTROL,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn row_action_btn_inner(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    focus: Option<FocusHandle>,
    size: f32,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .h(px(28.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(size))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg);

    if let Some(ic) = leading {
        el = el.child(icon(ic, size, colors.icon));
    }
    el = el.child(label.into());

    if enabled {
        if let Some(focus) = focus {
            let focus_click = focus.clone();
            el = el
                .track_focus(&focus)
                .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        } else {
            el = el
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, window, cx| {
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        }
    }
    el
}

pub const TRAINER_ACTION_H: f32 = 24.;

pub fn trainer_action_btn(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement + ParentElement {
    row_action_btn_inner(id, leading, label, enabled, p, None, type_scale::META, move |_, cx| {
        on_click(cx)
    })
    .h(px(TRAINER_ACTION_H))
    .line_height(px(16.))
}

pub fn trainer_step_btn(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    step_btn_inner(id, label, enabled, p, None, move |_, cx| on_click(cx))
        .size(px(TRAINER_ACTION_H))
        .line_height(px(16.))
}

pub fn step_btn_focus(
    id: impl Into<ElementId>,
    label: &'static str,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement + ParentElement {
    step_btn_inner(id, label, enabled, p, Some(focus.clone()), on_click)
}

fn step_btn_inner(
    id: impl Into<ElementId>,
    label: &'static str,
    enabled: bool,
    p: Palette,
    focus: Option<FocusHandle>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .size(px(24.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg);
    el = el.child(label);

    if enabled {
        if let Some(focus) = focus {
            let focus_click = focus.clone();
            el = el
                .track_focus(&focus)
                .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        } else {
            el = el
                .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
                .active(|s| s.bg(p.surface_active))
                .on_click(move |_, window, cx| {
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        }
    }
    el
}

#[allow(clippy::too_many_arguments)]
pub fn toggle_action_btn_focus(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    active: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement + ParentElement {
    toggle_action_btn_inner(
        id,
        leading,
        label,
        active,
        enabled,
        p,
        Some(focus.clone()),
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn toggle_action_btn_inner(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    active: bool,
    enabled: bool,
    p: Palette,
    focus: Option<FocusHandle>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: if active { p.primary_fg } else { p.text },
            icon: if active { p.primary_fg } else { p.text_secondary },
            bg: if active { p.accent } else { p.surface },
            border: if active { p.accent } else { p.border_strong },
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .h(px(34.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg);

    if let Some(ic) = leading {
        el = el.child(icon(ic, 14.0, colors.icon));
    }
    el = el.child(label.into());

    if enabled {
        if let Some(focus) = focus {
            let focus_click = focus.clone();
            el = el
                .track_focus(&focus)
                .focus(move |s| {
                    s.bg(if active { p.accent_hover } else { p.surface_hover })
                        .border_color(p.accent_ink)
                })
                .hover(move |s| {
                    s.bg(if active { p.accent_hover } else { p.surface_hover })
                })
                .active(move |s| {
                    s.bg(if active { p.accent_active } else { p.surface_active })
                })
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        } else {
            el = el
                .hover(move |s| {
                    s.bg(if active { p.accent_hover } else { p.surface_hover })
                })
                .active(move |s| {
                    s.bg(if active { p.accent_active } else { p.surface_active })
                })
                .on_click(move |_, window, cx| {
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        }
    }
    el
}

pub fn check_chip_focus(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    check_chip_inner(id, label, checked, p, Some(focus), on_click)
}

/// Standard 14×14 checkbox mark used inside chips, memory cells and the
/// close-confirm dialog. Unchecked is transparent; checked fills with accent.
pub fn checkbox_mark(checked: bool, p: Palette) -> Div {
    div()
        .flex_shrink_0()
        .size(px(14.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(if checked { p.accent } else { p.border_strong })
        .bg(if checked {
            p.accent
        } else {
            rgba(0x00000000).into()
        })
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |box_el| {
            box_el.child(icon(IconName::Check, 10.0, p.primary_fg))
        })
}

fn check_chip_inner(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    p: Palette,
    focus: Option<&FocusHandle>,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let focus_click = focus.cloned();
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .min_w_0()
        .h(px(28.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if checked {
            p.accent_border
        } else {
            p.border_subtle
        })
        .bg(if checked { p.accent_soft } else { p.surface })
        .flex()
        .items_center()
        .gap(px(6.0))
        .hover(move |s| {
            s.bg(if checked {
                p.active_cell_hover
            } else {
                p.surface_hover
            })
        })
        .child(checkbox_mark(checked, p))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(type_scale::META))
                .font_weight(FontWeight::NORMAL)
                .text_color(if checked { p.text } else { p.text_secondary })
                .child(label),
        );
    el = if let Some(focus) = focus {
        let focus_for_click = focus_click.clone();
        el.track_focus(focus)
            .focus_visible(|s| s.border_color(p.accent_ink))
            .on_click(move |_, window, cx| {
                if let Some(focus) = &focus_for_click {
                    window.focus(focus, cx);
                }
                on_click(cx);
                cx.refresh_windows();
            })
    } else {
        el.on_click(move |_, _, cx| {
            on_click(cx);
            cx.refresh_windows();
        })
    };
    el
}

/// Compact action button that sits inside the 48px global top bar.
pub fn topbar_btn(
    id: impl Into<ElementId>,
    leading: Option<IconName>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement + ParentElement {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .h(px(32.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg);
    if let Some(ic) = leading {
        el = el.child(icon(ic, 14.0, colors.icon));
    }
    el = el.child(label.into());
    if enabled {
        let handler: std::rc::Rc<dyn Fn(&mut App)> = std::rc::Rc::new(on_click);
        let click_handler = std::rc::Rc::clone(&handler);
        let key_handler = handler;
        let click_focus = focus.clone();
        let key_focus = focus.clone();
        el = el
            .track_focus(focus)
            .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
            .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, window, cx| {
                window.focus(&click_focus, cx);
                click_handler(cx);
                cx.refresh_windows();
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                    cx.stop_propagation();
                    window.focus(&key_focus, cx);
                    key_handler(cx);
                    cx.refresh_windows();
                }
            });
    }
    el
}

/// Icon-only 32px button for the global top bar on narrow windows.
pub fn topbar_icon_btn(
    id: impl Into<ElementId>,
    ic: IconName,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: p.text_secondary,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        },
    );
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .size(px(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .child(icon(ic, 14.0, colors.icon));
    if enabled {
        let handler: std::rc::Rc<dyn Fn(&mut App)> = std::rc::Rc::new(on_click);
        let click_handler = std::rc::Rc::clone(&handler);
        let key_handler = handler;
        let click_focus = focus.clone();
        let key_focus = focus.clone();
        el = el
            .track_focus(focus)
            .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
            .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, window, cx| {
                window.focus(&click_focus, cx);
                click_handler(cx);
                cx.refresh_windows();
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                    cx.stop_propagation();
                    window.focus(&key_focus, cx);
                    key_handler(cx);
                    cx.refresh_windows();
                }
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
        .px(px(8.0))
        .h(px(TRAINER_ACTION_H))
        .line_height(px(16.))
        .rounded(px(5.0))
        .border_1()
        .border_color(p.amber_border)
        .bg(p.amber_soft)
        .text_size(px(type_scale::META))
        .font_weight(FontWeight::NORMAL)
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialogTone {
    Secondary,
    Primary,
    Danger,
}

/// Unified footer button for dialogs: 32px high, at least 112px wide, normal weight.
pub fn dialog_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: DialogTone,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let (enabled_fg, enabled_bg, enabled_border, hover_bg, active_bg) = match tone {
        DialogTone::Primary => (
            p.primary_fg,
            p.accent,
            p.accent,
            p.accent_hover,
            p.accent_active,
        ),
        DialogTone::Danger => (
            p.red,
            p.danger_soft,
            p.danger_border,
            p.surface_hover,
            p.surface_active,
        ),
        DialogTone::Secondary => (
            p.text,
            p.surface,
            p.border_strong,
            p.surface_hover,
            p.surface_active,
        ),
    };
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: enabled_fg,
            icon: enabled_fg,
            bg: enabled_bg,
            border: enabled_border,
        },
    );
    let focus_border = match tone {
        DialogTone::Primary => p.primary_fg,
        DialogTone::Danger => p.red,
        DialogTone::Secondary => p.accent_ink,
    };
    let handler = std::rc::Rc::new(on_click);
    let mut el = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(32.0))
        .min_w(px(112.0))
        .px(px(12.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg)
        .child(label.into());
    if enabled {
        el = el.focus(move |s| s.bg(hover_bg).border_color(focus_border));
        let on_click = std::rc::Rc::clone(&handler);
        let on_key = std::rc::Rc::clone(&handler);
        el = el
            .hover(|s| s.bg(hover_bg))
            .active(|s| s.bg(active_bg))
            .on_click(move |_, _, cx| {
                on_click(cx);
                cx.refresh_windows();
            })
            .on_key_down(move |event, _, cx| {
                if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                    on_key(cx);
                    cx.refresh_windows();
                }
            });
    }
    el
}

pub fn seg_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(id, label, selected, enabled, p, SegmentKind::Item, None, on_click)
}

#[allow(clippy::too_many_arguments)]
pub fn seg_item_focus(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(
        id,
        label,
        selected,
        enabled,
        p,
        SegmentKind::Item,
        Some(focus),
        on_click,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn seg_tab_focus(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(
        id,
        label,
        selected,
        enabled,
        p,
        SegmentKind::Tab,
        Some(focus),
        on_click,
    )
}
/// Count-bearing segmented tab that participates in tracked keyboard focus.
#[allow(clippy::too_many_arguments)]
pub fn seg_tab_count_focus(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    count: usize,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(id, label, selected, enabled, p, SegmentKind::Count(count), Some(focus), on_click)
}

pub fn trainer_segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(id, label, selected, enabled, p, SegmentKind::Trainer, Some(focus), on_click)
}

#[derive(Clone, Copy)]
enum SegmentKind {
    Trainer,
    Item,
    Tab,
    Count(usize),
}

// Mouse focus and selection are independent. Only the model owns the raised fill.
fn segment_fill(selected: bool, enabled: bool, pressed: bool, raised: Hsla) -> Hsla {
    match (selected, enabled, pressed) {
        (true, false, _) => raised.opacity(0.55),
        (true, true, true) => raised.blend(rgba(0x0000000d).into()),
        (true, true, false) => raised,
        (false, true, true) => rgba(0x00000010).into(),
        (false, _, _) => rgba(0x00000000).into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    kind: SegmentKind,
    focus: Option<&FocusHandle>,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let (height, padding, font) = match kind {
        SegmentKind::Trainer => (22., 6., type_scale::META),
        SegmentKind::Item => (24., 8., type_scale::CONTROL),
        SegmentKind::Tab | SegmentKind::Count(_) => (26., 8., type_scale::CONTROL),
    };
    let mut el = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .h(px(height))
        .px(px(padding))
        .rounded(px(5.0))
        .border_1()
        .border_color(if selected && enabled { p.border_strong } else { rgba(0).into() })
        .bg(segment_fill(selected, enabled, false, p.segment_selected))
        .text_size(px(font))
        .font_weight(FontWeight::NORMAL)
        .text_color(if !enabled { p.muted } else if selected { p.text } else { p.text_secondary })
        .child(label.into());

    if let SegmentKind::Count(count) = kind {
        el = el.child(div().ml(px(4.)).text_color(if enabled && selected {
            p.text_secondary
        } else {
            p.muted
        }).child(count.to_string()));
    }
    if enabled {
        if let Some(focus) = focus {
            el = el.track_focus(focus).focus_visible(|s| s.border_color(p.accent_ink));
        }
        let focus_click = focus.cloned();
        // Other groups handle keyboard activation in the shell interceptor.
        let on_click = std::rc::Rc::new(on_click);
        if matches!(kind, SegmentKind::Count(_)) {
            let on_key = on_click.clone();
            el = el.on_key_down(move |event, _, cx| {
                if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                    cx.stop_propagation();
                    on_key(cx);
                    cx.refresh_windows();
                }
            });
        }
        el = el
            .hover(|s| s.text_color(p.text))
            .active(|s| s.bg(segment_fill(selected, true, true, p.segment_selected)))
            .on_click(move |_, window, cx| {
                if let Some(focus) = &focus_click {
                    window.focus(focus, cx);
                }
                on_click(cx);
                cx.refresh_windows();
            });
    }
    el
}

pub fn trainer_segmented_shell(p: Palette) -> Div {
    segmented_shell(p).p(px(1.)).h(px(26.))
}

pub fn segmented_shell(p: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(7.0))
        .bg(p.track)
        .border_1()
        .border_color(p.border_subtle)
}

pub fn kbd_badge(label: impl Into<SharedString>, p: Palette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .h(px(20.0))
        .flex()
        .items_center()
        .px(px(5.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(p.border)
        .text_size(px(type_scale::META))
        .text_color(p.muted)
        .child(label.into())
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
        .text_size(px(type_scale::CONTROL))
        .text_color(p.amber)
        .child(label)
}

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

#[allow(clippy::too_many_arguments)]
pub fn toggle_chip_focus(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    toggle_chip_inner(id, label, selected, enabled, p, Some(focus), false, on_click)
}

pub fn trainer_pickup_chip(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: &FocusHandle,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    toggle_chip_inner(id, label, selected, enabled, p, Some(focus), true, on_click)
}

#[allow(clippy::too_many_arguments)]
fn toggle_chip_inner(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    enabled: bool,
    p: Palette,
    focus: Option<&FocusHandle>,
    compact: bool,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let colors = control_colors(
        enabled,
        p,
        ControlColors {
            fg: if selected { p.text } else { p.text_secondary },
            icon: if selected { p.accent } else { p.border_strong },
            bg: if selected { p.accent_soft } else { p.bg },
            border: if selected { p.accent_border } else { p.border },
        },
    );
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(if compact { 22. } else { 24. }))
        .px(px(if compact { 6. } else { 8. }))
        .rounded(px(5.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_size(px(if compact { type_scale::META } else { type_scale::CONTROL }))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg)
        .child(
            div()
                .size(px(5.0))
                .rounded_full()
                .bg(colors.icon),
        )
        .child(label);
    if enabled {
        if let Some(focus) = focus {
            let focus_click = focus.clone();
            el = el
                .track_focus(focus)
                .focus_visible(|s| s.border_color(p.accent_ink))
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    on_click(cx);
                    cx.refresh_windows();
                });
        } else {
            el = el.on_click(move |_, _, cx| {
                on_click(cx);
                cx.refresh_windows();
            });
        }
        el = el
            .hover(|s| {
                s.bg(if selected {
                    p.active_cell_hover
                } else {
                    p.surface_hover
                })
                .text_color(p.text)
            })
            .active(|s| s.bg(if selected { p.active_cell_hover } else { rgba(0x00000010).into() }));
    }
    el
}

pub fn toast_tone_icon(p: Palette, tone: ToastTone) -> (IconName, Hsla) {
    match tone {
        ToastTone::Error => (IconName::CircleAlert, p.red),
        ToastTone::Info => (IconName::Info, p.accent_ink),
        ToastTone::Success => (IconName::Check, p.green),
    }
}

pub fn toast_surface(p: Palette, tone: ToastTone) -> Div {
    let (border, bg) = match tone {
        ToastTone::Error => (p.danger_border, p.danger_soft),
        ToastTone::Info | ToastTone::Success => (p.border, p.popover),
    };
    div()
        .max_w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .rounded_lg()
        .border_1()
        .border_color(border)
        .shadow_md()
        .bg(bg)
        .occlude()
        .text_color(p.text)
        .text_size(px(type_scale::CONTROL))
}

/// Standard 28×28 neutral icon-only button: transparent surface, 6px radius,
/// 14px muted icon, hover surface and pointer cursor. Callers attach their own
/// id, tooltip and click/focus behaviour; compact mini/toast variants stay
/// denser by design.
pub fn icon_button(id: impl Into<ElementId>, icon_name: IconName, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .size(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |s| s.bg(p.surface_hover))
        .child(icon(icon_name, 14.0, p.muted))
}

pub fn dismiss_icon_btn(
    id: impl Into<ElementId>,
    icon_size: f32,
    color: Hsla,
    p: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .p(px(3.0))
        .rounded_sm()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .hover(move |s| s.bg(p.surface_hover))
        .tooltip(move |w, cx| simple_tooltip("关闭", w, cx))
        .on_click(move |_, window, cx| {
            on_click(window, cx);
            cx.refresh_windows();
        })
        .child(icon(IconName::X, icon_size, color))
}

pub fn notice_bar(
    dismiss_id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    p: Palette,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let text = text.into();
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(p.danger_soft)
        .border_1()
        .border_color(p.danger_border)
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(type_scale::META))
        .text_color(p.red)
        .child(icon(IconName::CircleAlert, 14.0, p.red))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .child(dismiss_icon_btn(dismiss_id, 12.0, p.red, p, on_dismiss))
}

pub fn feature_help(id: FeatureId) -> &'static str {
    match id {
        ids::GOD_MODE => "免受敌人攻击造成的伤害。",
        ids::INF_HP => "维持角色生命值。",
        ids::NO_FALL_DAMAGE => {
            "免疫从高处落地造成的伤害和死亡，骑乘灵马时同样生效。掉入深渊或触发地图死亡区域仍会死亡。"
        }
        ids::INF_FP => "施放魔法和战技时维持专注值。",
        ids::INF_STAMINA => "攻击、翻滚和冲刺时维持精力。",
        ids::INF_GOODS => "使用消耗品时保留数量。",
        ids::INF_ARROWS => "射击时保留箭矢和弩箭。",
        ids::ONE_HIT_KILL => "大幅提高攻击对敌人造成的伤害。",
        ids::HORSE_NO_DEAD => "骑乘时保护灵马。",
        ids::IMMUNE_STATUS => "防止异常状态累积。",
        ids::STEALTH_MODE => "降低敌人发现你的几率。",
        ids::NO_RUNE_LOSS => "角色死亡时保留携带的卢恩。",
        ids::DISABLE_ENEMY_AI => "暂停敌人的自主行动。",
        ids::PARRY_ASSIST => "显示弹反时机，点击齿轮调整提示。",
        ids::FULL_FRAME_PARRY => "延长弹反动作的有效判定时间。",
        ids::TARGET_HUD => "显示目标信息，点击齿轮调整面板。",
        ids::AUTO_PICKUP => "自动收取范围内符合下方筛选的物品。",
        ids::AUTO_PICKUP_SKIP_MINE_STONES => "自动拾取时略过矿洞中的锻造石。",
        ids::INFINITE_GREAT_RUNE => "维持已装备大卢恩的效果。",
        ids::SENTRY_TORCH_REVEAL => "获得哨兵火把识破隐身敌人的效果。",
        ids::FREEZE_TIME => "暂停游戏内的昼夜变化。",
        ids::FORCE_FAST_TRAVEL => "解除快速传送的场景限制。",
        ids::SHOW_ALL_MAPS => "临时显示完整地图，关闭后恢复。",
        ids::SHOW_ALL_GRACES => "临时开放赐福，关闭后恢复。",
        ids::OUTGOING_DAMAGE_MULT => "调整对敌人造成的伤害，1x 为原始伤害。",
        ids::INCOMING_DAMAGE_MULT => "调整承受的伤害，0x 为零伤害。",
        ids::PLAYER_SPEED => "调整角色动作速度，1x 为正常速度。",
        ids::LIGHT_MODE => "选择跟随角色的照明效果。",
        ids::BUFF_DURATION_MULT => "调整武器附魔的持续时间。",
        _ => "调整当前游戏设置。",
    }
}

/// Shared section heading used by the settings page tabs.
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
        .focus(|s| s.bg(p.surface_hover))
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
        .when(!open, |d| {
            d.rounded_bl(px(7.0)).rounded_br(px(7.0))
        })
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

pub fn count_active_mods(snap: &ClientSnapshot) -> usize {
    crate::trainer_memory::PAGES
        .into_iter()
        .map(|p| snap.count(p))
        .sum()
}

pub fn warp_to_saved_slot(client: &TrainerClient, slot: ([f32; 3], i32), slot_idx: usize) {
    let (sp, saved_block) = slot;
    let toast = format!("已请求传送至槽 {}", slot_idx + 1);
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

#[allow(clippy::too_many_arguments)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModalSize {
    Compact,
    Standard,
    Large,
}

impl ModalSize {
    pub fn width(self) -> f32 {
        match self {
            ModalSize::Compact => 400.0,
            ModalSize::Standard => 560.0,
            ModalSize::Large => 744.0,
        }
    }
}

/// Shared dialog footer: fixed 52px surface, bottom inner corners, right-aligned
/// action row. Callers add `.justify_end()` / `.justify_between()` and the
/// `dialog_btn` children so every modal footer uses the same metrics.
pub fn modal_footer(p: Palette) -> Div {
    div()
        .flex_shrink_0()
        .h(px(52.0))
        .px(px(16.0))
        .bg(p.sidebar)
        .rounded_bl(px(7.0))
        .rounded_br(px(7.0))
        .border_t_1()
        .border_color(p.border)
        .flex()
        .items_center()
        .gap(px(8.0))
}

pub fn modal_card_backdrop(
    id_prefix: &'static str,
    size: ModalSize,
    header_icon: IconName,
    _icon_color: Hsla,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    anim_seq: Option<u64>,
    p: Palette,
    on_close: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let on_close_x = std::rc::Rc::new(on_close);
    let on_close_bg = std::rc::Rc::clone(&on_close_x);
    let card = div()
        .id((id_prefix, 1usize))
        .w(px(size.width()))
        .max_w(relative(0.92))
        .max_h(relative(0.88))
        .rounded(px(8.0))
        .bg(p.popover)
        .border_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_shrink_0()
                .h(px(52.0))
                .px(px(14.0))
                .bg(p.sidebar)
                .rounded_tl(px(7.0))
                .rounded_tr(px(7.0))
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
                        .child(icon(header_icon, 16.0, p.text_secondary))
                        .child(
                            div()
                                .text_size(px(type_scale::DIALOG))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(p.text)
                                .child(title.into()),
                        ),
                )
                .child(
                    icon_button((id_prefix, 2usize), IconName::X, p)
                        .tooltip(|w, cx| simple_tooltip("关闭", w, cx))
                        .on_click(move |_, _, cx| {
                            on_close_x(cx);
                        }),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .rounded_bl(px(7.0))
                .rounded_br(px(7.0))
                .child(body),
        );

    let card_el: AnyElement = if let Some(seq) = anim_seq
        && crate::win32::animations_enabled()
    {
        card.with_animation(
            (id_prefix, seq),
            Animation::new(std::time::Duration::from_millis(140)).with_easing(ease_out_quint()),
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
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            on_close_bg(cx);
        })
        .child(card_el)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pressing_a_segment_preserves_the_single_raised_selection() {
        use super::segment_fill;
        use gpui_kit::{Hsla, rgb};
        for color in [0xfffdf7, 0x39342c] {
            let raised: Hsla = rgb(color).into();
            for pressed in [None, Some(0), Some(1), Some(2), Some(3)] {
                let fills = [0, 1, 2, 3].map(|i| segment_fill(i == 1, true, pressed == Some(i), raised));
                assert_eq!(fills.iter().filter(|c| c.a == 1.).count(), 1);
                assert_eq!(fills[1].a, 1.);
                assert!(fills[1].l <= raised.l);
                if pressed != Some(1) {
                    assert_eq!(fills[1], raised);
                }
            }
            assert_eq!(segment_fill(false, false, true, raised).a, 0.);
            let disabled = segment_fill(true, false, false, raised);
            assert!(disabled.a > 0. && disabled.a < 1.);
        }
    }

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

    #[test]
    fn precision_workbench_dark_and_light_meet_wcag_aa() {
        // Dark: Warm Charcoal + Antique Gold
        assert!(contrast(0xeee8dd, 0x12110f) >= 4.5);
        assert!(contrast(0xeee8dd, 0x1a1815) >= 4.5);
        assert!(contrast(0xb8b0a2, 0x1a1815) >= 4.5);
        assert!(contrast(0x8c8375, 0x12110f) >= 4.5);
        assert!(contrast(0x1a1308, 0xc9a15a) >= 4.5);
        assert!(contrast(0xc9a15a, 0x1a1815) >= 4.5);

        // Light: Warm Paper + Antique Gold
        assert!(contrast(0x2a241a, 0xf4eee2) >= 4.5);
        assert!(contrast(0x2a241a, 0xfcf8f0) >= 4.5);
        assert!(contrast(0x544a3a, 0xfcf8f0) >= 4.5);
        assert!(contrast(0x695d4c, 0xf4eee2) >= 4.5);
        assert!(contrast(0x211604, 0xd4a65c) >= 4.5);
        assert!(contrast(0x8f6420, 0xfcf8f0) >= 4.5);
    }

    #[test]
    fn count_active_mods_reflects_connected_state_and_pickup_gating() {
        use super::{ClientSnapshot, count_active_mods};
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
        snap.telemetry.in_world = true;
        snap.telemetry.session_id = 1;
        snap.telemetry.auto_pickup_range = 5.0;
        snap.telemetry.auto_pickup_mask = pickup_mask::ALL;
        assert_eq!(count_active_mods(&snap), 1);

        snap.telemetry.active_toggles.push(ids::AUTO_PICKUP);
        snap.telemetry.light_mode = 2;
        assert_eq!(count_active_mods(&snap), 3);

        snap.telemetry.active_toggles.push(ids::INFINITE_GREAT_RUNE);
        assert_eq!(count_active_mods(&snap), 4);
    }

    #[test]
    fn is_valid_pos_rejects_zero_and_non_finite() {
        use super::is_valid_pos;
        assert!(!is_valid_pos([0.0, 0.0, 0.0]));
        assert!(!is_valid_pos([f32::NAN, 1.0, 2.0]));
        assert!(!is_valid_pos([1.0, f32::INFINITY, 2.0]));
        assert!(is_valid_pos([10.0, 20.0, 30.0]));
    }

    #[test]
    fn topbar_focus_tooltip_prioritizes_focused_action_and_hides_disabled_reset() {
        use super::topbar_focus_tooltip;
        assert_eq!(topbar_focus_tooltip(false, 3, true, false, true, false), None);
        assert_eq!(topbar_focus_tooltip(true, 0, false, false, true, false), None);
        assert_eq!(
            topbar_focus_tooltip(true, 3, true, false, false, false),
            Some("仅看已开启")
        );
        assert_eq!(
            topbar_focus_tooltip(true, 3, false, false, true, false),
            Some("还原全部临时修改，保留存档和设置")
        );
        assert_eq!(topbar_focus_tooltip(true, 3, false, false, false, false), None);
        assert_eq!(topbar_focus_tooltip(true, 3, true, true, false, false), None);
        assert_eq!(topbar_focus_tooltip(true, 3, false, false, true, true), None);
        assert_eq!(
            topbar_focus_tooltip(true, 3, true, true, true, false),
            Some("还原全部临时修改，保留存档和设置")
        );
    }

    #[test]
    fn sidebar_focus_tooltip_mirrors_settings_gear_only_when_focused() {
        use super::sidebar_focus_tooltip;
        assert_eq!(sidebar_focus_tooltip(false, false), None);
        assert_eq!(sidebar_focus_tooltip(false, true), None);
        assert_eq!(sidebar_focus_tooltip(true, false), Some("设置"));
        assert_eq!(sidebar_focus_tooltip(true, true), None);
    }

    #[test]
    fn modal_card_backdrop_uses_inner_corner_radii_without_outer_overflow_hidden() {
        let src = include_str!("ui.rs");
        let start = src
            .find("pub fn modal_card_backdrop")
            .expect("modal_card_backdrop missing");
        let body = &src[start..src.find("#[cfg(test)]").unwrap()];
        let header_slice = &body[..body.find("on_close_x(cx)").unwrap()];
        assert!(
            header_slice.contains("rounded_tl(px(7.0))")
                && header_slice.contains("rounded_tr(px(7.0))"),
            "modal header must carry 7px top inner radii to prevent corner bleed"
        );
        assert!(
            !header_slice.contains(".overflow_hidden()"),
            "outer rounded modal card must not rely on rectangular overflow_hidden()"
        );
        assert!(
            body.contains("rounded_bl(px(7.0))") && body.contains("rounded_br(px(7.0))"),
            "modal body wrapper must carry 7px bottom inner radii"
        );
    }

    #[test]
    fn disabled_controls_collapse_to_muted_palette_tokens() {
        use super::{ControlColors, Palette, control_colors};
        use gpui_kit::component::theme::Theme;

        let p = Palette::from_theme(&Theme::default());
        let enabled = ControlColors {
            fg: p.text,
            icon: p.text_secondary,
            bg: p.surface,
            border: p.border_strong,
        };
        assert!(control_colors(true, p, enabled) == enabled);

        let disabled = control_colors(false, p, enabled);
        assert!(disabled.fg == p.muted);
        assert!(disabled.icon == p.muted);
        assert!(disabled.bg == p.bg);
        assert!(disabled.border == p.border);
    }

    #[test]
    fn icon_button_and_checkbox_mark_are_shared_primitives() {
        let ui = include_str!("ui.rs");
        let modals = include_str!("modals.rs");
        let saves = include_str!("modals_saves.rs");
        assert!(ui.contains("pub fn icon_button("));
        assert!(ui.contains("pub fn checkbox_mark("));
        assert_eq!(modals.matches("checkbox_mark(checked, p)").count(), 1);
        assert_eq!(saves.matches("checkbox_mark(remember, p)").count(), 1);
        assert_eq!(
            modals
                .matches("icon_button(\"settings-page-close\", IconName::X, p)")
                .count(),
            1
        );
        assert!(ui.contains("icon_button((id_prefix, 2usize), IconName::X, p)"));
    }

    #[test]
    fn toast_overlays_block_underlay_pointer_events() {
        let ui = include_str!("ui.rs");
        let toast_start = ui.find("pub fn toast_surface").expect("toast_surface missing");
        let toast_end = ui.find("pub fn icon_button").expect("icon_button missing");
        let toast = &ui[toast_start..toast_end];
        assert!(toast.contains(".occlude()"), "toast body must occlude the underlay");

        let dismiss_start = ui.find("pub fn dismiss_icon_btn").expect("dismiss_icon_btn missing");
        let dismiss_end = ui.find("pub fn notice_bar").expect("notice_bar missing");
        let dismiss = &ui[dismiss_start..dismiss_end];
        assert!(dismiss.contains(".occlude()"), "toast close button must occlude the underlay");
        assert!(
            dismiss.contains(".on_mouse_down(MouseButton::Left"),
            "toast close button must stop mouse-down propagation"
        );

        let feedback = include_str!("feedback.rs");
        assert_eq!(feedback.matches(".occlude()").count(), 1);
        assert_eq!(feedback.matches(".on_mouse_down(MouseButton::Left").count(), 1);
    }
}
