use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::shell::{Palette, placeholder_panel};

pub fn render(p: Palette) -> impl IntoElement {
    placeholder_panel(
        IconName::BookOpen,
        "抗性",
        "后续将接入交界地敌人抗性图鉴",
        p,
    )
}
