use std::sync::{Arc, RwLock};

use gracevault_core::service::AppService;

/// Thread-safe handle shared by the UI shell and its background jobs so that
/// switching the vault root directory hot-swaps the active `AppService` cleanly.
#[derive(Clone, Default)]
pub struct SharedVaultHandle {
    inner: Arc<RwLock<Option<AppService>>>,
}

impl SharedVaultHandle {
    pub fn new(service: Option<AppService>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(service)),
        }
    }

    pub fn try_suspend(&self) -> bool {
        let Ok(mut current) = self.inner.try_write() else {
            return false;
        };
        *current = None;
        true
    }

    pub fn set(&self, service: Option<AppService>) {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        *guard = service;
    }

    pub fn get(&self) -> Option<AppService> {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }
}
