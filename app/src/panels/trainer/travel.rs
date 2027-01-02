use super::*;

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    pub(super) fn travel(&self) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let view = self.view;
        let t = &self.snap.telemetry;
        let in_world = self.snap.ready();
        let travel = |id| self.visible(id, "地图与传送");
        let slots = self.extra("地图与传送 坐标 位置 保存 书签 槽 覆盖 zuobiao");
        let show_travel = slots
            || [
                ids::FORCE_FAST_TRAVEL,
                ids::SHOW_ALL_MAPS,
                ids::SHOW_ALL_GRACES,
            ]
            .into_iter()
            .any(travel);
        if !show_travel {
            return None;
        }
        let cur_pos = t.pos;
        let cur_block = t.block_id;
        let mut travel_body = div().w_full().flex().flex_col();
        if slots {
            travel_body = travel_body.child(
                list_row("row-cur-pos", p)
                    .tooltip(|w, cx| {
                        crate::shell::simple_tooltip(
                            "显示当前位置，可将位置保存到下方任意槽位。",
                            w,
                            cx,
                        )
                    })
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text)
                            .child("当前坐标"),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text_secondary)
                            .child(if in_world {
                                format!("{:.1}, {:.1}, {:.1}", cur_pos[0], cur_pos[1], cur_pos[2])
                            } else {
                                "—".into()
                            }),
                    ),
            );

            for (idx, slot) in view.saved_slots.iter().enumerate() {
                let cb_save = self.on_action.clone();
                let c_save_toast = client.clone();
                let right = if let Some((sp, saved_block)) = *slot {
                    let c_warp = client.clone();
                    div()
                        .flex()
                        .gap_1()
                        .child(trainer_action_btn(
                            ("slot-overwrite", idx),
                            Some(IconName::MapPin),
                            "覆盖",
                            in_world,
                            p,
                            move |cx| {
                                if !is_valid_pos(cur_pos) {
                                    c_save_toast.show_info_toast("当前坐标尚未就绪");
                                    return;
                                }
                                cb_save(TrainerAction::SaveSlot(idx, cur_pos, cur_block), cx);
                                c_save_toast.show_toast(format!("已覆盖坐标槽 {}", idx + 1));
                            },
                        ))
                        .child(trainer_action_btn(
                            ("slot-warp", idx),
                            Some(IconName::Zap),
                            "传送",
                            in_world,
                            p,
                            move |_| {
                                warp_to_saved_slot(&c_warp, (sp, saved_block), idx);
                            },
                        ))
                        .into_any_element()
                } else {
                    trainer_action_btn(
                        ("slot-save", idx),
                        Some(IconName::MapPin),
                        "保存当前",
                        in_world,
                        p,
                        move |cx| {
                            if !is_valid_pos(cur_pos) {
                                c_save_toast.show_info_toast("当前坐标尚未就绪");
                                return;
                            }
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
                            .text_size(px(type_scale::CONTROL))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text_secondary)
                            .child(format!("槽 {}", idx + 1)),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(if slot.is_some() { p.accent } else { p.muted })
                            .truncate()
                            .child(match slot {
                                Some((sp, _)) => {
                                    format!("{:.1}, {:.1}, {:.1}", sp[0], sp[1], sp[2])
                                }
                                None => "空槽位".into(),
                            }),
                    );

                travel_body = travel_body.child(
                    list_row(("slot-row", idx), p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "保存或覆盖当前位置，也可以传送至已保存的位置。",
                                w,
                                cx,
                            )
                        })
                        .child(left)
                        .child(right),
                );
            }
        }

        travel_body = travel_body
            .when(travel(ids::FORCE_FAST_TRAVEL), |d| {
                d.child(toggle_row(
                    (
                        "sw-fasttravel",
                        ids::FORCE_FAST_TRAVEL,
                        "随时快速传送",
                        self.hk_badge(ids::FORCE_FAST_TRAVEL),
                    ),
                    self.is_on(ids::FORCE_FAST_TRAVEL),
                    self.can(ids::FORCE_FAST_TRAVEL),
                    self.badge_for(ids::FORCE_FAST_TRAVEL),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(travel(ids::SHOW_ALL_MAPS), |d| {
                d.child(toggle_row(
                    (
                        "sw-show-maps",
                        ids::SHOW_ALL_MAPS,
                        "临时解锁全地图",
                        self.hk_badge(ids::SHOW_ALL_MAPS),
                    ),
                    self.is_on(ids::SHOW_ALL_MAPS),
                    self.can(ids::SHOW_ALL_MAPS),
                    self.badge_for(ids::SHOW_ALL_MAPS),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(travel(ids::SHOW_ALL_GRACES), |d| {
                d.child(toggle_row(
                    (
                        "sw-show-graces",
                        ids::SHOW_ALL_GRACES,
                        "临时解锁全赐福",
                        self.hk_badge(ids::SHOW_ALL_GRACES),
                    ),
                    self.is_on(ids::SHOW_ALL_GRACES),
                    self.can(ids::SHOW_ALL_GRACES),
                    self.badge_for(ids::SHOW_ALL_GRACES),
                    client.clone(),
                    p,
                    true,
                ))
            });
        Some(self.card(6, "travel", IconName::Compass, "地图与传送", travel_body))
    }

    pub(super) fn permanent(&self) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let view = self.view;
        let in_world = self.snap.ready();

        if !self.extra("永久解锁全地图 永久解锁全赐福") {
            return None;
        }
        let maps_armed = in_world
            && view
                .confirm_unlock
                .is_some_and(|(k, until)| k == CONFIRM_MAPS && Instant::now() < until);
        let graces_armed = in_world
            && view
                .confirm_unlock
                .is_some_and(|(k, until)| k == CONFIRM_GRACES && Instant::now() < until);
        let cb_m = self.on_action.clone();
        let cb_g = self.on_action.clone();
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
                    c_maps.run_action_with_toast(
                        ActionCommand::UnlockMap { region_id: 0 },
                        "已永久解锁全地图",
                    );
                },
            )
            .into_any_element()
        } else {
            trainer_action_btn(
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
                    c_graces.run_action_with_toast(
                        ActionCommand::UnlockGrace {
                            grace_id: 0,
                            permanent: true,
                        },
                        "已永久解锁全赐福",
                    );
                },
            )
            .into_any_element()
        } else {
            trainer_action_btn(
                "perm-unlock-graces",
                Some(IconName::Flame),
                "永久解锁全赐福",
                in_world,
                p,
                move |cx| cb_g(TrainerAction::ArmConfirm(CONFIRM_GRACES), cx),
            )
            .into_any_element()
        };

        let cb = self.on_action.clone();
        Some(
            collapsible_card(
                9,
                IconName::MapPin,
                "永久解锁",
                view.collapsed.contains("permanent-open"),
                p,
                div()
                    .px_2()
                    .py_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.amber)
                            .child("此操作会写入存档，无法通过还原全部撤销。"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(maps_btn)
                            .child(graces_btn),
                    ),
                move |cx| cb(TrainerAction::ToggleCollapse("permanent-open"), cx),
            )
            .into_any_element(),
        )
    }
}
