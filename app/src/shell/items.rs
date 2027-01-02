use super::*;

impl AppShell {
    pub(super) fn select_item_category(
        &mut self,
        category: Option<ItemCategory>,
        cx: &mut Context<Self>,
    ) {
        self.item_view.category = category;
        if category != Some(ItemCategory::Weapon) {
            self.item_view.weapon_type = None;
            self.item_view.weapon_menu_open = false;
            self.item_view.infusion = 0;
            self.item_view.infusion_open = false;
        }
        self.item_view.rebuild_cache(&self.search_query);
        cx.notify();
    }

    pub(super) fn select_item_category_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(category) = (if index == 0 {
            Some(None)
        } else {
            ItemCategory::ALL.get(index - 1).copied().map(Some)
        }) else {
            return;
        };
        self.select_item_category(category, cx);
    }

    pub(super) fn item_focus_order(&self) -> Vec<(ItemFocusTarget, FocusHandle)> {
        let mut order = Vec::new();
        for (index, handle) in self.item_category_focus.iter().enumerate() {
            order.push((ItemFocusTarget::Category(index), handle.clone()));
        }
        match self.item_view.category {
            Some(ItemCategory::Weapon) => {
                order.push((
                    ItemFocusTarget::WeaponTrigger,
                    self.item_weapon_type_focus.clone(),
                ));
                for (index, handle) in self.item_upgrade_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Upgrade(index), handle.clone()));
                }
                order.push((
                    ItemFocusTarget::InfusionTrigger,
                    self.item_infusion_trigger_focus.clone(),
                ));
                if self.item_view.weapon_menu_open {
                    order.push((
                        ItemFocusTarget::WeaponClear,
                        self.item_weapon_clear_focus.clone(),
                    ));
                    for (index, handle) in self.item_weapon_chip_focus.iter().enumerate() {
                        order.push((ItemFocusTarget::WeaponChip(index), handle.clone()));
                    }
                }
                if self.item_view.infusion_open {
                    for (index, handle) in self.item_infusion_focus.iter().enumerate() {
                        order.push((ItemFocusTarget::Infusion(index), handle.clone()));
                    }
                }
            }
            None => {
                for (index, handle) in self.item_quantity_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Quantity(index), handle.clone()));
                }
                for (index, handle) in self.item_upgrade_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Upgrade(index), handle.clone()));
                }
            }
            Some(
                ItemCategory::Upgrade
                | ItemCategory::Consumable
                | ItemCategory::Material
                | ItemCategory::KeyBook,
            ) => {
                for (index, handle) in self.item_quantity_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Quantity(index), handle.clone()));
                }
            }
            Some(_) => {}
        }
        order
    }

    pub(super) fn item_focused_target(&self, window: &Window) -> Option<ItemFocusTarget> {
        self.item_focus_order()
            .into_iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(target, _)| target)
    }

    pub(super) fn focus_item_target(
        &self,
        target: ItemFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, handle)) = self
            .item_focus_order()
            .into_iter()
            .find(|(candidate, _)| *candidate == target)
        {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn next_item_focus(
        &self,
        current: ItemFocusTarget,
        forward: bool,
    ) -> Option<ItemFocusTarget> {
        let order = self.item_focus_order();
        let index = order.iter().position(|(target, _)| *target == current)?;
        let len = order.len();
        let next = if forward {
            (index + 1) % len
        } else {
            (index + len - 1) % len
        };
        Some(order[next].0)
    }

    pub(super) fn activate_item_focus(
        &mut self,
        target: ItemFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const UPGRADES: [u8; 3] = [0, 10, 25];
        const QUANTITIES: [u32; 3] = [1, 10, 99];
        match target {
            ItemFocusTarget::Category(index) => {
                self.select_item_category_index(index, cx);
                self.focus_item_target(ItemFocusTarget::Category(index), window, cx);
                return;
            }
            ItemFocusTarget::WeaponTrigger => {
                let opening = !self.item_view.weapon_menu_open;
                self.item_view.weapon_menu_open = opening;
                if opening {
                    self.focus_item_target(ItemFocusTarget::WeaponClear, window, cx);
                }
            }
            ItemFocusTarget::WeaponClear => {
                self.item_view.weapon_type = None;
                self.item_view.weapon_menu_open = false;
                self.item_view.rebuild_cache(&self.search_query);
                self.focus_item_target(ItemFocusTarget::WeaponTrigger, window, cx);
            }
            ItemFocusTarget::WeaponChip(index) => {
                if let Some(wt) = WeaponType::GROUPS
                    .iter()
                    .flat_map(|(_, types)| types.iter())
                    .nth(index)
                    .copied()
                {
                    self.item_view.weapon_type = Some(wt);
                    self.item_view.weapon_menu_open = false;
                    self.item_view.rebuild_cache(&self.search_query);
                    self.focus_item_target(ItemFocusTarget::WeaponTrigger, window, cx);
                }
            }
            ItemFocusTarget::Upgrade(index) => {
                if let Some(upgrade) = UPGRADES.get(index) {
                    self.item_view.upgrade = *upgrade;
                }
            }
            ItemFocusTarget::InfusionTrigger => {
                let opening = !self.item_view.infusion_open;
                self.item_view.infusion_open = opening;
                if opening {
                    let index = (self.item_view.infusion as usize).min(INFUSIONS.len() - 1);
                    self.focus_item_target(ItemFocusTarget::Infusion(index), window, cx);
                }
            }
            ItemFocusTarget::Infusion(index) => {
                if let Some((id, _)) = INFUSIONS.get(index) {
                    self.item_view.infusion = *id;
                }
            }
            ItemFocusTarget::Quantity(index) => {
                if let Some(quantity) = QUANTITIES.get(index) {
                    self.item_view.quantity = *quantity;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn render_items_page(
        &mut self,
        main_w: f32,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this_item = cx.entity().clone();
        panels::items::render(
            &self.snap,
            &self.item_view,
            &self.client,
            &panels::items::ItemFocusHandles {
                category: &self.item_category_focus,
                weapon_type: &self.item_weapon_type_focus,
                weapon_clear: &self.item_weapon_clear_focus,
                weapon_chips: &self.item_weapon_chip_focus,
                upgrade: &self.item_upgrade_focus,
                infusion_trigger: &self.item_infusion_trigger_focus,
                infusion: &self.item_infusion_focus,
                quantity: &self.item_quantity_focus,
            },
            main_w,
            p,
            move |upd, cx| {
                this_item.update(cx, |shell, cx| {
                    match upd {
                        ItemFilterUpdate::Category(cat) => {
                            shell.select_item_category(cat, cx);
                        }
                        ItemFilterUpdate::WeaponType(wt) => {
                            shell.item_view.weapon_type = wt;
                            shell.item_view.weapon_menu_open = false;
                            shell.item_view.rebuild_cache(&shell.search_query);
                        }
                        ItemFilterUpdate::ToggleWeaponMenu => {
                            shell.item_view.weapon_menu_open = !shell.item_view.weapon_menu_open;
                        }
                        ItemFilterUpdate::ToggleInfusion => {
                            shell.item_view.infusion_open = !shell.item_view.infusion_open;
                        }
                        ItemFilterUpdate::Quantity(qty) => shell.item_view.quantity = qty,
                        ItemFilterUpdate::Upgrade(upg) => shell.item_view.upgrade = upg,
                        ItemFilterUpdate::Infusion(inf) => shell.item_view.infusion = inf,
                        ItemFilterUpdate::ToggleFavorite(id) => {
                            if !shell.item_view.favorites.remove(&id) {
                                shell.item_view.favorites.insert(id);
                            }
                            shell.item_view.rebuild_cache(&shell.search_query);
                            shell.persist_config();
                        }
                    }
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }
}
