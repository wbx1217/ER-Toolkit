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
    list_row_bordered, toggle_row, trainer_action_btn, trainer_pickup_chip, trainer_step_btn,
    trainer_segment, trainer_segmented_shell,
    toggle_row_layout, two_line_tooltip, warp_to_saved_slot,
};

fn rune_target_field(
    input: &Entity<InputState>,
    client: TrainerClient,
    enabled: bool,
    p: Palette,
) -> impl IntoElement + use<> {
    let field = input.clone();
    let apply = div()
        .id("rune-set")
        .flex_shrink_0()
        .flex()
        .items_center()
        .h(px(20.))
        .line_height(px(16.))
        .px(px(6.))
        .rounded(px(4.))
        .whitespace_nowrap()
        .text_size(px(type_scale::META))
        .text_color(if enabled { p.accent_ink } else { p.muted })
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|s| s.bg(p.accent_soft))
                .active(|s| s.bg(p.accent_border))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let raw = field.read(cx).value();
                    match raw.trim().parse::<u32>() {
                        Ok(n @ 0..=999_999_999) => {
                            client.set_int(ids::RUNES, i64::from(n));
                            window.blur(cx);
                        }
                        _ => client.show_error_toast("请输入 0 到 999999999 的整数"),
                    }
                    cx.refresh_windows();
                })
        })
        .child("设置");
    let suffix = div()
        .flex()
        .items_center()
        .gap(px(3.))
        .child(div().w(px(1.)).h(px(14.)).bg(p.border_strong))
        .child(apply);

    // Input::h applies only to multiline fields. The suffix shares the input's focus ring.
    div()
        .w(px(144.))
        .flex_shrink_0()
        .on_mouse_down_out(crate::shell::blur_input_on_outside_press(input))
        .child(
            Styled::h(Input::new(input).with_size(Size::Small), px(TRAINER_ACTION_H))
                .text_size(px(type_scale::META))
                .py_0()
                .suffix(suffix)
                .disabled(!enabled),
        )
}

pub const CARD_KEYS: [&str; 9] = [
    "core", "explore", "damage", "assist", "stats", "pickup", "light", "world", "travel",
];
const ADV_SW_IDS: [&str; 3] = ["sw-adv-0", "sw-adv-1", "sw-adv-2"];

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

