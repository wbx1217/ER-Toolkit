use super::*;

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    pub(super) fn lighting(&self, focus: &TrainerFocusHandles<'_>) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let t = &self.snap.telemetry;
        let light = |id| self.visible(id, "常驻与照明");
        let show_light = [
            ids::INFINITE_GREAT_RUNE,
            ids::LIGHT_MODE,
            ids::SENTRY_TORCH_REVEAL,
            ids::BUFF_DURATION_MULT,
        ]
        .into_iter()
        .any(light);
        if !show_light {
            return None;
        }
        let can_light = self.can(ids::LIGHT_MODE);
        let mut light_seg = trainer_segmented_shell(p);
        for (idx, (bid, lbl)) in [
            ("lt-off", "关闭"),
            ("lt-star", "星光"),
            ("lt-lantern", "提灯"),
            ("lt-stone", "照明石"),
        ]
        .into_iter()
        .enumerate()
        {
            let mode = LIGHT_VALUES[idx];
            let c = client.clone();
            let selected = t.light_mode as i64 == mode;
            light_seg = light_seg.child(trainer_segment(
                bid,
                lbl,
                selected,
                can_light,
                p,
                &focus.light[idx],
                move |_| {
                    c.set_int(ids::LIGHT_MODE, mode);
                },
            ));
        }

        let buff_seg = self.float_segments(
            ids::BUFF_DURATION_MULT,
            t.buff_duration_mult,
            BUFF_VALUES,
            [
                ("buff-1x", "1x"),
                ("buff-2x", "2x"),
                ("buff-5x", "5x"),
                ("buff-perm", "永久"),
            ],
            focus.buff,
        );

        let light_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(light(ids::INFINITE_GREAT_RUNE), |d| {
                d.child(toggle_row(
                    (
                        "sw-great-rune",
                        ids::INFINITE_GREAT_RUNE,
                        "大卢恩常驻",
                        self.hk_badge(ids::INFINITE_GREAT_RUNE),
                    ),
                    self.is_on(ids::INFINITE_GREAT_RUNE),
                    self.can(ids::INFINITE_GREAT_RUNE),
                    self.badge_for(ids::INFINITE_GREAT_RUNE),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(light(ids::LIGHT_MODE), |d| {
                d.child(
                    self.parameter_row("row-light", "随身照明", ids::LIGHT_MODE, true)
                        .child(light_seg),
                )
            })
            .when(light(ids::SENTRY_TORCH_REVEAL), |d| {
                d.child(toggle_row(
                    (
                        "sw-sentry",
                        ids::SENTRY_TORCH_REVEAL,
                        "哨兵火把显隐",
                        self.hk_badge(ids::SENTRY_TORCH_REVEAL),
                    ),
                    self.is_on(ids::SENTRY_TORCH_REVEAL),
                    self.can(ids::SENTRY_TORCH_REVEAL),
                    self.badge_for(ids::SENTRY_TORCH_REVEAL),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(light(ids::BUFF_DURATION_MULT), |d| {
                d.child(
                    self.parameter_row("row-buff", "附魔时长", ids::BUFF_DURATION_MULT, false)
                        .child(buff_seg),
                )
            });
        Some(self.card(4, "light", IconName::Sparkles, "常驻与照明", light_body))
    }

    pub(super) fn time(&self) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let t = &self.snap.telemetry;
        let in_world = self.snap.ready();
        let lock = self.visible(ids::FREEZE_TIME, "世界时间");
        let clock = self.extra("世界时间 当前时间 快速跳转 清晨 正午 黄昏 深夜 time");
        if !(lock || clock) {
            return None;
        }
        let c_time_plus = client.clone();
        let c_morning = client.clone();
        let c_noon = client.clone();
        let c_dusk = client.clone();
        let c_night = client.clone();

        let world_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(lock, |d| {
                d.child(toggle_row(
                    (
                        "sw-time-lock",
                        ids::FREEZE_TIME,
                        "锁定时间",
                        self.hk_badge(ids::FREEZE_TIME),
                    ),
                    self.is_on(ids::FREEZE_TIME),
                    self.can(ids::FREEZE_TIME),
                    self.badge_for(ids::FREEZE_TIME),
                    client.clone(),
                    p,
                    true,
                ))
            })
            .when(clock, |d| {
                d.child(
                    list_row("row-time", p)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "显示游戏内时间，点击右侧按钮推进一小时。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("当前时间"),
                                )
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{:02}:{:02}", t.time_hour, t.time_minute)
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(trainer_action_btn(
                            "time-plus-1h",
                            None,
                            "+1小时",
                            in_world,
                            p,
                            move |_| {
                                c_time_plus.run_action(ActionCommand::AdvanceTimeHours(1));
                            },
                        )),
                )
                .child(
                    list_row_bordered("row-time-jump", p, false)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip("将游戏时间切换到指定时段。", w, cx)
                        })
                        .child(
                            div()
                                .text_size(px(type_scale::CONTROL))
                                .text_color(p.muted)
                                .child("快速跳转"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child(trainer_action_btn(
                                    "t-morning",
                                    Some(IconName::Sunrise),
                                    "清晨",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_morning.run_action(ActionCommand::SetTime {
                                            hour: 6,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-noon",
                                    Some(IconName::Sun),
                                    "正午",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_noon.run_action(ActionCommand::SetTime {
                                            hour: 12,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-dusk",
                                    Some(IconName::Sunset),
                                    "黄昏",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_dusk.run_action(ActionCommand::SetTime {
                                            hour: 18,
                                            minute: 0,
                                        });
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "t-night",
                                    Some(IconName::Moon),
                                    "深夜",
                                    in_world,
                                    p,
                                    move |_| {
                                        c_night.run_action(ActionCommand::SetTime {
                                            hour: 0,
                                            minute: 0,
                                        });
                                    },
                                )),
                        ),
                )
            });
        Some(self.card(5, "world", IconName::Clock, "世界时间", world_body))
    }
}
