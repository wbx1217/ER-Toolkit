mod assets;
mod catalog;
mod config;
mod hotkeys;
mod hud;
mod ipc;
mod launcher;
mod panels;
mod shell;
mod win32;

use gpui_kit::*;

use shell::AppShell;

fn main() {
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let cfg = config::AppConfig::load();
            shell::apply_app_theme(shell::parse_theme_mode(&cfg.theme_mode), cx);

            let bounds = Bounds::centered(None, size(px(1040.0), px(680.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ER-Toolkit".into()),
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
