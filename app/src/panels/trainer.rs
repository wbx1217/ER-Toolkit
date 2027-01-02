use crate::shell::type_scale;
use std::collections::HashSet;
use std::time::Instant;

use er_protocol::{ActionCommand, FeatureId, ids, pickup_mask};
use er_trainer_core::{
    ControlKind, FeatureCategory, FeatureRegistry, scadutree_tooltip, spirit_ash_tooltip,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::hotkeys::{HotkeyAction, HotkeyMap};
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{
    CellEdges, Palette, TRAINER_ACTION_H, ToggleBadge, action_btn_warning, collapsible_card,
    collapsible_card_with_right, empty_state, icon, is_valid_pos, kbd_badge, list_row,
    list_row_bordered, toggle_row, toggle_row_layout, trainer_action_btn, trainer_pickup_chip,
    trainer_segment, trainer_segmented_shell, trainer_step_btn, two_line_tooltip,
    warp_to_saved_slot,
};
mod combat;
mod pickup;
mod stats;
mod travel;
mod world;

pub(crate) use stats::submit_rune_target;

pub const CARD_KEYS: [&str; 9] = [
    "core", "explore", "damage", "assist", "stats", "pickup", "light", "world", "travel",
];

pub const DAMAGE_OUT_VALUES: [f32; 4] = [1.0, 2.0, 5.0, 10.0];
pub const DAMAGE_IN_VALUES: [f32; 4] = [1.0, 0.5, 0.2, 0.0];
pub const PICKUP_RANGE_VALUES: [f32; 5] = [1.0, 2.0, 3.0, 5.0, 8.0];
pub const PICKUP_MASK_BITS: [u8; 4] = [
    pickup_mask::MATERIALS,
    pickup_mask::ENEMY_DROPS,
    pickup_mask::WORLD_ITEMS,
    pickup_mask::LOST_RUNES,
];
pub const SPEED_VALUES: [f32; 5] = [0.5, 1.0, 1.5, 2.0, 3.0];
pub const LIGHT_VALUES: [i64; 4] = [0, 1, 2, 3];
pub const BUFF_VALUES: [f32; 4] = [1.0, 2.0, 5.0, 0.0];

pub struct TrainerFocusHandles<'a> {
    pub damage_out: &'a [FocusHandle; 4],
    pub damage_in: &'a [FocusHandle; 4],
    pub speed: &'a [FocusHandle; 5],
    pub pickup_mask: &'a [FocusHandle; 4],
    pub pickup_range: &'a [FocusHandle; 5],
    pub light: &'a [FocusHandle; 4],
    pub buff: &'a [FocusHandle; 4],
}

pub const CONFIRM_MAPS: u8 = 1;
pub const CONFIRM_GRACES: u8 = 2;

