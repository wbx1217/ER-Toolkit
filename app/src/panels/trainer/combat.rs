use super::*;

const ADV_SW_IDS: [&str; 3] = ["sw-adv-0", "sw-adv-1", "sw-adv-2"];

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    pub(super) fn core(&self) -> Option<AnyElement> {
        self.group(
            0,
            "core",
            "战斗与生存",
            IconName::Shield,
            &[
                (ids::GOD_MODE, "sw-god"),
                (ids::INF_HP, "sw-hp"),
                (ids::INF_FP, "sw-fp"),
                (ids::INF_STAMINA, "sw-stamina"),
                (ids::IMMUNE_STATUS, "sw-immune"),
                (ids::NO_FALL_DAMAGE, "sw-fall"),
                (ids::ONE_HIT_KILL, "sw-kill"),
            ],
        )
    }

    pub(super) fn explore(&self) -> Option<AnyElement> {
        self.group(
            8,
            "explore",
            "消耗与探索",
            IconName::Compass,
            &[
                (ids::INF_GOODS, "sw-goods"),
                (ids::INF_ARROWS, "sw-arrows"),
                (ids::HORSE_NO_DEAD, "sw-horse"),
                (ids::STEALTH_MODE, "sw-stealth"),
                (ids::NO_RUNE_LOSS, "sw-no-rune-loss"),
            ],
        )
    }

    fn group(
        &self,
        idx: usize,
        key: &'static str,
        title: &'static str,
        glyph: IconName,
        rows: &[(FeatureId, &'static str)],
    ) -> Option<AnyElement> {
        let view = self.view;
        let client = self.client;
        let p = self.p;
        let items: Vec<_> = rows
            .iter()
            .filter(|(id, _)| self.visible(*id, title))
            .collect();
        if items.is_empty() {
            return None;
        }
        let mut body = div().flex().flex_col().w_full();
        for (i, &&(id, sw)) in items.iter().enumerate() {
            let spec = view.registry.get(id).expect("registered toggle");
            body = body.child(toggle_row(
                (sw, id, spec.title, self.hk_badge(id)),
                self.is_on(id),
                self.can(id),
                self.badge_for(id),
                client.clone(),
                p,
                i + 1 < items.len(),
            ));
        }
        Some(self.card(idx, key, glyph, title, body))
    }

    pub(super) fn damage(&self, focus: &TrainerFocusHandles<'_>) -> Option<AnyElement> {
        let t = &self.snap.telemetry;
        let show_dmg_out_row =
            self.visible(ids::OUTGOING_DAMAGE_MULT, "伤害调整 伤害倍率 增伤 输出");
        let show_dmg_in_row =
            self.visible(ids::INCOMING_DAMAGE_MULT, "伤害调整 受伤倍率 减伤 承伤");
        if !(show_dmg_out_row || show_dmg_in_row) {
            return None;
        }
        let mut damage_body = div().w_full().flex().flex_col();
        if show_dmg_out_row {
            let seg = self.float_segments(
                ids::OUTGOING_DAMAGE_MULT,
                t.damage_out_mult,
                DAMAGE_OUT_VALUES,
                [
                    ("dmg-out-1", "1x"),
                    ("dmg-out-2", "2x"),
                    ("dmg-out-5", "5x"),
                    ("dmg-out-10", "10x"),
                ],
                focus.damage_out,
            );
            damage_body = damage_body.child(
                self.parameter_row(
                    "row-dmg-out",
                    "伤害倍率",
                    ids::OUTGOING_DAMAGE_MULT,
                    show_dmg_in_row,
                )
                .child(seg),
            );
        }
        if show_dmg_in_row {
            let seg = self.float_segments(
                ids::INCOMING_DAMAGE_MULT,
                t.damage_in_mult,
                DAMAGE_IN_VALUES,
                [
                    ("dmg-in-1", "1x"),
                    ("dmg-in-05", "0.5x"),
                    ("dmg-in-02", "0.2x"),
                    ("dmg-in-0", "0x"),
                ],
                focus.damage_in,
            );
            damage_body = damage_body.child(
                self.parameter_row("row-dmg-in", "受伤倍率", ids::INCOMING_DAMAGE_MULT, false)
                    .child(seg),
            );
        }
        Some(self.card(7, "damage", IconName::Zap, "伤害调整", damage_body))
    }

    pub(super) fn assist(
        &self,
        parry_focus: &FocusHandle,
        hud_focus: &FocusHandle,
    ) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let view = self.view;
        let show_hud_row = self.visible(ids::TARGET_HUD, "战斗辅助");
        let adv_specs: Vec<_> = view
            .registry
            .by_category(FeatureCategory::CombatAssist)
            .into_iter()
            .filter(|s| matches!(s.control, ControlKind::Toggle) && s.id != ids::TARGET_HUD)
            .filter(|s| self.visible(s.id, "战斗辅助"))
            .collect();
        if !show_hud_row && adv_specs.is_empty() {
            return None;
        }
        let mut adv_body = div().w_full().flex().flex_col();
        for (idx, spec) in adv_specs.iter().enumerate() {
            let sw_id = ADV_SW_IDS.get(idx).copied().unwrap_or("sw-adv-x");
            let bottom = idx + 1 < adv_specs.len() || show_hud_row;
            let settings = (spec.id == ids::PARRY_ASSIST).then(|| {
                let open = self.on_action.clone();
                let open_key = self.on_action.clone();
                div()
                    .id("btn-parry-config")
                    .p(px(4.0))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgba(0x00000000))
                    .track_focus(parry_focus)
                    .focus_visible(|s| s.border_color(p.accent_ink))
                    .hover(|s| s.bg(p.surface_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        open(TrainerAction::OpenParryConfig, cx);
                    })
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                            cx.stop_propagation();
                            open_key(TrainerAction::OpenParryConfig, cx);
                        }
                    })
                    .child(icon(IconName::Settings, 13.0, p.accent))
                    .into_any_element()
            });
            adv_body = adv_body.child(crate::shell::configurable_toggle(
                (sw_id, spec.id, spec.title, self.hk_badge(spec.id)),
                self.is_on(spec.id),
                self.can(spec.id),
                self.badge_for(spec.id),
                client.clone(),
                p,
                CellEdges {
                    half: false,
                    right: false,
                    bottom,
                },
                settings,
            ));
        }
        if show_hud_row {
            let hud_on = view.hud_enabled;
            let hud_title = view
                .registry
                .get(ids::TARGET_HUD)
                .map(|s| s.title)
                .unwrap_or("敌情面板");
            let cb_toggle_hud = self.on_action.clone();
            let cb_cfg_hud = self.on_action.clone();
            let cb_cfg_hud_key = self.on_action.clone();
            adv_body = adv_body.child(
                toggle_row_layout("row-target-hud")
                    .tooltip({
                        let tip = client.memory_tip(ids::TARGET_HUD);
                        move |w, cx| {
                            two_line_tooltip(
                                crate::shell::feature_help(ids::TARGET_HUD).into(),
                                tip.into(),
                                w,
                                cx,
                            )
                        }
                    })
                    .w_full()
                    .rounded_bl(px(7.0))
                    .rounded_br(px(7.0))
                    .hover(|d| d.bg(p.surface_hover))
                    .on_click(move |_, _, cx| {
                        cb_toggle_hud(TrainerAction::ToggleHud, cx);
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(type_scale::CONTROL))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .child(hud_title),
                            )
                            .when_some(self.hk_badge(ids::TARGET_HUD), |d, hk| {
                                d.child(kbd_badge(hk.to_string(), p))
                            }),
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
                                    .border_1()
                                    .border_color(rgba(0x00000000))
                                    .track_focus(hud_focus)
                                    .focus_visible(|s| s.border_color(p.accent_ink))
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        cb_cfg_hud(TrainerAction::OpenHudConfig, cx);
                                    })
                                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                        if event.keystroke.key == "enter"
                                            || event.keystroke.key == "space"
                                        {
                                            cx.stop_propagation();
                                            cb_cfg_hud_key(TrainerAction::OpenHudConfig, cx);
                                        }
                                    })
                                    .child(icon(IconName::Settings, 13.0, p.accent)),
                            )
                            .child(
                                Switch::new("sw-target-hud")
                                    .with_size(Size::Medium)
                                    .tab_stop(false)
                                    .checked(hud_on)
                                    .color(p.green),
                            ),
                    ),
            );
        }
        Some(self.card(1, "assist", IconName::Swords, "战斗辅助", adv_body))
    }
}
