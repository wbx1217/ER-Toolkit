use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum GuardError {
    #[error("存档备份失败")]
    Io(#[from] std::io::Error),
    #[error("未找到游戏存档文件")]
    SaveNotFound,
}

/// Seam invoked before persistent mutations (permanent grace, boss respawn,
/// ItemGib, persistent stats) so saves can be recovered if anything goes wrong.
pub trait SaveGuard: Send + Sync {
    fn backup_before_mutation(&self, reason: &str) -> Result<String, GuardError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSaveAdapter;

impl SaveGuard for NoopSaveAdapter {
    fn backup_before_mutation(&self, _reason: &str) -> Result<String, GuardError> {
        Ok("noop".to_string())
    }
}

pub struct RollingFileSaveAdapter {
    save_file: PathBuf,
    backup_dir: PathBuf,
    keep_latest: usize,
    min_interval: Duration,
    last_backup: Mutex<Option<Instant>>,
}

impl RollingFileSaveAdapter {
    pub fn new(save_file: PathBuf, backup_dir: PathBuf, keep_latest: usize) -> Self {
        Self {
            save_file,
            backup_dir,
            keep_latest: keep_latest.max(1),
            min_interval: Duration::from_secs(30),
            last_backup: Mutex::new(None),
        }
    }

    pub fn with_min_interval(mut self, interval: Duration) -> Self {
        self.min_interval = interval;
        self
    }

    /// Auto-discovers the most recently modified `%APPDATA%\EldenRing\<steam_id>\ER0000.sl2`.
    pub fn discover_default() -> Option<Self> {
        let appdata = std::env::var_os("APPDATA")?;
        let er_dir = PathBuf::from(appdata).join("EldenRing");
        Self::discover_latest_in_dir(&er_dir)
    }

    pub(crate) fn discover_latest_in_dir(er_dir: &Path) -> Option<Self> {
        let entries = fs::read_dir(er_dir).ok()?;
        let mut best: Option<(Option<SystemTime>, PathBuf, PathBuf)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let candidate = path.join("ER0000.sl2");
            if !candidate.is_file() {
                continue;
            }
            let modified = fs::metadata(&candidate).and_then(|m| m.modified()).ok();
            let replace = match &best {
                None => true,
                Some((best_mod, _, _)) => match (modified, *best_mod) {
                    (Some(m), Some(bm)) => m > bm,
                    (Some(_), None) => true,
                    _ => false,
                },
            };
            if replace {
                let backup_dir = path.join("er_toolkit_backups");
                best = Some((modified, candidate, backup_dir));
            }
        }
        best.map(|(_, save_file, backup_dir)| Self::new(save_file, backup_dir, 10))
    }

    fn is_managed_backup_name(name: &std::ffi::OsStr) -> bool {
        name.to_str()
            .is_some_and(|s| s.starts_with("ER0000_") && s.ends_with(".sl2"))
    }

    fn prune_old_backups(dir: &Path, keep: usize) -> Result<(), std::io::Error> {
        let mut files: Vec<_> = fs::read_dir(dir)?
            .flatten()
            .filter(|e| e.path().is_file() && Self::is_managed_backup_name(&e.file_name()))
            .collect();
        if files.len() <= keep {
            return Ok(());
        }
        files.sort_by_key(|e| e.file_name());
        let to_remove = files.len() - keep;
        for entry in files.into_iter().take(to_remove) {
            let _ = fs::remove_file(entry.path());
        }
        Ok(())
    }
}

impl SaveGuard for RollingFileSaveAdapter {
    fn backup_before_mutation(&self, reason: &str) -> Result<String, GuardError> {
        let mut guard = self.last_backup.lock().unwrap_or_else(|e| e.into_inner());
        if !self.save_file.is_file() {
            return Err(GuardError::SaveNotFound);
        }
        if self.min_interval > Duration::ZERO
            && guard.is_some_and(|t| t.elapsed() < self.min_interval)
        {
            return Ok("throttled".to_string());
        }
        fs::create_dir_all(&self.backup_dir)?;
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let safe_reason: String = reason
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(24)
            .collect();
        let file_name = format!("ER0000_{ts_ms}_{safe_reason}.sl2");
        let dest = self.backup_dir.join(&file_name);
        let tmp = self.backup_dir.join(format!("{file_name}.tmp"));
        fs::copy(&self.save_file, &tmp)?;
        if let Err(e) = fs::rename(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            return Err(GuardError::Io(e));
        }
        *guard = Some(Instant::now());
        let _ = Self::prune_old_backups(&self.backup_dir, self.keep_latest);
        Ok(dest.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("er_save_guard_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn throttles_rapid_burst_and_preserves_initial_backup() {
        let dir = temp_test_dir("throttle");
        let save = dir.join("ER0000.sl2");
        let backups = dir.join("backups");
        fs::write(&save, b"save-v1").unwrap();

        let adapter = RollingFileSaveAdapter::new(save.clone(), backups.clone(), 10);
        let first = adapter.backup_before_mutation("item_gib").unwrap();
        assert!(Path::new(&first).is_file());
        assert_eq!(adapter.backup_before_mutation("item_gib").unwrap(), "throttled");
        assert_eq!(adapter.backup_before_mutation("runes").unwrap(), "throttled");
        assert_eq!(fs::read_dir(&backups).unwrap().count(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creates_distinct_millisecond_files_and_prunes_oldest() {
        let dir = temp_test_dir("prune");
        let save = dir.join("ER0000.sl2");
        let backups = dir.join("backups");
        fs::write(&save, b"save-v1").unwrap();

        let adapter = RollingFileSaveAdapter::new(save, backups.clone(), 2)
            .with_min_interval(Duration::ZERO);
        let p1 = adapter.backup_before_mutation("a").unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let p2 = adapter.backup_before_mutation("b").unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let p3 = adapter.backup_before_mutation("c").unwrap();

        assert_ne!(p1, p2);
        assert_ne!(p2, p3);
        assert!(!Path::new(&p1).exists());
        assert!(Path::new(&p2).is_file());
        assert!(Path::new(&p3).is_file());
        assert_eq!(fs::read_dir(&backups).unwrap().count(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn discover_latest_picks_newest_save_across_accounts() {
        let dir = temp_test_dir("latest");
        let acc_old = dir.join("1111");
        let acc_new = dir.join("2222");
        fs::create_dir_all(&acc_old).unwrap();
        fs::create_dir_all(&acc_new).unwrap();
        fs::write(acc_old.join("ER0000.sl2"), b"old").unwrap();
        std::thread::sleep(Duration::from_millis(25));
        fs::write(acc_new.join("ER0000.sl2"), b"new").unwrap();

        let adapter = RollingFileSaveAdapter::discover_latest_in_dir(&dir).unwrap();
        assert_eq!(adapter.save_file, acc_new.join("ER0000.sl2"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_preserves_unrelated_files() {
        let dir = temp_test_dir("prune_filter");
        let save = dir.join("ER0000.sl2");
        let backups = dir.join("backups");
        fs::write(&save, b"save").unwrap();
        fs::create_dir_all(&backups).unwrap();
        let note = backups.join("README.txt");
        let other = backups.join("notes.bak");
        fs::write(&note, b"keep").unwrap();
        fs::write(&other, b"keep").unwrap();

        let adapter = RollingFileSaveAdapter::new(save, backups.clone(), 1)
            .with_min_interval(Duration::ZERO);
        let p1 = adapter.backup_before_mutation("first").unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let p2 = adapter.backup_before_mutation("second").unwrap();

        assert!(!Path::new(&p1).exists());
        assert!(Path::new(&p2).is_file());
        assert!(note.is_file());
        assert!(other.is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
