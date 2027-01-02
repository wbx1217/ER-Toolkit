use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageBuffer, Rgb};
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, GetWindowDC, HGDIOBJ,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;

const PW_RENDERFULLCONTENT: u32 = 2;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible,
};

pub const THUMBNAIL_WIDTH: u32 = 960;
pub const THUMBNAIL_HEIGHT: u32 = 540;
pub const GAME_PROCESS_IMAGE: &str = "eldenring.exe";
const THUMBNAIL_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_SOURCE_PIXELS: i64 = 40_000_000;

static CAPTURE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

pub(crate) fn process_path_is_game(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    name.eq_ignore_ascii_case(GAME_PROCESS_IMAGE)
}

/// Read-only capture of visible `eldenring.exe` window as a 960×540 JPEG.
pub fn capture_game_thumbnail() -> Option<Vec<u8>> {
    if CAPTURE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return None;
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            CAPTURE_IN_FLIGHT.store(false, Ordering::Release);
        }
    }
    let guard = Guard;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let spawned = std::thread::Builder::new()
        .name("er-thumbnail".into())
        .spawn(move || {
            let _g = guard;
            let res = std::panic::catch_unwind(capture_game_sync).unwrap_or(None);
            let _ = tx.send(res);
        });
    if spawned.is_err() {
        return None;
    }
    rx.recv_timeout(THUMBNAIL_TIMEOUT).ok().flatten()
}

unsafe extern "system" fn find_game(hwnd: HWND, data: isize) -> i32 {
    unsafe {
        if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && is_game_window(hwnd) {
            // EnumWindows runs synchronously with a pointer to our local HWND.
            *(data as *mut HWND) = hwnd;
            return 0;
        }
    }
    1
}

fn capture_game_sync() -> Option<Vec<u8>> {
    let mut hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() || !unsafe { is_game_window(hwnd) } {
        hwnd = std::ptr::null_mut();
        unsafe { EnumWindows(Some(find_game), (&raw mut hwnd) as isize) };
    }
    if hwnd.is_null() {
        return None;
    }
    unsafe {
        if !is_game_window(hwnd) || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w < 64 || h < 64 || (w as i64) * (h as i64) > MAX_SOURCE_PIXELS {
            return None;
        }
        // GPU-rendered windows can return a black bitmap through PrintWindow.
        // Request one frame from this game window only, including when covered.
        if let Some((bytes, width, height)) = capture_frame(hwnd) {
            return encode_thumbnail(&bytes, width, height);
        }
        if !is_game_window(hwnd) || IsIconic(hwnd) != 0 {
            return None;
        }
        let bgra = capture_window_bgra(hwnd, w, h)?;
        encode_thumbnail(&bgra, w as u32, h as u32)
    }
}

type Pixels = (Vec<u8>, u32, u32);
struct SingleFrame(std::sync::mpsc::SyncSender<Pixels>);

impl GraphicsCaptureApiHandler for SingleFrame {
    type Flags = std::sync::mpsc::SyncSender<Pixels>;
    type Error = Box<dyn std::error::Error + Send + Sync>;
    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self(ctx.flags))
    }
    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let (w, h) = (frame.width(), frame.height());
        if w < 64 || h < 64 || i64::from(w) * i64::from(h) > MAX_SOURCE_PIXELS {
            control.stop();
            return Ok(());
        }
        let mut buffer = frame.buffer()?;
        let data = buffer.as_nopadding_buffer()?;
        if !is_uniform_bgra(data) {
            let _ = self.0.try_send((data.to_vec(), w, h));
            control.stop();
        }
        Ok(())
    }
}

fn capture_frame(hwnd: HWND) -> Option<Pixels> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let settings = Settings::new(
        Window::from_raw_hwnd(hwnd),
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        tx,
    );
    let worker = SingleFrame::start_free_threaded(settings).ok()?;
    let frame = rx.recv_timeout(Duration::from_millis(450)).ok();
    let _ = worker.stop();
    frame
}

unsafe fn is_game_window(hwnd: HWND) -> bool {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 || len == 0 || len as usize > buf.len() {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        process_path_is_game(&path)
    }
}

unsafe fn capture_window_bgra(hwnd: HWND, width: i32, height: i32) -> Option<Vec<u8>> {
    unsafe {
        let src_dc = GetWindowDC(hwnd);
        if src_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(src_dc);
        if mem_dc.is_null() {
            ReleaseDC(hwnd, src_dc);
            return None;
        }
        let bitmap = CreateCompatibleBitmap(src_dc, width, height);
        if bitmap.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(hwnd, src_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bitmap as HGDIOBJ);
        let printed = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT) != 0;
        SelectObject(mem_dc, old);

        let mut pixels = if printed {
            read_bitmap_bgra(mem_dc, bitmap, width, height)
        } else {
            None
        };
        let mut valid = pixels.as_ref().is_some_and(|p| !is_uniform_bgra(p));

        // A background DC can contain pixels from overlapping applications.
        if !valid && GetForegroundWindow() == hwnd && is_game_window(hwnd) {
            let sel = SelectObject(mem_dc, bitmap as HGDIOBJ);
            let blt = BitBlt(
                mem_dc,
                0,
                0,
                width,
                height,
                src_dc,
                0,
                0,
                SRCCOPY | CAPTUREBLT,
            );
            SelectObject(mem_dc, sel);
            if blt != 0
                && let Some(blt_pixels) = read_bitmap_bgra(mem_dc, bitmap, width, height)
                && !is_uniform_bgra(&blt_pixels)
            {
                pixels = Some(blt_pixels);
                valid = true;
            }
        }

        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(mem_dc);
        ReleaseDC(hwnd, src_dc);
        valid.then_some(pixels).flatten()
    }
}

