use crate::shell::type_scale;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use er_protocol::ActionCommand;
use er_trainer_core::items::INFUSIONS;
use er_trainer_core::{ItemCategory, WeaponType};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::catalog::SharedCatalogs;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{
    MAX_VISIBLE_ROWS, Palette, empty_state, fav_star_btn, icon, row_action_btn, seg_item_focus,
    seg_tab_focus, segmented_shell, table_card_shell,
};

pub struct ItemFocusHandles<'a> {
    pub category: &'a [FocusHandle; 12],
    pub weapon_type: &'a FocusHandle,
    pub weapon_clear: &'a FocusHandle,
    pub weapon_chips: &'a [FocusHandle],
    pub upgrade: &'a [FocusHandle; 3],
    pub infusion_trigger: &'a FocusHandle,
    pub infusion: &'a [FocusHandle; 13],
    pub quantity: &'a [FocusHandle; 3],
}

pub struct ItemViewState {
    pub category: Option<ItemCategory>,
    pub weapon_type: Option<WeaponType>,
    pub weapon_menu_open: bool,
    pub infusion_open: bool,
    pub quantity: u32,
    pub upgrade: u8,
    pub infusion: u8,
    pub favorites: HashSet<u32>,
    pub catalogs: Arc<SharedCatalogs>,
    pub localized_names: HashMap<u32, String>,
    pub cache_ready: bool,
    pub cached_indices: Vec<usize>,
}

impl ItemViewState {
    pub fn new(
        catalogs: Arc<SharedCatalogs>,
        favorites: HashSet<u32>,
        localized_names: HashMap<u32, String>,
    ) -> Self {
        Self {
            category: None,
            weapon_type: None,
            weapon_menu_open: false,
            infusion_open: false,
            quantity: 10,
            upgrade: 0,
            infusion: 0,
            favorites,
            catalogs,
            localized_names,
            cache_ready: false,
            cached_indices: Vec::new(),
        }
    }

    pub fn display_name<'a>(&'a self, id: u32, fallback: &'a str) -> &'a str {
        self.localized_names
            .get(&id)
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .unwrap_or(fallback)
    }

    pub fn rebuild_cache(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        let wt_filter = if self.category == Some(ItemCategory::Weapon) {
            self.weapon_type
        } else {
            None
        };
        let all = self.catalogs.items().all();
        let mut indices: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, i)| self.category.is_none_or(|c| i.category == c))
            .filter(|(_, i)| wt_filter.is_none_or(|wt| i.weapon_type() == Some(wt)))
            .filter(|(_, i)| {
                i.matches_query(&q)
                    || self.localized_names.get(&i.id)
                        .is_some_and(|name| name.to_lowercase().contains(&q))
            })
            .map(|(idx, _)| idx)
            .collect();

        let favs = &self.favorites;
        indices.sort_by_key(|&idx| {
            let item = &all[idx];
            let exact = !q.is_empty() && (self.display_name(item.id, &item.name).eq_ignore_ascii_case(&q)
                || item.name.eq_ignore_ascii_case(&q));
            (!exact, !favs.contains(&item.id))
        });
        self.cached_indices = indices;
        self.cache_ready = true;
    }
}

const MIN_NAME_W: f32 = 140.0;

pub enum ItemFilterUpdate {
    Category(Option<ItemCategory>),
    WeaponType(Option<WeaponType>),
    ToggleWeaponMenu,
    ToggleInfusion,
    Quantity(u32),
    Upgrade(u8),
    Infusion(u8),
    ToggleFavorite(u32),
}

fn is_stackable_category(cat: ItemCategory) -> bool {
    matches!(
        cat,
        ItemCategory::Upgrade
            | ItemCategory::Consumable
            | ItemCategory::Material
            | ItemCategory::KeyBook
    )
}

fn toolbar_divider(p: Palette) -> Div {
    div().w(px(1.0)).h(px(16.0)).bg(p.border)
}

