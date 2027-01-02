use crate::shell::type_scale;
use std::collections::HashSet;
use std::sync::Arc;

use er_protocol::ids;
use er_trainer_core::{BossRegion, BossStatusFilter, is_night_hour};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::catalog::SharedCatalogs;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{
    Palette, action_btn_focus, empty_state, fav_star_btn, icon, row_action_btn, seg_tab_focus,
    segmented_shell, simple_tooltip, table_card_shell, two_line_tooltip,
};

#[derive(Debug, Clone)]
pub struct PendingNightBoss {
    pub name: String,
    pub session: u64,
    pub boss: u32,
    pub rematch: bool,
}

pub struct BossViewState {
    pub region: Option<BossRegion>,
    pub region_open: bool,
    pub status: BossStatusFilter,
    pub favorites: HashSet<u32>,
    pub catalogs: Arc<SharedCatalogs>,
    pub cache_ready: bool,
    pub cached_indices: Vec<usize>,
    pub defeated_count: usize,
}

impl BossViewState {
    pub fn new(catalogs: Arc<SharedCatalogs>, favorites: HashSet<u32>) -> Self {
        Self {
            region: None,
            region_open: true,
            status: BossStatusFilter::All,
            favorites,
            catalogs,
            cache_ready: false,
            cached_indices: Vec::new(),
            defeated_count: 0,
        }
    }

    pub fn rebuild_cache(&mut self, query: &str, defeated_flags: &Option<HashSet<u32>>) {
        let q = query.trim().to_lowercase();
        let all = self.catalogs.bosses().all();
        self.defeated_count = all
            .iter()
            .filter(|b| {
                defeated_flags
                    .as_ref()
                    .is_some_and(|set| set.contains(&b.defeat_flag))
            })
            .count();
        let mut indices: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, b)| self.region.is_none_or(|r| b.region == r))
            .filter(|(_, b)| match self.status {
                BossStatusFilter::All => true,
                BossStatusFilter::Defeated => defeated_flags
                    .as_ref()
                    .is_some_and(|set| set.contains(&b.defeat_flag)),
                BossStatusFilter::Alive => defeated_flags
                    .as_ref()
                    .is_some_and(|set| !set.contains(&b.defeat_flag)),
            })
            .filter(|(_, b)| {
                q.is_empty()
                    || b.name.to_lowercase().contains(&q)
                    || b.region.label().to_lowercase().contains(&q)
                    || b.keywords.to_lowercase().contains(&q)
            })
            .map(|(idx, _)| idx)
            .collect();

        let favs = &self.favorites;
        indices.sort_by_key(|&idx| !favs.contains(&all[idx].id));
        self.cached_indices = indices;
        self.cache_ready = true;
    }
}

pub enum BossFilterUpdate {
    Status(BossStatusFilter),
    Region(Option<BossRegion>),
    ToggleRegionStrip,
    ToggleFavorite(u32),
    RequestNightRespawn(PendingNightBoss),
}

const MIN_NAME_W: f32 = 150.0;

pub struct BossFocus {
    pub status: [FocusHandle; 3],
    pub region: [FocusHandle; 8],
    pub region_toggle: FocusHandle,
    pub refresh: FocusHandle,
}

impl BossFocus {
    pub fn new(cx: &mut App) -> Self {
        Self {
            status: std::array::from_fn(|_| cx.focus_handle()),
            region: std::array::from_fn(|_| cx.focus_handle()),
            region_toggle: cx.focus_handle(),
            refresh: cx.focus_handle(),
        }
    }
}

