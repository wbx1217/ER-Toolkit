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
struct Point {
    x: i32,
    y: i32,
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
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
    fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: isize, lp_point: *mut Point) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn MonitorFromPoint(pt: u64, dw_flags: u32) -> isize;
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
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn ReleaseCapture() -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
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
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
    fn CloseHandle(h_object: isize) -> i32;
    fn QueryFullProcessImageNameW(
        h_process: isize,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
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
const WS_EX_TOPMOST: isize = 0x0000_0008;
const WS_EX_TRANSPARENT: isize = 0x0000_0020;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_LAYERED: isize = 0x0008_0000;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const LWA_ALPHA: u32 = 0x0000_0002;
const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MOVE_CAPTION: usize = 0xF012;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const SPI_GETWORKAREA: u32 = 0x0030;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

pub const HUD_WINDOW_TITLE: &str = "ER-TargetHUD";
pub const SAVE_HUD_WINDOW_TITLE: &str = "ER-Toolkit SaveHUD";
const GAME_WINDOW_TITLE: &str = "ELDEN RING\u{2122}";

static SAVED_NORMAL_STYLE: AtomicIsize = AtomicIsize::new(0);

pub fn animations_enabled() -> bool {
    let mut enabled: u32 = 1;
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled, 0) };
    if ok == 0 { true } else { enabled != 0 }
}

struct FindCtx {
    target_title: &'static str,
    found: isize,
}

unsafe extern "system" fn find_window_cb(hwnd: isize, lparam: isize) -> i32 {
    let ctx = unsafe { &mut *(lparam as *mut FindCtx) };
    let mut buf = [0u16; 64];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len > 0 {
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        if title == ctx.target_title {
            ctx.found = hwnd;
            return 0;
        }
    }
    1
}

fn find_thread_window_exact(target_title: &'static str) -> Option<isize> {
    let mut ctx = FindCtx {
        target_title,
        found: 0,
    };
    unsafe {
        let tid = GetCurrentThreadId();
        let _ = EnumThreadWindows(tid, find_window_cb, (&mut ctx as *mut FindCtx) as isize);
    }
    (ctx.found != 0).then_some(ctx.found)
}

pub fn find_app_hwnd() -> Option<isize> {
    find_thread_window_exact(crate::APP_TITLE).inspect(|&hwnd| apply_window_icon(hwnd))
}

fn apply_window_icon(hwnd: isize) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return;
        }
        // winresource assigns ID 1 to the primary icon. Windows owns LR_SHARED handles.
        for (kind, width, height) in [
            (ICON_BIG, SM_CXICON, SM_CYICON),
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
        ] {
            let icon = LoadImageW(
                module,
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                GetSystemMetrics(width),
                GetSystemMetrics(height),
                LR_SHARED,
            );
            if !icon.is_null() {
                SendMessageW(hwnd as _, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}

pub fn find_hud_hwnd() -> Option<isize> {
    find_thread_window_exact(HUD_WINDOW_TITLE)
}

pub fn find_save_hud_hwnd() -> Option<isize> {
    find_thread_window_exact(SAVE_HUD_WINDOW_TITLE)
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

fn monitor_work_area_for_point(x: i32, y: i32) -> Option<Rect> {
    let packed = (x as u32 as u64) | ((y as u32 as u64) << 32);
    unsafe {
        let hmon = MonitorFromPoint(packed, MONITOR_DEFAULTTONEAREST);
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

pub fn place_window_at(
    hwnd: isize,
    x: i32,
    y: i32,
    logical_w: f32,
    logical_h: f32,
    scale: f32,
    topmost: bool,
) {
    if hwnd == 0 {
        return;
    }
    ensure_not_iconic(hwnd);
    let (outer_w, outer_h) = outer_size_for_client(hwnd, logical_w, logical_h, scale);
    let (cx, cy) = if let Some(work) =
        monitor_work_area_for_point(x, y).or_else(|| monitor_work_area(hwnd))
    {
        let max_x = (work.right - outer_w).max(work.left);
        let max_y = (work.bottom - outer_h).max(work.top);
        (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
    } else {
        (x, y)
    };
    let after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        let _ = SetWindowPos(hwnd, after, cx, cy, outer_w, outer_h, SWP_NOACTIVATE);
    }
}

pub fn start_window_drag(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(hwnd, WM_SYSCOMMAND, SC_MOVE_CAPTION, 0);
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

pub fn round_save_hud(hwnd: isize) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            std::ptr::from_ref(&DWMWCP_ROUND).cast(),
            std::mem::size_of_val(&DWMWCP_ROUND) as u32,
        );
    }
}

pub fn configure_hud_overlay(hwnd: isize, click_through: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        // Force pure WS_POPUP (no caption/border/thickframe) so Windows never paints a titlebar.
        let cur_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let desired_style = WS_POPUP | (cur_style & WS_VISIBLE);
        let mut style_changed = false;
        if cur_style != desired_style {
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, desired_style);
            style_changed = true;
        }

        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let base = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        // LWA_ALPHA = 255 keeps layered click-through visible while DirectComposition preserves per-pixel alpha.
        let target = if click_through {
            cur | base | WS_EX_LAYERED | WS_EX_TRANSPARENT
        } else {
            (cur | base) & !(WS_EX_TRANSPARENT | WS_EX_LAYERED)
        };
        if target != cur {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, target);
            style_changed = true;
        }
        if click_through {
            let _ = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        }
        if style_changed {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

pub fn is_elden_ring_hwnd(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let mut title_buf = [0u16; 64];
        let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if tlen > 0 && String::from_utf16_lossy(&title_buf[..tlen as usize]) == GAME_WINDOW_TITLE {
            return true;
        }
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return false;
        }
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle == 0 {
            return false;
        }
        let mut path_buf = [0u16; 520];
        let mut path_len = path_buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &mut path_len);
        let _ = CloseHandle(proc_handle);
        if ok != 0 && path_len > 0 {
            let exe = String::from_utf16_lossy(&path_buf[..path_len as usize]).to_lowercase();
            return exe.ends_with(r"\eldenring.exe");
        }
    }
    false
}

