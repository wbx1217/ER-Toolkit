use er_protocol::{ActionCommand, BlockWarpTarget};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::*;

use crate::ipc::{ClientSnapshot, TrainerClient};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub track: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    pub hp: Hsla,
    pub fp: Hsla,
    pub sp: Hsla,
    pub green: Hsla,
    pub green_soft: Hsla,
    pub green_border: Hsla,
    pub amber: Hsla,
    pub amber_soft: Hsla,
    pub amber_border: Hsla,
    pub red: Hsla,
    pub toast_bg: Hsla,
    pub toast_text: Hsla,
}

impl Palette {
    /// Notion Alabaster warm paper + restrained tarnished gold (WCAG AA verified).
    pub fn alabaster() -> Self {
        Self {
            bg: rgb(0xfcfcfa).into(),
            sidebar: rgb(0xf6f5f2).into(),
            surface: rgb(0xffffff).into(),
            surface_hover: rgb(0xf5f4f0).into(),
            surface_active: rgb(0xeae7df).into(),
            track: rgb(0xf0efe9).into(),
            border: rgb(0xe6e4dd).into(),
            border_subtle: rgb(0xf0efe9).into(),
            border_strong: rgb(0xd5d1c7).into(),
            text: rgb(0x1f1e1c).into(),
            text_secondary: rgb(0x57534e).into(),
            muted: rgb(0x736e67).into(),
            accent: rgb(0x8b5e2a).into(),
            accent_hover: rgb(0x744d21).into(),
            accent_soft: rgb(0xf6efe6).into(),
            hp: rgb(0xdc2626).into(),
            fp: rgb(0x4f46e5).into(),
            sp: rgb(0x15803d).into(),
            green: rgb(0x15803d).into(),
            green_soft: rgb(0xecfdf5).into(),
            green_border: rgb(0xa7f3d0).into(),
            amber: rgb(0xa16207).into(),
            amber_soft: rgb(0xfef3c7).into(),
            amber_border: rgb(0xfcd34d).into(),
            red: rgb(0xdc2626).into(),
            toast_bg: rgb(0x1f1e1c).into(),
            toast_text: rgb(0xfaf9f6).into(),
        }
    }
}

pub fn icon(name: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    Icon::new(name).size(px(size_px)).text_color(color)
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
        .px(px(8.0))
        .py(px(3.5))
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
            .cursor_pointer()
            .hover(|s| s.bg(p.surface_hover).border_color(rgb(0xc6c1b6)))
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
        .px(px(8.0))
        .py(px(3.5))
        .rounded_md()
        .border_1()
        .border_color(p.amber_border)
        .bg(p.amber_soft)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.amber)
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0xfde68a)))
        .active(|s| s.bg(rgb(0xfcd34d)))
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
        .cursor_pointer()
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
        .px(px(7.0))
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
            .cursor_pointer()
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
        .px(px(4.0))
        .py(px(0.5))
        .rounded_sm()
        .bg(p.bg)
        .border_1()
        .border_color(p.border_strong)
        .text_xs()
        .text_color(p.text_secondary)
        .child(label)
}

pub fn count_active_mods(snap: &ClientSnapshot) -> usize {
    if !snap.connected || !snap.telemetry.in_world {
        return 0;
    }
    let t = &snap.telemetry;
    t.active_toggles.len()
        + ((t.damage_out_mult - 1.0).abs() >= 0.05) as usize
        + ((t.damage_in_mult - 1.0).abs() >= 0.05) as usize
        + ((t.player_speed - 1.0).abs() >= 0.05) as usize
        + (t.light_mode != 0) as usize
        + ((t.buff_duration_mult - 1.0).abs() >= 0.05) as usize
}

pub fn warp_to_saved_slot(
    client: &TrainerClient,
    slot: ([f32; 3], i32),
    _cur_block: i32,
    slot_idx: usize,
) {
    let (sp, saved_block) = slot;
    // Delegate distance & overworld-grid delta check to agent using live BlockPosition.
    if saved_block != 0 {
        client.run_action(ActionCommand::WarpBlock(BlockWarpTarget {
            block_id: saved_block as u32,
            pos: sp,
            angle: 0.0,
        }));
    } else {
        client.run_action(ActionCommand::WarpCoords { pos: sp });
    }
    client.show_toast(format!("已传送至槽 {}", slot_idx + 1));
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
    fn alabaster_palette_meets_wcag_aa() {
        assert!(contrast(0x1f1e1c, 0xfcfcfa) >= 4.5);
        assert!(contrast(0x57534e, 0xffffff) >= 4.5);
        assert!(contrast(0x736e67, 0xfcfcfa) >= 4.5);
        assert!(contrast(0xffffff, 0x8b5e2a) >= 4.5);
    }
}
