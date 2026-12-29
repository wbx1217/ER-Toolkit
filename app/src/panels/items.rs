use std::collections::HashSet;

use er_protocol::ActionCommand;
use er_trainer_core::{ItemCatalog, ItemCategory, WeaponType};
use gpui_kit::assets::IconName;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::shell::{Palette, action_btn, icon, seg_item, segmented_shell, tab_pill};

pub struct ItemViewState {
    pub category: Option<ItemCategory>,
    pub weapon_type: Option<WeaponType>,
    pub weapon_menu_open: bool,
    pub infusion_open: bool,
    pub quantity: u32,
    pub upgrade: u8,
    pub infusion: u8,
    pub favorites: HashSet<u32>,
    pub catalog: ItemCatalog,
    pub cached_indices: Vec<usize>,
}

impl Default for ItemViewState {
    fn default() -> Self {
        Self {
            category: None,
            weapon_type: None,
            weapon_menu_open: false,
            infusion_open: false,
            quantity: 10,
            upgrade: 0,
            infusion: 0,
            favorites: HashSet::new(),
            catalog: ItemCatalog::new(),
            cached_indices: Vec::new(),
        }
    }
}

impl ItemViewState {
    pub fn rebuild_cache(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        let wt_filter = if self.category == Some(ItemCategory::Weapon) {
            self.weapon_type
        } else {
            None
        };
        let mut indices: Vec<usize> = self
            .catalog
            .all()
            .iter()
            .enumerate()
            .filter(|(_, i)| self.category.is_none_or(|c| i.category == c))
            .filter(|(_, i)| wt_filter.is_none_or(|wt| i.weapon_type() == Some(wt)))
            .filter(|(_, i)| {
                if q.is_empty() {
                    return true;
                }
                if i.name.to_lowercase().contains(&q)
                    || i.category.label().to_lowercase().contains(&q)
                    || i.keywords.to_lowercase().contains(&q)
                {
                    return true;
                }
                if let Some(wt) = i.weapon_type() {
                    return wt.label().contains(&q) || wt.aliases().contains(&q);
                }
                false
            })
            .map(|(idx, _)| idx)
            .collect();

        let all = self.catalog.all();
        let favs = &self.favorites;
        indices.sort_by_key(|&idx| !favs.contains(&all[idx].id));
        self.cached_indices = indices;
    }
}

const INFUSIONS: [(u8, &str); 13] = [
    (0, "普通"),
    (1, "厚重"),
    (2, "锋利"),
    (3, "优质"),
    (4, "火焰"),
    (5, "焰术"),
    (6, "雷电"),
    (7, "神圣"),
    (8, "魔力"),
    (9, "寒冷"),
    (10, "毒"),
    (11, "血"),
    (12, "神秘"),
];

