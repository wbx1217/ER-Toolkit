use std::io::ErrorKind;
use std::path::Path;

use gracevault_core::desktop::{AUTOSTART_RUN_KEY, autostart_command};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};

pub const DEFAULT_VALUE_NAME: &str = "ER-Toolkit";

pub fn resolved_value_name() -> String {
    if let Ok(ov) = std::env::var("ER_TOOLKIT_AUTOSTART_VALUE")
        && !ov.trim().is_empty()
    {
        return ov.trim().to_string();
    }
    DEFAULT_VALUE_NAME.to_string()
}

fn validate_value_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("开机自启名称不能为空".to_string());
    }
    if name.contains('\0') {
        return Err("开机自启名称不能包含空字符".to_string());
    }
    Ok(())
}

#[cfg(test)]
fn production_write_guard(value_name: &str) -> Result<(), String> {
    if value_name == DEFAULT_VALUE_NAME {
        return Err("测试禁止修改生产开机自启项 ER-Toolkit".to_string());
    }
    Ok(())
}

#[cfg(not(test))]
fn production_write_guard(_value_name: &str) -> Result<(), String> {
    Ok(())
}

trait RunStore {
    fn read(&self, name: &str) -> std::io::Result<Option<String>>;
    fn write(&self, name: &str, cmd: &str) -> std::io::Result<()>;
    fn delete(&self, name: &str) -> std::io::Result<()>;
}

struct WinRunStore;

impl RunStore for WinRunStore {
    fn read(&self, name: &str) -> std::io::Result<Option<String>> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = match hkcu.open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_QUERY_VALUE) {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        match key.get_value::<String, _>(name) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write(&self, name: &str, cmd: &str) -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = match hkcu.open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_SET_VALUE | KEY_QUERY_VALUE) {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound => hkcu.create_subkey(AUTOSTART_RUN_KEY)?.0,
            Err(e) => return Err(e),
        };
        key.set_value(name, &cmd.to_string())
    }

    fn delete(&self, name: &str) -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = match hkcu.open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_SET_VALUE | KEY_QUERY_VALUE) {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        match key.delete_value(name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

pub fn read_autostart(value_name: &str) -> Result<bool, String> {
    read_autostart_with(&WinRunStore, value_name)
}

pub fn apply_autostart(value_name: &str, enabled: bool, exe_path: &Path) -> Result<(), String> {
    production_write_guard(value_name)?;
    apply_autostart_with(&WinRunStore, value_name, enabled, exe_path)
}

fn read_autostart_with(store: &dyn RunStore, value_name: &str) -> Result<bool, String> {
    validate_value_name(value_name)?;
    store
        .read(value_name)
        .map(|v| v.is_some())
        .map_err(|e| format!("读取开机自启状态失败：{e}"))
}

fn apply_autostart_with(
    store: &dyn RunStore,
    value_name: &str,
    enabled: bool,
    exe_path: &Path,
) -> Result<(), String> {
    validate_value_name(value_name)?;
    let prev = store
        .read(value_name)
        .map_err(|e| format!("读取原开机自启项失败：{e}"))?;

    if enabled {
        let cmd = autostart_command(exe_path);
        if cmd.is_empty() {
            return Err("无法生成开机自启命令：程序路径为空".to_string());
        }
        store
            .write(value_name, &cmd)
            .map_err(|e| format!("写入开机自启项失败：{e}"))?;
        let verify = store.read(value_name);
        if !matches!(verify, Ok(Some(ref got)) if got == &cmd) {
            let _ = match prev {
                Some(old) => store.write(value_name, &old),
                None => store.delete(value_name),
            };
            return Err("开机自启项写入校验失败，已尝试恢复原状".to_string());
        }
        Ok(())
    } else {
        store
            .delete(value_name)
            .map_err(|e| format!("移除开机自启项失败：{e}"))?;
        let verify = store.read(value_name);
        if !matches!(verify, Ok(None)) {
            if let Some(old) = prev {
                let _ = store.write(value_name, &old);
            }
            return Err("开机自启项移除校验失败，已尝试恢复原状".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct MemRunStore {
        val: RefCell<Option<String>>,
        corrupt_next_write: Cell<bool>,
    }

    impl RunStore for MemRunStore {
        fn read(&self, _name: &str) -> std::io::Result<Option<String>> {
            Ok(self.val.borrow().clone())
        }
        fn write(&self, _name: &str, cmd: &str) -> std::io::Result<()> {
            if self.corrupt_next_write.replace(false) {
                *self.val.borrow_mut() = Some("corrupted".into());
                return Ok(());
            }
            *self.val.borrow_mut() = Some(cmd.to_string());
            Ok(())
        }
        fn delete(&self, _name: &str) -> std::io::Result<()> {
            *self.val.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn enable_disable_idempotent_rollback_and_prod_guard() {
        let store = MemRunStore::default();
        let exe = Path::new(r"D:\Games\ER-Toolkit.exe");

        assert!(apply_autostart(DEFAULT_VALUE_NAME, true, exe).is_err());
        assert!(!read_autostart_with(&store, "ERSaveTest-mem").unwrap());

        apply_autostart_with(&store, "ERSaveTest-mem", true, exe).unwrap();
        assert!(read_autostart_with(&store, "ERSaveTest-mem").unwrap());
        assert_eq!(
            store.val.borrow().as_deref(),
            Some(r#""D:\Games\ER-Toolkit.exe""#)
        );

        // Corrupt verify rolls back to previous valid command.
        store.corrupt_next_write.set(true);
        assert!(
            apply_autostart_with(&store, "ERSaveTest-mem", true, Path::new(r"E:\Other.exe"))
                .is_err()
        );
        assert_eq!(
            store.val.borrow().as_deref(),
            Some(r#""D:\Games\ER-Toolkit.exe""#)
        );

        // Idempotent disable.
        apply_autostart_with(&store, "ERSaveTest-mem", false, exe).unwrap();
        assert!(!read_autostart_with(&store, "ERSaveTest-mem").unwrap());
        apply_autostart_with(&store, "ERSaveTest-mem", false, exe).unwrap();
        assert!(!read_autostart_with(&store, "ERSaveTest-mem").unwrap());
    }
}
