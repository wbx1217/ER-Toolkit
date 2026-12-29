use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::shell::{Palette, placeholder_panel};

pub fn render(p: Palette) -> impl IntoElement {
    placeholder_panel(
        IconName::Layers,
        "Mod",
        "后续将接入 ME3 模组开关与配置管理",
        p,
    )
}
