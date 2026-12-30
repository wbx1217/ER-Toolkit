use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    Me3Offline,
    SteamVanilla,
    Custom,
}

impl LaunchMode {
    pub const ALL: [LaunchMode; 3] = [
        LaunchMode::Me3Offline,
        LaunchMode::SteamVanilla,
        LaunchMode::Custom,
    ];

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "steam" => LaunchMode::SteamVanilla,
            "custom" => LaunchMode::Custom,
            _ => LaunchMode::Me3Offline,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            LaunchMode::Me3Offline => "me3",
            LaunchMode::SteamVanilla => "steam",
            LaunchMode::Custom => "custom",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            LaunchMode::Me3Offline => "ME3 离线",
            LaunchMode::SteamVanilla => "Steam 原版",
            LaunchMode::Custom => "自定义启动",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            LaunchMode::Me3Offline => "ME3 离线（修改器）",
            LaunchMode::SteamVanilla => "Steam 原版",
            LaunchMode::Custom => "自定义启动（Mod / 其他）",
        }
    }
}

pub fn detect_me3_path() -> Option<String> {
    let mut candidates = vec![PathBuf::from(r"D:\me3-windows-amd64\launch-eldenring-mods.bat")];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("launch-eldenring-mods.bat"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

pub fn parse_vdf_library_paths(vdf_text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut rest = vdf_text;
    while let Some(idx) = rest.find("\"path\"") {
        let after_key = rest[idx + 6..].trim_start();
        if let Some(after_quote) = after_key.strip_prefix('"')
            && let Some(end) = after_quote.find('"')
        {
            let normalized = after_quote[..end].replace("\\\\", "\\").replace('/', "\\");
            if !normalized.is_empty() {
                out.push(PathBuf::from(normalized));
            }
            rest = &after_quote[end + 1..];
        } else {
            rest = after_key;
        }
    }
    out
}

pub fn detect_steam_elden_ring_path() -> Option<String> {
    let mut steam_roots = Vec::new();
    if let Some(p) = reg_read_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
        && !p.trim().is_empty()
    {
        steam_roots.push(PathBuf::from(p.replace('/', "\\")));
    }
    for sub in [r"SOFTWARE\WOW6432Node\Valve\Steam", r"SOFTWARE\Valve\Steam"] {
        if let Some(p) = reg_read_string(HKEY_LOCAL_MACHINE, sub, "InstallPath") {
            let pb = PathBuf::from(p.replace('/', "\\"));
            if !steam_roots.contains(&pb) {
                steam_roots.push(pb);
            }
        }
    }

    let mut libraries = Vec::new();
    for root in steam_roots {
        if !libraries.contains(&root) {
            libraries.push(root.clone());
        }
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(vdf) {
            for lib in parse_vdf_library_paths(&text) {
                if !libraries.contains(&lib) {
                    libraries.push(lib);
                }
            }
        }
    }

    libraries
        .into_iter()
        .map(|lib| {
            lib.join("steamapps")
                .join("common")
                .join("ELDEN RING")
                .join("Game")
                .join("eldenring.exe")
        })
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

pub fn resolve_launch_target(mode: LaunchMode, custom_path: &str) -> Result<String, String> {
    match mode {
        LaunchMode::Me3Offline => {
            detect_me3_path().ok_or_else(|| "未检测到 me3 启动脚本".to_string())
        }
        LaunchMode::SteamVanilla => {
            detect_steam_elden_ring_path().ok_or_else(|| "未检测到 Steam 版艾尔登法环".to_string())
        }
        LaunchMode::Custom => {
            let trimmed = custom_path.trim();
            if trimmed.is_empty() {
                Err("尚未选择自定义启动文件".to_string())
            } else if !Path::new(trimmed).is_file() {
                Err(format!("启动文件不存在：{trimmed}"))
            } else {
                Ok(trimmed.to_string())
            }
        }
    }
}

pub fn launch_game(path: &str) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("启动文件不存在：路径为空".to_string());
    }
    let raw = Path::new(trimmed);
    if !raw.is_file() {
        return Err(format!("启动文件不存在：{trimmed}"));
    }

    let file_path = std::path::absolute(raw).unwrap_or_else(|_| raw.to_path_buf());
    // Dedicated STA thread satisfies ShellExecuteW COM requirement for `.lnk` targets.
    std::thread::Builder::new()
        .name("er-launch-sta".into())
        .spawn(move || {
            let com_hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED) };
            let should_uninit = com_hr >= 0;

            let op = wide("open");
            let file = wide_os(file_path.as_os_str());
            let dir = file_path
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| wide_os(d.as_os_str()));

            let code = unsafe {
                ShellExecuteW(
                    0,
                    op.as_ptr(),
                    file.as_ptr(),
                    std::ptr::null(),
                    dir.as_ref().map_or(std::ptr::null(), |w| w.as_ptr()),
                    SW_SHOWNORMAL,
                )
            };

            if should_uninit {
                unsafe { CoUninitialize() };
            }

            if code <= 32 {
                Err(format!("启动游戏失败（系统错误码 {code}）"))
            } else {
                Ok(())
            }
        })
        .map_err(|_| "启动游戏失败，请重试".to_string())?
        .join()
        .map_err(|_| "启动游戏失败，请重试".to_string())?
}

