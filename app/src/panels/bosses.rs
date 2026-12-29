use std::collections::HashSet;

use er_protocol::{ActionCommand, BlockWarpTarget, ids};
use er_trainer_core::{BossCatalog, BossRegion, BossStatusFilter, is_night_hour};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{Palette, action_btn, icon, seg_item, segmented_shell, tab_pill};

#[derive(Debug, Clone)]
pub struct PendingNightBoss {
    pub name: String,
    pub reset_flags: Vec<(u32, bool)>,
    pub warp_target: BlockWarpTarget,
}

pub struct BossViewState {
    pub region: Option<BossRegion>,
    pub region_open: bool,
    pub status: BossStatusFilter,
    pub favorites: HashSet<u32>,
    pub catalog: BossCatalog,
    pub cached_indices: Vec<usize>,
    pub defeated_count: usize,
}

impl Default for BossViewState {
    fn default() -> Self {
        Self {
            region: None,
            region_open: true,
            status: BossStatusFilter::All,
            favorites: HashSet::new(),
            catalog: BossCatalog::new(),
            cached_indices: Vec::new(),
            defeated_count: 0,
        }
    }
}

impl BossViewState {
    pub fn rebuild_cache(&mut self, query: &str, defeated_flags: &HashSet<u32>) {
        let q = query.trim().to_lowercase();
        let all = self.catalog.all();
        self.defeated_count = all
            .iter()
            .filter(|b| defeated_flags.contains(&b.defeat_flag))
            .count();
        let mut indices: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, b)| self.region.is_none_or(|r| b.region == r))
            .filter(|(_, b)| match self.status {
                BossStatusFilter::All => true,
                BossStatusFilter::Defeated => defeated_flags.contains(&b.defeat_flag),
                BossStatusFilter::Alive => !defeated_flags.contains(&b.defeat_flag),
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
    }
}

pub enum BossFilterUpdate {
    Status(BossStatusFilter),
    Region(Option<BossRegion>),
    ToggleRegionStrip,
    ToggleFavorite(u32),
    RequestNightRespawn(PendingNightBoss),
}

const MAX_VISIBLE_ROWS: usize = 120;
const MIN_NAME_W: f32 = 150.0;