fn feature_badge(id: FeatureId, in_world: bool, snap: &ClientSnapshot) -> Option<ToggleBadge> {
    if in_world && !snap.is_feature_available(id) {
        return Some(ToggleBadge::Unavailable);
    }
    None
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
    let t = &snap.telemetry;
    let in_world = snap.ready();
    let is_on = |id: FeatureId| t.active_toggles.contains(&id);
    let can = |id: FeatureId| {
        if in_world {
            snap.is_feature_available(id)
        } else {
            crate::trainer_memory::configurable(id)
        }
    };
    let badge_for = |id: FeatureId| feature_badge(id, in_world, snap);

    let q_trim = query.trim().to_lowercase();
    let searching = !q_trim.is_empty();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let effective_w = content_w.min(1160.0);
    let two_col_cards = effective_w >= 680.0;
    let is_open = |key: &str| {
        if view.active_only {
            !view.active_collapsed.contains(key)
        } else {
            !view.collapsed.contains(key)
        }
    };
    let hk_badge = |id: FeatureId| view.hotkeys.active_binding(HotkeyAction::Feature(id.0));
    let visible = |id, aliases: &str| {
        (!view.active_only || snap.feature_active(id))
            && matches_row(&view.registry, id, &q_trim, aliases)
    };
    let extra = |aliases: &str| !view.active_only && (!searching || aliases.contains(&q_trim));
    let group =
        |idx, key: &'static str, title: &'static str, glyph, rows: &[(FeatureId, &'static str)]| {
            let items: Vec<_> = rows.iter().filter(|(id, _)| visible(*id, title)).collect();
            if items.is_empty() {
                return None;
            }
            let mut body = div().flex().flex_col().w_full();
            for (i, &&(id, sw)) in items.iter().enumerate() {
                let spec = view.registry.get(id).expect("registered toggle");
                body = body.child(toggle_row(
                    (sw, id, spec.title, hk_badge(id)),
                    is_on(id),
                    can(id),
                    badge_for(id),
                    client.clone(),
                    p,
                    i + 1 < items.len(),
                ));
            }
            let cb = on_action.clone();
            Some(collapsible_card(
                idx,
                glyph,
                title,
                is_open(key),
                p,
                body,
                move |cx| cb(TrainerAction::ToggleCollapse(key), cx),
            ))
        };
    let core_card = group(
        0,
        "core",
        "战斗与生存",
        IconName::Shield,
        &[
            (ids::GOD_MODE, "sw-god"),
            (ids::INF_HP, "sw-hp"),
            (ids::INF_FP, "sw-fp"),
            (ids::INF_STAMINA, "sw-stamina"),
            (ids::IMMUNE_STATUS, "sw-immune"),
            (ids::NO_FALL_DAMAGE, "sw-fall"),
            (ids::ONE_HIT_KILL, "sw-kill"),
        ],
    );
    let explore_card = group(
        8,
        "explore",
        "消耗与探索",
        IconName::Compass,
        &[
            (ids::INF_GOODS, "sw-goods"),
            (ids::INF_ARROWS, "sw-arrows"),
            (ids::HORSE_NO_DEAD, "sw-horse"),
            (ids::STEALTH_MODE, "sw-stealth"),
            (ids::NO_RUNE_LOSS, "sw-no-rune-loss"),
        ],
    );
    let show_dmg_out_row = visible(ids::OUTGOING_DAMAGE_MULT, "伤害调整 伤害倍率 增伤 输出");
    let show_dmg_in_row = visible(ids::INCOMING_DAMAGE_MULT, "伤害调整 受伤倍率 减伤 承伤");
    let show_damage = show_dmg_out_row || show_dmg_in_row;
    let show_hud_row = visible(ids::TARGET_HUD, "战斗辅助");
    let show_pickup = (!view.active_only || snap.feature_active(ids::AUTO_PICKUP))
        && view
            .registry
            .card_matches(FeatureCategory::AutoPickup, query, "自动拾取 捡 范围");
    let show_speed = visible(ids::PLAYER_SPEED, "角色速度");
    let runes = visible(ids::RUNES, "角色 卢恩");
    let tree = visible(ids::SCADUTREE_BLESSING, "角色 dlc 幽影树庇佑");
    let ash = visible(ids::SPIRIT_ASH_BLESSING, "角色 dlc 灵灰庇佑");
    let show_stats = show_speed || runes || tree || ash;
    let light = |id| visible(id, "常驻与照明");
    let show_light = [
        ids::INFINITE_GREAT_RUNE,
        ids::LIGHT_MODE,
        ids::SENTRY_TORCH_REVEAL,
        ids::BUFF_DURATION_MULT,
    ]
    .into_iter()
    .any(light);
    let lock = visible(ids::FREEZE_TIME, "世界时间");
    let clock = extra("世界时间 当前时间 快速跳转 清晨 正午 黄昏 深夜 time");
    let show_world = lock || clock;
    let travel = |id| visible(id, "地图与传送");
    let slots = extra("地图与传送 坐标 位置 保存 书签 槽 覆盖 zuobiao");
    let permanent = extra("永久解锁全地图 永久解锁全赐福");
    let show_travel = slots
        || [
            ids::FORCE_FAST_TRAVEL,
            ids::SHOW_ALL_MAPS,
            ids::SHOW_ALL_GRACES,
        ]
        .into_iter()
        .any(travel);
    let parameter_row = |key: &'static str, label: &'static str, id, bottom| {
        let tip = client.memory_tip(id);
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
    };
    let damage_card = show_damage.then(|| {
        let mut damage_body = div().w_full().flex().flex_col();
        if show_dmg_out_row {
            let en = can(ids::OUTGOING_DAMAGE_MULT);
            let mut seg = trainer_segmented_shell(p);
            for (idx, (bid, lbl)) in [
                ("dmg-out-1", "1x"),
                ("dmg-out-2", "2x"),
                ("dmg-out-5", "5x"),
                ("dmg-out-10", "10x"),
            ]
            .into_iter()
            .enumerate()
            {
                let mult = DAMAGE_OUT_VALUES[idx];
                let c = client.clone();
                let selected = (t.damage_out_mult - mult).abs() < 0.05;
                seg = seg.child(trainer_segment(
                    bid,
                    lbl,
                    selected,
                    en,
                    p,
                    &focus.damage_out[idx],
                    move |_| {
                        c.set_float(ids::OUTGOING_DAMAGE_MULT, mult);
                    },
                ));
            }
            damage_body = damage_body.child(
                parameter_row(
                    "row-dmg-out",
                    "伤害倍率",
                    ids::OUTGOING_DAMAGE_MULT,
                    show_dmg_in_row,
                )
                .child(seg),
            );
        }
        if show_dmg_in_row {
            let en = can(ids::INCOMING_DAMAGE_MULT);
            let mut seg = trainer_segmented_shell(p);
            for (idx, (bid, lbl)) in [
                ("dmg-in-1", "1x"),
                ("dmg-in-05", "0.5x"),
                ("dmg-in-02", "0.2x"),
                ("dmg-in-0", "0x"),
            ]
            .into_iter()
            .enumerate()
            {
                let mult = DAMAGE_IN_VALUES[idx];
                let c = client.clone();
                let selected = (t.damage_in_mult - mult).abs() < 0.05;
                seg = seg.child(trainer_segment(
                    bid,
                    lbl,
                    selected,
                    en,
                    p,
                    &focus.damage_in[idx],
                    move |_| {
                        c.set_float(ids::INCOMING_DAMAGE_MULT, mult);
                    },
                ));
            }
            damage_body = damage_body.child(
                parameter_row("row-dmg-in", "受伤倍率", ids::INCOMING_DAMAGE_MULT, false)
                    .child(seg),
            );
        }
        let cb_dmg = on_action.clone();
        collapsible_card(
            7,
            IconName::Zap,
            "伤害调整",
            is_open("damage"),
            p,
            damage_body,
            move |cx| cb_dmg(TrainerAction::ToggleCollapse("damage"), cx),
        )
    });

    let adv_specs: Vec<_> = view
        .registry
        .by_category(FeatureCategory::CombatAssist)
        .into_iter()
        .filter(|s| matches!(s.control, ControlKind::Toggle) && s.id != ids::TARGET_HUD)
        .filter(|s| visible(s.id, "战斗辅助"))
        .collect();
    let show_assist = show_hud_row || !adv_specs.is_empty();
    let assist_card = show_assist.then(|| {
        let mut adv_body = div().w_full().flex().flex_col();
        for (idx, spec) in adv_specs.iter().enumerate() {
            let sw_id = ADV_SW_IDS.get(idx).copied().unwrap_or("sw-adv-x");
            let bottom = idx + 1 < adv_specs.len() || show_hud_row;
            let settings = (spec.id == ids::PARRY_ASSIST).then(|| {
                let open = on_action.clone();
                let open_key = on_action.clone();
                div()
                    .id("btn-parry-config")
                    .p(px(4.0))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgba(0x00000000))
                    .track_focus(parry_focus)
                    .focus(|s| s.bg(p.surface_active).border_color(p.border_strong))
                    .hover(|s| s.bg(p.surface_active))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        open(TrainerAction::OpenParryConfig, cx);
                    })
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "enter"
                            || event.keystroke.key == "space"
                        {
                            cx.stop_propagation();
                            open_key(TrainerAction::OpenParryConfig, cx);
                        }
                    })
                    .child(icon(IconName::Settings, 13.0, p.accent))
                    .into_any_element()
            });
            adv_body = adv_body.child(crate::shell::configurable_toggle(
                (sw_id, spec.id, spec.title, hk_badge(spec.id)),
                is_on(spec.id),
                can(spec.id),
                badge_for(spec.id),
                client.clone(),
                p,
                CellEdges {
                    half: false,
                    right: false,
                    bottom,
                },
                settings,
            ));
        }
        if show_hud_row {
            let hud_on = view.hud_enabled;
            let hud_title = view
                .registry
                .get(ids::TARGET_HUD)
                .map(|s| s.title)
                .unwrap_or("敌情面板");
            let cb_toggle_hud = on_action.clone();
            let cb_cfg_hud = on_action.clone();
            let cb_cfg_hud_key = on_action.clone();
            adv_body = adv_body.child(
                toggle_row_layout("row-target-hud")
                    .tooltip({
                        let tip = client.memory_tip(ids::TARGET_HUD);
                        move |w, cx| {
                            two_line_tooltip(
                                crate::shell::feature_help(ids::TARGET_HUD).into(),
                                tip.into(),
                                w,
                                cx,
                            )
                        }
                    })
                    .w_full()
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .hover(|d| d.bg(p.surface_hover))
                    .on_click(move |_, _, cx| {
                        cb_toggle_hud(TrainerAction::ToggleHud, cx);
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(type_scale::CONTROL))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .child(hud_title),
                            )
                            .when_some(hk_badge(ids::TARGET_HUD), |d, hk| {
                                d.child(kbd_badge(hk.to_string(), p))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("btn-hud-config")
                                    .p(px(4.0))
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(rgba(0x00000000))
                                    .track_focus(hud_focus)
                                    .focus(|s| s.bg(p.surface_active).border_color(p.border_strong))
                                    .hover(|s| s.bg(p.surface_active))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        cb_cfg_hud(TrainerAction::OpenHudConfig, cx);
                                    })
                                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                        if event.keystroke.key == "enter"
                                            || event.keystroke.key == "space"
                                        {
                                            cx.stop_propagation();
                                            cb_cfg_hud_key(TrainerAction::OpenHudConfig, cx);
                                        }
                                    })
                                    .child(icon(IconName::Settings, 13.0, p.accent)),
                            )
                            .child(
                                Switch::new("sw-target-hud")
                                    .with_size(Size::Medium)
                                    .tab_stop(false)
                                    .checked(hud_on)
                                    .color(p.green),
                            ),
                    ),
            );
        }
        let cb_assist = on_action.clone();
        collapsible_card(
            1,
            IconName::Swords,
            "战斗辅助",
            is_open("assist"),
            p,
            adv_body,
            move |cx| cb_assist(TrainerAction::ToggleCollapse("assist"), cx),
        )
    });

    let pickup_card = show_pickup.then(|| {
        let pickup_on = is_on(ids::AUTO_PICKUP);
        let can_pickup = can(ids::AUTO_PICKUP);
        let can_pk_range = can(ids::AUTO_PICKUP_RANGE);
        let mut pickup_range_seg = trainer_segmented_shell(p);
        for (idx, (bid, lbl)) in [
            ("pk-rng-1", "1x"),
            ("pk-rng-2", "2x"),
            ("pk-rng-3", "3x"),
            ("pk-rng-5", "5x"),
            ("pk-rng-8", "8x"),
        ]
        .into_iter()
        .enumerate()
        {
            let rng = PICKUP_RANGE_VALUES[idx];
            let c = client.clone();
            let selected = (t.auto_pickup_range - rng).abs() < 0.05;
            pickup_range_seg = pickup_range_seg.child(trainer_segment(
                bid,
                lbl,
                selected,
                can_pk_range,
                p,
                &focus.pickup_range[idx],
                move |_| {
                    c.set_float(ids::AUTO_PICKUP_RANGE, rng);
                },
            ));
        }

        let can_pk_mask = can(ids::AUTO_PICKUP_MASK);
        let mut pickup_cat_row = div().flex().flex_wrap().gap(px(4.0));
        let cur_mask = t.auto_pickup_mask;
        for (idx, (cid, lbl)) in [
            ("pk-cat-mat", "素材"),
            ("pk-cat-drop", "敌人掉落"),
            ("pk-cat-item", "场景光点"),
            ("pk-cat-rune", "掉落卢恩"),
        ]
        .into_iter()
        .enumerate()
        {
            let bit = PICKUP_MASK_BITS[idx];
            let c = client.clone();
            let selected = (cur_mask & bit) != 0;
            pickup_cat_row = pickup_cat_row.child(trainer_pickup_chip(
                cid,
                lbl,
                selected,
                can_pk_mask,
                p,
                &focus.pickup_mask[idx],
                move |_| {
                    c.toggle_pickup_mask_bit(bit);
                },
            ));
        }

        let c_pk_master = client.clone();
        let pickup_master_slot = div()
            .id("pickup-master-slot")
            .tooltip({
                let tip = client.memory_tip(ids::AUTO_PICKUP);
                move |w, cx| {
                    two_line_tooltip(
                        crate::shell::feature_help(ids::AUTO_PICKUP).into(),
                        tip.into(),
                        w,
                        cx,
                    )
                }
            })
            .flex()
            .items_center()
            .gap(px(6.0))
            .p(px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                if can_pickup {
                    c_pk_master.toggle_bool(ids::AUTO_PICKUP, None);
                    cx.refresh_windows();
                }
            })
            .when_some(hk_badge(ids::AUTO_PICKUP), |d, hk| {
                d.child(kbd_badge(hk.to_string(), p))
            })
            .child(
                Switch::new("sw-autopickup-hdr")
                    .with_size(Size::Medium)
                    .tab_stop(false)
                    .checked(pickup_on)
                    .disabled(!can_pickup)
                    .color(p.green),
            )
            .into_any_element();

        let pickup_body = div()
            .w_full()
            .flex()
            .flex_col()
            .child(
                list_row("row-pickup-types", p)
                    .tooltip(|w, cx| {
                        crate::shell::simple_tooltip(
                            "选择自动拾取的物品类型，可同时选择多项。",
                            w,
                            cx,
                        )
                    })
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("拾取类型"),
                    )
                    .child(pickup_cat_row),
            )
            .child(
                list_row("row-pickup-range", p)
                    .tooltip(|w, cx| {
                        crate::shell::simple_tooltip("调整自动拾取距离，1x 为普通范围。", w, cx)
                    })
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("拾取范围"),
                    )
                    .child(pickup_range_seg),
            )
            .child(toggle_row(
                (
                    "sw-skip-mine",
                    ids::AUTO_PICKUP_SKIP_MINE_STONES,
                    "跳过矿洞锻造石",
                    hk_badge(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                ),
                is_on(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                can(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                badge_for(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                client.clone(),
                p,
                false,
            ));

        let cb_pk = on_action.clone();
        collapsible_card_with_right(
            2,
            IconName::Download,
            "自动拾取",
            Some(pickup_master_slot),
            is_open("pickup"),
            p,
            pickup_body,
            move |cx| cb_pk(TrainerAction::ToggleCollapse("pickup"), cx),
        )
    });

    let stats_card = show_stats.then(|| {
        let cur_speed = t.player_speed;
        let can_speed = can(ids::PLAYER_SPEED);
        let mut speed_seg = trainer_segmented_shell(p);
        for (idx, (bid, lbl)) in [
            ("spd-05", "0.5x"),
            ("spd-10", "1x"),
            ("spd-15", "1.5x"),
            ("spd-20", "2x"),
            ("spd-30", "3x"),
        ]
        .into_iter()
        .enumerate()
        {
            let spd = SPEED_VALUES[idx];
            let c = client.clone();
            let selected = (cur_speed - spd).abs() < 0.05;
            speed_seg = speed_seg.child(trainer_segment(
                bid,
                lbl,
                selected,
                can_speed,
                p,
                &focus.speed[idx],
                move |_| {
                    c.set_float(ids::PLAYER_SPEED, spd);
                },
            ));
        }
        let c_r10 = client.clone();
        let c_r100 = client.clone();
        let c_s_dn = client.clone();
        let c_s_up = client.clone();
        let c_a_dn = client.clone();
        let c_a_up = client.clone();
        let can_runes = can(ids::RUNES);
        let can_scadu = can(ids::SCADUTREE_BLESSING);
        let can_ash = can(ids::SPIRIT_ASH_BLESSING);
        let scadu_lvl = t.scadutree_blessing;
        let ash_lvl = t.spirit_ash_blessing;
        let (scadu_l1, scadu_l2) = scadutree_tooltip(scadu_lvl);
        let (ash_l1, ash_l2) = spirit_ash_tooltip(ash_lvl);

        let stats_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(show_speed, |d| {
                d.child(
                    parameter_row("row-speed", "角色速度", ids::PLAYER_SPEED, true)
                        .child(speed_seg),
                )
            })
            .when(runes, |d| {
                d.child(
                    list_row("row-runes", p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "输入卢恩数量或使用右侧按钮增加卢恩，会写入当前角色存档。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .text_size(px(type_scale::CONTROL))
                                .text_color(p.text)
                                .child("卢恩"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    rune_target_field(rune_input, client.clone(), can_runes, p),
                                )
                                .child(trainer_action_btn(
                                    "rune-100k",
                                    None,
                                    "+10万",
                                    can_runes,
                                    p,
                                    move |_| {
                                        c_r10.run_action_with_toast(
                                            ActionCommand::AddRunes(100_000),
                                            "已增加 10 万卢恩",
                                        );
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "rune-1m",
                                    None,
                                    "+100万",
                                    can_runes,
                                    p,
                                    move |_| {
                                        c_r100.run_action_with_toast(
                                            ActionCommand::AddRunes(1_000_000),
                                            "已增加 100 万卢恩",
                                        );
                                    },
                                )),
                        ),
                )
            })
            .when(tree, |d| {
                d.child(
                    list_row("row-scadu", p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "调整幽影之地中角色的攻击力和减伤率。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .id("scadu-tip-anchor")
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .tooltip(move |w, cx| {
                                    two_line_tooltip(scadu_l1.clone(), scadu_l2.clone(), w, cx)
                                })
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("幽影树庇佑"),
                                )
                                .child(icon(IconName::Info, 12.0, p.muted))
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{scadu_lvl} / 20")
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(trainer_step_btn("scadu-dn", "−", can_scadu, p, move |_| {
                                    c_s_dn.adjust_int(ids::SCADUTREE_BLESSING, -1, 0, 20);
                                }))
                                .child(trainer_step_btn("scadu-up", "+", can_scadu, p, move |_| {
                                    c_s_up.adjust_int(ids::SCADUTREE_BLESSING, 1, 0, 20);
                                })),
                        ),
                )
            })
            .when(ash, |d| {
                d.child(
                    list_row_bordered("row-ash", p, false)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "调整幽影之地中的骨灰和灵马庇佑等级。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .id("ash-tip-anchor")
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .tooltip(move |w, cx| {
                                    two_line_tooltip(ash_l1.clone(), ash_l2.clone(), w, cx)
                                })
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("灵灰庇佑"),
                                )
                                .child(icon(IconName::Info, 12.0, p.muted))
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{ash_lvl} / 10")
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(trainer_step_btn("ash-dn", "−", can_ash, p, move |_| {
                                    c_a_dn.adjust_int(ids::SPIRIT_ASH_BLESSING, -1, 0, 10);
                                }))
                                .child(trainer_step_btn("ash-up", "+", can_ash, p, move |_| {
                                    c_a_up.adjust_int(ids::SPIRIT_ASH_BLESSING, 1, 0, 10);
                                })),
                        ),
                )
            });
        let cb_s = on_action.clone();
        collapsible_card(
            3,
            IconName::Crown,
            "角色",
            is_open("stats"),
            p,
            stats_body,
            move |cx| cb_s(TrainerAction::ToggleCollapse("stats"), cx),
        )
    });

    let light_card = show_light.then(|| {
        let can_light = can(ids::LIGHT_MODE);
        let mut light_seg = trainer_segmented_shell(p);
        for (idx, (bid, lbl)) in [
            ("lt-off", "关闭"),
            ("lt-star", "星光"),
            ("lt-lantern", "提灯"),
            ("lt-stone", "照明石"),
        ]
        .into_iter()
        .enumerate()
        {
            let mode = LIGHT_VALUES[idx];
            let c = client.clone();
            let selected = t.light_mode as i64 == mode;
            light_seg = light_seg.child(trainer_segment(
                bid,
                lbl,
                selected,
                can_light,
                p,
                &focus.light[idx],
                move |_| {
                    c.set_int(ids::LIGHT_MODE, mode);
                },
            ));
        }

        let can_buff = can(ids::BUFF_DURATION_MULT);
        let mut buff_seg = trainer_segmented_shell(p);
        for (idx, (bid, lbl)) in [
            ("buff-1x", "1x"),
            ("buff-2x", "2x"),
            ("buff-5x", "5x"),
            ("buff-perm", "永久"),
        ]
        .into_iter()
        .enumerate()
        {
            let val = BUFF_VALUES[idx];
            let c = client.clone();
            let selected = (t.buff_duration_mult - val).abs() < 0.05;
            buff_seg = buff_seg.child(trainer_segment(
                bid,
                lbl,
                selected,
                can_buff,
                p,
                &focus.buff[idx],
                move |_| {
                    c.set_float(ids::BUFF_DURATION_MULT, val);
                },
            ));
        }

        let light_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(light(ids::INFINITE_GREAT_RUNE), |d| {
                d.child(toggle_row(
                    (
                        "sw-great-rune",
                        ids::INFINITE_GREAT_RUNE,
                        "大卢恩常驻",
                        hk_badge(ids::INFINITE_GREAT_RUNE),
                    ),
                    is_on(ids::INFINITE_GREAT_RUNE),
                    can(ids::INFINITE_GREAT_RUNE),
                    badge_for(ids::INFINITE_GREAT_RUNE),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(light(ids::LIGHT_MODE), |d| {
                d.child(
                    parameter_row("row-light", "随身照明", ids::LIGHT_MODE, true).child(light_seg),
                )
            })
            .when(light(ids::SENTRY_TORCH_REVEAL), |d| {
                d.child(toggle_row(
                    (
                        "sw-sentry",
                        ids::SENTRY_TORCH_REVEAL,
                        "哨兵火把显隐",
                        hk_badge(ids::SENTRY_TORCH_REVEAL),
                    ),
                    is_on(ids::SENTRY_TORCH_REVEAL),
                    can(ids::SENTRY_TORCH_REVEAL),
                    badge_for(ids::SENTRY_TORCH_REVEAL),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(light(ids::BUFF_DURATION_MULT), |d| {
                d.child(
                    parameter_row("row-buff", "附魔时长", ids::BUFF_DURATION_MULT, false)
                        .child(buff_seg),
                )
            });
        let cb_l = on_action.clone();
        collapsible_card(
            4,
            IconName::Sparkles,
            "常驻与照明",
            is_open("light"),
            p,
            light_body,
            move |cx| cb_l(TrainerAction::ToggleCollapse("light"), cx),
        )
    });

    let world_card = show_world.then(|| {
        let c_time_plus = client.clone();
        let c_morning = client.clone();
        let c_noon = client.clone();
        let c_dusk = client.clone();
        let c_night = client.clone();

        let world_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(lock, |d| {
                d.child(toggle_row(
                    (
                        "sw-time-lock",
                        ids::FREEZE_TIME,
                        "锁定时间",
                        hk_badge(ids::FREEZE_TIME),
                    ),
                    is_on(ids::FREEZE_TIME),
                    can(ids::FREEZE_TIME),
                    badge_for(ids::FREEZE_TIME),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(clock, |d| {
                d.child(
                    list_row("row-time", p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "显示游戏内时间，点击右侧按钮推进一小时。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("当前时间"),
                                )
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{:02}:{:02}", t.time_hour, t.time_minute)
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(trainer_action_btn(
                            "time-plus-1h",
                            None,
                            "+1小时",
                            in_world,
                            p,
                            move |_| {
                                c_time_plus.run_action(ActionCommand::AdvanceTimeHours(1));
                            },
                        )),
                )
                .child(
                    list_row_bordered("row-time-jump", p, false)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip("将游戏时间切换到指定时段。", w, cx)
                        })
                        .child(
                            div()
                                .text_size(px(type_scale::CONTROL))
                                .text_color(p.muted)
                                .child("快速跳转"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child(trainer_action_btn(
                                    "t-morning",
                                    Some(IconName::Sunrise),
                                    "清晨",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_morning.run_action(ActionCommand::SetTime {
                                            hour: 6,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-noon",
                                    Some(IconName::Sun),
                                    "正午",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_noon.run_action(ActionCommand::SetTime {
                                            hour: 12,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-dusk",
                                    Some(IconName::Sunset),
                                    "黄昏",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_dusk.run_action(ActionCommand::SetTime {
                                            hour: 18,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-night",
                                    Some(IconName::Moon),
                                    "深夜",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_night.run_action(ActionCommand::SetTime {
                                            hour: 0,
                                            minute: 0,
                                        });
                                    },
                                )),
                        ),
                )
            });
        let cb_w = on_action.clone();
        collapsible_card(
            5,
            IconName::Clock,
            "世界时间",
            is_open("world"),
            p,
            world_body,
            move |cx| cb_w(TrainerAction::ToggleCollapse("world"), cx),
        )
    });

    let travel_card = show_travel.then(|| {
        let cur_pos = t.pos;
        let cur_block = t.block_id;
        let mut travel_body = div().w_full().flex().flex_col();
        if slots {
            travel_body = travel_body.child(
                list_row("row-cur-pos", p)
                    .tooltip(|w, cx| {
                        crate::shell::simple_tooltip(
                            "显示当前位置，可将位置保存到下方任意槽位。",
                            w,
                            cx,
                        )
                    })
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text)
                            .child("当前坐标"),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child(if in_world {
                                format!("{:.1}, {:.1}, {:.1}", cur_pos[0], cur_pos[1], cur_pos[2])
                            } else {
                                "—".into()
                            }),
                    ),
            );

            for (idx, slot) in view.saved_slots.iter().enumerate() {
                let cb_save = on_action.clone();
                let c_save_toast = client.clone();
                let right = if let Some((sp, saved_block)) = *slot {
                    let c_warp = client.clone();
                    div()
                        .flex()
                        .gap_1()
                        .child(trainer_action_btn(
                            ("slot-overwrite", idx),
                            Some(IconName::MapPin),
                            "覆盖",
                            in_world,
                            p,
                            move |cx| {
                                if !is_valid_pos(cur_pos) {
                                    c_save_toast.show_info_toast("当前坐标尚未就绪");
                                    return;
                                }
                                cb_save(TrainerAction::SaveSlot(idx, cur_pos, cur_block), cx);
                                c_save_toast.show_toast(format!("已覆盖坐标槽 {}", idx + 1));
                            },
                        ))
                        .child(trainer_action_btn(
                            ("slot-warp", idx),
                            Some(IconName::Zap),
                            "传送",
                            in_world,
                            p,
                            move |_| {
                                warp_to_saved_slot(&c_warp, (sp, saved_block), idx);
                            },
                        ))
                        .into_any_element()
                } else {
                    trainer_action_btn(
                        ("slot-save", idx),
                        Some(IconName::MapPin),
                        "保存当前",
                        in_world,
                        p,
                        move |cx| {
                            if !is_valid_pos(cur_pos) {
                                c_save_toast.show_info_toast("当前坐标尚未就绪");
                                return;
                            }
                            cb_save(TrainerAction::SaveSlot(idx, cur_pos, cur_block), cx);
                            c_save_toast.show_toast(format!("已保存到槽 {}", idx + 1));
                        },
                    )
                    .into_any_element()
                };

                let left = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .bg(p.track)
                            .text_size(px(type_scale::CONTROL))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text_secondary)
                            .child(format!("槽 {}", idx + 1)),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(if slot.is_some() { p.accent } else { p.muted })
                            .truncate()
                            .child(match slot {
                                Some((sp, _)) => {
                                    format!("{:.1}, {:.1}, {:.1}", sp[0], sp[1], sp[2])
                                }
                                None => "空槽位".into(),
                            }),
                    );

                travel_body = travel_body.child(
                    list_row(("slot-row", idx), p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "保存或覆盖当前位置，也可以传送至已保存的位置。",
                                w,
                                cx,
                            )
                        })
                        .child(left)
                        .child(right),
                );
            }
        }

        travel_body = travel_body
            .when(travel(ids::FORCE_FAST_TRAVEL), |d| {
                d.child(toggle_row(
                    (
                        "sw-fasttravel",
                        ids::FORCE_FAST_TRAVEL,
                        "随时快速传送",
                        hk_badge(ids::FORCE_FAST_TRAVEL),
                    ),
                    is_on(ids::FORCE_FAST_TRAVEL),
                    can(ids::FORCE_FAST_TRAVEL),
                    badge_for(ids::FORCE_FAST_TRAVEL),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(travel(ids::SHOW_ALL_MAPS), |d| {
                d.child(toggle_row(
                    (
                        "sw-show-maps",
                        ids::SHOW_ALL_MAPS,
                        "临时解锁全地图",
                        hk_badge(ids::SHOW_ALL_MAPS),
                    ),
                    is_on(ids::SHOW_ALL_MAPS),
                    can(ids::SHOW_ALL_MAPS),
                    badge_for(ids::SHOW_ALL_MAPS),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(travel(ids::SHOW_ALL_GRACES), |d| {
                d.child(toggle_row(
                    (
                        "sw-show-graces",
                        ids::SHOW_ALL_GRACES,
                        "临时解锁全赐福",
                        hk_badge(ids::SHOW_ALL_GRACES),
                    ),
                    is_on(ids::SHOW_ALL_GRACES),
                    can(ids::SHOW_ALL_GRACES),
                    badge_for(ids::SHOW_ALL_GRACES),
                    client.clone(),
                    p,
                    true,
                ))
            });
        let cb_t = on_action.clone();
        collapsible_card(
            6,
            IconName::Compass,
            "地图与传送",
            is_open("travel"),
            p,
            travel_body,
            move |cx| cb_t(TrainerAction::ToggleCollapse("travel"), cx),
        )
    });
    let permanent_card = permanent.then(|| {
        let maps_armed = in_world
            && view
                .confirm_unlock
                .is_some_and(|(k, until)| k == CONFIRM_MAPS && Instant::now() < until);
        let graces_armed = in_world
            && view
                .confirm_unlock
                .is_some_and(|(k, until)| k == CONFIRM_GRACES && Instant::now() < until);
        let cb_m = on_action.clone();
        let cb_g = on_action.clone();
        let c_maps = client.clone();
        let c_graces = client.clone();

        let maps_btn: AnyElement = if maps_armed {
            action_btn_warning(
                "perm-unlock-maps",
                IconName::TriangleAlert,
                "确认永久解锁？",
                p,
                move |cx| {
                    cb_m(TrainerAction::ClearConfirm, cx);
                    c_maps.run_action_with_toast(
                        ActionCommand::UnlockMap { region_id: 0 },
                        "已永久解锁全地图",
                    );
                },
            )
            .into_any_element()
        } else {
            trainer_action_btn(
                "perm-unlock-maps",
                Some(IconName::Map),
                "永久解锁全地图",
                in_world,
                p,
                move |cx| cb_m(TrainerAction::ArmConfirm(CONFIRM_MAPS), cx),
            )
            .into_any_element()
        };

        let graces_btn: AnyElement = if graces_armed {
            action_btn_warning(
                "perm-unlock-graces",
                IconName::TriangleAlert,
                "确认永久解锁？",
                p,
                move |cx| {
                    cb_g(TrainerAction::ClearConfirm, cx);
                    c_graces.run_action_with_toast(
                        ActionCommand::UnlockGrace {
                            grace_id: 0,
                            permanent: true,
                        },
                        "已永久解锁全赐福",
                    );
                },
            )
            .into_any_element()
        } else {
            trainer_action_btn(
                "perm-unlock-graces",
                Some(IconName::Flame),
                "永久解锁全赐福",
                in_world,
                p,
                move |cx| cb_g(TrainerAction::ArmConfirm(CONFIRM_GRACES), cx),
            )
            .into_any_element()
        };

        let cb = on_action.clone();
        collapsible_card(
            9,
            IconName::MapPin,
            "永久解锁",
            view.collapsed.contains("permanent-open"),
            p,
            div()
                .px_2()
                .py_1()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .text_color(p.amber)
                        .child("此操作会写入存档，无法通过还原全部撤销。"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(maps_btn)
                        .child(graces_btn),
                ),
            move |cx| cb(TrainerAction::ToggleCollapse("permanent-open"), cx),
        )
    });

    // ── Independent Full-Page 2-Column Layout (no cross-column stretching) ──
    let has_left = core_card.is_some() || explore_card.is_some() || show_damage || show_assist;
    let has_right = show_stats || show_pickup || show_world || show_light || show_travel || permanent;
    let content_row: AnyElement = if !has_left && !has_right {
        empty_state(
            IconName::Search,
            "没有匹配的功能",
            Some("试试清空搜索关键词，或切换侧栏模块。"),
            p,
        )
            .into_any_element()
    } else if two_col_cards && has_left && has_right {
        let mut left_col = div()
            .w(relative(0.5))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.0));
        if let Some(core_card) = core_card {
            left_col = left_col.child(core_card);
        }
        left_col = left_col.children(explore_card);
        if let Some(damage_card) = damage_card {
            left_col = left_col.child(damage_card);
        }
        if let Some(assist_card) = assist_card {
            left_col = left_col.child(assist_card);
        }

        let mut right_col = div()
            .w(relative(0.5))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.0));
        if let Some(stats_card) = stats_card {
            right_col = right_col.child(stats_card);
        }
        right_col = right_col
            .children(pickup_card)
            .children(light_card)
            .children(world_card);
        if let Some(travel_card) = travel_card {
            right_col = right_col.child(travel_card);
        }
        right_col = right_col.children(permanent_card);

        div()
            .w_full()
            .flex()
            .gap(px(12.0))
            .items_start()
            .child(left_col)
            .child(right_col)
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(12.0))
            .children(core_card)
            .children(explore_card)
            .children(damage_card)
            .children(assist_card)
            .children(stats_card)
            .children(pickup_card)
            .children(light_card)
            .children(world_card)
            .children(travel_card)
            .children(permanent_card)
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

    #[gpui_kit::test]
    fn rune_input_blurs_on_outside_clicks_and_valid_submit(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::collapsible::Collapsible;
        use gpui_kit::component::input::InputState;
        use gpui_kit::component::scroll::ScrollableElement;
        use gpui_kit::component::theme::{ActiveTheme as _, Theme};
        use gpui_kit::{
            AppContext as _, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
            IntoElement, Modifiers, MouseButton, ParentElement as _, Render, Styled as _, Window,
            div, point, px,
        };

        cx.update(|cx| cx.set_global(Theme::default()));
        let (client, _rx) = crate::ipc::tests::test_client();

        struct Harness {
            input: Entity<InputState>,
            other_focus: FocusHandle,
            client: crate::ipc::TrainerClient,
        }

        impl Render for Harness {
            fn render(
                &mut self,
                _window: &mut Window,
                cx: &mut gpui_kit::Context<Self>,
            ) -> impl IntoElement {
                let p = crate::shell::Palette::from_theme(cx.theme());
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scrollbar()
                    .child(
                        Collapsible::new()
                            .motion_id("test-rune-card")
                            .open(true)
                            .content(
                                div()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_4()
                                    .child(
                                        div()
                                            .debug_selector(|| "test-rune-wrap".into())
                                            .child(super::rune_target_field(
                                                &self.input,
                                                self.client.clone(),
                                                true,
                                                p,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("test-blank-area")
                                            .debug_selector(|| "test-blank-area".into())
                                            .w(px(200.0))
                                            .h(px(40.0)),
                                    )
                                    .child(
                                        div()
                                            .id("test-other-btn")
                                            .debug_selector(|| "test-other-btn".into())
                                            .track_focus(&self.other_focus)
                                            .w(px(120.0))
                                            .h(px(32.0)),
                                    ),
                            ),
                    )
            }
        }

        let (view, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("目标卢恩"));
            let other_focus = cx.focus_handle();
            Harness {
                input,
                other_focus,
                client,
            }
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let input = view.read_with(cx, |h, _| h.input.clone());
        let other_focus = view.read_with(cx, |h, _| h.other_focus.clone());
        let is_input_focused = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| input.read(cx).focus_handle(cx).is_focused(window))
        };
        let blank_center = cx.debug_bounds("test-blank-area").unwrap().center();
        let other_center = cx.debug_bounds("test-other-btn").unwrap().center();
        let wrap_bounds = cx.debug_bounds("test-rune-wrap").unwrap();
        let set_btn_pos = point(
            wrap_bounds.left() + px(144.0) - px(18.0),
            wrap_bounds.center().y,
        );

        // 1. Focus input and left-click blank area -> blurs.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx));

        cx.simulate_click(blank_center, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "left-clicking outside must blur rune_input"
        );

        // 2. Focus input and right-click blank area -> blurs.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx));

        cx.simulate_mouse_down(blank_center, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(blank_center, MouseButton::Right, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "right-clicking outside must blur rune_input"
        );

        // 3. Focus input and click another focusable control -> moves focus cleanly.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(other_center, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "clicking another control must blur rune_input"
        );
        assert!(cx.update(|window, _| other_focus.is_focused(window)));

        // 4. Invalid submit keeps focus; valid submit blurs.
        cx.update(|window, cx| {
            input.update(cx, |s, cx| {
                s.set_value("abc", window, cx);
                s.focus(window, cx);
            });
            window.draw(cx).clear(cx);
        });
        cx.simulate_click(set_btn_pos, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx), "invalid submit should keep focus");

        cx.update(|window, cx| {
            input.update(cx, |s, cx| s.set_value("12345", window, cx));
            window.draw(cx).clear(cx);
        });
        cx.simulate_click(set_btn_pos, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(!is_input_focused(cx), "valid submit must blur rune_input");
    }
}
