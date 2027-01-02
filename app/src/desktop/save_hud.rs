use std::cell::RefCell;
use std::time::Duration;

use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::*;

use crate::shell::Palette;
use crate::win32;

const SAVE_HUD_W: f32 = 348.0;
const SAVE_HUD_H: f32 = 64.0;
const SAVE_HUD_MARGIN: f32 = 20.0;
const SAVE_HUD_DURATION: Duration = Duration::from_millis(2200);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveHudTone {
    #[default]
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
struct SaveHudMsg {
    title: String,
    subtitle: String,
    tone: SaveHudTone,
}

struct SaveHudView {
    msg: SaveHudMsg,
}

impl Render for SaveHudView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::from_theme(cx.theme());
        let accent = match self.msg.tone {
            SaveHudTone::Success => p.green,
            SaveHudTone::Error => p.red,
            SaveHudTone::Info => p.accent,
        };
        div()
            .size_full()
            .bg(p.popover)
            .flex()
            .flex_row()
            .items_center()
            .px(px(14.))
            .gap(px(12.))
            .font_family("Microsoft YaHei UI")
            .child(
                div()
                    .flex_none()
                    .w(px(4.))
                    .h(px(40.))
                    .rounded(px(2.))
                    .bg(accent),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .truncate()
                            .child(self.msg.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(self.msg.subtitle.clone()),
                    ),
            )
    }
}

#[derive(Default)]
struct SaveHudState {
    window: Option<AnyWindowHandle>,
    hwnd: isize,
    seq: u64,
}

thread_local! {
    static SAVE_HUD: RefCell<SaveHudState> = RefCell::new(SaveHudState::default());
}

pub fn show(
    cx: &mut App,
    dpi: f32,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    tone: SaveHudTone,
) {
    let msg = SaveHudMsg {
        title: title.into(),
        subtitle: subtitle.into(),
        tone,
    };

    let (old_win, next_seq) = SAVE_HUD.with(|cell| {
        let mut st = cell.borrow_mut();
        st.seq = st.seq.wrapping_add(1);
        (st.window.take(), st.seq)
    });
    if let Some(handle) = old_win {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }

    let dpi = dpi.max(0.5);
    let (wx, wy, ww, _wh) = win32::primary_monitor_work_rect();
    let bounds = Bounds {
        origin: point(px(wx as f32 / dpi), px(wy as f32 / dpi)),
        size: size(px(SAVE_HUD_W), px(SAVE_HUD_H)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(win32::SAVE_HUD_WINDOW_TITLE.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Opaque,
        ..Default::default()
    };

    // Let GPUI present the first frame. Showing a hidden swap chain via
    // ShowWindow before the first draw can leave a blank layered window.
    let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
        window.set_window_title(win32::SAVE_HUD_WINDOW_TITLE);
        let hwnd = raw_window_handle::HasWindowHandle::window_handle(window)
            .ok()
            .and_then(|h| match h.as_raw() {
                raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                _ => None,
            })
            .or_else(win32::find_save_hud_hwnd);
        if let Some(hwnd) = hwnd {
            win32::configure_hud_overlay(hwnd, true);
            // The shell can be hidden or on a different DPI monitor.
            let scale = window.scale_factor();
            let width = (SAVE_HUD_W * scale).round() as i32;
            let height = (SAVE_HUD_H * scale).round() as i32;
            let margin = (SAVE_HUD_MARGIN * scale).round() as i32;
            win32::move_resize_hud(hwnd, wx + ww - width - margin, wy + margin, width, height);
            win32::round_save_hud(hwnd);
            SAVE_HUD.with(|cell| cell.borrow_mut().hwnd = hwnd);
        }
        cx.new(|_| SaveHudView { msg })
    });
    cx.spawn(async move |cx| {
        if let Ok((handle, _)) = open_task.await {
            let still_current = cx.update(|cx| {
                let is_latest = SAVE_HUD.with(|cell| cell.borrow().seq == next_seq);
                if is_latest {
                    SAVE_HUD.with(|cell| cell.borrow_mut().window = Some(handle));
                } else {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
                is_latest
            });
            if still_current {
                cx.background_executor().timer(SAVE_HUD_DURATION).await;
                cx.update(|cx| {
                    let is_latest = SAVE_HUD.with(|cell| cell.borrow().seq == next_seq);
                    if is_latest {
                        destroy(cx);
                    }
                });
            }
        }
    })
    .detach();
}

pub fn destroy(cx: &mut App) {
    let win = SAVE_HUD.with(|cell| {
        let mut st = cell.borrow_mut();
        st.seq = st.seq.wrapping_add(1);
        st.hwnd = 0;
        st.window.take()
    });
    if let Some(handle) = win {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}
