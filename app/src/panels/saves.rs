use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::shell::{Palette, placeholder_panel};

pub fn render(p: Palette) -> impl IntoElement {
    placeholder_panel(
        IconName::Archive,
        "存档",
        "后续将接入存档备份与恢复功能",
        p,
    )
}
