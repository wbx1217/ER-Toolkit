use std::borrow::Cow;

use gpui_kit::assets::{Assets as DefaultAssets, icon_assets};
#[cfg(test)]
use gpui_kit::assets::IconName;
use gpui_kit::{AssetSource, Result, SharedString};

// Non-default Lucide icons statically embedded via `icon_assets!`.
// Icons already in `gpui-kit-assets/default-icons.txt` fall through to `DefaultAssets`.
icon_assets!(
    ExtraIcons,
    [
        SlidersHorizontal,
        Package,
        Swords,
        Archive,
        Layers,
        Shield,
        Sparkles,
        Crown,
        Clock,
        Compass,
        Sunrise,
        Sunset,
        MapPin,
        Zap,
        Flame,
        RotateCcw,
        Keyboard,
        Gamepad2,
        ArrowLeftRight,
        ListFilter,
        Pin,
        PinOff,
        Maximize2,
        PictureInPicture2,
        Download,
        X,
    ]
);

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Ok(Some(bytes)) = ExtraIcons.load(path) {
            return Ok(Some(bytes));
        }
        DefaultAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = ExtraIcons.list(path)?;
        out.extend(DefaultAssets.list(path)?);
        Ok(out)
    }
}

#[cfg(test)]
pub const USED_ICONS: &[IconName] = &[
    IconName::SlidersHorizontal,
    IconName::Package,
    IconName::Swords,
    IconName::Archive,
    IconName::Layers,
    IconName::BookOpen,
    IconName::Shield,
    IconName::Sparkles,
    IconName::Crown,
    IconName::Clock,
    IconName::Compass,
    IconName::Sunrise,
    IconName::Sun,
    IconName::Sunset,
    IconName::Moon,
    IconName::MapPin,
    IconName::Zap,
    IconName::Map,
    IconName::Flame,
    IconName::RotateCcw,
    IconName::RefreshCw,
    IconName::Settings2,
    IconName::Settings,
    IconName::Info,
    IconName::Download,
    IconName::Keyboard,
    IconName::Gamepad2,
    IconName::ArrowLeftRight,
    IconName::ChevronDown,
    IconName::ChevronRight,
    IconName::ChevronsUpDown,
    IconName::Play,
    IconName::Plus,
    IconName::Check,
    IconName::FolderOpen,
    IconName::ListFilter,
    IconName::Pin,
    IconName::PinOff,
    IconName::Maximize2,
    IconName::PictureInPicture2,
    IconName::TriangleAlert,
    IconName::StarFill,
    IconName::Star,
    IconName::X,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_used_icons_load_valid_svg() {
        for &ic in USED_ICONS {
            let path = ic.path();
            let loaded = AppAssets
                .load(&path)
                .unwrap_or_else(|e| panic!("failed to load {ic:?} ({path}): {e}"));
            let bytes = loaded.unwrap_or_else(|| panic!("missing icon asset {ic:?} ({path})"));
            assert!(
                bytes.windows(4).any(|w| w == b"<svg"),
                "icon {ic:?} ({path}) does not contain <svg"
            );
        }
    }
}
