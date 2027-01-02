use super::*;

impl AppShell {
    pub(super) fn trainer_focus_order(&self) -> Vec<(TrainerFocusTarget, FocusHandle)> {
        let view = &self.trainer_view;
        let q = self.search_query.trim().to_lowercase();
        let visible = |id, aliases: &str| {
            (!view.active_only || self.snap.feature_active(id))
                && panels::trainer::matches_row(&view.registry, id, &q, aliases)
        };
        let is_open = |key: &str| {
            if view.active_only {
                !view.active_collapsed.contains(key)
            } else {
                !view.collapsed.contains(key)
            }
        };
        let mut order = Vec::new();
        let show_dmg_out = visible(ids::OUTGOING_DAMAGE_MULT, "伤害调整 伤害倍率 增伤 输出");
        let show_dmg_in = visible(ids::INCOMING_DAMAGE_MULT, "伤害调整 受伤倍率 减伤 承伤");
        if (show_dmg_out || show_dmg_in) && is_open("damage") {
            if show_dmg_out {
                for (index, handle) in self.trainer_damage_out_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::DamageOut(index), handle.clone()));
                }
            }
            if show_dmg_in {
                for (index, handle) in self.trainer_damage_in_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::DamageIn(index), handle.clone()));
                }
            }
        }
        let show_speed = visible(ids::PLAYER_SPEED, "角色速度");
        let runes = visible(ids::RUNES, "角色 卢恩");
        let tree = visible(ids::SCADUTREE_BLESSING, "角色 dlc 幽影树庇佑");
        let ash = visible(ids::SPIRIT_ASH_BLESSING, "角色 dlc 灵灰庇佑");
        if show_speed && (show_speed || runes || tree || ash) && is_open("stats") {
            for (index, handle) in self.trainer_speed_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::Speed(index), handle.clone()));
            }
        }
        let show_pickup = (!view.active_only || self.snap.feature_active(ids::AUTO_PICKUP))
            && view.registry.card_matches(
                FeatureCategory::AutoPickup,
                &self.search_query,
                "自动拾取 捡 范围",
            );
        if show_pickup && is_open("pickup") {
            for (index, handle) in self.trainer_pickup_mask_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::PickupMask(index), handle.clone()));
            }
            for (index, handle) in self.trainer_pickup_range_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::PickupRange(index), handle.clone()));
            }
        }
        let light_visible = |id| visible(id, "常驻与照明");
        let show_light = [
            ids::INFINITE_GREAT_RUNE,
            ids::LIGHT_MODE,
            ids::SENTRY_TORCH_REVEAL,
            ids::BUFF_DURATION_MULT,
        ]
        .into_iter()
        .any(light_visible);
        if show_light && is_open("light") {
            if light_visible(ids::LIGHT_MODE) {
                for (index, handle) in self.trainer_light_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::Light(index), handle.clone()));
                }
            }
            if light_visible(ids::BUFF_DURATION_MULT) {
                for (index, handle) in self.trainer_buff_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::Buff(index), handle.clone()));
                }
            }
        }
        order
    }

    pub(super) fn trainer_focused_target(&self, window: &Window) -> Option<TrainerFocusTarget> {
        self.trainer_focus_order()
            .into_iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(target, _)| target)
    }

    /// True when a Trainer control still owns focus but its card was hidden,
    /// collapsed, or filtered out of the current focus order.
    pub(super) fn trainer_focus_orphaned(&self, window: &Window) -> bool {
        self.trainer_focused_target(window).is_none()
            && (self
                .trainer_damage_out_focus
                .iter()
                .any(|handle| handle.is_focused(window))
                || self
                    .trainer_damage_in_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_speed_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_pickup_mask_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_pickup_range_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_light_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_buff_focus
                    .iter()
                    .any(|handle| handle.is_focused(window)))
    }

    pub(super) fn focus_trainer_target(
        &self,
        target: TrainerFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, handle)) = self
            .trainer_focus_order()
            .into_iter()
            .find(|(candidate, _)| *candidate == target)
        {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn next_trainer_focus(
        &self,
        current: TrainerFocusTarget,
        forward: bool,
    ) -> Option<TrainerFocusTarget> {
        let order = self.trainer_focus_order();
        let index = order.iter().position(|(target, _)| *target == current)?;
        let len = order.len();
        let next = if forward {
            (index + 1) % len
        } else {
            (index + len - 1) % len
        };
        Some(order[next].0)
    }

    pub(super) fn step_trainer_focus(
        &self,
        target: TrainerFocusTarget,
        forward: bool,
    ) -> Option<TrainerFocusTarget> {
        let step = |index: usize, count: usize| {
            if forward {
                (index + 1) % count
            } else {
                (index + count - 1) % count
            }
        };
        Some(match target {
            TrainerFocusTarget::DamageOut(index) => TrainerFocusTarget::DamageOut(step(index, 4)),
            TrainerFocusTarget::DamageIn(index) => TrainerFocusTarget::DamageIn(step(index, 4)),
            TrainerFocusTarget::Speed(index) => TrainerFocusTarget::Speed(step(index, 5)),
            TrainerFocusTarget::PickupMask(index) => TrainerFocusTarget::PickupMask(step(index, 4)),
            TrainerFocusTarget::PickupRange(index) => {
                TrainerFocusTarget::PickupRange(step(index, 5))
            }
            TrainerFocusTarget::Light(index) => TrainerFocusTarget::Light(step(index, 4)),
            TrainerFocusTarget::Buff(index) => TrainerFocusTarget::Buff(step(index, 4)),
        })
    }

    pub(super) fn edge_trainer_focus(
        &self,
        target: TrainerFocusTarget,
        end: bool,
    ) -> Option<TrainerFocusTarget> {
        let edge = |count: usize| if end { count - 1 } else { 0 };
        Some(match target {
            TrainerFocusTarget::DamageOut(_) => TrainerFocusTarget::DamageOut(edge(4)),
            TrainerFocusTarget::DamageIn(_) => TrainerFocusTarget::DamageIn(edge(4)),
            TrainerFocusTarget::Speed(_) => TrainerFocusTarget::Speed(edge(5)),
            TrainerFocusTarget::PickupMask(_) => TrainerFocusTarget::PickupMask(edge(4)),
            TrainerFocusTarget::PickupRange(_) => TrainerFocusTarget::PickupRange(edge(5)),
            TrainerFocusTarget::Light(_) => TrainerFocusTarget::Light(edge(4)),
            TrainerFocusTarget::Buff(_) => TrainerFocusTarget::Buff(edge(4)),
        })
    }

    pub(super) fn activate_trainer_focus(
        &mut self,
        target: TrainerFocusTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            TrainerFocusTarget::DamageOut(index) => {
                if let Some(value) = DAMAGE_OUT_VALUES.get(index) {
                    self.client.set_float(ids::OUTGOING_DAMAGE_MULT, *value);
                }
            }
            TrainerFocusTarget::DamageIn(index) => {
                if let Some(value) = DAMAGE_IN_VALUES.get(index) {
                    self.client.set_float(ids::INCOMING_DAMAGE_MULT, *value);
                }
            }
            TrainerFocusTarget::Speed(index) => {
                if let Some(value) = SPEED_VALUES.get(index) {
                    self.client.set_float(ids::PLAYER_SPEED, *value);
                }
            }
            TrainerFocusTarget::PickupMask(index) => {
                if let Some(bit) = PICKUP_MASK_BITS.get(index) {
                    self.client.toggle_pickup_mask_bit(*bit);
                }
            }
            TrainerFocusTarget::PickupRange(index) => {
                if let Some(value) = PICKUP_RANGE_VALUES.get(index) {
                    self.client.set_float(ids::AUTO_PICKUP_RANGE, *value);
                }
            }
            TrainerFocusTarget::Light(index) => {
                if let Some(value) = LIGHT_VALUES.get(index) {
                    self.client.set_int(ids::LIGHT_MODE, *value);
                }
            }
            TrainerFocusTarget::Buff(index) => {
                if let Some(value) = BUFF_VALUES.get(index) {
                    self.client.set_float(ids::BUFF_DURATION_MULT, *value);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn render_trainer_page(
        &mut self,
        main_w: f32,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this_trainer = cx.entity().clone();
        panels::trainer::render(
            &self.snap,
            &self.trainer_view,
            &self.client,
            &TrainerFocusHandles {
                damage_out: &self.trainer_damage_out_focus,
                damage_in: &self.trainer_damage_in_focus,
                speed: &self.trainer_speed_focus,
                pickup_mask: &self.trainer_pickup_mask_focus,
                pickup_range: &self.trainer_pickup_range_focus,
                light: &self.trainer_light_focus,
                buff: &self.trainer_buff_focus,
            },
            &self.rune_input,
            &self.search_query,
            main_w,
            p,
            &self.parry_cfg_focus,
            &self.hud_cfg_row_focus,
            move |action, cx| {
                this_trainer.update(cx, |shell, cx| {
                    match action {
                        TrainerAction::SaveSlot(idx, pos, block) => {
                            shell.trainer_view.saved_slots[idx] = Some((pos, block));
                            shell.persist_config();
                        }
                        TrainerAction::ToggleCollapse(key) => {
                            if shell.trainer_view.active_only {
                                let folded = &mut shell.trainer_view.active_collapsed;
                                if !folded.remove(key) {
                                    folded.insert(key.to_string());
                                }
                            } else if !shell.trainer_view.collapsed.remove(key) {
                                shell.trainer_view.collapsed.insert(key.to_string());
                            }
                            shell.persist_config();
                        }
                        TrainerAction::ArmConfirm(kind) => {
                            shell.trainer_view.confirm_unlock =
                                Some((kind, Instant::now() + Duration::from_millis(2500)));
                        }
                        TrainerAction::ClearConfirm => {
                            shell.trainer_view.confirm_unlock = None;
                        }
                        TrainerAction::ToggleHud => {
                            shell.toggle_hud(cx);
                            return;
                        }
                        TrainerAction::OpenParryConfig => {
                            shell.modal_seq = shell.modal_seq.wrapping_add(1);
                            shell.show_parry_cfg_modal = true;
                            shell.modal_return_focus = Some(shell.parry_cfg_focus.clone());
                        }
                        TrainerAction::OpenHudConfig => {
                            shell.open_hud_cfg_modal(cx);
                            shell.modal_return_focus = Some(shell.hud_cfg_row_focus.clone());
                            return;
                        }
                    }
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }
}