fn client_rect_screen(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    if hwnd == 0 || unsafe { IsIconic(hwnd) != 0 } {
        return None;
    }
    let mut cli = Rect::default();
    let mut pt = Point::default();
    unsafe {
        if GetClientRect(hwnd, &mut cli) == 0 || ClientToScreen(hwnd, &mut pt) == 0 {
            return None;
        }
    }
    let w = cli.right - cli.left;
    let h = cli.bottom - cli.top;
    if w > 100 && h > 100 {
        Some((pt.x, pt.y, w, h))
    } else {
        None
    }
}

pub fn elden_ring_foreground_client_rect_for_pid(pid: Option<u32>) -> Option<(i32, i32, i32, i32)> {
    let fg = unsafe { GetForegroundWindow() };
    if fg == 0 {
        return None;
    }
    if let Some(expected_pid) = pid.filter(|&p| p != 0) {
        let mut fg_pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(fg, &mut fg_pid);
        }
        if fg_pid != expected_pid {
            return None;
        }
        return client_rect_screen(fg);
    }
    if !is_elden_ring_hwnd(fg) {
        return None;
    }
    client_rect_screen(fg)
}

pub fn elden_ring_foreground_client_rect() -> Option<(i32, i32, i32, i32)> {
    elden_ring_foreground_client_rect_for_pid(None)
}

pub fn elden_ring_any_client_rect() -> Option<(i32, i32, i32, i32)> {
    let mut wide: Vec<u16> = GAME_WINDOW_TITLE.encode_utf16().collect();
    wide.push(0);
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    client_rect_screen(hwnd)
}

pub fn primary_monitor_work_rect() -> (i32, i32, i32, i32) {
    let mut rc = Rect::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&mut rc as *mut Rect) as *mut u32,
            0,
        )
    };
    if ok != 0 && rc.right > rc.left && rc.bottom > rc.top {
        (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
    } else {
        (0, 0, 1920, 1080)
    }
}

pub fn get_window_screen_pos(hwnd: isize) -> Option<(i32, i32)> {
    if hwnd == 0 {
        return None;
    }
    let mut rc = Rect::default();
    if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
        Some((rc.left, rc.top))
    } else {
        None
    }
}

pub fn move_resize_hud(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
    }
}

pub fn is_window_visible(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

pub fn show_and_activate_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn hide_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const SW_SHOWNORMAL: i32 = 1;
const BIF_RETURNONLYFSDIRS: u32 = 0x0000_0001;
const BIF_NEWDIALOGSTYLE: u32 = 0x0000_0040;
const MAX_PATH_W: usize = 260;

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: isize,
    pidl_root: isize,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: isize,
    lparam: isize,
    i_image: i32,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const std::ffi::c_void, co_init: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(pv: *mut std::ffi::c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show_cmd: i32,
    ) -> isize;
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, path: *mut u16) -> i32;
}

fn wide_os(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Open an existing directory in Windows Explorer.
pub fn open_folder_in_explorer(path: &std::path::Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("目录不存在：{}", path.display()));
    }
    let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let target = wide_os(path.as_os_str());
    let code = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if code <= 32 {
        Err(format!("无法打开文件夹（系统错误码 {code}）"))
    } else {
        Ok(())
    }
}

/// Open a native Win32 folder picker dialog on a dedicated STA thread.
pub fn pick_folder(hwnd_owner: isize, title: &str) -> Option<std::path::PathBuf> {
    let title = title.to_string();
    std::thread::Builder::new()
        .name("er-folder-picker".into())
        .spawn(move || {
            let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED) };
            let should_uninit = hr >= 0;

            let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            let mut display_buf = vec![0u16; MAX_PATH_W];
            let mut bi = BrowseInfoW {
                hwnd_owner,
                pidl_root: 0,
                psz_display_name: display_buf.as_mut_ptr(),
                lpsz_title: title_w.as_ptr(),
                ul_flags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                lpfn: 0,
                lparam: 0,
                i_image: 0,
            };

            let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
            let out = if !pidl.is_null() {
                let mut path_buf = vec![0u16; 1024];
                let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
                unsafe { CoTaskMemFree(pidl) };
                if ok != 0 {
                    let len = path_buf
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(path_buf.len());
                    let s = String::from_utf16_lossy(&path_buf[..len]);
                    (!s.trim().is_empty()).then(|| std::path::PathBuf::from(s))
                } else {
                    None
                }
            } else {
                None
            };

            if should_uninit {
                unsafe { CoUninitialize() };
            }
            out
        })
        .ok()?
        .join()
        .ok()
        .flatten()
}