pub fn render(
    snap: &ClientSnapshot,
    view: &BossViewState,
    client: &TrainerClient,
    main_w: f32,
    p: Palette,
    on_update: impl Fn(BossFilterUpdate, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let in_world = snap.connected && snap.telemetry.in_world;
    let all_bosses = view.catalog.all();
    let total_filtered = view.cached_indices.len();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let compact_action = content_w < 560.0;
    let wide = content_w >= 640.0;
    let region_w = if wide { 132.0 } else { 102.0 };
    let status_w = if wide { 78.0 } else { 66.0 };
    let action_col_w = if compact_action { 88.0 } else { 126.0 };
    let action_label = if compact_action {
        "复活传送"
    } else {
        "复活并前往雾门"
    };
    let min_table_w = MIN_NAME_W + region_w + status_w + action_col_w + 72.0;

    let mut status_seg = segmented_shell(p);
    for (id, lbl, st) in [
        ("bs-all", "全部", BossStatusFilter::All),
        ("bs-dead", "已击杀", BossStatusFilter::Defeated),
        ("bs-alive", "存活", BossStatusFilter::Alive),
    ] {
        let cb = on_update.clone();
        status_seg = status_seg.child(seg_item(id, lbl, view.status == st, true, p, move |cx| {
            cb(BossFilterUpdate::Status(st), cx);
        }));
    }

    let region_label = match view.region {
        Some(r) => format!("区域：{}", r.label()),
        None => "区域：全部".to_string(),
    };
    let active_region = view.region.is_some();
    let cb_reg_toggle = on_update.clone();
    let c_refresh = client.clone();

    let top_bar = div()
        .w_full()
        .px(px(pad))
        .pt_3()
        .pb_2()
        .flex()
        .flex_col()
        .gap_2()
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
                        .gap(px(5.0))
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded_md()
                        .border_1()
                        .border_color(if active_region {
                            p.accent
                        } else {
                            p.border_strong
                        })
                        .bg(if active_region {
                            p.accent_soft
                        } else {
                            p.surface
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if active_region {
                            p.accent
                        } else {
                            p.text_secondary
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_hover))
                        .active(|s| s.bg(p.surface_active))
                        .on_click(move |_, _, cx| {
                            cb_reg_toggle(BossFilterUpdate::ToggleRegionStrip, cx)
                        })
                        .child(icon(
                            IconName::Compass,
                            12.0,
                            if active_region {
                                p.accent
                            } else {
                                p.text_secondary
                            },
                        ))
                        .child(region_label)
                        .child(icon(IconName::ChevronDown, 12.0, p.muted)),
                )
                .child(div().flex_1())
                .child(action_btn(
                    "boss-refresh",
                    Some(IconName::RefreshCw),
                    "刷新状态",
                    in_world,
                    p,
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
                    let mut region_row = div().w_full().flex().gap(px(3.0)).flex_wrap();
                    {
                        let cb = on_update.clone();
                        region_row = region_row.child(tab_pill(
                            "br-all",
                            "全部区域",
                            view.region.is_none(),
                            p,
                            move |cx| cb(BossFilterUpdate::Region(None), cx),
                        ));
                    }
                    for (idx, reg) in BossRegion::ALL.into_iter().enumerate() {
                        let cb = on_update.clone();
                        region_row = region_row.child(tab_pill(
                            ("br-reg", idx),
                            reg.label(),
                            view.region == Some(reg),
                            p,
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
        .justify_center()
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
                .text_xs()
                .font_weight(FontWeight::NORMAL)
                .text_color(p.text_secondary)
                .child(format!("{total_filtered}")),
        );
    if in_world && content_w >= 540.0 {
        name_header = name_header.child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .px(px(6.0))
                .py(px(0.5))
                .rounded_sm()
                .bg(p.accent_soft)
                .text_xs()
                .font_weight(FontWeight::NORMAL)
                .text_color(p.accent)
                .child(format!("已击杀 {} / {}", view.defeated_count, all_bosses.len())),
        );
    }

    let thead = div()
        .flex_shrink_0()
        .w_full()
        .min_w(px(min_table_w))
        .h(px(34.0))
        .rounded_tl(px(7.0))
        .rounded_tr(px(7.0))
        .pl_3()
        .pr(px(28.0))
        .bg(p.bg)
        .border_b_1()
        .border_color(p.border)
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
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
        rows = rows.child(
            div()
                .py_10()
                .flex()
                .justify_center()
                .text_xs()
                .text_color(p.muted)
                .child("没有匹配的 Boss"),
        );
    } else {
        let visible_count = total_filtered.min(MAX_VISIBLE_ROWS);
        for (row_idx, &idx) in view.cached_indices.iter().take(MAX_VISIBLE_ROWS).enumerate() {
            let boss = &all_bosses[idx];
            let boss_id = boss.id;
            let fav = view.favorites.contains(&boss_id);
            let defeated = snap.defeated_flags.contains(&boss.defeat_flag);
            let dot_color = if !in_world {
                p.muted
            } else if defeated {
                p.amber
            } else {
                p.green
            };
            let state_text = if !in_world {
                "—"
            } else if defeated {
                "已击杀"
            } else {
                "存活"
            };
            let flags = boss.reset_flags.clone();
            let warp_target = boss.fog_gate_warp;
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
                    .py(px(6.5))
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
                            .child(
                                div()
                                    .id(("boss-fav", boss_id as usize))
                                    .flex_shrink_0()
                                    .p(px(2.0))
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_active))
                                    .on_click(move |_, _, cx| {
                                        cb_fav(BossFilterUpdate::ToggleFavorite(boss_id), cx)
                                    })
                                    .child(icon(
                                        if fav {
                                            IconName::StarFill
                                        } else {
                                            IconName::Star
                                        },
                                        13.0,
                                        if fav { p.amber } else { p.muted },
                                    )),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .truncate()
                                    .child(boss.name.clone()),
                            )
                            .when(night_only, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .child(icon(IconName::Moon, 11.0, p.muted)),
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
                                    .text_xs()
                                    .whitespace_nowrap()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded_sm()
                                    .bg(p.track)
                                    .border_1()
                                    .border_color(p.border)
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
                                    .text_xs()
                                    .whitespace_nowrap()
                                    .text_color(dot_color)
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
                            .child(action_btn(
                                ("respawn", boss_id as usize),
                                Some(IconName::Swords),
                                action_label,
                                in_world,
                                p,
                                move |cx| {
                                    if night_only && !is_night_hour(cur_hour) {
                                        if time_locked {
                                            cb_night(
                                                BossFilterUpdate::RequestNightRespawn(
                                                    PendingNightBoss {
                                                        name: boss_name.clone(),
                                                        reset_flags: flags.clone(),
                                                        warp_target,
                                                    },
                                                ),
                                                cx,
                                            );
                                            return;
                                        }
                                        c_respawn.run_action(ActionCommand::SetTime {
                                            hour: 22,
                                            minute: 0,
                                        });
                                        c_respawn.run_action(ActionCommand::ResetEventFlags {
                                            flags: flags.clone(),
                                            reload_world: true,
                                            warp_target: Some(warp_target),
                                        });
                                        c_respawn.show_toast(format!(
                                            "已调至夜晚并复活前往 {boss_name} 雾门"
                                        ));
                                        return;
                                    }
                                    c_respawn.run_action(ActionCommand::ResetEventFlags {
                                        flags: flags.clone(),
                                        reload_world: true,
                                        warp_target: Some(warp_target),
                                    });
                                    c_respawn.show_toast(format!("已复活并前往 {boss_name} 雾门"));
                                },
                            )),
                    ),
            );
        }
    }

    let mut table_card = div()
        .flex_1()
        .min_h_0()
        .mx(px(pad))
        .mb_3()
        .rounded_lg()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .id("boss-table-inner")
                .overflow_x_scroll()
                .child(thead)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w(px(min_table_w))
                        .overflow_y_scrollbar()
                        .child(rows),
                ),
        );

    if total_filtered > MAX_VISIBLE_ROWS {
        table_card = table_card.child(
            div()
                .flex_shrink_0()
                .w_full()
                .rounded_bl(px(7.0))
                .rounded_br(px(7.0))
                .px_3()
                .py(px(6.0))
                .bg(p.bg)
                .border_t_1()
                .border_color(p.border)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_xs()
                .text_color(p.muted)
                .child(
                    div()
                        .whitespace_nowrap()
                        .child(format!("已显示前 {MAX_VISIBLE_ROWS} 项（共 {total_filtered} 项）")),
                )
                .when(content_w >= 460.0, |d| {
                    d.child(div().whitespace_nowrap().child("输入关键词缩小范围"))
                }),
        );
    }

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
