use super::{ControlColors, Palette, control_colors, icon, type_scale};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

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
    row_action_btn_inner(
        id,
        leading,
        label,
        enabled,
        p,
        None,
        type_scale::CONTROL,
        on_click,
    )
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
    row_action_btn_inner(
        id,
        leading,
        label,
        enabled,
        p,
        None,
        type_scale::META,
        move |_, cx| on_click(cx),
    )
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
            icon: if active {
                p.primary_fg
            } else {
                p.text_secondary
            },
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
                    s.bg(if active {
                        p.accent_hover
                    } else {
                        p.surface_hover
                    })
                    .border_color(p.accent_ink)
                })
                .hover(move |s| {
                    s.bg(if active {
                        p.accent_hover
                    } else {
                        p.surface_hover
                    })
                })
                .active(move |s| {
                    s.bg(if active {
                        p.accent_active
                    } else {
                        p.surface_active
                    })
                })
                .on_click(move |_, window, cx| {
                    window.focus(&focus_click, cx);
                    on_click(window, cx);
                    cx.refresh_windows();
                });
        } else {
            el = el
                .hover(move |s| {
                    s.bg(if active {
                        p.accent_hover
                    } else {
                        p.surface_hover
                    })
                })
                .active(move |s| {
                    s.bg(if active {
                        p.accent_active
                    } else {
                        p.surface_active
                    })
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
