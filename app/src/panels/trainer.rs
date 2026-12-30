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

use crate::hotkeys::HotkeyMode;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{
    CellEdges, Palette, ToggleBadge, action_btn, action_btn_warning, collapsible_card,
    collapsible_card_with_right, count_light_mods, count_pickup_mods, icon, is_valid_pos,
    list_row, list_row_bordered, seg_item, segmented_shell, toggle_chip, toggle_row,
    two_line_tooltip, warp_to_saved_slot, whole_cell_toggle,
};

pub const CARD_KEYS: [&str; 7] = [
    "core", "advanced", "pickup", "stats", "light", "world", "travel",
];

const CORE_SW_IDS: [&str; 10] = [
    "sw-core-0",
    "sw-core-1",
    "sw-core-2",
    "sw-core-3",
    "sw-core-4",
    "sw-core-5",
    "sw-core-6",
    "sw-core-7",
    "sw-core-8",
    "sw-core-9",
];
const ADV_SW_IDS: [&str; 3] = ["sw-adv-0", "sw-adv-1", "sw-adv-2"];
const DMG_OUT_KW: &str = "伤害倍率 增伤 shanghai damage beilv gongji 倍率 输出";
const DMG_IN_KW: &str = "受伤倍率 减伤 承伤 shoushang defense beilv jianshang";

pub const CONFIRM_MAPS: u8 = 1;
pub const CONFIRM_GRACES: u8 = 2;

pub enum TrainerAction {
    SaveSlot(usize, [f32; 3], i32),
    ToggleCollapse(&'static str),
    ArmConfirm(u8),
    ClearConfirm,
    ToggleHud,
    OpenHudConfig,
}

pub struct TrainerViewState {
    pub saved_slots: [Option<([f32; 3], i32)>; 3],
    pub collapsed: HashSet<String>,
    pub pre_search_collapsed: Option<HashSet<String>>,
    pub confirm_unlock: Option<(u8, Instant)>,
    pub hotkey_mode: HotkeyMode,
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
            hotkey_mode: HotkeyMode::Alt,
            hud_enabled: false,
            registry: FeatureRegistry::new(),
        }
    }
}

pub fn card_matches_query(card_key: &str, query: &str, registry: &FeatureRegistry) -> bool {
    match card_key {
        "core" => registry.card_matches(FeatureCategory::CombatCore, query, "核心 战斗"),
        "advanced" => registry.card_matches(FeatureCategory::CombatAdvanced, query, "进阶 弹反"),
        "pickup" => registry.card_matches(FeatureCategory::AutoPickup, query, "自动拾取 捡 范围"),
        "stats" => {
            registry.card_matches(FeatureCategory::Stats, query, "角色 卢恩 庇佑 大卢恩 dlc")
        }
        "light" => registry.card_matches(FeatureCategory::LightAndBuff, query, "辉光石 附魔 照明"),
        "world" => registry.card_matches(FeatureCategory::World, query, "清晨 正午 黄昏 深夜"),
        "travel" => registry.card_matches(
            FeatureCategory::Travel,
            query,
            "传送 坐标 位置 保存 书签 槽 覆盖 解锁 全地图 全赐福 zuobiao",
        ),
        _ => true,
    }
}