pub enum TrainerAction {
    SaveSlot(usize, [f32; 3], i32),
    ToggleCollapse(&'static str),
    ArmConfirm(u8),
    ClearConfirm,
    ToggleHud,
    OpenHudConfig,
    OpenParryConfig,
}

pub struct TrainerViewState {
    pub saved_slots: [Option<([f32; 3], i32)>; 3],
    pub collapsed: HashSet<String>,
    pub pre_search_collapsed: Option<HashSet<String>>,
    pub confirm_unlock: Option<(u8, Instant)>,
    pub active_only: bool,
    pub active_collapsed: HashSet<String>,
    pub hotkeys: HotkeyMap,
    pub hud_enabled: bool,
    pub registry: FeatureRegistry,
}

impl Default for TrainerViewState {
    fn default() -> Self {
        Self {
            saved_slots: [None, None, None],
            collapsed: HashSet::new(),
            pre_search_collapsed: None,
            confirm_unlock: None,
            active_only: false,
            active_collapsed: HashSet::new(),
            hotkeys: HotkeyMap::default(),
            hud_enabled: false,
            registry: FeatureRegistry::new(),
        }
    }
}

pub(crate) fn matches_row(
    registry: &FeatureRegistry,
    id: FeatureId,
    q: &str,
    aliases: &str,
) -> bool {
    q.is_empty()
        || aliases.contains(q)
        || registry.get(id).is_some_and(|s| {
            s.title.to_lowercase().contains(q) || s.keywords.to_lowercase().contains(q)
        })
}

struct Cards<'a, F> {
    snap: &'a ClientSnapshot,
    view: &'a TrainerViewState,
    client: &'a TrainerClient,
    query: String,
    p: Palette,
    on_action: F,
}

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    fn is_on(&self, id: FeatureId) -> bool {
        self.snap.telemetry.active_toggles.contains(&id)
    }

    fn can(&self, id: FeatureId) -> bool {
        if self.snap.ready() {
            self.snap.is_feature_available(id)
        } else {
            crate::trainer_memory::configurable(id)
        }
    }

    fn badge_for(&self, id: FeatureId) -> Option<ToggleBadge> {
        (self.snap.ready() && !self.snap.is_feature_available(id))
            .then_some(ToggleBadge::Unavailable)
    }

    fn is_open(&self, key: &str) -> bool {
        let view = self.view;
        if view.active_only {
            !view.active_collapsed.contains(key)
        } else {
            !view.collapsed.contains(key)
        }
    }

    fn hk_badge(&self, id: FeatureId) -> Option<&str> {
        self.view
            .hotkeys
            .active_binding(HotkeyAction::Feature(id.0))
    }

    fn visible(&self, id: FeatureId, aliases: &str) -> bool {
        (!self.view.active_only || self.snap.feature_active(id))
            && matches_row(&self.view.registry, id, &self.query, aliases)
    }

    fn extra(&self, aliases: &str) -> bool {
        !self.view.active_only && aliases.contains(&self.query)
    }

    fn card(
        &self,
        idx: usize,
        key: &'static str,
        glyph: IconName,
        title: &'static str,
        body: Div,
    ) -> AnyElement {
        let cb = self.on_action.clone();
        collapsible_card(
            idx,
            glyph,
            title,
            self.is_open(key),
            self.p,
            body,
            move |cx| cb(TrainerAction::ToggleCollapse(key), cx),
        )
        .into_any_element()
    }

    fn float_segments<const N: usize>(
        &self,
        id: FeatureId,
        current: f32,
        values: [f32; N],
        buttons: [(&'static str, &'static str); N],
        focus: &[FocusHandle; N],
    ) -> Div {
        let enabled = self.can(id);
        let mut row = trainer_segmented_shell(self.p);
        for (((key, label), value), handle) in buttons.into_iter().zip(values).zip(focus) {
            let client = self.client.clone();
            row = row.child(trainer_segment(
                key,
                label,
                (current - value).abs() < 0.05,
                enabled,
                self.p,
                handle,
                move |_| client.set_float(id, value),
            ));
        }
        row
    }

    fn parameter_row(
        &self,
        key: &'static str,
        label: &'static str,
        id: FeatureId,
        bottom: bool,
    ) -> Stateful<Div> {
        let p = self.p;
        let tip = self.client.memory_tip(id);
        list_row_bordered(key, p, bottom)
            .tooltip(move |w, cx| {
                two_line_tooltip(crate::shell::feature_help(id).into(), tip.into(), w, cx)
            })
            .child(
                div()
                    .text_size(px(type_scale::CONTROL))
                    .text_color(p.text)
                    .child(label),
            )
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    snap: &ClientSnapshot,
    view: &TrainerViewState,
    client: &TrainerClient,
    focus: &TrainerFocusHandles<'_>,
    rune_input: &Entity<InputState>,
    query: &str,
    main_w: f32,
    p: Palette,
    parry_focus: &FocusHandle,
    hud_focus: &FocusHandle,
    on_action: impl Fn(TrainerAction, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let cards = Cards {
        snap,
        view,
        client,
        query: query.trim().to_lowercase(),
        p,
        on_action,
    };
    let left = [
        cards.core(),
        cards.explore(),
        cards.damage(focus),
        cards.assist(parry_focus, hud_focus),
    ];
    let right = [
        cards.stats(focus, rune_input),
        cards.pickup(focus),
        cards.lighting(focus),
        cards.time(),
        cards.travel(),
        cards.permanent(),
    ];
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let effective_w = content_w.min(1160.0);
    let two_col_cards = effective_w >= 680.0;
    let has_left = left.iter().any(Option::is_some);
    let has_right = right.iter().any(Option::is_some);
    let left = left.into_iter().flatten();
    let right = right.into_iter().flatten();
    let content_row: AnyElement = if !has_left && !has_right {
        empty_state(
            IconName::Search,
            "没有匹配的功能",
            Some("试试清空搜索关键词，或切换侧栏模块。"),
            p,
        )
        .into_any_element()
    } else if two_col_cards && has_left && has_right {
        let column = || {
            div()
                .w(relative(0.5))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(12.0))
        };
        div()
            .w_full()
            .flex()
            .gap(px(12.0))
            .items_start()
            .child(column().children(left))
            .child(column().children(right))
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(12.0))
            .children(left.chain(right))
            .into_any_element()
    };

    div().flex().flex_col().flex_1().overflow_hidden().child(
        div().flex_1().overflow_y_scrollbar().child(
            div().w_full().px(px(pad)).pt(px(14.0)).pb(px(16.0)).child(
                div()
                    .w_full()
                    .max_w(px(1160.0))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .child(content_row),
            ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::{FeatureRegistry, ids, matches_row};
    #[gpui_kit::test]
    fn search_and_active_only_keep_permanent_unlock_separate(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::theme::{ActiveTheme as _, Theme};
        let (client, _rx) = crate::ipc::tests::test_client();
        let snap = client.snapshot();
        let mut view = super::TrainerViewState::default();
        let p = cx.update(|cx| {
            cx.set_global(Theme::default());
            super::Palette::from_theme(cx.theme())
        });
        for (query, active_only, travel, permanent) in [
            ("", false, true, true),
            ("永久解锁", false, false, true),
            ("坐标", false, true, false),
            ("永久解锁", true, false, false),
        ] {
            view.active_only = active_only;
            let cards = super::Cards {
                snap: &snap,
                view: &view,
                client: &client,
                query: query.into(),
                p,
                on_action: |_: super::TrainerAction, _: &mut gpui_kit::App| {},
            };
            assert_eq!(cards.travel().is_some(), travel, "{query}");
            assert_eq!(cards.permanent().is_some(), permanent, "{query}");
        }
    }

    #[test]
    fn search_matches_individual_controls() {
        let reg = FeatureRegistry::new();
        assert!(matches_row(&reg, ids::GOD_MODE, "god", "战斗"));
        for query in ["摔伤", "摔死", "坠落", "掉落", "跳崖", "防摔"] {
            assert!(matches_row(&reg, ids::NO_FALL_DAMAGE, query, "战斗与生存"));
        }
        assert!(!matches_row(&reg, ids::INF_FP, "无敌", "战斗"));
        assert!(matches_row(
            &reg,
            ids::INCOMING_DAMAGE_MULT,
            "减伤",
            "受伤倍率 减伤"
        ));
        assert!(matches_row(&reg, ids::PLAYER_SPEED, "速度", "角色速度"));
    }
}
