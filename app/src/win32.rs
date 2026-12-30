use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, Ordering};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: Rect,
    rc_work: Rect,
    dw_flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumThreadWindows(
        dw_thread_id: u32,
        lp_fn: unsafe extern "system" fn(isize, isize) -> i32,
        lparam: isize,
    ) -> i32;
    fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
    fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MonitorInfo) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, b_alpha: u8, dw_flags: u32) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn ShowWindowAsync(hwnd: isize, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut u32,
        f_win_ini: u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const u32,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_POPUP: isize = 0x8000_0000u32 as isize;
const WS_VISIBLE: isize = 0x1000_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
const LWA_ALPHA: u32 = 0x0000_0002;
const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;

static SAVED_NORMAL_STYLE: AtomicIsize = AtomicIsize::new(0);

pub fn animations_enabled() -> bool {
    let mut enabled: u32 = 1;
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled, 0) };
    if ok == 0 { true } else { enabled != 0 }
}

unsafe extern "system" fn find_window_cb(hwnd: isize, lparam: isize) -> i32 {
    let mut buf = [0u16; 64];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len > 0 {
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        if title.starts_with("ER-Toolkit") {
            let out = lparam as *mut isize;
            unsafe {
                *out = hwnd;
            }
            return 0;
        }
    }
    1
}

pub fn find_app_hwnd() -> Option<isize> {
    let mut found: isize = 0;
    unsafe {
        let tid = GetCurrentThreadId();
        let _ = EnumThreadWindows(tid, find_window_cb, (&mut found as *mut isize) as isize);
    }
    if found != 0 { Some(found) } else { None }
}

fn ensure_not_iconic(hwnd: isize) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
}

pub fn set_window_borderless(hwnd: isize, borderless: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if borderless {
            if SAVED_NORMAL_STYLE.load(Ordering::Acquire) == 0 && (cur & WS_POPUP) == 0 {
                SAVED_NORMAL_STYLE.store(cur, Ordering::Release);
            }
            let target = WS_POPUP | WS_VISIBLE;
            if cur != target {
                let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, target);
            }
        } else {
            let saved = SAVED_NORMAL_STYLE.load(Ordering::Acquire);
            if saved != 0 && cur != saved {
                let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, saved);
            }
        }
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref,
            size_of::<u32>() as u32,
        );
        let _ = SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn outer_size_for_client(hwnd: isize, logical_w: f32, logical_h: f32, scale: f32) -> (i32, i32) {
    let mut win_rc = Rect::default();
    let mut cli_rc = Rect::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut win_rc);
        let _ = GetClientRect(hwnd, &mut cli_rc);
    }
    let (frame_w, frame_h) = if cli_rc.right <= cli_rc.left || cli_rc.bottom <= cli_rc.top {
        (0, 0)
    } else {
        let raw_w = (win_rc.right - win_rc.left) - (cli_rc.right - cli_rc.left);
        let raw_h = (win_rc.bottom - win_rc.top) - (cli_rc.bottom - cli_rc.top);
        let max_w = (64.0 * scale).round() as i32;
        let max_h = (96.0 * scale).round() as i32;
        (raw_w.clamp(0, max_w), raw_h.clamp(0, max_h))
    };
    let client_w = (logical_w * scale).round() as i32;
    let client_h = (logical_h * scale).round() as i32;
    (client_w + frame_w, client_h + frame_h)
}

fn monitor_work_area(hwnd: isize) -> Option<Rect> {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon == 0 {
            return None;
        }
        let mut mi = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            Some(mi.rc_work)
        } else {
            None
        }
    }
}

pub fn place_window_top_right(
    hwnd: isize,
    logical_w: f32,
    logical_h: f32,
    scale: f32,
    topmost: bool,
    margin_logical: f32,
) {
    if hwnd == 0 {
        return;
    }
    ensure_not_iconic(hwnd);
    let (outer_w, outer_h) = outer_size_for_client(hwnd, logical_w, logical_h, scale);
    let Some(work) = monitor_work_area(hwnd) else {
        set_window_topmost(hwnd, topmost);
        return;
    };
    let margin = (margin_logical * scale).round() as i32;
    let x = work.right - outer_w - margin;
    let y = work.top + margin;
    let after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        let _ = SetWindowPos(hwnd, after, x, y, outer_w, outer_h, SWP_NOACTIVATE);
    }
}

pub fn place_window_centered(
    hwnd: isize,
    logical_w: f32,
    logical_h: f32,
    scale: f32,
    activate: bool,
) {
    if hwnd == 0 {
        return;
    }
    ensure_not_iconic(hwnd);
    let (outer_w, outer_h) = outer_size_for_client(hwnd, logical_w, logical_h, scale);
    let Some(work) = monitor_work_area(hwnd) else {
        set_window_topmost(hwnd, false);
        return;
    };
    let x = work.left + ((work.right - work.left) - outer_w) / 2;
    let y = work.top + ((work.bottom - work.top) - outer_h) / 2;
    let flags = if activate { 0 } else { SWP_NOACTIVATE };
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_NOTOPMOST, x, y, outer_w, outer_h, flags);
    }
}

pub fn set_window_topmost(hwnd: isize, topmost: bool) {
    if hwnd == 0 {
        return;
    }
    let after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn set_window_opacity(hwnd: isize, alpha: u8) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if alpha < 255 {
            if style & WS_EX_LAYERED == 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED);
            }
            let _ = SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        } else if style & WS_EX_LAYERED != 0 {
            let _ = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !WS_EX_LAYERED);
        }
    }
}

pub fn toggle_window_visibility(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        } else {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}
