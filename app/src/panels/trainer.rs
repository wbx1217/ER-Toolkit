use std::collections::HashSet;
use std::time::Instant;

use er_protocol::{ActionCommand, FeatureId, ids};
use er_trainer_core::FeatureRegistry;
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::hotkeys::HotkeyMode;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{
    Palette, action_btn, action_btn_warning, icon, kbd_badge, seg_item, segmented_shell,
    warp_to_saved_slot,
};

pub const CARD_KEYS: [&str; 5] = ["combat", "effects", "stats", "world", "travel"];

const COMBAT_IDS: [FeatureId; 11] = [
    ids::GOD_MODE,
    ids::INF_HP,
    ids::INF_FP,
    ids::INF_STAMINA,
    ids::INF_GOODS,
    ids::INF_ARROWS,
    ids::ONE_HIT_KILL,
    ids::HORSE_NO_DEAD,
    ids::IMMUNE_STATUS,
    ids::DISABLE_ENEMY_AI,
    ids::NO_RUNE_LOSS,
];
const DMG_OUT_KW: &str = "伤害倍率 增伤 shanghai damage beilv";
const DMG_IN_KW: &str = "受伤倍率 减伤 承伤 shoushang defense beilv";

pub const CONFIRM_MAPS: u8 = 1;
pub const CONFIRM_GRACES: u8 = 2;

pub enum TrainerAction {
    SaveSlot(usize, [f32; 3], i32),
    ToggleCollapse(&'static str),
    ArmConfirm(u8),
    ClearConfirm,
}

pub struct TrainerViewState {
    pub saved_slots: [Option<([f32; 3], i32)>; 3],
    pub collapsed: HashSet<String>,
    pub pre_search_collapsed: Option<HashSet<String>>,
    pub confirm_unlock: Option<(u8, Instant)>,
    pub hotkey_mode: HotkeyMode,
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
            registry: FeatureRegistry::new(),
        }
    }
}

pub fn card_matches_query(card_key: &str, query: &str, registry: &FeatureRegistry) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    match card_key {
        "combat" => {
            DMG_OUT_KW.contains(&q)
                || DMG_IN_KW.contains(&q)
                || COMBAT_IDS.iter().any(|&fid| {
                    registry.get(fid).is_some_and(|s| {
                        s.title.to_lowercase().contains(&q)
                            || s.keywords.to_lowercase().contains(&q)
                    })
                })
        }
        "stats" => "角色 数值 卢恩 等级 幽影树 灵灰 庇佑 dlc luen youyingshu linghui".contains(&q),
        "world" => {
            "时间 移速 移动速度 奔跑 跑图 锁定时间 白天 夜晚 清晨 正午 黄昏 深夜 shijian yisu sudu"
                .contains(&q)
        }
        "travel" => {
            "传送 坐标 位置 保存 书签 槽 覆盖 地图 赐福 解锁 全地图 全赐福 ditu cifu map grace chuansong zuobiao"
                .contains(&q)
        }
        "effects" => {
            "特效 星光 提灯 照明石 辉光石 哨兵火把 显隐 隐身 黑刀 照明 附魔 附魔时长 永久 buff xingguang tideng zhaomingshi shaobing fumo"
                .contains(&q)
        }
        _ => true,
    }
}