const MAX_VISIBLE_ROWS: usize = 120;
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
    main_w: f32,
    p: Palette,
    on_update: impl Fn(ItemFilterUpdate, &mut App) + 'static + Clone,
) -> impl IntoElement {
    let in_world = snap.connected && snap.telemetry.in_world;
    let all_items = view.catalog.all();
    let total_filtered = view.cached_indices.len();
    let pad = if main_w >= 560.0 { 20.0 } else { 12.0 };
    let content_w = (main_w - pad * 2.0).max(260.0);
    let wide = content_w >= 620.0;
    let cat_w = if wide { 112.0 } else { 90.0 };
    let spec_w = if wide { 96.0 } else { 78.0 };
    let action_w = if wide { 84.0 } else { 76.0 };
    let min_table_w = MIN_NAME_W + cat_w + spec_w + action_w + 72.0;

    // Tier 1: Category filter rail
    let mut cat_row = div()
        .w_full()
        .px(px(pad))
        .pt_3()
        .pb_2()
        .flex()
        .gap(px(3.0))
        .flex_wrap()
        .items_center();
    {
        let cb = on_update.clone();
        cat_row = cat_row.child(tab_pill(
            "it-cat-all",
            "全部",
            view.category.is_none(),
            p,
            move |cx| cb(ItemFilterUpdate::Category(None), cx),
        ));
    }
    for (idx, cat) in ItemCategory::ALL.into_iter().enumerate() {
        let cb = on_update.clone();
        cat_row = cat_row.child(tab_pill(
            ("it-cat", idx),
            cat.label(),
            view.category == Some(cat),
            p,
            move |cx| cb(ItemFilterUpdate::Category(Some(cat)), cx),
        ));
    }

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
            upg_seg = upg_seg.child(seg_item(
                ("it-upg", idx),
                lbl,
                view.upgrade == upg,
                true,
                p,
                move |cx| cb(ItemFilterUpdate::Upgrade(upg), cx),
            ));
        }

        let cb_inf = on_update.clone();
        let bar = div()
            .w_full()
            .px_3()
            .py(px(6.0))
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap_3()
            .flex_wrap()
            .child(
                div()
                    .id("btn-weapon-types")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded_md()
                    .border_1()
                    .border_color(if active_wt { p.accent } else { p.border_strong })
                    .bg(if active_wt { p.accent_soft } else { p.surface })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active_wt { p.accent } else { p.text })
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .active(|s| s.bg(p.surface_active))
                    .on_click(move |_, _, cx| cb_menu(ItemFilterUpdate::ToggleWeaponMenu, cx))
                    .child(icon(
                        IconName::ListFilter,
                        12.0,
                        if active_wt {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    ))
                    .child(wt_label)
                    .child(icon(IconName::ChevronDown, 12.0, p.muted)),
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
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child("强化"),
                    )
                    .child(upg_seg),
            )
            .child(toolbar_divider(p))
            .child(
                div()
                    .id("btn-infusion-drawer")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded_md()
                    .border_1()
                    .border_color(if view.infusion != 0 {
                        p.accent
                    } else {
                        p.border_strong
                    })
                    .bg(if view.infusion != 0 {
                        p.accent_soft
                    } else {
                        p.surface
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if view.infusion != 0 {
                        p.accent
                    } else {
                        p.text_secondary
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .active(|s| s.bg(p.surface_active))
                    .on_click(move |_, _, cx| cb_inf(ItemFilterUpdate::ToggleInfusion, cx))
                    .child(icon(
                        IconName::SlidersHorizontal,
                        12.0,
                        if view.infusion != 0 {
                            p.accent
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
                    .child(icon(IconName::ChevronDown, 12.0, p.muted)),
            );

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
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child("官方简中武器种类（42 类）"),
                    )
                    .child(
                        div()
                            .id("wt-clear")
                            .whitespace_nowrap()
                            .text_xs()
                            .text_color(p.accent)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.accent_soft))
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .on_click(move |_, _, cx| cb_clr(ItemFilterUpdate::WeaponType(None), cx))
                            .child("清除筛选"),
                    ),
            );
        }
        for (g_idx, (group_name, types)) in WeaponType::GROUPS.iter().enumerate() {
            let mut chips = div().flex().flex_wrap().gap_1();
            for (t_idx, &wt) in types.iter().enumerate() {
                let active = view.weapon_type == Some(wt);
                let cb = on_update.clone();
                chips = chips.child(
                    div()
                        .id(("wt-chip", g_idx * 100 + t_idx))
                        .whitespace_nowrap()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_sm()
                        .border_1()
                        .border_color(if active { p.accent } else { p.border })
                        .bg(if active { p.accent_soft } else { p.bg })
                        .text_xs()
                        .text_color(if active { p.accent } else { p.text_secondary })
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_hover))
                        .active(|s| s.bg(p.surface_active))
                        .on_click(move |_, _, cx| cb(ItemFilterUpdate::WeaponType(Some(wt)), cx))
                        .child(wt.label()),
                );
            }
            wt_panel = wt_panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(p.muted).child(*group_name))
                    .child(chips),
            );
        }

        let mut inf_seg = segmented_shell(p).flex_wrap();
        for (idx, (inf_id, lbl)) in INFUSIONS.into_iter().enumerate() {
            let cb = on_update.clone();
            inf_seg = inf_seg.child(seg_item(
                ("it-inf", idx),
                lbl,
                view.infusion == inf_id,
                true,
                p,
                move |cx| cb(ItemFilterUpdate::Infusion(inf_id), cx),
            ));
        }

        Some(
            div()
                .w_full()
                .px(px(pad))
                .pb_2()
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
            qty_seg = qty_seg.child(seg_item(
                ("it-qty", idx),
                lbl,
                view.quantity == qty,
                true,
                p,
                move |cx| cb(ItemFilterUpdate::Quantity(qty), cx),
            ));
        }

        let mut bar = div()
            .w_full()
            .px_3()
            .py(px(6.0))
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap_3()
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
                            .text_xs()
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
                upg_seg = upg_seg.child(seg_item(
                    ("it-upg", idx),
                    lbl,
                    view.upgrade == upg,
                    true,
                    p,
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
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child("武器强化"),
                    )
                    .child(upg_seg),
            );
        }

        Some(div().w_full().px(px(pad)).pb_2().child(bar).into_any_element())
    } else {
        None
    };

    // Tier 3: Sticky-header responsive aligned table (right-edge math: thead pr(28) = tbody pr(16) + row pr(12))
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
        .child(
            div()
                .flex_1()
                .min_w(px(MIN_NAME_W))
                .flex()
                .items_center()
                .justify_center()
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
                        .text_xs()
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
                .child("强化等级"),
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
        rows = rows.child(
            div()
                .py_10()
                .flex()
                .justify_center()
                .text_xs()
                .text_color(p.muted)
                .child("没有匹配的物品"),
        );
    } else {
        let visible_count = total_filtered.min(MAX_VISIBLE_ROWS);
        for (row_idx, &idx) in view.cached_indices.iter().take(MAX_VISIBLE_ROWS).enumerate() {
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
            let item_name = item.name.clone();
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
                                    .id(("item-fav", item_id as usize))
                                    .flex_shrink_0()
                                    .p(px(2.0))
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_active))
                                    .on_click(move |_, _, cx| {
                                        cb_fav(ItemFilterUpdate::ToggleFavorite(item_id), cx)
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
                                    .child(item.name.clone()),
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
                            .text_xs()
                            .whitespace_nowrap()
                            .font_weight(if meta_label.is_some() {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if meta_label.is_some() {
                                p.accent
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
                            .child(action_btn(
                                ("item-add", item_id as usize),
                                Some(IconName::Plus),
                                "添加",
                                in_world,
                                p,
                                move |_| {
                                    c_add.run_action(ActionCommand::ItemGib {
                                        item_id,
                                        count,
                                        upgrade,
                                        ash_of_war: None,
                                        infusion,
                                    });
                                    c_add.show_toast(format!("已添加 {item_name}"));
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
                .id("item-table-inner")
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
                .child(cat_row)
                .when_some(toolbar_block, |this, bar| this.child(bar))
                .child(table_card),
        )
}