pub fn render(
    snap: &ClientSnapshot,
    view: &BossViewState,
    client: &TrainerClient,
    focus: &BossFocus,
    main_w: f32,
    p: Palette,
    on_update: impl Fn(BossFilterUpdate, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let in_world = snap.connected && snap.telemetry.in_world;
    let all_bosses = view.catalogs.bosses().all();
    let total_filtered = view.cached_indices.len();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let compact_action = content_w < 560.0;
    let wide = content_w >= 640.0;
    let region_w = if wide { 132.0 } else { 102.0 };
    let status_w = if wide { 78.0 } else { 66.0 };
    let action_col_w = if compact_action { 88.0 } else { 126.0 };
    let known = in_world && snap.telemetry.session_id != 0 && snap.defeated_flags.is_some();
    let min_table_w = MIN_NAME_W + region_w + status_w + action_col_w + 72.0;

    let mut status_seg = segmented_shell(p).flex_wrap().h(px(34.0)).items_center();
    for (idx, (id, lbl, st)) in [
        ("bs-all", "全部", BossStatusFilter::All),
        ("bs-dead", "已击杀", BossStatusFilter::Defeated),
        ("bs-alive", "存活", BossStatusFilter::Alive),
    ]
    .into_iter()
    .enumerate()
    {
        let cb = on_update.clone();
        status_seg = status_seg.child(seg_tab_focus(
            id,
            lbl,
            view.status == st,
            true,
            p,
            &focus.status[idx],
            move |cx| {
                cb(BossFilterUpdate::Status(st), cx);
            },
        ));
    }

    let region_label = match view.region {
        Some(r) => format!("区域：{}", r.label()),
        None => "区域：全部".to_string(),
    };
    let active_region = view.region.is_some();
    let cb_reg_toggle = on_update.clone();
    let reg_toggle_click = focus.region_toggle.clone();
    let c_refresh = client.clone();

    let top_bar = div()
        .w_full()
        .px(px(pad))
        .pt(px(14.0))
        .pb(px(10.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .w_full()
                .flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(status_seg)
                .child(
                    div()
                        .id("btn-boss-region-toggle")
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(34.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(if active_region {
                            p.accent_border
                        } else {
                            p.border_strong
                        })
                        .bg(if active_region {
                            p.accent_soft
                        } else {
                            p.surface
                        })
                        .text_size(px(type_scale::CONTROL))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if active_region {
                            p.accent_ink
                        } else {
                            p.text
                        })
                        .hover(|s| s.bg(if active_region { p.active_cell_hover } else { p.surface_hover }))
                        .active(|s| s.bg(if active_region { p.accent_soft } else { p.track }))
                        .track_focus(&focus.region_toggle)
                        .focus_visible(|s| s.border_color(p.accent_ink))
                        .on_click(move |_, window, cx| {
                            window.focus(&reg_toggle_click, cx);
                            cb_reg_toggle(BossFilterUpdate::ToggleRegionStrip, cx)
                        })
                        .child(icon(
                            IconName::Compass,
                            14.0,
                            if active_region {
                                p.accent_ink
                            } else {
                                p.text_secondary
                            },
                        ))
                        .child(region_label)
                        .child(icon(IconName::ChevronDown, 13.0, p.muted)),
                )
                .child(div().flex_1())
                .when(snap.boss_busy, |d| {
                    d.child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.accent_ink)
                            .child("正在准备挑战"),
                    )
                })
                .child(action_btn_focus(
                    "boss-refresh",
                    Some(IconName::RefreshCw),
                    "刷新状态",
                    in_world && !snap.boss_busy,
                    p,
                    &focus.refresh,
                    move |_| {
                        c_refresh.refresh_bosses();
                    },
                )),
        )
        .child(
            Collapsible::new()
                .w_full()
                .motion_id("boss-regions")
                .open(view.region_open)
                .content({
                    let mut region_row = segmented_shell(p).w_full().flex_wrap().mt(px(2.0));
                    {
                        let cb = on_update.clone();
                        region_row = region_row.child(seg_tab_focus(
                            "br-all",
                            "全部区域",
                            view.region.is_none(),
                            true,
                            p,
                            &focus.region[0],
                            move |cx| cb(BossFilterUpdate::Region(None), cx),
                        ));
                    }
                    for (idx, reg) in BossRegion::ALL.into_iter().enumerate() {
                        let cb = on_update.clone();
                        region_row = region_row.child(seg_tab_focus(
                            ("br-reg", idx),
                            reg.label(),
                            view.region == Some(reg),
                            true,
                            p,
                            &focus.region[idx + 1],
                            move |cx| cb(BossFilterUpdate::Region(Some(reg)), cx),
                        ));
                    }
                    region_row
                }),
        );

    let mut name_header = div()
        .flex_1()
        .min_w(px(MIN_NAME_W))
        .flex()
        .items_center()
        .gap_2()
        .child(div().whitespace_nowrap().child("Boss 名称"))
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .px(px(6.0))
                .py(px(0.5))
                .rounded_sm()
                .bg(p.track)
                .text_size(px(type_scale::META))
                .font_weight(FontWeight::NORMAL)
                .text_color(p.text_secondary)
                .child(format!("{total_filtered}")),
        );
    if known && content_w >= 540.0 {
        name_header = name_header.child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .px(px(6.0))
                .py(px(0.5))
                                .rounded_sm()
                                .bg(p.accent_soft)
                                .text_size(px(type_scale::META))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(p.accent_ink)
                .child(format!(
                    "已击杀 {} / {}",
                    view.defeated_count,
                    all_bosses.len()
                )),
        );
    }

    let thead = div()
        .flex_shrink_0()
        .w_full()
        .min_w(px(min_table_w))
        .h(px(40.0))
        .rounded_tl(px(7.0))
        .rounded_tr(px(7.0))
        .pl_3()
        .pr(px(28.0))
        .bg(p.surface)
        .border_b_1()
        .border_color(p.border)
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(type_scale::META))
        .font_weight(FontWeight::NORMAL)
        .text_color(p.muted)
        .child(name_header)
        .child(
            div()
                .w(px(region_w))
                .min_w(px(region_w))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child("区域"),
        )
        .child(
            div()
                .w(px(status_w))
                .min_w(px(status_w))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child("状态"),
        )
        .child(
            div()
                .w(px(action_col_w))
                .min_w(px(action_col_w))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child("操作"),
        );

    let mut rows = div()
        .w_full()
        .min_w(px(min_table_w))
        .pr(px(16.0))
        .flex()
        .flex_col();
    if view.cached_indices.is_empty() {
        rows = rows.child(if !known {
            empty_state(
                IconName::CircleAlert,
                "暂时无法确认 Boss 状态",
                Some("连接游戏并刷新后再试。"),
                p,
            )
        } else {
            empty_state(
                IconName::Search,
                "没有匹配的 Boss",
                Some("试试切换区域或清空搜索关键词。"),
                p,
            )
        });
    } else {
        let visible_count = total_filtered;
        for (row_idx, &idx) in view.cached_indices.iter().enumerate() {
            let boss = &all_bosses[idx];
            let boss_id = boss.id;
            let fav = view.favorites.contains(&boss_id);
            let defeated = snap
                .defeated_flags
                .as_ref()
                .is_some_and(|f| f.contains(&boss.defeat_flag));
            let session = snap.telemetry.session_id;
            let flag = boss.defeat_flag;
            let restriction = boss.guard.and_then(|guard| {
                let flags = snap.defeated_flags.as_ref()?;
                (defeated && !guard.allows(|id| Some(flags.contains(&id)))).then_some(guard.hint)
            });
            let rematch = restriction.is_none()
                && snap
                    .defeated_flags
                    .as_ref()
                    .is_some_and(|flags| er_trainer_core::bosses::can_rematch(flag, flags));
            let warning = boss.practice_hint.filter(|_| known && rematch);
            let action_label = if !known {
                "未确认"
            } else if rematch {
                "重战"
            } else if restriction.is_some() {
                "仅传送"
            } else {
                "传送"
            };
            let dot_color = if !known {
                p.muted
            } else if defeated {
                p.amber
            } else {
                p.green
            };
            let state_text = if !known {
                "未知"
            } else if defeated {
                "已击杀"
            } else {
                "存活"
            };
            let boss_name = boss.name.clone();
            let night_only = boss.night_only;
            let cur_hour = snap.telemetry.time_hour;
            let time_locked = snap.telemetry.active_toggles.contains(&ids::FREEZE_TIME);
            let c_respawn = client.clone();
            let cb_fav = on_update.clone();
            let cb_night = on_update.clone();

            let has_bottom = row_idx + 1 < visible_count;
            rows = rows.child(
                div()
                    .id(("boss-row", boss_id as usize))
                    .w_full()
                    .pl_3()
                    .pr_3()
                    .min_h(px(42.0))
                    .py(px(4.0))
                    .border_color(p.border_subtle)
                    .when(has_bottom, |d| d.border_b_1())
                    .flex()
                    .items_center()
                    .gap_2()
                    .hover(|s| s.bg(p.surface_hover))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(MIN_NAME_W))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(fav_star_btn(
                                ("boss-fav", boss_id as usize),
                                fav,
                                p,
                                move |cx| cb_fav(BossFilterUpdate::ToggleFavorite(boss_id), cx),
                            ))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .truncate()
                                    .child(boss.name.clone()),
                            )
                            .when(night_only, |d| {
                                d.child(
                                    div()
                                        .id(("boss-night", boss_id as usize))
                                        .flex_shrink_0()
                                        .size(px(18.0))
                                        .rounded_sm()
                                        .bg(p.night_badge_soft)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .tooltip(|w, cx| {
                                            simple_tooltip("仅夜晚出现 · 传送时自动调至夜晚", w, cx)
                                        })
                                        .child(icon(IconName::Moon, 11.0, p.night_badge)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w(px(region_w))
                            .min_w(px(region_w))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_size(px(type_scale::META))
                                    .whitespace_nowrap()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded_sm()
                                    .bg(p.track)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_color(p.text_secondary)
                                    .truncate()
                                    .child(boss.region.label()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(status_w))
                            .min_w(px(status_w))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .child(div().size(px(6.0)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .text_size(px(type_scale::META))
                                    .whitespace_nowrap()
                                    .text_color(p.text_secondary)
                                    .child(state_text),
                            ),
                    )
                    .child(
                        div()
                            .w(px(action_col_w))
                            .min_w(px(action_col_w))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .id(("challenge-help", boss_id as usize))
                            .tooltip(move |w, cx| {
                                if let Some(hint) = warning {
                                    return two_line_tooltip(
                                        "重战可能改变剧情进度".into(),
                                        hint.into(),
                                        w,
                                        cx,
                                    );
                                }
                                simple_tooltip(
                                    restriction.unwrap_or(if rematch {
                                        "重置本场战斗并传送至雾门前（仅获得卢恩）"
                                    } else {
                                        "传送至雾门前，不重置战斗"
                                    }),
                                    w,
                                    cx,
                                )
                            })
                            .child(
                                row_action_btn(
                                    ("respawn", boss_id as usize),
                                    Some(IconName::Swords),
                                    action_label,
                                    known && !snap.boss_busy,
                                    p,
                                    move |_, cx| {
                                        if night_only && !is_night_hour(cur_hour) && time_locked {
                                            cb_night(
                                                BossFilterUpdate::RequestNightRespawn(
                                                    PendingNightBoss {
                                                        name: boss_name.clone(),
                                                        session,
                                                        boss: flag,
                                                        rematch,
                                                    },
                                                ),
                                                cx,
                                            );
                                            return;
                                        }
                                        c_respawn.challenge(session, flag, rematch, false);
                                    },
                                )
                                .children(
                                    warning.map(|_| icon(IconName::CircleAlert, 12.0, p.amber)),
                                ),
                            ),
                    ),
            );
        }
    }

    let table_card = table_card_shell(
        "boss-table-inner",
        pad,
        min_table_w,
        content_w,
        None,
        thead,
        rows,
        p,
    );

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .max_w(px(1160.0))
                .mx_auto()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(top_bar)
                .child(table_card),
        )
}