fn mini_vital(
    label: &'static str,
    current: i32,
    max: i32,
    color: Hsla,
    p: Palette,
) -> impl IntoElement {
    let ratio = if max > 0 {
        (current as f32 / max as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    div()
        .flex_1()
        .min_w(px(90.0))
        .flex()
        .items_center()
        .gap_2()
        .child(div().text_xs().text_color(p.text_secondary).child(label))
        .child(
            div()
                .flex_1()
                .h(px(5.0))
                .rounded_full()
                .bg(p.track)
                .overflow_hidden()
                .child(div().h_full().w(relative(ratio)).rounded_full().bg(color)),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .child(if max > 0 {
                    format!("{current}")
                } else {
                    "—".into()
                }),
        )
}

#[derive(Clone, Copy)]
pub struct CellEdges {
    pub half: bool,
    pub right: bool,
    pub bottom: bool,
}

fn list_row(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    list_row_bordered(id, p, true)
}

fn list_row_bordered(id: impl Into<ElementId>, p: Palette, bottom: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .px_3()
        .py(px(6.0))
        .border_color(p.border_subtle)
        .when(bottom, |d| d.border_b_1())
        .hover(|s| s.bg(p.surface_hover))
}

/// Whole-cell clickable toggle: inner `Switch` has no competing `on_change`.
pub fn whole_cell_toggle(
    spec: (&'static str, FeatureId, &'static str, Option<&'static str>),
    checked: bool,
    enabled: bool,
    client: TrainerClient,
    p: Palette,
    edges: CellEdges,
) -> impl IntoElement {
    let (id_str, feature_id, label, hotkey) = spec;
    let mut left = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .min_w_0()
        .child(
            div()
                .text_xs()
                .text_color(if enabled { p.text } else { p.muted })
                .truncate()
                .child(label),
        );
    if let Some(hk) = hotkey {
        left = left.child(kbd_badge(hk, p));
    }

    let mut cell = div()
        .id(("tog-cell", feature_id.0 as usize))
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py(px(6.0))
        .border_color(p.border_subtle)
        .child(left)
        .child(
            Switch::new(id_str)
                .with_size(Size::Small)
                .tab_stop(false)
                .checked(checked)
                .disabled(!enabled)
                .color(p.green),
        );

    cell = if edges.half {
        cell.w(relative(0.5))
    } else {
        cell.w_full()
    };
    if edges.right {
        cell = cell.border_r_1();
    }
    if edges.bottom {
        cell = cell.border_b_1();
    }
    if enabled {
        cell = cell
            .cursor_pointer()
            .hover(|s| s.bg(p.surface_hover))
            .active(|s| s.bg(p.surface_active))
            .on_click(move |_, _, cx| {
                client.set_bool(feature_id, !checked);
                cx.refresh_windows();
            });
    }
    cell
}

fn toggle_row(
    spec: (&'static str, FeatureId, &'static str, Option<&'static str>),
    checked: bool,
    enabled: bool,
    client: TrainerClient,
    p: Palette,
) -> impl IntoElement {
    whole_cell_toggle(
        spec,
        checked,
        enabled,
        client,
        p,
        CellEdges {
            half: false,
            right: false,
            bottom: true,
        },
    )
}

fn collapsible_card(
    meta: (&'static str, IconName, &'static str),
    badge: Option<String>,
    open: bool,
    p: Palette,
    body: impl IntoElement,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let (card_key, ic, title) = meta;
    let mut header_left = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(icon(ic, 13.0, p.text_secondary))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_secondary)
                .child(title),
        );
    if let Some(b) = badge {
        header_left = header_left.child(
            div()
                .h(px(18.0))
                .px(px(6.0))
                .rounded_sm()
                .bg(if open { p.track } else { p.accent_soft })
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if open { p.text_secondary } else { p.accent })
                .child(b),
        );
    }

    let header = div()
        .id(("card-hdr", card_key.as_ptr() as usize))
        .w_full()
        .h(px(34.0))
        .rounded_tl(px(7.0))
        .rounded_tr(px(7.0))
        .when(!open, |d| d.rounded_bl(px(7.0)).rounded_br(px(7.0)))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .bg(p.bg)
        .border_b_1()
        .border_color(if open {
            p.border
        } else {
            rgba(0x00000000).into()
        })
        .cursor_pointer()
        .hover(|s| s.bg(p.surface_hover))
        .active(|s| s.bg(p.surface_active))
        .on_click(move |_, _, cx| on_toggle(cx))
        .child(header_left)
        .child(icon(
            if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            },
            13.0,
            p.muted,
        ));

    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .child(
            Collapsible::new()
                .w_full()
                .motion_id(("card-motion", card_key.as_ptr() as usize))
                .open(open)
                .child(header)
                .content(div().w_full().flex().flex_col().child(body)),
        )
}

