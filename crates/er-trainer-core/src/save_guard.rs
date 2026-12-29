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

    /// Auto-discovers the first `%APPDATA%\EldenRing\<steam_id>\ER0000.sl2`.
    pub fn discover_default() -> Option<Self> {
        let appdata = std::env::var_os("APPDATA")?;
        let er_dir = PathBuf::from(appdata).join("EldenRing");
        let entries = fs::read_dir(&er_dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let candidate = path.join("ER0000.sl2");
                if candidate.is_file() {
                    let backup_dir = path.join("er_modifier_backups");
                    return Some(Self::new(candidate, backup_dir, 10));
                }
            }
        }
        None
    }

    fn prune_old_backups(dir: &Path, keep: usize) -> Result<(), std::io::Error> {
        let mut files: Vec<_> = fs::read_dir(dir)?
            .flatten()
            .filter(|e| e.path().is_file())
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
        if !self.save_file.is_file() {
            return Err(GuardError::SaveNotFound);
        }
        if let Ok(guard) = self.last_backup.lock()
            && self.min_interval > Duration::ZERO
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
        fs::copy(&self.save_file, &dest)?;
        if let Ok(mut guard) = self.last_backup.lock() {
            *guard = Some(Instant::now());
        }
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
}
