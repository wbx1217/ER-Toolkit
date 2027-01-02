use std::{path::Path, sync::Arc};

use gracevault_core::{
    SystemClock, elden,
    service::{AppService, ProfileKey},
    storage::Vault,
};

// Standard PC BND4 entries include a 16-byte digest. Verify the bytes we
// actually store, including inactive slots and the regulation entry.
pub(crate) fn digest(data: &[u8]) -> Result<[u8; 16], &'static str> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_MD5_ALG_HANDLE, BCryptHash};
    let mut out = [0; 16];
    // SAFETY: BCryptHash consumes these exact slice lengths synchronously.
    let status = unsafe {
        BCryptHash(
            BCRYPT_MD5_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            out.as_mut_ptr(),
            16,
        )
    };
    if status != 0 {
        return Err("无法校验存档，请稍后重试");
    }
    Ok(out)
}

pub(crate) fn validate(bytes: &[u8], key: &ProfileKey) -> Result<(), &'static str> {
    const INVALID: &str = "存档结构异常，请选择完整的 PC 存档";
    if !bytes.starts_with(b"BND4") || bytes.len() != 0x1ba03d0 {
        return Err(INVALID);
    }
    let account = key.steam_id.parse::<u64>().map_err(|_| "当前账号无效")?;
    let mut offset = 0x300usize;
    let mut occupied = false;
    for i in 0..12 {
        let size = match i {
            10 => 0x60010,
            11 => 0x240020,
            _ => 0x280010,
        };
        let desc = 0x40 + 0x20 * i;
        if bytes[desc + 8..desc + 16] != (size as u64).to_le_bytes()
            || bytes[desc + 16..desc + 20] != (offset as u32).to_le_bytes()
        {
            return Err(INVALID);
        }
        let entry = bytes.get(offset..offset + size).ok_or(INVALID)?;
        let data = &entry[16..];
        if i == 10 && data[4..12] != account.to_le_bytes() {
            return Err("存档与当前账号不符");
        }
        if i < 10 && bytes[0x19003a0 + 0x1964 + i] != 0 {
            occupied = true;
            if data[..4] == [0; 4] {
                return Err("角色数据不完整");
            }
        }
        if digest(data)? != entry[..16] {
            return Err("存档校验失败，请选择未损坏的存档");
        }
        offset += size;
    }
    if !occupied || elden::parse_sl2_metadata(bytes).char_name.is_none() {
        return Err("未找到可用角色");
    }
    Ok(())
}

pub(crate) fn verify_restore(
    svc: &AppService,
    key: &ProfileKey,
    id: i64,
) -> Result<(), gracevault_core::service::ServiceError> {
    use gracevault_core::service::{ErrorKind, ServiceError};
    let error = |msg: &str| ServiceError::new(ErrorKind::InvalidInput, msg);
    let record = svc.get_snapshot(id)?;
    if !record.title.starts_with("导入存档") {
        return Ok(());
    }
    let vault =
        Vault::open_with_layout_and_clock(svc.vault_dir(), svc.layout(), Arc::new(SystemClock))
            .map_err(|_| error("无法打开存档库"))?;
    let (account, file, bytes) = vault
        .read_snapshot_bytes(id)
        .map_err(|_| error("无法读取导入的存档"))?;
    if account != key.steam_id || file != key.filename {
        return Err(error("存档归属已更改"));
    }
    validate(&bytes, key).map_err(error)
}

/// Import only a user-selected PC save into the active vault. Never replace the live file.
pub(crate) fn import(svc: &AppService, key: &ProfileKey, path: &Path) -> Result<i64, &'static str> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sl2"))
    {
        return Err("请选择 .sl2 存档文件");
    }
    let info = path.metadata().map_err(|_| "无法读取所选文件")?;
    if !info.is_file() || !(0x1903000..=64 * 1024 * 1024).contains(&info.len()) {
        return Err("文件大小异常，请选择完整的游戏存档");
    }
    let bytes = elden::read_save_stable(path).map_err(|_| "文件正在写入或无法读取，请稍后重试")?;
    validate(&bytes, key)?;
    let meta = elden::parse_sl2_metadata(&bytes);
    let vault =
        Vault::open_with_layout_and_clock(svc.vault_dir(), svc.layout(), Arc::new(SystemClock))
            .map_err(|_| "无法打开备份目录")?;
    let title = format!(
        "导入存档 · {}",
        path.file_stem().unwrap_or_default().to_string_lossy()
    );
    vault
        .create_snapshot(
            &key.steam_id,
            &key.filename,
            &title,
            "manual",
            false,
            &bytes,
            &meta,
            None,
            false,
        )
        .map_err(|_| "导入结果未确认，请检查备份列表")?
        .map(|s| s.id)
        .ok_or("未创建备份")
}