pub fn render(
    snap: &ClientSnapshot,
    view: &TrainerViewState,
    client: &TrainerClient,
    query: &str,
    main_w: f32,
    p: Palette,
    on_action: impl Fn(TrainerAction, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let t = &snap.telemetry;
    let in_world = snap.connected && t.in_world;
    let is_on = |id: FeatureId| in_world && t.active_toggles.contains(&id);
    let q_trim = query.trim().to_lowercase();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let effective_w = content_w.min(1160.0);
    let two_col_cards = effective_w >= 760.0;
    let card_w = if two_col_cards {
        (effective_w - 12.0) * 0.5
    } else {
        effective_w
    };
    let two_col_switches = card_w >= 340.0;
    let is_open = |key: &str| !view.collapsed.contains(key);

    let show_combat = card_matches_query("combat", query, &view.registry);
    let show_stats = card_matches_query("stats", query, &view.registry);
    let show_world = card_matches_query("world", query, &view.registry);
    let show_travel = card_matches_query("travel", query, &view.registry);
    let show_effects = card_matches_query("effects", query, &view.registry);

    let hk = view.hotkey_mode;
    let combat_items: Vec<(&'static str, FeatureId, &'static str, Option<&'static str>)> = vec![
        ("sw-god", ids::GOD_MODE, "无敌模式", hk.badge(0)),
        ("sw-hp", ids::INF_HP, "无限生命", hk.badge(1)),
        ("sw-fp", ids::INF_FP, "无限专注", hk.badge(2)),
        ("sw-sp", ids::INF_STAMINA, "无限精力", hk.badge(3)),
        ("sw-goods", ids::INF_GOODS, "无限消耗品", None),
        ("sw-arrows", ids::INF_ARROWS, "无限箭矢", None),
        ("sw-ohk", ids::ONE_HIT_KILL, "一击必杀", hk.badge(4)),
        ("sw-horse", ids::HORSE_NO_DEAD, "灵马无敌", None),
        ("sw-immune", ids::IMMUNE_STATUS, "免疫异常状态", hk.badge(5)),
        ("sw-noai", ids::DISABLE_ENEMY_AI, "禁用敌人 AI", hk.badge(6)),
        ("sw-norune", ids::NO_RUNE_LOSS, "死亡不掉卢恩", None),
    ];

    let combat_on_count = combat_items.iter().filter(|it| is_on(it.1)).count()
        + usize::from(in_world && (t.damage_out_mult - 1.0).abs() >= 0.05)
        + usize::from(in_world && (t.damage_in_mult - 1.0).abs() >= 0.05);
    let filtered_combat: Vec<_> = combat_items
        .into_iter()
        .filter(|(_, fid, label, _)| {
            q_trim.is_empty()
                || label.to_lowercase().contains(&q_trim)
                || view.registry.get(*fid).is_some_and(|s| {
                    s.title.to_lowercase().contains(&q_trim)
                        || s.keywords.to_lowercase().contains(&q_trim)
                })
        })
        .collect();

    let mut combat_body = div().w_full().flex().flex_col();
    if two_col_switches {
        let total_pairs = filtered_combat.len().div_ceil(2);
        for (row_idx, pair) in filtered_combat.chunks(2).enumerate() {
            let mut grid_row = div().w_full().flex();
            let has_second = pair.len() == 2;
            let bottom = row_idx + 1 < total_pairs || q_trim.is_empty();
            grid_row = grid_row.child(whole_cell_toggle(
                pair[0],
                is_on(pair[0].1),
                in_world,
                client.clone(),
                p,
                CellEdges {
                    half: true,
                    right: true,
                    bottom,
                },
            ));
            if has_second {
                grid_row = grid_row.child(whole_cell_toggle(
                    pair[1],
                    is_on(pair[1].1),
                    in_world,
                    client.clone(),
                    p,
                    CellEdges {
                        half: true,
                        right: false,
                        bottom,
                    },
                ));
            } else {
                grid_row = grid_row.child(
                    div()
                        .w(relative(0.5))
                        .min_w_0()
                        .border_color(p.border_subtle)
                        .when(bottom, |d| d.border_b_1()),
                );
            }
            combat_body = combat_body.child(grid_row);
        }
    } else {
        let total = filtered_combat.len();
        for (idx, item) in filtered_combat.into_iter().enumerate() {
            let bottom = idx + 1 < total || q_trim.is_empty();
            combat_body = combat_body.child(whole_cell_toggle(
                item,
                is_on(item.1),
                in_world,
                client.clone(),
                p,
                CellEdges {
                    half: false,
                    right: false,
                    bottom,
                },
            ));
        }
    }

    let show_dmg_out = q_trim.is_empty() || DMG_OUT_KW.contains(&q_trim);
    let show_dmg_in = q_trim.is_empty() || DMG_IN_KW.contains(&q_trim);
    if show_dmg_out {
        let mut seg = segmented_shell(p);
        for (bid, mult, lbl) in [
            ("dmg-out-1", 1.0f32, "1x"),
            ("dmg-out-2", 2.0, "2x"),
            ("dmg-out-5", 5.0, "5x"),
            ("dmg-out-10", 10.0, "10x"),
        ] {
            let c = client.clone();
            let selected = (t.damage_out_mult - mult).abs() < 0.05;
            seg = seg.child(seg_item(bid, lbl, selected, in_world, p, move |_| {
                c.set_float(ids::OUTGOING_DAMAGE_MULT, mult);
            }));
        }
        combat_body = combat_body.child(
            list_row_bordered("row-dmg-out", p, show_dmg_in)
                .child(div().text_xs().text_color(p.text).child("伤害倍率"))
                .child(seg),
        );
    }
    if show_dmg_in {
        let mut seg = segmented_shell(p);
        for (bid, mult, lbl) in [
            ("dmg-in-1", 1.0f32, "1x"),
            ("dmg-in-05", 0.5, "0.5x"),
            ("dmg-in-02", 0.2, "0.2x"),
            ("dmg-in-0", 0.0, "0x"),
        ] {
            let c = client.clone();
            let selected = (t.damage_in_mult - mult).abs() < 0.05;
            seg = seg.child(seg_item(bid, lbl, selected, in_world, p, move |_| {
                c.set_float(ids::INCOMING_DAMAGE_MULT, mult);
            }));
        }
        combat_body = combat_body.child(
            list_row_bordered("row-dmg-in", p, false)
                .child(div().text_xs().text_color(p.text).child("受伤倍率"))
                .child(seg),
        );
    }

    let combat_badge = (combat_on_count > 0).then(|| format!("已开 {combat_on_count}"));
    let cb_c = on_action.clone();
    let combat_card = collapsible_card(
        ("combat", IconName::Shield, "战斗与生存"),
        combat_badge,
        is_open("combat"),
        p,
        combat_body,
        move |cx| cb_c(TrainerAction::ToggleCollapse("combat"), cx),
    );

    // Effects card (official `照明石`)
    let mut light_seg = segmented_shell(p);
    for (bid, mode, lbl) in [
        ("lt-off", 0i64, "关闭"),
        ("lt-star", 1, "星光"),
        ("lt-lantern", 2, "提灯"),
        ("lt-stone", 3, "照明石"),
    ] {
        let c = client.clone();
        let selected = t.light_mode as i64 == mode;
        light_seg = light_seg.child(seg_item(bid, lbl, selected, in_world, p, move |_| {
            c.set_int(ids::LIGHT_MODE, mode);
        }));
    }

    let mut buff_seg = segmented_shell(p);
    for (bid, val, lbl) in [
        ("buff-1x", 1.0f32, "1x"),
        ("buff-2x", 2.0, "2x"),
        ("buff-5x", 5.0, "5x"),
        ("buff-perm", 0.0, "永久"),
    ] {
        let c = client.clone();
        let selected = (t.buff_duration_mult - val).abs() < 0.05;
        buff_seg = buff_seg.child(seg_item(bid, lbl, selected, in_world, p, move |_| {
            c.set_float(ids::BUFF_DURATION_MULT, val);
        }));
    }

    let effects_changed = (t.light_mode != 0) as usize
        + is_on(ids::SENTRY_TORCH_REVEAL) as usize
        + ((t.buff_duration_mult - 1.0).abs() >= 0.05) as usize;
    let effects_body = div()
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
            in_world,
            client.clone(),
            p,
        ))
        .child(
            list_row_bordered("row-buff", p, false)
                .child(div().text_xs().text_color(p.text).child("附魔时长"))
                .child(buff_seg),
        );
    let cb_e = on_action.clone();
    let effects_card = collapsible_card(
        ("effects", IconName::Sparkles, "特效与附魔"),
        (effects_changed > 0 && in_world).then(|| format!("已调 {effects_changed}")),
        is_open("effects"),
        p,
        effects_body,
        move |cx| cb_e(TrainerAction::ToggleCollapse("effects"), cx),
    );

    // Stats card (numeric steppers: 0/4 icons for strict All-or-None parity)
    let c_r10 = client.clone();
    let c_r100 = client.clone();
    let c_s_dn = client.clone();
    let c_s_up = client.clone();
    let c_a_dn = client.clone();
    let c_a_up = client.clone();
    let runes_cur = t.runes as i64;
    let scadu_cur = t.scadutree_blessing as i64;
    let ash_cur = t.spirit_ash_blessing as i64;

    let stats_body = div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            list_row("row-runes", p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(p.text).child("卢恩"))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{}", t.runes)
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(action_btn("rune-100k", None, "+10万", in_world, p, move |_| {
                            c_r10.set_int(ids::RUNES, (runes_cur + 100_000).min(999_999_999));
                        }))
                        .child(action_btn("rune-1m", None, "+100万", in_world, p, move |_| {
                            c_r100.set_int(ids::RUNES, (runes_cur + 1_000_000).min(999_999_999));
                        })),
                ),
        )
        .child(
            list_row("row-scadu", p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(p.text).child("幽影树庇佑"))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{} / 20", t.scadutree_blessing)
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(action_btn("scadu-dn", None, "-", in_world, p, move |_| {
                            c_s_dn.set_int(ids::SCADUTREE_BLESSING, (scadu_cur - 1).max(0));
                        }))
                        .child(action_btn("scadu-up", None, "+", in_world, p, move |_| {
                            c_s_up.set_int(ids::SCADUTREE_BLESSING, (scadu_cur + 1).min(20));
                        })),
                ),
        )
        .child(
            list_row_bordered("row-ash", p, false)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(p.text).child("灵灰庇佑"))
                        .child(div().text_xs().text_color(p.text_secondary).child(
                            if in_world {
                                format!("{} / 10", t.spirit_ash_blessing)
                            } else {
                                "—".into()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(action_btn("ash-dn", None, "-", in_world, p, move |_| {
                            c_a_dn.set_int(ids::SPIRIT_ASH_BLESSING, (ash_cur - 1).max(0));
                        }))
                        .child(action_btn("ash-up", None, "+", in_world, p, move |_| {
                            c_a_up.set_int(ids::SPIRIT_ASH_BLESSING, (ash_cur + 1).min(10));
                        })),
                ),
        );
    let cb_s = on_action.clone();
    let stats_card = collapsible_card(
        ("stats", IconName::Crown, "角色与庇佑"),
        in_world.then(|| format!("庇佑 {}", t.scadutree_blessing)),
        is_open("stats"),
        p,
        stats_body,
        move |cx| cb_s(TrainerAction::ToggleCollapse("stats"), cx),
    );

    // World card (all 4 time jumps have Sunrise/Sun/Sunset/Moon icons)
    let cur_speed = t.player_speed;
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
        speed_seg = speed_seg.child(seg_item(bid, lbl, selected, in_world, p, move |_| {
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
            in_world,
            client.clone(),
            p,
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
        ("world", IconName::Clock, "时间与移速"),
        in_world.then(|| format!("{cur_speed:.1}x · {:02}:{:02}", t.time_hour, t.time_minute)),
        is_open("world"),
        p,
        world_body,
        move |cx| cb_w(TrainerAction::ToggleCollapse("world"), cx),
    );

    // Travel card: frictionless 3-slot 1-click bookmarks + 2-step permanent unlock confirm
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
                        warp_to_saved_slot(&c_warp, (sp, saved_block), cur_block, idx);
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
                c_maps.run_action(ActionCommand::UnlockMap { region_id: 0 });
                c_maps.show_toast("已永久解锁全地图");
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
                c_graces.run_action(ActionCommand::UnlockGrace {
                    grace_id: 0,
                    permanent: true,
                });
                c_graces.show_toast("已永久解锁全赐福");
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

    if two_col_switches {
        travel_body = travel_body.child(
            div()
                .flex()
                .w_full()
                .child(whole_cell_toggle(
                    ("sw-fasttravel", ids::FORCE_FAST_TRAVEL, "随时传送", None),
                    is_on(ids::FORCE_FAST_TRAVEL),
                    in_world,
                    client.clone(),
                    p,
                    CellEdges {
                        half: true,
                        right: true,
                        bottom: true,
                    },
                ))
                .child(whole_cell_toggle(
                    ("sw-show-maps", ids::SHOW_ALL_MAPS, "临时全地图", None),
                    is_on(ids::SHOW_ALL_MAPS),
                    in_world,
                    client.clone(),
                    p,
                    CellEdges {
                        half: true,
                        right: false,
                        bottom: true,
                    },
                )),
        );
    } else {
        travel_body = travel_body
            .child(toggle_row(
                ("sw-fasttravel", ids::FORCE_FAST_TRAVEL, "随时传送", None),
                is_on(ids::FORCE_FAST_TRAVEL),
                in_world,
                client.clone(),
                p,
            ))
            .child(toggle_row(
                ("sw-show-maps", ids::SHOW_ALL_MAPS, "临时全地图", None),
                is_on(ids::SHOW_ALL_MAPS),
                in_world,
                client.clone(),
                p,
            ));
    }
    travel_body = travel_body
        .child(toggle_row(
            ("sw-show-graces", ids::SHOW_ALL_GRACES, "临时解锁全赐福", None),
            is_on(ids::SHOW_ALL_GRACES),
            in_world,
            client.clone(),
            p,
        ))
        .child(
            list_row_bordered("row-perm-unlock", p, false)
                .child(div().text_xs().text_color(p.muted).child("永久解锁"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(maps_btn)
                        .child(graces_btn),
                ),
        );

    let travel_on = is_on(ids::FORCE_FAST_TRAVEL) as usize
        + is_on(ids::SHOW_ALL_MAPS) as usize
        + is_on(ids::SHOW_ALL_GRACES) as usize;
    let cb_t = on_action;
    let travel_card = collapsible_card(
        ("travel", IconName::Compass, "地图与传送"),
        (travel_on > 0).then(|| format!("已开 {travel_on}")),
        is_open("travel"),
        p,
        travel_body,
        move |cx| cb_t(TrainerAction::ToggleCollapse("travel"), cx),
    );

    // Slim single-row vitals strip (auto-collapses to waiting bar when not in world)
    let vitals_inner = if in_world {
        div()
            .w_full()
            .max_w(px(1160.0))
            .mx_auto()
            .px_3()
            .min_h(px(38.0))
            .py(px(7.0))
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.0))
            .gap_y(px(6.0))
            .child(mini_vital("生命", t.hp, t.max_hp, p.hp, p))
            .child(mini_vital("专注", t.fp, t.max_fp, p.fp, p))
            .child(mini_vital("精力", t.stamina, t.max_stamina, p.sp, p))
            .when(content_w >= 680.0, |d| {
                d.child(div().w(px(1.0)).h(px(16.0)).bg(p.border))
            })
            .child(
                div()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(format!(
                        "Lv {} · 庇佑 {} · 卢恩 {}",
                        t.level, t.scadutree_blessing, t.runes
                    )),
            )
    } else {
        div()
            .w_full()
            .max_w(px(1160.0))
            .mx_auto()
            .px_3()
            .min_h(px(30.0))
            .py(px(5.0))
            .rounded_lg()
            .bg(p.sidebar)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(6.0)).rounded_full().bg(p.amber))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_xs()
                            .text_color(p.muted)
                            .child("等待进入游戏 · 进入世界后自动展开状态条"),
                    ),
            )
            .when(content_w >= 480.0, |d| {
                d.child(
                    div()
                        .whitespace_nowrap()
                        .text_xs()
                        .text_color(p.muted)
                        .child("离线保护就绪"),
                )
            })
    };
    let vitals_strip = div().w_full().px(px(pad)).pt_3().child(vitals_inner);

    let has_left = show_combat || show_effects;
    let has_right = show_stats || show_world || show_travel;
    let content_row: AnyElement = if two_col_cards && has_left && has_right {
        let mut left_col = div()
            .w(relative(0.5))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(10.0));
        if show_combat {
            left_col = left_col.child(combat_card);
        }
        if show_effects {
            left_col = left_col.child(effects_card);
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
        if show_world {
            right_col = right_col.child(world_card);
        }
        if show_travel {
            right_col = right_col.child(travel_card);
        }

        div()
            .w_full()
            .flex()
            .gap_3()
            .items_start()
            .child(left_col)
            .child(right_col)
            .into_any_element()
    } else {
        let mut stack = div().w_full().flex().flex_col().gap(px(10.0));
        if show_combat {
            stack = stack.child(combat_card);
        }
        if show_stats {
            stack = stack.child(stats_card);
        }
        if show_world {
            stack = stack.child(world_card);
        }
        if show_travel {
            stack = stack.child(travel_card);
        }
        if show_effects {
            stack = stack.child(effects_card);
        }
        stack.into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .overflow_hidden()
        .child(vitals_strip)
        .child(
            div().flex_1().overflow_y_scrollbar().child(
                div().w_full().px(px(pad)).py_3().child(
                    div()
                        .w_full()
                        .max_w(px(1160.0))
                        .mx_auto()
                        .child(content_row),
                ),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::{FeatureRegistry, card_matches_query};

    #[test]
    fn combat_search_matches_registry_and_avoids_empty_card() {
        let reg = FeatureRegistry::new();
        assert!(card_matches_query("combat", "god", &reg));
        assert!(card_matches_query("combat", "秒杀", &reg));
        assert!(card_matches_query("combat", "damage", &reg));
        assert!(card_matches_query("combat", "圣杯瓶", &reg));
        // Unmatched broad labels must not expand an empty combat card.
        assert!(!card_matches_query("combat", "战斗", &reg));
        assert!(!card_matches_query("combat", "nonexistent_xyz", &reg));
    }
}
