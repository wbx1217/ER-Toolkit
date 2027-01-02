use super::type_scale;
use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;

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
            segment_selected: if is_dark {
                rgb(0x39342c).into()
            } else {
                c.secondary
            },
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

/// Disabled controls always use muted text/icon,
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