fn feature_badge(
    id: FeatureId,
    in_world: bool,
    snap: &ClientSnapshot,
) -> Option<ToggleBadge> {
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
    rune_input: &Entity<InputState>,
    query: &str,
    main_w: f32,
    p: Palette,
    on_action: impl Fn(TrainerAction, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let t = &snap.telemetry;
    let in_world = snap.connected && t.in_world;
    let is_on = |id: FeatureId| snap.connected && t.active_toggles.contains(&id);
    let can = |id: FeatureId| in_world && snap.is_feature_available(id);
    let badge_for = |id: FeatureId| feature_badge(id, in_world, snap);

    let q_trim = query.trim().to_lowercase();
    let pad = if main_w >= 560.0 { 16.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let effective_w = content_w.min(1160.0);
    let two_col_cards = effective_w >= 680.0;
    let card_w = if two_col_cards {
        (effective_w - 10.0) * 0.5
    } else {
        effective_w
    };
    let two_col_core = card_w >= 320.0;
    let is_open = |key: &str| !view.collapsed.contains(key);

    let show_core = card_matches_query("core", query, &view.registry);
    let show_adv = card_matches_query("advanced", query, &view.registry);
    let show_pickup = card_matches_query("pickup", query, &view.registry);
    let show_stats = card_matches_query("stats", query, &view.registry);
    let show_light = card_matches_query("light", query, &view.registry);
    let show_world = card_matches_query("world", query, &view.registry);
    let show_travel = card_matches_query("travel", query, &view.registry);

    let hk = view.hotkey_mode;

    // ── Left 1: 核心战斗 (10 toggles, A1~A0) ────────────────────────────────
    let core_specs = view.registry.by_category(FeatureCategory::CombatCore);
    let core_items: Vec<(&'static str, FeatureId, &'static str, Option<&'static str>)> = core_specs
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.control, ControlKind::Toggle))
        .map(|(i, s)| {
            let sw_id = CORE_SW_IDS.get(i).copied().unwrap_or("sw-core-x");
            let badge = s.hotkey_slot.and_then(|slot| hk.badge(slot));
            (sw_id, s.id, s.title, badge)
        })
        .collect();
    let core_on_count = core_items.iter().filter(|it| is_on(it.1)).count();
    let filtered_core: Vec<_> = if q_trim.is_empty() {
        core_items
    } else {
        let matched: Vec<_> = core_items
            .iter()
            .copied()
            .filter(|it| {
                view.registry.get(it.1).is_some_and(|s| {
                    s.title.to_lowercase().contains(&q_trim)
                        || s.keywords.to_lowercase().contains(&q_trim)
                })
            })
            .collect();
        if matched.is_empty() {
            core_items
        } else {
            matched
        }
    };

    let mut core_body = div().w_full().flex().flex_col();
    if two_col_core {
        let rows = filtered_core.len().div_ceil(2);
        for (r_idx, pair) in filtered_core.chunks(2).enumerate() {
            let bottom = r_idx + 1 < rows;
            let has_second = pair.len() == 2;
            let mut row = div().flex().w_full().child(whole_cell_toggle(
                pair[0],
                is_on(pair[0].1),
                can(pair[0].1),
                badge_for(pair[0].1),
                client.clone(),
                p,
                CellEdges {
                    half: true,
                    right: true,
                    bottom,
                },
            ));
            if has_second {
                row = row.child(whole_cell_toggle(
                    pair[1],
                    is_on(pair[1].1),
                    can(pair[1].1),
                    badge_for(pair[1].1),
                    client.clone(),
                    p,
                    CellEdges {
                        half: true,
                        right: false,
                        bottom,
                    },
                ));
            } else {
                row = row.child(
                    div()
                        .w(relative(0.5))
                        .min_w_0()
                        .border_color(p.border_subtle)
                        .when(bottom, |d| d.border_b_1()),
                );
            }
            core_body = core_body.child(row);
        }
    } else {
        let total = filtered_core.len();
        for (idx, item) in filtered_core.into_iter().enumerate() {
            core_body = core_body.child(toggle_row(
                item,
                is_on(item.1),
                can(item.1),
                badge_for(item.1),
                client.clone(),
                p,
                idx + 1 < total,
            ));
        }
    }
    let cb_core = on_action.clone();
    let core_card = collapsible_card(
        0,
        IconName::Shield,
        "核心战斗",
        (core_on_count > 0).then(|| format!("{core_on_count} / 10")),
        is_open("core"),
        p,
        core_body,
        move |cx| cb_core(TrainerAction::ToggleCollapse("core"), cx),
    );

    // ── Left 2: 战斗进阶 ────────────────────────────────────────────────────
    let adv_specs: Vec<_> = view
        .registry
        .by_category(FeatureCategory::CombatAdvanced)
        .into_iter()
        .filter(|s| matches!(s.control, ControlKind::Toggle) && s.id != ids::TARGET_HUD)
        .collect();
    let show_hud_row = q_trim.is_empty()
        || view.registry.get(ids::TARGET_HUD).is_some_and(|s| {
            s.title.to_lowercase().contains(&q_trim) || s.keywords.to_lowercase().contains(&q_trim)
        });
    let adv_on_count = adv_specs.iter().filter(|s| is_on(s.id)).count()
        + usize::from(view.hud_enabled)
        + usize::from(snap.connected && (t.damage_out_mult - 1.0).abs() >= 0.05)
        + usize::from(snap.connected && (t.damage_in_mult - 1.0).abs() >= 0.05);
    let show_dmg_out = q_trim.is_empty() || DMG_OUT_KW.contains(&q_trim);
    let show_dmg_in = q_trim.is_empty() || DMG_IN_KW.contains(&q_trim);

    let mut adv_body = div().w_full().flex().flex_col();
    for (idx, spec) in adv_specs.iter().enumerate() {
        let sw_id = ADV_SW_IDS.get(idx).copied().unwrap_or("sw-adv-x");
        let bottom = idx + 1 < adv_specs.len() || show_hud_row || show_dmg_out || show_dmg_in;
        adv_body = adv_body.child(toggle_row(
            (sw_id, spec.id, spec.title, None),
            is_on(spec.id),
            can(spec.id),
            badge_for(spec.id),
            client.clone(),
            p,
            bottom,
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
        let bottom = show_dmg_out || show_dmg_in;
        adv_body = adv_body.child(
            div()
                .id("row-target-hud")
                .w_full()
                .min_h(px(34.0))
                .px_3()
                .py(px(6.0))
                .border_color(p.border_subtle)
                .when(bottom, |d| d.border_b_1())
                .bg(if hud_on {
                    p.active_cell_bg
                } else {
                    rgba(0x00000000).into()
                })
                .hover(|s| {
                    s.bg(if hud_on {
                        p.active_cell_hover
                    } else {
                        p.surface_hover
                    })
                })
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .on_click(move |_, _, cx| {
                    cb_toggle_hud(TrainerAction::ToggleHud, cx);
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if hud_on {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(p.text)
                                .child(hud_title),
                        ),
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
                                .hover(|s| s.bg(p.surface_active))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    cb_cfg_hud(TrainerAction::OpenHudConfig, cx);
                                })
                                .child(icon(IconName::Settings, 13.0, p.accent)),
                        )
                        .child(
                            Switch::new("sw-target-hud")
                                .with_size(Size::Small)
                                .tab_stop(false)
                                .checked(hud_on)
                                .color(p.green),
                        ),
                ),
        );
    }
    if show_dmg_out {
        let en = can(ids::OUTGOING_DAMAGE_MULT);
        let mut seg = segmented_shell(p);
        for (bid, mult, lbl) in [
            ("dmg-out-1", 1.0f32, "1x"),
            ("dmg-out-2", 2.0, "2x"),
            ("dmg-out-5", 5.0, "5x"),
            ("dmg-out-10", 10.0, "10x"),
        ] {
            let c = client.clone();
            let selected = (t.damage_out_mult - mult).abs() < 0.05;
            seg = seg.child(seg_item(bid, lbl, selected, en, p, move |_| {
                c.set_float(ids::OUTGOING_DAMAGE_MULT, mult);
            }));
        }
        adv_body = adv_body.child(
            list_row_bordered("row-dmg-out", p, show_dmg_in)
                .child(div().text_xs().text_color(p.text).child("伤害倍率"))
                .child(seg),
        );
    }
    if show_dmg_in {
        let en = can(ids::INCOMING_DAMAGE_MULT);
        let mut seg = segmented_shell(p);
        for (bid, mult, lbl) in [
            ("dmg-in-1", 1.0f32, "1x"),
            ("dmg-in-05", 0.5, "0.5x"),
            ("dmg-in-02", 0.2, "0.2x"),
            ("dmg-in-0", 0.0, "0x"),
        ] {
            let c = client.clone();
            let selected = (t.damage_in_mult - mult).abs() < 0.05;
            seg = seg.child(seg_item(bid, lbl, selected, en, p, move |_| {
                c.set_float(ids::INCOMING_DAMAGE_MULT, mult);
            }));
        }
        adv_body = adv_body.child(
            list_row_bordered("row-dmg-in", p, false)
                .child(div().text_xs().text_color(p.text).child("受伤倍率"))
                .child(seg),
        );
    }
    let cb_adv = on_action.clone();
    let adv_card = collapsible_card(
        1,
        IconName::Swords,
        "战斗进阶",
        (adv_on_count > 0).then(|| format!("已调 {adv_on_count}")),
        is_open("advanced"),
        p,
        adv_body,
        move |cx| cb_adv(TrainerAction::ToggleCollapse("advanced"), cx),
    );

    // ── Left 3: 自动拾取 (standalone card with master switch in header) ────
    let pickup_on = is_on(ids::AUTO_PICKUP);
    let can_pickup = can(ids::AUTO_PICKUP);
    let can_pk_range = can(ids::AUTO_PICKUP_RANGE);
    let mut pickup_range_seg = segmented_shell(p);
    for (bid, rng, lbl) in [
        ("pk-rng-1", 1.0f32, "1x"),
        ("pk-rng-2", 2.0, "2x"),
        ("pk-rng-3", 3.0, "3x"),
        ("pk-rng-5", 5.0, "5x"),
        ("pk-rng-8", 8.0, "8x"),
    ] {
        let c = client.clone();
        let selected = (t.auto_pickup_range - rng).abs() < 0.05;
        pickup_range_seg =
            pickup_range_seg.child(seg_item(bid, lbl, selected, can_pk_range, p, move |_| {
                c.set_float(ids::AUTO_PICKUP_RANGE, rng);
            }));
    }

    let can_pk_mask = can(ids::AUTO_PICKUP_MASK);
    let mut pickup_cat_row = div().flex().flex_wrap().gap(px(4.0));
    let cur_mask = t.auto_pickup_mask;
    for (cid, bit, lbl) in [
        ("pk-cat-mat", pickup_mask::MATERIALS, "素材"),
        ("pk-cat-drop", pickup_mask::ENEMY_DROPS, "敌人掉落"),
        ("pk-cat-item", pickup_mask::WORLD_ITEMS, "场景光点"),
        ("pk-cat-rune", pickup_mask::LOST_RUNES, "掉落卢恩"),
    ] {
        let c = client.clone();
        let selected = (cur_mask & bit) != 0;
        pickup_cat_row = pickup_cat_row.child(toggle_chip(
            cid,
            lbl,
            selected,
            can_pk_mask,
            p,
            move |_| {
                c.toggle_pickup_mask_bit(bit);
            },
        ));
    }

    let c_pk_master = client.clone();
    let pickup_master_slot = div()
        .id("pickup-master-slot")
        .flex()
        .items_center()
        .p(px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            if can_pickup {
                c_pk_master.toggle_bool(ids::AUTO_PICKUP, None);
                cx.refresh_windows();
            }
        })
        .child(
            Switch::new("sw-autopickup-hdr")
                .with_size(Size::Small)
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
        .opacity(if pickup_on { 1.0 } else { 0.56 })
        .child(
            list_row("row-pickup-types", p)
                .child(div().text_xs().text_color(p.text_secondary).child("拾取类型"))
                .child(pickup_cat_row),
        )
        .child(
            list_row("row-pickup-range", p)
                .child(div().text_xs().text_color(p.text_secondary).child("拾取范围"))
                .child(pickup_range_seg),
        )
        .child(toggle_row(
            (
                "sw-skip-mine",
                ids::AUTO_PICKUP_SKIP_MINE_STONES,
                "跳过矿洞锻造石",
                None,
            ),
            is_on(ids::AUTO_PICKUP_SKIP_MINE_STONES),
            can(ids::AUTO_PICKUP_SKIP_MINE_STONES),
            badge_for(ids::AUTO_PICKUP_SKIP_MINE_STONES),
            client.clone(),
            p,
            false,
        ));
    let pickup_mods = count_pickup_mods(snap);
    let cb_pk = on_action.clone();
    let pickup_card = collapsible_card_with_right(
        2,
        IconName::Download,
        "自动拾取",
        (!is_open("pickup") && pickup_mods > 0).then(|| format!("已开 {pickup_mods}")),
        pickup_on && can_pickup,
        Some(pickup_master_slot),
        is_open("pickup"),
        p,
        pickup_body,
        move |cx| cb_pk(TrainerAction::ToggleCollapse("pickup"), cx),
    );

    // ── Right 1: 角色与庇佑 (Rune input slot + No Rune Loss + Great Rune + DLC Blessings) ──
    let c_r10 = client.clone();
    let c_r100 = client.clone();
    let c_rune_toast = client.clone();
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

    let stats_toggles = div()
        .flex()
        .w_full()
        .child(whole_cell_toggle(
            ("sw-no-rune-loss", ids::NO_RUNE_LOSS, "死亡不掉卢恩", None),
            is_on(ids::NO_RUNE_LOSS),
            can(ids::NO_RUNE_LOSS),
            badge_for(ids::NO_RUNE_LOSS),
            client.clone(),
            p,
            CellEdges {
                half: true,
                right: true,
                bottom: true,
            },
        ))
        .child(whole_cell_toggle(
            (
                "sw-great-rune",
                ids::INFINITE_GREAT_RUNE,
                "大卢恩常驻",
                None,
            ),
            is_on(ids::INFINITE_GREAT_RUNE),
            can(ids::INFINITE_GREAT_RUNE),
            badge_for(ids::INFINITE_GREAT_RUNE),
            client.clone(),
            p,
            CellEdges {
                half: true,
                right: false,
                bottom: true,
            },
        ));

    let stats_body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            list_row("row-runes", p)
                .child(div().text_xs().text_color(p.text).child("卢恩"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(
                            div().w(px(86.0)).child(
                                Input::new(rune_input)
                                    .with_size(Size::Small)
                                    .disabled(!can_runes),
                            ),
                        )
                        .child(action_btn("rune-set", None, "设置", can_runes, p, move |_| {
                            c_rune_toast.show_toast("手动输入卢恩即将支持");
                        }))
                        .child(action_btn("rune-100k", None, "+10万", can_runes, p, move |_| {
                            c_r10.run_action_with_toast(
                                ActionCommand::AddRunes(100_000),
                                "已增加 10 万卢恩",
                            );
                        }))
                        .child(action_btn("rune-1m", None, "+100万", can_runes, p, move |_| {
                            c_r100.run_action_with_toast(
                                ActionCommand::AddRunes(1_000_000),
                                "已增加 100 万卢恩",
                            );
                        })),
                ),
        )
        .child(stats_toggles)
        .child(
            list_row("row-scadu", p)
                .child(
                    div()
                        .id("scadu-tip-anchor")
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .tooltip(move |w, cx| {
                            two_line_tooltip(scadu_l1.clone(), scadu_l2.clone(), w, cx)
                        })
                        .child(div().text_xs().text_color(p.text).child("幽影树庇佑"))
                        .child(icon(IconName::Info, 12.0, p.muted))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{scadu_lvl} / 20")
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(action_btn("scadu-dn", None, "-", can_scadu, p, move |_| {
                            c_s_dn.adjust_int(ids::SCADUTREE_BLESSING, -1, 0, 20);
                        }))
                        .child(action_btn("scadu-up", None, "+", can_scadu, p, move |_| {
                            c_s_up.adjust_int(ids::SCADUTREE_BLESSING, 1, 0, 20);
                        })),
                ),
        )
        .child(
            list_row_bordered("row-ash", p, false)
                .child(
                    div()
                        .id("ash-tip-anchor")
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .tooltip(move |w, cx| {
                            two_line_tooltip(ash_l1.clone(), ash_l2.clone(), w, cx)
                        })
                        .child(div().text_xs().text_color(p.text).child("灵灰庇佑"))
                        .child(icon(IconName::Info, 12.0, p.muted))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{ash_lvl} / 10")
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(action_btn("ash-dn", None, "-", can_ash, p, move |_| {
                            c_a_dn.adjust_int(ids::SPIRIT_ASH_BLESSING, -1, 0, 10);
                        }))
                        .child(action_btn("ash-up", None, "+", can_ash, p, move |_| {
                            c_a_up.adjust_int(ids::SPIRIT_ASH_BLESSING, 1, 0, 10);
                        })),
                ),
        );
    let cb_s = on_action.clone();
    let stats_card = collapsible_card(
        3,
        IconName::Crown,
        "角色与庇佑",
        in_world.then(|| format!("庇佑 {scadu_lvl}")),
        is_open("stats"),
        p,
        stats_body,
        move |cx| cb_s(TrainerAction::ToggleCollapse("stats"), cx),
    );

    // ── Right 2: 照明与附魔 ─────────────────────────────────────────────────
    let can_light = can(ids::LIGHT_MODE);
    let mut light_seg = segmented_shell(p);
    for (bid, mode, lbl) in [
        ("lt-off", 0i64, "关闭"),
        ("lt-star", 1, "星光"),
        ("lt-lantern", 2, "提灯"),
        ("lt-stone", 3, "照明石"),
    ] {
        let c = client.clone();
        let selected = t.light_mode as i64 == mode;
        light_seg = light_seg.child(seg_item(bid, lbl, selected, can_light, p, move |_| {
            c.set_int(ids::LIGHT_MODE, mode);
        }));
    }

    let can_buff = can(ids::BUFF_DURATION_MULT);
    let mut buff_seg = segmented_shell(p);
    for (bid, val, lbl) in [
        ("buff-1x", 1.0f32, "1x"),
        ("buff-2x", 2.0, "2x"),
        ("buff-5x", 5.0, "5x"),
        ("buff-perm", 0.0, "永久"),
    ] {
        let c = client.clone();
        let selected = (t.buff_duration_mult - val).abs() < 0.05;
        buff_seg = buff_seg.child(seg_item(bid, lbl, selected, can_buff, p, move |_| {
            c.set_float(ids::BUFF_DURATION_MULT, val);
        }));
    }

    let light_mods = count_light_mods(snap);
    let light_body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            list_row("row-light", p)
                .child(div().text_xs().text_color(p.text).child("随身照明"))
                .child(light_seg),
        )
        .child(toggle_row(
            ("sw-sentry", ids::SENTRY_TORCH_REVEAL, "哨兵火把显隐", None),
            is_on(ids::SENTRY_TORCH_REVEAL),
            can(ids::SENTRY_TORCH_REVEAL),
            badge_for(ids::SENTRY_TORCH_REVEAL),
            client.clone(),
            p,
            true,
        ))
        .child(
            list_row_bordered("row-buff", p, false)
                .child(div().text_xs().text_color(p.text).child("附魔时长"))
                .child(buff_seg),
        );
    let cb_l = on_action.clone();
    let light_card = collapsible_card(
        4,
        IconName::Sparkles,
        "照明与附魔",
        (light_mods > 0).then(|| format!("已调 {light_mods}")),
        is_open("light"),
        p,
        light_body,
        move |cx| cb_l(TrainerAction::ToggleCollapse("light"), cx),
    );

    // ── Right 3: 时间与移速 ─────────────────────────────────────────────────
    let cur_speed = t.player_speed;
    let can_speed = can(ids::PLAYER_SPEED);
    let mut speed_seg = segmented_shell(p);
    for (bid, spd, lbl) in [
        ("spd-05", 0.5f32, "0.5x"),
        ("spd-10", 1.0, "1x"),
        ("spd-15", 1.5, "1.5x"),
        ("spd-20", 2.0, "2x"),
        ("spd-30", 3.0, "3x"),
    ] {
        let c = client.clone();
        let selected = (cur_speed - spd).abs() < 0.05;
        speed_seg = speed_seg.child(seg_item(bid, lbl, selected, can_speed, p, move |_| {
            c.set_float(ids::PLAYER_SPEED, spd);
        }));
    }

    let c_time_plus = client.clone();
    let c_morning = client.clone();
    let c_noon = client.clone();
    let c_dusk = client.clone();
    let c_night = client.clone();

    let world_body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            list_row("row-speed", p)
                .child(div().text_xs().text_color(p.text).child("移动速度"))
                .child(speed_seg),
        )
        .child(toggle_row(
            ("sw-time-lock", ids::FREEZE_TIME, "锁定时间", None),
            is_on(ids::FREEZE_TIME),
            can(ids::FREEZE_TIME),
            badge_for(ids::FREEZE_TIME),
            client.clone(),
            p,
            true,
        ))
        .child(
            list_row("row-time", p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(p.text).child("当前时间"))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{:02}:{:02}", t.time_hour, t.time_minute)
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(action_btn("time-plus-1h", None, "+1小时", in_world, p, move |_| {
                    c_time_plus.run_action(ActionCommand::AdvanceTimeHours(1));
                })),
        )
        .child(
            list_row_bordered("row-time-jump", p, false)
                .child(div().text_xs().text_color(p.muted).child("快速跳转"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(action_btn(
                            "t-morning",
                            Some(IconName::Sunrise),
                            "清晨",
                            in_world,
                            p,
                            move |_| {
                                c_morning.run_action(ActionCommand::SetTime { hour: 6, minute: 0 });
                            },
                        ))
                        .child(action_btn(
                            "t-noon",
                            Some(IconName::Sun),
                            "正午",
                            in_world,
                            p,
                            move |_| {
                                c_noon.run_action(ActionCommand::SetTime { hour: 12, minute: 0 });
                            },
                        ))
                        .child(action_btn(
                            "t-dusk",
                            Some(IconName::Sunset),
                            "黄昏",
                            in_world,
                            p,
                            move |_| {
                                c_dusk.run_action(ActionCommand::SetTime { hour: 18, minute: 0 });
                            },
                        ))
                        .child(action_btn(
                            "t-night",
                            Some(IconName::Moon),
                            "深夜",
                            in_world,
                            p,
                            move |_| {
                                c_night.run_action(ActionCommand::SetTime { hour: 0, minute: 0 });
                            },
                        )),
                ),
        );
    let cb_w = on_action.clone();
    let world_card = collapsible_card(
        5,
        IconName::Clock,
        "时间与移速",
        in_world.then(|| format!("{cur_speed:.1}x · {:02}:{:02}", t.time_hour, t.time_minute)),
        is_open("world"),
        p,
        world_body,
        move |cx| cb_w(TrainerAction::ToggleCollapse("world"), cx),
    );

    // ── Right 4: 地图与传送 (3 slots + temporary toggles + 2-step permanent unlock) ──
    let cur_pos = t.pos;
    let cur_block = t.block_id;
    let mut travel_body = div().w_full().flex().flex_col().child(
        list_row("row-cur-pos", p)
            .child(div().text_xs().text_color(p.text).child("当前坐标"))
            .child(div().text_xs().text_color(p.text_secondary).child(
                if in_world {
                    format!("{:.1}, {:.1}, {:.1}", cur_pos[0], cur_pos[1], cur_pos[2])
                } else {
                    "—".into()
                },
            )),
    );

    for (idx, slot) in view.saved_slots.iter().enumerate() {
        let cb_save = on_action.clone();
        let c_save_toast = client.clone();
        let right = if let Some((sp, saved_block)) = *slot {
            let c_warp = client.clone();
            div()
                .flex()
                .gap_1()
                .child(action_btn(
                    ("slot-overwrite", idx),
                    Some(IconName::MapPin),
                    "覆盖",
                    in_world,
                    p,
                    move |cx| {
                        if !is_valid_pos(cur_pos) {
                            c_save_toast.show_toast("当前坐标尚未就绪");
                            return;
                        }
                        cb_save(TrainerAction::SaveSlot(idx, cur_pos, cur_block), cx);
                        c_save_toast.show_toast(format!("已覆盖坐标槽 {}", idx + 1));
                    },
                ))
                .child(action_btn(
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
            action_btn(
                ("slot-save", idx),
                Some(IconName::MapPin),
                "保存当前",
                in_world,
                p,
                move |cx| {
                    if !is_valid_pos(cur_pos) {
                        c_save_toast.show_toast("当前坐标尚未就绪");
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
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_secondary)
                    .child(format!("槽 {}", idx + 1)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if slot.is_some() { p.accent } else { p.muted })
                    .truncate()
                    .child(match slot {
                        Some((sp, _)) => format!("{:.1}, {:.1}, {:.1}", sp[0], sp[1], sp[2]),
                        None => "空槽位".into(),
                    }),
            );

        travel_body = travel_body.child(list_row(("slot-row", idx), p).child(left).child(right));
    }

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
        action_btn(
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
        action_btn(
            "perm-unlock-graces",
            Some(IconName::Flame),
            "永久解锁全赐福",
            in_world,
            p,
            move |cx| cb_g(TrainerAction::ArmConfirm(CONFIRM_GRACES), cx),
        )
        .into_any_element()
    };

    travel_body = travel_body
        .child(toggle_row(
            ("sw-fasttravel", ids::FORCE_FAST_TRAVEL, "随时快速传送", None),
            is_on(ids::FORCE_FAST_TRAVEL),
            can(ids::FORCE_FAST_TRAVEL),
            badge_for(ids::FORCE_FAST_TRAVEL),
            client.clone(),
            p,
            true,
        ))
        .child(toggle_row(
            ("sw-show-maps", ids::SHOW_ALL_MAPS, "临时解锁全地图", None),
            is_on(ids::SHOW_ALL_MAPS),
            can(ids::SHOW_ALL_MAPS),
            badge_for(ids::SHOW_ALL_MAPS),
            client.clone(),
            p,
            true,
        ))
        .child(toggle_row(
            ("sw-show-graces", ids::SHOW_ALL_GRACES, "临时解锁全赐福", None),
            is_on(ids::SHOW_ALL_GRACES),
            can(ids::SHOW_ALL_GRACES),
            badge_for(ids::SHOW_ALL_GRACES),
            client.clone(),
            p,
            true,
        ))
        .child(
            list_row_bordered("row-perm-unlock", p, false)
                .child(div().text_xs().text_color(p.muted).child("永久解锁"))
                .child(div().flex().flex_wrap().gap_1().child(maps_btn).child(graces_btn)),
        );

    let travel_on = is_on(ids::FORCE_FAST_TRAVEL) as usize
        + is_on(ids::SHOW_ALL_MAPS) as usize
        + is_on(ids::SHOW_ALL_GRACES) as usize;
    let cb_t = on_action;
    let travel_card = collapsible_card(
        6,
        IconName::Compass,
        "地图与传送",
        (travel_on > 0).then(|| format!("已开 {travel_on}")),
        is_open("travel"),
        p,
        travel_body,
        move |cx| cb_t(TrainerAction::ToggleCollapse("travel"), cx),
    );

    // ── Independent Full-Page 2-Column Layout (no cross-column stretching) ──
    let has_left = show_core || show_adv || show_pickup;
    let has_right = show_stats || show_light || show_world || show_travel;
    let content_row: AnyElement = if !has_left && !has_right {
        div()
            .w_full()
            .py_12()
            .flex()
            .justify_center()
            .text_xs()
            .text_color(p.muted)
            .child("没有匹配的功能")
            .into_any_element()
    } else if two_col_cards && has_left && has_right {
        let mut left_col = div()
            .w(relative(0.5))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(10.0));
        if show_core {
            left_col = left_col.child(core_card);
        }
        if show_adv {
            left_col = left_col.child(adv_card);
        }
        if show_pickup {
            left_col = left_col.child(pickup_card);
        }

        let mut right_col = div()
            .w(relative(0.5))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(10.0));
        if show_stats {
            right_col = right_col.child(stats_card);
        }
        if show_light {
            right_col = right_col.child(light_card);
        }
        if show_world {
            right_col = right_col.child(world_card);
        }
        if show_travel {
            right_col = right_col.child(travel_card);
        }

        div()
            .w_full()
            .flex()
            .gap(px(10.0))
            .items_start()
            .child(left_col)
            .child(right_col)
            .into_any_element()
    } else {
        let mut stack = div().w_full().flex().flex_col().gap(px(10.0));
        if show_core {
            stack = stack.child(core_card);
        }
        if show_stats {
            stack = stack.child(stats_card);
        }
        if show_adv {
            stack = stack.child(adv_card);
        }
        if show_pickup {
            stack = stack.child(pickup_card);
        }
        if show_light {
            stack = stack.child(light_card);
        }
        if show_world {
            stack = stack.child(world_card);
        }
        if show_travel {
            stack = stack.child(travel_card);
        }
        stack.into_any_element()
    };

    div().flex().flex_col().flex_1().overflow_hidden().child(
        div().flex_1().overflow_y_scrollbar().child(
            div()
                .w_full()
                .px(px(pad))
                .py_3()
                .child(div().w_full().max_w(px(1160.0)).mx_auto().child(content_row)),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::{CARD_KEYS, FeatureRegistry, card_matches_query};

    #[test]
    fn seven_card_search_matches_registry_and_avoids_empty_card() {
        let reg = FeatureRegistry::new();
        assert_eq!(CARD_KEYS.len(), 7);
        assert!(card_matches_query("core", "god", &reg));
        assert!(card_matches_query("core", "潜行", &reg));
        assert!(card_matches_query("advanced", "弹反", &reg));
        assert!(card_matches_query("pickup", "shiqu", &reg));
        assert!(card_matches_query("pickup", "矿洞锻造石", &reg));
        assert!(card_matches_query("stats", "大卢恩", &reg));
        assert!(card_matches_query("stats", "scadu", &reg));
        assert!(card_matches_query("light", "light", &reg));
        assert!(card_matches_query("light", "油脂", &reg));
        assert!(card_matches_query("world", "time", &reg));
        assert!(card_matches_query("travel", "战斗中", &reg));
        assert!(!card_matches_query("core", "nonexistent_xyz", &reg));
    }
}
