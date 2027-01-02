mod assets;
mod catalog;
mod config;
mod desktop;
mod hotkeys;
mod hud;
mod ipc;
mod launcher;
mod panels;
mod save_import;
mod shell;
mod trainer_memory;
mod vault_handle;
#[cfg(test)]
mod vault_regressions;
mod win32;

use std::cell::RefCell;

use gpui_kit::*;

use desktop::instance::InstanceAcquire;
use shell::AppShell;

const APP_TITLE: &str = env!("APP_TITLE");

fn main() {
    let (desktop_tx, desktop_rx) = desktop::channel();
    let instance_guard = match desktop::instance::acquire_or_wake(&desktop_tx) {
        InstanceAcquire::Owner(guard) => guard,
        InstanceAcquire::Duplicate => return,
    };
    let bootstrap = RefCell::new(Some((instance_guard, desktop_tx, desktop_rx)));

    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let cfg = config::AppConfig::load();
            shell::apply_app_theme(shell::parse_theme_mode(&cfg.theme_mode), cx);

            let boot = bootstrap.borrow_mut().take();
            let bounds = Bounds::centered(None, size(px(shell::FULL_SIZE.0), px(shell::FULL_SIZE.1)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.0), px(600.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_TITLE.into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let (guard, tx, rx) = boot.expect("bootstrap taken once");
                cx.new(|cx| AppShell::new(window, guard, tx, rx, cx))
            })
            .detach_and_log_err(cx);
        });
}
