pub mod bosses;
pub mod items;
pub mod registry;
pub mod save_guard;
pub mod transport;

pub use bosses::{BossCatalog, BossRegion, BossSpec, BossStatusFilter, is_night_hour};
pub use items::{ItemCatalog, ItemCategory, ItemSpec, WeaponType, validate_item_gib};

pub use registry::{ControlKind, FeatureCategory, FeatureRegistry, FeatureSpec};
pub use save_guard::{GuardError, NoopSaveAdapter, RollingFileSaveAdapter, SaveGuard};
pub use transport::{NamedPipeTransport, TrainerError, TrainerService, TrainerTransport};
