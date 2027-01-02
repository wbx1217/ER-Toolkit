use super::{ControlColors, Palette, control_colors, type_scale};
use gpui_kit::*;

pub fn seg_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    p: Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    segment(
        id,
        label,
        selected,
        enabled,
        p,
        SegmentKind::Item,
        None,
        on_click,
    )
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
    segment(
        id,
        label,
        selected,
        enabled,
        p,
        SegmentKind::Count(count),
        Some(focus),
        on_click,
    )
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
    segment(
        id,
        label,
        selected,
        enabled,
        p,
        SegmentKind::Trainer,
        Some(focus),
        on_click,
    )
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
        .border_color(if selected && enabled {
            p.border_strong
        } else {
            rgba(0).into()
        })
        .bg(segment_fill(selected, enabled, false, p.segment_selected))
        .text_size(px(font))
        .font_weight(FontWeight::NORMAL)
        .text_color(if !enabled {
            p.muted
        } else if selected {
            p.text
        } else {
            p.text_secondary
        })
        .child(label.into());

    if let SegmentKind::Count(count) = kind {
        el = el.child(
            div()
                .ml(px(4.))
                .text_color(if enabled && selected {
                    p.text_secondary
                } else {
                    p.muted
                })
                .child(count.to_string()),
        );
    }
    if enabled {
        if let Some(focus) = focus {
            el = el
                .track_focus(focus)
                .focus_visible(|s| s.border_color(p.accent_ink));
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
    toggle_chip_inner(
        id,
        label,
        selected,
        enabled,
        p,
        Some(focus),
        false,
        on_click,
    )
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
        .text_size(px(if compact {
            type_scale::META
        } else {
            type_scale::CONTROL
        }))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg)
        .child(div().size(px(5.0)).rounded_full().bg(colors.icon))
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
            .active(|s| {
                s.bg(if selected {
                    p.active_cell_hover
                } else {
                    rgba(0x00000010).into()
                })
            });
    }
    el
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
                let fills =
                    [0, 1, 2, 3].map(|i| segment_fill(i == 1, true, pressed == Some(i), raised));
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
}
