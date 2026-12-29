mod assets;
mod config;
mod hotkeys;
mod ipc;
mod launcher;
mod panels;
mod shell;
mod win32;

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;

use shell::AppShell;

fn main() {
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Light, None, cx);
            Theme::update(cx, |theme| {
                // Lock scrollbar permanently to Always-on slim track (no user toggle).
                theme.scrollbar_mode = ScrollbarMode::Always;
                theme.colors.background = rgb(0xfcfcfa).into();
                theme.colors.foreground = rgb(0x1f1e1c).into();
                theme.colors.border = rgb(0xe6e4dd).into();
                theme.colors.input = rgb(0xd5d1c7).into();
                theme.colors.primary = rgb(0x8b5e2a).into();
                theme.colors.primary_hover = rgb(0x744d21).into();
                theme.colors.primary_active = rgb(0x63411b).into();
                theme.colors.ring = rgb(0x8b5e2a).into();
                theme.colors.muted = rgb(0xf0efe9).into();
                theme.colors.muted_foreground = rgb(0x736e67).into();
                theme.colors.scrollbar = rgba(0x00000000).into();
                theme.colors.scrollbar_thumb = rgba(0x736e6758).into();
                theme.colors.scrollbar_thumb_hover = rgba(0x57534e90).into();
            });

            let bounds = Bounds::centered(None, size(px(1040.0), px(680.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ER-Modifier".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| AppShell::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