unsafe fn read_bitmap_bgra(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
    width: i32,
    height: i32,
) -> Option<Vec<u8>> {
    let len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let mut buf = vec![0u8; len];
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        bmiColors: [Default::default()],
    };
    let rows = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            buf.as_mut_ptr().cast(),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    (rows == height).then_some(buf)
}

fn is_uniform_bgra(pixels: &[u8]) -> bool {
    if pixels.len() < 4 {
        return true;
    }
    let first = [pixels[0], pixels[1], pixels[2]];
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .step_by((pixels.len() / 4 / 512).max(1))
        .all(|p| p[0] == first[0] && p[1] == first[1] && p[2] == first[2])
}

/// Center-crop BGRA source to 16:9, bilinear resize to 960×540, JPEG-encode (quality 82).
pub(crate) fn encode_thumbnail(bgra: &[u8], src_w: u32, src_h: u32) -> Option<Vec<u8>> {
    if src_w == 0 || src_h == 0 || bgra.len() < (src_w as usize) * (src_h as usize) * 4 {
        return None;
    }
    let target_ratio = THUMBNAIL_WIDTH as f32 / THUMBNAIL_HEIGHT as f32;
    let src_ratio = src_w as f32 / src_h as f32;
    let (crop_x, crop_y, crop_w, crop_h) = if src_ratio > target_ratio {
        let cw = ((src_h as f32) * target_ratio).round().max(1.0) as u32;
        ((src_w - cw) / 2, 0, cw.min(src_w), src_h)
    } else {
        let ch = ((src_w as f32) / target_ratio).round().max(1.0) as u32;
        (0, (src_h - ch) / 2, src_w, ch.min(src_h))
    };

    let sample = |x: u32, y: u32| -> [f32; 3] {
        let idx = ((y * src_w + x) * 4) as usize;
        [bgra[idx + 2] as f32, bgra[idx + 1] as f32, bgra[idx] as f32]
    };

    let mut img = ImageBuffer::<Rgb<u8>, Vec<u8>>::new(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT);
    for dy in 0..THUMBNAIL_HEIGHT {
        let fy =
            crop_y as f32 + (dy as f32 + 0.5) * (crop_h as f32 / THUMBNAIL_HEIGHT as f32) - 0.5;
        let fy = fy.clamp(0.0, (src_h - 1) as f32);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = fy - y0 as f32;
        for dx in 0..THUMBNAIL_WIDTH {
            let fx =
                crop_x as f32 + (dx as f32 + 0.5) * (crop_w as f32 / THUMBNAIL_WIDTH as f32) - 0.5;
            let fx = fx.clamp(0.0, (src_w - 1) as f32);
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = fx - x0 as f32;

            let p00 = sample(x0, y0);
            let p10 = sample(x1, y0);
            let p01 = sample(x0, y1);
            let p11 = sample(x1, y1);
            let mut rgb = [0u8; 3];
            for c in 0..3 {
                let top = p00[c] * (1.0 - wx) + p10[c] * wx;
                let bot = p01[c] * (1.0 - wx) + p11[c] * wx;
                rgb[c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
            img.put_pixel(dx, dy, Rgb(rgb));
        }
    }

    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, 82);
    enc.encode_image(&img).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn process_name_check_is_case_insensitive() {
        assert!(process_path_is_game(
            r"D:\Steam\ELDEN RING\Game\eldenring.exe"
        ));
        assert!(process_path_is_game(r"C:/Games/ELDENRING.EXE"));
        assert!(!process_path_is_game(r"C:\Windows\explorer.exe"));
    }

    #[test]
    fn encode_thumbnail_produces_960x540_jpeg() {
        let (w, h) = (320u32, 240u32);
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                bgra[idx] = (x % 256) as u8;
                bgra[idx + 1] = (y % 256) as u8;
                bgra[idx + 2] = ((x + y) % 256) as u8;
                bgra[idx + 3] = 255;
            }
        }
        assert!(!is_uniform_bgra(&bgra));
        let jpg = encode_thumbnail(&bgra, w, h).expect("encode jpeg");
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
        let decoded = image::load(Cursor::new(&jpg), image::ImageFormat::Jpeg).unwrap();
        assert_eq!(decoded.width(), THUMBNAIL_WIDTH);
        assert_eq!(decoded.height(), THUMBNAIL_HEIGHT);
    }
}