pub fn render(
    snap: &ClientSnapshot,
    view: &ItemViewState,
    client: &TrainerClient,
    focus: &ItemFocusHandles<'_>,
    main_w: f32,
    p: Palette,
    on_update: impl Fn(ItemFilterUpdate, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let in_world = snap.connected && snap.telemetry.in_world;
    let all_items = view.catalogs.items().all();
    let total_filtered = view.cached_indices.len();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let wide = content_w >= 620.0;
    let cat_w = if wide { 112.0 } else { 90.0 };
    let spec_w = if wide { 96.0 } else { 78.0 };
    let action_w = if wide { 84.0 } else { 76.0 };
    let min_table_w = MIN_NAME_W + cat_w + spec_w + action_w + 72.0;

    // Tier 1: Category filter rail (segmented tabs in a shared toolbar)
    let cat_row_base = div()
        .w_full()
        .px(px(pad))
        .pt(px(14.0))
        .pb(px(10.0))
        .gap_2();
    let mut cat_seg = segmented_shell(p).flex_wrap().items_center();
    {
        let cb = on_update.clone();
        cat_seg = cat_seg.child(seg_tab_focus(
            "it-cat-all",
            "全部",
            view.category.is_none(),
            true,
            p,
            &focus.category[0],
            move |cx| cb(ItemFilterUpdate::Category(None), cx),
        ));
    }
    for (idx, cat) in ItemCategory::ALL.into_iter().enumerate() {
        let cb = on_update.clone();
        cat_seg = cat_seg.child(seg_tab_focus(
            ("it-cat", idx),
            cat.label(),
            view.category == Some(cat),
            true,
            p,
            &focus.category[idx + 1],
            move |cx| cb(ItemFilterUpdate::Category(Some(cat)), cx),
        ));
    }
    let cat_count =
        div()
            .text_size(px(type_scale::CONTROL))
            .text_color(p.muted)
            .whitespace_nowrap()
            .child(format!("共 {total_filtered} 件"));
    let cat_row = if wide {
        cat_row_base
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .child(cat_seg)
            .child(cat_count)
    } else {
        cat_row_base
            .flex()
            .flex_col()
            .items_start()
            .child(cat_seg)
            .child(cat_count)
    };

    let is_weapon = view.category == Some(ItemCategory::Weapon);
    let is_all = view.category.is_none();
    let is_stack = view.category.is_some_and(is_stackable_category);

    // Tier 2: Contextual toolbar (hidden when selected category has no parameters)
    let toolbar_block: Option<AnyElement> = if is_weapon {
        let cb_menu = on_update.clone();
        let wt_label = match view.weapon_type {
            Some(wt) => format!("种类：{}", wt.label()),
            None => "种类：全部".to_string(),
        };
        let active_wt = view.weapon_type.is_some();

        let mut upg_seg = segmented_shell(p);
        for (idx, (upg, lbl)) in [(0u8, "+0"), (10, "+10"), (25, "+25")]
            .into_iter()
            .enumerate()
        {
            let cb = on_update.clone();
            upg_seg = upg_seg.child(seg_item_focus(
                ("it-upg", idx),
                lbl,
                view.upgrade == upg,
                true,
                p,
                &focus.upgrade[idx],
                move |cx| cb(ItemFilterUpdate::Upgrade(upg), cx),
            ));
        }

        let cb_inf = on_update.clone();
        let wt_focus_click = focus.weapon_type.clone();
        let inf_focus_click = focus.infusion_trigger.clone();
        let bar = div()
            .w_full()
            .px_3()
            .py(px(5.0))
            .min_h(px(44.0))
            .rounded(px(8.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(10.0))
            .flex_wrap()
            .child(
                div()
                    .id("btn-weapon-types")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if active_wt { p.accent_border } else { p.border_strong })
                    .bg(if active_wt { p.accent_soft } else { p.surface })
                    .text_size(px(type_scale::CONTROL))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(if active_wt { p.accent_ink } else { p.text })
                    .track_focus(focus.weapon_type)
                    .focus_visible(|s| s.border_color(p.accent_ink))
                    .hover(|s| s.bg(if active_wt { p.active_cell_hover } else { p.surface_hover }))
                    .active(|s| s.bg(if active_wt { p.accent_soft } else { p.track }))
                    .on_click(move |_, window, cx| {
                        window.focus(&wt_focus_click, cx);
                        cb_menu(ItemFilterUpdate::ToggleWeaponMenu, cx);
                    })
                    .child(icon(
                        IconName::ListFilter,
                        14.0,
                        if active_wt {
                            p.accent_ink
                        } else {
                            p.text_secondary
                        },
                    ))
                    .child(wt_label)
                    .child(icon(IconName::ChevronDown, 13.0, p.muted)),
            )
            .child(toolbar_divider(p))
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("强化"),
                    )
                    .child(upg_seg),
            )
            .child(toolbar_divider(p))
            .child({
                let active_inf = view.infusion != 0;
                div()
                    .id("btn-infusion-drawer")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if active_inf {
                        p.accent_border
                    } else {
                        p.border_strong
                    })
                    .bg(if active_inf {
                        p.accent_soft
                    } else {
                        p.surface
                    })
                    .text_size(px(type_scale::CONTROL))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(if active_inf {
                        p.accent_ink
                    } else {
                        p.text_secondary
                    })
                    .track_focus(focus.infusion_trigger)
                    .focus_visible(|s| s.border_color(p.accent_ink))
                    .hover(move |s| {
                        s.bg(if active_inf {
                            p.active_cell_hover
                        } else {
                            p.surface_hover
                        })
                    })
                    .active(move |s| {
                        s.bg(if active_inf {
                            p.accent_soft
                        } else {
                            p.track
                        })
                    })
                    .on_click(move |_, window, cx| {
                        window.focus(&inf_focus_click, cx);
                        cb_inf(ItemFilterUpdate::ToggleInfusion, cx);
                    })
                    .child(icon(
                        IconName::SlidersHorizontal,
                        14.0,
                        if active_inf {
                            p.accent_ink
                        } else {
                            p.text_secondary
                        },
                    ))
                    .child(format!(
                        "质变：{}",
                        INFUSIONS
                            .get(view.infusion as usize)
                            .copied()
                            .unwrap_or(INFUSIONS[0])
                            .1
                    ))
                    .child(icon(IconName::ChevronDown, 13.0, p.muted))
            });

        let mut wt_panel = div()
            .w_full()
            .mt_2()
            .p_3()
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap_2();
        {
            let cb_clr = on_update.clone();
            let clr_focus_click = focus.weapon_type.clone();
            wt_panel = wt_panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb_1()
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text)
                            .child("官方简中武器种类（42 类）"),
                    )
                    .child(
                        div()
                            .id("wt-clear")
                            .whitespace_nowrap()
                            .text_size(px(type_scale::META))
                            .text_color(p.accent_ink)
                            .hover(|s| s.bg(p.accent_soft))
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgba(0x00000000))
                            .track_focus(focus.weapon_clear)
                            .focus_visible(|s| s.border_color(p.accent_ink))
                            .on_click(move |_, window, cx| {
                                window.focus(&clr_focus_click, cx);
                                cb_clr(ItemFilterUpdate::WeaponType(None), cx)
                            })
                            .child("清除筛选"),
                    ),
            );
        }
        let mut chip_index = 0usize;
        for (g_idx, (group_name, types)) in WeaponType::GROUPS.iter().enumerate() {
            let mut chips = div().flex().flex_wrap().gap_1();
            for (t_idx, &wt) in types.iter().enumerate() {
                let active = view.weapon_type == Some(wt);
                let cb = on_update.clone();
                let chip_idx = chip_index;
                chip_index += 1;
                let chip_focus = &focus.weapon_chips[chip_idx];
                let wt_focus_click = focus.weapon_type.clone();
                chips = chips.child(
                    div()
                        .id(("wt-chip", g_idx * 100 + t_idx))
                        .whitespace_nowrap()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_sm()
                        .border_1()
                        .border_color(if active { p.accent_border } else { p.border })
                        .bg(if active { p.accent_soft } else { p.bg })
                        .text_size(px(type_scale::META))
                        .text_color(if active { p.accent_ink } else { p.text_secondary })
                        .hover(|s| s.text_color(p.text))
                        .active(|s| s.bg(if active { p.active_cell_hover } else { p.track }))
                        .track_focus(chip_focus)
                        .focus_visible(|s| s.border_color(p.accent_ink))
                        .on_click(move |_, window, cx| {
                            window.focus(&wt_focus_click, cx);
                            cb(ItemFilterUpdate::WeaponType(Some(wt)), cx)
                        })
                        .child(wt.label()),
                );
            }
            wt_panel = wt_panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child(*group_name),
                    )
                    .child(chips),
            );
        }

        let mut inf_seg = segmented_shell(p).flex_wrap();
        for (idx, (inf_id, lbl)) in INFUSIONS.into_iter().enumerate() {
            let cb = on_update.clone();
            inf_seg = inf_seg.child(seg_item_focus(
                ("it-inf", idx),
                lbl,
                view.infusion == inf_id,
                true,
                p,
                &focus.infusion[idx],
                move |cx| cb(ItemFilterUpdate::Infusion(inf_id), cx),
            ));
        }

        Some(
            div()
                .w_full()
                .px(px(pad))
                .pb(px(10.0))
                .flex()
                .flex_col()
                .child(bar)
                .child(
                    Collapsible::new()
                        .w_full()
                        .motion_id("item-weapon-types")
                        .open(view.weapon_menu_open)
                        .content(wt_panel),
                )
                .child(
                    Collapsible::new()
                        .w_full()
                        .motion_id("item-infusions")
                        .open(view.infusion_open)
                        .content(
                            div()
                                .w_full()
                                .mt_2()
                                .p_2()
                                .rounded_lg()
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .child(inf_seg),
                        ),
                )
                .into_any_element(),
        )
    } else if is_stack || is_all {
        let mut qty_seg = segmented_shell(p);
        for (idx, (qty, lbl)) in [(1u32, "1"), (10, "10"), (99, "99")]
            .into_iter()
            .enumerate()
        {
            let cb = on_update.clone();
            qty_seg = qty_seg.child(seg_item_focus(
                ("it-qty", idx),
                lbl,
                view.quantity == qty,
                true,
                p,
                &focus.quantity[idx],
                move |cx| cb(ItemFilterUpdate::Quantity(qty), cx),
            ));
        }

        let mut bar = div()
            .w_full()
            .px_3()
            .py(px(5.0))
            .min_h(px(44.0))
            .rounded(px(8.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(10.0))
            .flex_wrap()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("数量"),
                    )
                    .child(qty_seg),
            );

        if is_all {
            let mut upg_seg = segmented_shell(p);
            for (idx, (upg, lbl)) in [(0u8, "+0"), (10, "+10"), (25, "+25")]
                .into_iter()
                .enumerate()
            {
                let cb = on_update.clone();
                upg_seg = upg_seg.child(seg_item_focus(
                    ("it-upg", idx),
                    lbl,
                    view.upgrade == upg,
                    true,
                    p,
                    &focus.upgrade[idx],
                    move |cx| cb(ItemFilterUpdate::Upgrade(upg), cx),
                ));
            }
            bar = bar.child(toolbar_divider(p)).child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child("武器强化"),
                    )
                    .child(upg_seg),
            );
        }

        Some(
            div()
                .w_full()
                .px(px(pad))
                .pb(px(10.0))
                .child(bar)
                .into_any_element(),
        )
    } else {
        None
    };

    // Tier 3: Sticky-header responsive aligned table (right-edge math: thead pr(28) = tbody pr(16) + row pr(12))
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
        .child(
            div()
                .flex_1()
                .min_w(px(MIN_NAME_W))
                .flex()
                .items_center()
                .gap_2()
                .child(div().whitespace_nowrap().child("物品名称"))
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
                ),
        )
        .child(
            div()
                .w(px(cat_w))
                .min_w(px(cat_w))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child("分类"),
        )
        .child(
            div()
                .w(px(spec_w))
                .min_w(px(spec_w))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child("规格"),
        )
        .child(
            div()
                .w(px(action_w))
                .min_w(px(action_w))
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
        rows = rows.child(empty_state(
            IconName::Search,
            "没有匹配的物品",
            Some("试试清空搜索关键词，或切换分类与筛选条件。"),
            p,
        ));
    } else {
        let visible_count = total_filtered.min(MAX_VISIBLE_ROWS);
        for (row_idx, &idx) in view
            .cached_indices
            .iter()
            .take(MAX_VISIBLE_ROWS)
            .enumerate()
        {
            let item = &all_items[idx];
            let item_id = item.id;
            let fav = view.favorites.contains(&item_id);
            let count = if item.max_stack <= 1 {
                1
            } else {
                view.quantity.min(item.max_stack)
            };
            let upgrade = if item.max_upgrade > 0 {
                view.upgrade.min(item.max_upgrade)
            } else {
                0
            };
            let infusion = if item.category == ItemCategory::Weapon && item.max_upgrade == 25 {
                view.infusion
            } else {
                0
            };
            let item_name = view.display_name(item_id, &item.name).to_string();
            let c_add = client.clone();
            let cb_fav = on_update.clone();

            let cat_badge = item
                .weapon_type()
                .map(|wt| wt.label())
                .unwrap_or_else(|| item.category.label());

            let meta_label = if item.max_upgrade > 0 {
                if infusion > 0 {
                    let inf_label = INFUSIONS
                        .get(infusion as usize)
                        .copied()
                        .unwrap_or(INFUSIONS[0])
                        .1;
                    Some(format!("{inf_label} +{upgrade}"))
                } else {
                    Some(format!("+{upgrade}"))
                }
            } else if item.max_stack > 1 {
                Some(format!("×{count}"))
            } else {
                None
            };

            let has_bottom = row_idx + 1 < visible_count;
            rows = rows.child(
                div()
                    .id(("item-row", item_id as usize))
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
                                ("item-fav", item_id as usize),
                                fav,
                                p,
                                move |cx| cb_fav(ItemFilterUpdate::ToggleFavorite(item_id), cx),
                            ))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .truncate()
                                    .child(item_name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(cat_w))
                            .min_w(px(cat_w))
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
                                    .child(cat_badge),
                            ),
                    )
                    .child(
                        div()
                            .w(px(spec_w))
                            .min_w(px(spec_w))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(type_scale::META))
                            .whitespace_nowrap()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(if meta_label.is_some() {
                                p.accent_ink
                            } else {
                                p.muted
                            })
                            .child(meta_label.unwrap_or_else(|| "—".into())),
                    )
                    .child(
                        div()
                            .w(px(action_w))
                            .min_w(px(action_w))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(row_action_btn(
                                ("item-add", item_id as usize),
                                Some(IconName::Plus),
                                "添加",
                                in_world,
                                p,
                                move |_, _| {
                                    c_add.run_action_with_toast(
                                        ActionCommand::ItemGib {
                                            item_id,
                                            count,
                                            upgrade,
                                            ash_of_war: None,
                                            infusion,
                                        },
                                        format!("已添加 {item_name}"),
                                    );
                                },
                            )),
                    ),
            );
        }
    }

    let table_card = table_card_shell(
        "item-table-inner",
        pad,
        min_table_w,
        content_w,
        (total_filtered > MAX_VISIBLE_ROWS).then_some(total_filtered),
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
                .child(cat_row)
                .when_some(toolbar_block, |this, bar| this.child(bar))
                .child(table_card),
        )
}

#[cfg(test)]
mod tests {
    use super::{ItemViewState, ItemCategory, HashSet, HashMap};

    #[test]
    fn localized_search_keeps_original_names_and_weapon_filters() {
        let mut view = ItemViewState::new(
            Default::default(),
            HashSet::new(),
            HashMap::from([(9_060_000, "测试译名".into())]),
        );
        view.category = Some(ItemCategory::Weapon);
        for query in ["测试译名", " MOONVEIL ", "yueyin"] {
            view.rebuild_cache(query);
            assert_eq!(view.cached_indices.len(), 1);
            assert_eq!(view.catalogs.items().all()[view.cached_indices[0]].id, 9_060_000);
        }
        view.category = Some(ItemCategory::Armor);
        view.rebuild_cache("测试译名");
        assert!(view.cached_indices.is_empty());
    }
}
