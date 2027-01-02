use crate::shell::type_scale;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_core::view_model::{
    self, EmptyReason, PAGE_SIZE, ViewInputs, ViewItem, ViewKind, ViewState,
};
use gracevault_model::{AppState, category_label, format_timestamp};

use crate::shell::{Palette, empty_state, icon};

use super::{ActionCb, SaveAction};

// Match the vault's (created_at DESC, id DESC) order across pages and filters.
fn backup_numbers(
    active: &[gracevault_core::view_model::ViewSnapshot],
) -> std::collections::HashMap<i64, usize> {
    let mut keys: Vec<_> = active
        .iter()
        .filter(|r| !r.deleted && r.category != "pre_restore")
        .map(|r| (r.created_at, r.id))
        .collect();
    keys.sort_unstable();
    keys.into_iter()
        .enumerate()
        .map(|(idx, (_, id))| (id, idx + 1))
        .collect()
}

// Reuse the core's query matcher on bounded chunks, without re-sorting the
// full history once per page. Only visible rows become GPUI elements.
fn filtered_items(inputs: &ViewInputs, view: &ViewState) -> Vec<ViewItem> {
    if view.kind == ViewKind::Recycle {
        return view_model::render(inputs, view).items;
    }
    let mut filter = view.clone();
    filter.page = 0;
    filter.selected_id = None;
    let mut items = Vec::new();
    for chunk in inputs.active.chunks(PAGE_SIZE) {
        let part = ViewInputs::from_active(chunk.to_vec());
        items.extend(view_model::render(&part, &filter).items);
    }
    items.sort_unstable_by_key(|i| std::cmp::Reverse((i.snapshot.created_at, i.id())));
    items
}
#[derive(Default)]
pub struct SaveList {
    revision: Option<(u64, u64)>,
    items: Rc<Vec<ViewItem>>,
    numbers: Rc<std::collections::HashMap<i64, usize>>,
    scroll: UniformListScrollHandle,
    selected: Option<i64>,
}
impl SaveList {
    pub fn select(&self, model: &mut gracevault_model::AppModel, id: i64) {
        if model.select(id) {
            return;
        }
        if let (Some(from), Some(to)) = (
            model.state.output.selected_filtered_index,
            self.items.iter().position(|item| item.id() == id),
        ) {
            model.select_adjacent(to as isize - from as isize);
        }
    }
}
pub(super) fn render(
    state: &AppState,
    cache: &mut SaveList,
    generation: u64,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let out = &state.output;
    let selected_id = state.selected_id();
    let revision = (generation, state.revision);
    if cache.revision != Some(revision) {
        cache.items = Rc::new(filtered_items(&state.view_inputs, &state.view));
        cache.numbers = Rc::new(backup_numbers(&state.view_inputs.active));
        cache.revision = Some(revision);
    }
    if selected_id != cache.selected {
        if let Some(i) = out.selected_filtered_index {
            cache.scroll.scroll_to_item(i, ScrollStrategy::Top);
        }
        cache.selected = selected_id;
    }
    let items = cache.items.clone();
    let numbers = cache.numbers.clone();
    let count = items.len();
    let total = if out.kind == ViewKind::Recycle {
        state.view_inputs.deleted.len() + usize::from(state.view_inputs.restore_point.is_some())
    } else {
        numbers.len()
    };
    let rows = if items.is_empty() {
        let (title, hint) = match out.empty_reason() {
            Some(EmptyReason::NoData) => (
                "暂无存档备份",
                "点击右上角「立即备份」留档，或在设置中开启后台自动备份。",
            ),
            Some(EmptyReason::EmptyStarred) => {
                ("暂无收藏快照", "在列表中点击星标即可收藏关键节点。")
            }
            Some(EmptyReason::EmptyRecycle) => ("回收站为空", "删除的快照会先保留在这里 30 天。"),
            Some(EmptyReason::NoFilterMatches) => {
                ("当前筛选下没有快照", "切换类型筛选可查看其他记录。")
            }
            Some(EmptyReason::NoSearchResults) => {
                ("未找到匹配快照", "试试缩短或清空顶部搜索关键词。")
            }
            None => ("暂无内容", ""),
        };
        div().flex_1().child(
            empty_state(
                IconName::Archive,
                title,
                (!hint.is_empty()).then_some(hint),
                p,
            ),
        )
            .into_any_element()
    } else {
        let list = uniform_list("vault-history", count, move |range, _, _| {
            range
                .map(|idx| {
                    let item = &items[idx];
                    let snap = &item.snapshot;
                    let is_selected = selected_id == Some(snap.id);
                    let is_rp = item.is_restore_point();

                    let id = snap.id;
                    let cb_sel = Rc::clone(&cb);
                    let cb_star = Rc::clone(&cb);
                    let can_star = !item.is_deleted() && !is_rp;

                    let is_guard = super::is_trainer_guard(&snap.category, &snap.title);
                    let badge_text = if is_rp {
                        "还原前"
                    } else if is_guard {
                        "修改前"
                    } else {
                        match snap.category.as_str() {
                            "manual" => "手动",
                            "auto" => "定时",
                            "launch" => "进游戏",
                            "exit" => "退游戏",
                            "pre_restore" => "还原点",
                            _ => category_label(&snap.category),
                        }
                    };
                    let mut meta_parts = Vec::new();
                    if let Some(n) = numbers.get(&id) {
                        meta_parts.push(format!("#{n}"));
                    }
                    let ts = format_timestamp(snap.created_at);
                    if let Some(name) = snap.char_name.as_deref().filter(|s| !s.trim().is_empty()) {
                        let mut who = name.to_string();
                        if let Some(lv) = snap.char_level {
                            who.push_str(&format!(" Lv.{lv}"));
                        }
                        meta_parts.push(who);
                    } else if let Some(lv) = snap.char_level {
                        meta_parts.push(format!("Lv.{lv}"));
                    }

                    let meta_line = meta_parts.join(" · ");

                    div()
                        .id(("save-row", idx))
                        .w_full()
                        .px(px(12.0))
                        .h(px(56.0))
                        .border_b_1()
                        .border_color(p.border_subtle)
                        .when(idx == 0, |d| d.rounded_tl(px(7.0)).rounded_tr(px(7.0)))
                        .bg(if is_selected {
                            p.accent_soft
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(move |s| {
                            s.bg(if is_selected {
                                p.active_cell_hover
                            } else {
                                p.surface_hover
                            })
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_click(move |_, _, cx| cb_sel(SaveAction::SelectSnapshot(id), cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div().flex().items_center().gap(px(6.0)).child(
                                        div()
                                            .min_w_0()
                                            .text_size(px(type_scale::BODY))
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(p.text)
                                            .truncate()
                                            .child(item.display_title.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(p.raised)
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .text_size(px(type_scale::META))
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(p.text_secondary)
                                            .child(badge_text.to_string()),
                                    ),
                                )
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(meta_line),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(type_scale::BODY))
                                .text_color(p.text_secondary)
                                .whitespace_nowrap()
                                .child(ts),
                        )
                        .when(can_star, |d| {
                            let starred = snap.starred;
                            d.child(
                                div()
                                    .id(("save-row-star", idx))
                                    .flex_shrink_0()
                                    .p(px(4.0))
                                    .rounded_sm()
                                    .hover(|s| s.bg(p.surface_active))
                                    .tooltip(move |w, cx| {
                                        crate::shell::simple_tooltip(
                                            if starred {
                                                "取消收藏"
                                            } else {
                                                "收藏快照"
                                            },
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        cb_star(SaveAction::ToggleStar(id), cx);
                                    })
                                    .child(icon(
                                        if starred {
                                            IconName::StarFill
                                        } else {
                                            IconName::Star
                                        },
                                        13.0,
                                        if starred { p.amber } else { p.muted },
                                    )),
                            )
                        })
                })
                .collect()
        })
        .track_scroll(&cache.scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(Scrollbar::vertical(&cache.scroll))
            .into_any_element()
    };

    let footer = div()
        .flex_shrink_0()
        .h(px(36.0))
        .px(px(14.0))
        .rounded_bl(px(7.0))
        .rounded_br(px(7.0))
        .border_t_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(type_scale::CONTROL))
        .text_color(p.muted)
        .child(if out.kind == ViewKind::Recycle {
            let protected = cache
                .items
                .iter()
                .filter(|item| item.is_restore_point())
                .count();
            if protected > 0 {
                format!(
                    "已删除 {} 条 · 另有 {protected} 个受保护的还原点",
                    count - protected
                )
            } else {
                format!("已删除 {count} 条")
            }
        } else if count != total || !out.query.trim().is_empty() {
            format!("找到 {count} 条，共 {total} 条备份")
        } else {
            format!("共 {total} 条备份")
        })
        .when(out.kind != ViewKind::Recycle, |d| {
            d.child("回收站保留 30 天")
        });

    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .rounded_lg()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .child(rows)
        .child(footer)
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_joins_pages_and_keeps_query_order() {
        use gracevault_core::view_model::{ViewInputs, ViewSnapshot, ViewState};
        let inputs = ViewInputs::from_active(
            (1..=14)
                .map(|id| ViewSnapshot {
                    id,
                    created_at: id,
                    title: if id % 2 == 0 {
                        "挑战".into()
                    } else {
                        "探索".into()
                    },
                    ..Default::default()
                })
                .collect(),
        );
        let mut view = ViewState::default();
        assert_eq!(super::filtered_items(&inputs, &view).len(), 14);
        view.query = "挑战".into();
        assert_eq!(
            super::filtered_items(&inputs, &view)
                .iter()
                .map(|i| i.id())
                .collect::<Vec<_>>(),
            vec![14, 12, 10, 8, 6, 4, 2]
        );
    }
    use super::backup_numbers;
    #[test]
    fn numbers_follow_active_history_not_visible_rows() {
        use gracevault_core::view_model::ViewSnapshot;
        let row = |id, created_at| ViewSnapshot {
            id,
            created_at,
            ..Default::default()
        };
        let mut records = vec![row(8, 30), row(4, 20), row(3, 20), row(9, 5), row(6, 25)];
        records[3].category = "pre_restore".into();
        records[4].deleted = true;
        let numbers = backup_numbers(&records);
        assert_eq!(numbers.len(), 3);
        assert_eq!((numbers[&8], numbers[&4], numbers[&3]), (3, 2, 1));
        records[1].deleted = true;
        assert_eq!(backup_numbers(&records)[&8], 2);
        records[1].deleted = false;
        assert_eq!(backup_numbers(&records)[&8], 3);
    }
}