pub fn pick_launch_file(hwnd_owner: isize) -> Option<String> {
    let filter = "启动程序 (*.bat;*.exe;*.lnk;*.cmd)\0*.bat;*.exe;*.lnk;*.cmd\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect::<Vec<u16>>();
    let title = wide("选择艾尔登法环启动文件");
    let mut buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner,
        h_instance: 0,
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: buf.as_mut_ptr(),
        n_max_file: buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    if s.trim().is_empty() { None } else { Some(s) }
}

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
const KEY_READ: u32 = 0x20019;
const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const SW_SHOWNORMAL: i32 = 1;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: isize,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<OpenFileNameW>() == 152);

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(
        hkey: isize,
        sub_key: *const u16,
        options: u32,
        sam_desired: u32,
        result: *mut isize,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: isize,
        value_name: *const u16,
        reserved: *const u32,
        val_type: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, co_init: u32) -> i32;
    fn CoUninitialize();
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
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_os(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn reg_read_string(root: isize, sub_key: &str, name: &str) -> Option<String> {
    let sub_w = wide(sub_key);
    let name_w = wide(name);
    let mut hkey: isize = 0;
    if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }

    let mut val_type: u32 = 0;
    let mut len: u32 = 0;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut len,
        )
    };
    let out = if res == 0 && len > 0 && (val_type == REG_SZ || val_type == REG_EXPAND_SZ) {
        let mut buf = vec![0u8; len as usize];
        if unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null(),
                &mut val_type,
                buf.as_mut_ptr(),
                &mut len,
            )
        } == 0
        {
            let words: Vec<u16> = buf[..len as usize]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&w| w != 0)
                .collect();
            Some(String::from_utf16_lossy(&words))
        } else {
            None
        }
    } else {
        None
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_launch_modes_and_defaults_to_me3() {
        assert_eq!(LaunchMode::parse("me3"), LaunchMode::Me3Offline);
        assert_eq!(LaunchMode::parse("steam"), LaunchMode::SteamVanilla);
        assert_eq!(LaunchMode::parse("custom"), LaunchMode::Custom);
        assert_eq!(LaunchMode::parse("unknown"), LaunchMode::Me3Offline);
    }

    #[test]
    fn parses_steam_library_vdf() {
        let vdf = r#"
        "libraryfolders"
        {
            "0" { "path" "C:\\Program Files (x86)\\Steam" }
            "1" { "path" "D:\\Program Files (x86)\\Steam" }
        }"#;
        let libs = parse_vdf_library_paths(vdf);
        assert_eq!(
            libs,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\Program Files (x86)\Steam"),
            ]
        );
    }

    #[test]
    fn launch_game_rejects_empty_and_missing() {
        assert!(launch_game("").is_err());
        assert!(launch_game(r"Z:\definitely_missing_eldenring_launcher.exe").is_err());
    }
}
