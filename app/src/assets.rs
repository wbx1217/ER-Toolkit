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
        Move,
        X,
    ]
);

fn hud_asset(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        "hud/std.png" => include_bytes!("../assets/hud/std.png"),
        "hud/slash.png" => include_bytes!("../assets/hud/slash.png"),
        "hud/strike.png" => include_bytes!("../assets/hud/strike.png"),
        "hud/pierce.png" => include_bytes!("../assets/hud/pierce.png"),
        "hud/magic.png" => include_bytes!("../assets/hud/magic.png"),
        "hud/fire.png" => include_bytes!("../assets/hud/fire.png"),
        "hud/lightning.png" => include_bytes!("../assets/hud/lightning.png"),
        "hud/holy.png" => include_bytes!("../assets/hud/holy.png"),
        "hud/poison.png" => include_bytes!("../assets/hud/poison.png"),
        "hud/rot.png" => include_bytes!("../assets/hud/rot.png"),
        "hud/bleed.png" => include_bytes!("../assets/hud/bleed.png"),
        "hud/blight.png" => include_bytes!("../assets/hud/blight.png"),
        "hud/frost.png" => include_bytes!("../assets/hud/frost.png"),
        "hud/sleep.png" => include_bytes!("../assets/hud/sleep.png"),
        "hud/madness.png" => include_bytes!("../assets/hud/madness.png"),
        "hud/buddy_waku.png" => include_bytes!("../assets/hud/buddy_waku.png"),
        "hud/cond_waku.png" => include_bytes!("../assets/hud/cond_waku.png"),
        "hud/bar_edge.png" => include_bytes!("../assets/hud/bar_edge.png"),
        "hud/bar_red.png" => include_bytes!("../assets/hud/bar_red.png"),
        "hud/bar_blue.png" => include_bytes!("../assets/hud/bar_blue.png"),
        "hud/bar_green.png" => include_bytes!("../assets/hud/bar_green.png"),
        "hud/bar_yellow.png" => include_bytes!("../assets/hud/bar_yellow.png"),
        "hud/bar_poison.png" => include_bytes!("../assets/hud/bar_poison.png"),
        "hud/bar_rot.png" => include_bytes!("../assets/hud/bar_rot.png"),
        "hud/bar_bleed.png" => include_bytes!("../assets/hud/bar_bleed.png"),
        "hud/bar_blight.png" => include_bytes!("../assets/hud/bar_blight.png"),
        "hud/bar_frost.png" => include_bytes!("../assets/hud/bar_frost.png"),
        "hud/bar_sleep.png" => include_bytes!("../assets/hud/bar_sleep.png"),
        "hud/bar_madness.png" => include_bytes!("../assets/hud/bar_madness.png"),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = hud_asset(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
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
    IconName::Move,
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

    #[test]
    fn all_hud_assets_load_valid_png() {
        const HUD_PATHS: &[&str] = &[
            "hud/std.png",
            "hud/slash.png",
            "hud/strike.png",
            "hud/pierce.png",
            "hud/magic.png",
            "hud/fire.png",
            "hud/lightning.png",
            "hud/holy.png",
            "hud/poison.png",
            "hud/rot.png",
            "hud/bleed.png",
            "hud/blight.png",
            "hud/frost.png",
            "hud/sleep.png",
            "hud/madness.png",
            "hud/buddy_waku.png",
            "hud/cond_waku.png",
            "hud/bar_edge.png",
            "hud/bar_red.png",
            "hud/bar_blue.png",
            "hud/bar_green.png",
            "hud/bar_yellow.png",
            "hud/bar_poison.png",
            "hud/bar_rot.png",
            "hud/bar_bleed.png",
            "hud/bar_blight.png",
            "hud/bar_frost.png",
            "hud/bar_sleep.png",
            "hud/bar_madness.png",
        ];
        for &path in HUD_PATHS {
            let bytes = AppAssets
                .load(path)
                .unwrap_or_else(|e| panic!("failed to load {path}: {e}"))
                .unwrap_or_else(|| panic!("missing hud asset {path}"));
            assert!(
                bytes.starts_with(&[0x89, b'P', b'N', b'G']),
                "asset {path} is not a valid PNG"
            );
        }
    }
}
