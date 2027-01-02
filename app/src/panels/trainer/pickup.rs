use super::*;

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    pub(super) fn pickup(&self, focus: &TrainerFocusHandles<'_>) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let view = self.view;
        let snap = self.snap;
        let t = &self.snap.telemetry;
        let query = &self.query;
        let show_pickup = (!view.active_only || snap.feature_active(ids::AUTO_PICKUP))
            && view
                .registry
                .card_matches(FeatureCategory::AutoPickup, query, "自动拾取 捡 范围");
        if !show_pickup {
            return None;
        }
        let pickup_on = self.is_on(ids::AUTO_PICKUP);
        let can_pickup = self.can(ids::AUTO_PICKUP);
        let pickup_range_seg = self.float_segments(
            ids::AUTO_PICKUP_RANGE,
            t.auto_pickup_range,
            PICKUP_RANGE_VALUES,
            [
                ("pk-rng-1", "1x"),
                ("pk-rng-2", "2x"),
                ("pk-rng-3", "3x"),
                ("pk-rng-5", "5x"),
                ("pk-rng-8", "8x"),
            ],
            focus.pickup_range,
        );

        let can_pk_mask = self.can(ids::AUTO_PICKUP_MASK);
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
            .when_some(self.hk_badge(ids::AUTO_PICKUP), |d, hk| {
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
                    self.hk_badge(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                ),
                self.is_on(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                self.can(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                self.badge_for(ids::AUTO_PICKUP_SKIP_MINE_STONES),
                client.clone(),
                p,
                false,
            ));

        let cb_pk = self.on_action.clone();
        Some(
            collapsible_card_with_right(
                2,
                IconName::Download,
                "自动拾取",
                Some(pickup_master_slot),
                self.is_open("pickup"),
                p,
                pickup_body,
                move |cx| cb_pk(TrainerAction::ToggleCollapse("pickup"), cx),
            )
            .into_any_element(),
        )
    }
}
