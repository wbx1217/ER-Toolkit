use std::sync::OnceLock;

use er_trainer_core::{BossCatalog, ItemCatalog};

/// Lazily parses each static catalog at most once, shared across UI and IPC worker.
/// Hidden modules never trigger parsing.
#[derive(Default)]
pub struct SharedCatalogs {
    items: OnceLock<ItemCatalog>,
    bosses: OnceLock<BossCatalog>,
}

impl SharedCatalogs {
    pub fn items(&self) -> &ItemCatalog {
        self.items.get_or_init(ItemCatalog::new)
    }

    pub fn bosses(&self) -> &BossCatalog {
        self.bosses.get_or_init(BossCatalog::new)
    }

    #[cfg(test)]
    pub fn is_items_loaded(&self) -> bool {
        self.items.get().is_some()
    }

    #[cfg(test)]
    pub fn is_bosses_loaded(&self) -> bool {
        self.bosses.get().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::SharedCatalogs;

    #[test]
    fn catalogs_parse_lazily_on_first_access() {
        let shared = SharedCatalogs::default();
        assert!(!shared.is_items_loaded());
        assert!(!shared.is_bosses_loaded());

        assert!(shared.bosses().all().len() >= 200);
        assert!(shared.is_bosses_loaded());
        assert!(!shared.is_items_loaded());

        assert!(shared.items().all().len() >= 2000);
        assert!(shared.is_items_loaded());
    }
}
