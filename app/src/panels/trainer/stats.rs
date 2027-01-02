use super::*;

impl<F: Fn(TrainerAction, &mut App) + Clone + 'static> Cards<'_, F> {
    pub(super) fn stats(
        &self,
        focus: &TrainerFocusHandles<'_>,
        rune_input: &Entity<InputState>,
    ) -> Option<AnyElement> {
        let client = self.client;
        let p = self.p;
        let t = &self.snap.telemetry;
        let in_world = self.snap.ready();
        let show_speed = self.visible(ids::PLAYER_SPEED, "角色速度");
        let runes = self.visible(ids::RUNES, "角色 卢恩");
        let tree = self.visible(ids::SCADUTREE_BLESSING, "角色 dlc 幽影树庇佑");
        let ash = self.visible(ids::SPIRIT_ASH_BLESSING, "角色 dlc 灵灰庇佑");
        if !(show_speed || runes || tree || ash) {
            return None;
        }
        let speed_seg = self.float_segments(
            ids::PLAYER_SPEED,
            t.player_speed,
            SPEED_VALUES,
            [
                ("spd-05", "0.5x"),
                ("spd-10", "1x"),
                ("spd-15", "1.5x"),
                ("spd-20", "2x"),
                ("spd-30", "3x"),
            ],
            focus.speed,
        );
        let c_r10 = client.clone();
        let c_r100 = client.clone();
        let c_s_dn = client.clone();
        let c_s_up = client.clone();
        let c_a_dn = client.clone();
        let c_a_up = client.clone();
        let can_runes = self.can(ids::RUNES);
        let can_scadu = self.can(ids::SCADUTREE_BLESSING);
        let can_ash = self.can(ids::SPIRIT_ASH_BLESSING);
        let scadu_lvl = t.scadutree_blessing;
        let ash_lvl = t.spirit_ash_blessing;
        let (scadu_l1, scadu_l2) = scadutree_tooltip(scadu_lvl);
        let (ash_l1, ash_l2) = spirit_ash_tooltip(ash_lvl);

        let speed_bottom = runes || tree || ash;
        let runes_bottom = tree || ash;
        let tree_bottom = ash;
        let stats_body = div()
            .w_full()
            .flex()
            .flex_col()
            .when(show_speed, |d| {
                d.child(
                    self.parameter_row("row-speed", "角色速度", ids::PLAYER_SPEED, speed_bottom)
                        .child(speed_seg),
                )
            })
            .when(runes, |d| {
                d.child(
                    list_row_bordered("row-runes", p, runes_bottom)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "输入卢恩数量或使用右侧按钮增加卢恩，会写入当前角色存档。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .text_size(px(type_scale::CONTROL))
                                .text_color(p.text)
                                .child("卢恩"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(rune_target_field(rune_input, client.clone(), can_runes, p))
                                .child(trainer_action_btn(
                                    "rune-100k",
                                    None,
                                    "+10万",
                                    can_runes,
                                    p,
                                    move |_| {
                                        c_r10.run_action_with_toast(
                                            ActionCommand::AddRunes(100_000),
                                            "已增加 10 万卢恩",
                                        );
                                    },
                                ))
                                .child(trainer_action_btn(
                                    "rune-1m",
                                    None,
                                    "+100万",
                                    can_runes,
                                    p,
                                    move |_| {
                                        c_r100.run_action_with_toast(
                                            ActionCommand::AddRunes(1_000_000),
                                            "已增加 100 万卢恩",
                                        );
                                    },
                                )),
                        ),
                )
            })
            .when(tree, |d| {
                d.child(
                    list_row_bordered("row-scadu", p, tree_bottom)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "调整幽影之地中角色的攻击力和减伤率。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .id("scadu-tip-anchor")
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .tooltip(move |w, cx| {
                                    two_line_tooltip(scadu_l1.clone(), scadu_l2.clone(), w, cx)
                                })
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("幽影树庇佑"),
                                )
                                .child(icon(IconName::Info, 12.0, p.muted))
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{scadu_lvl} / 20")
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(trainer_step_btn(
                                    "scadu-dn",
                                    "−",
                                    can_scadu,
                                    p,
                                    move |_| {
                                        c_s_dn.adjust_int(ids::SCADUTREE_BLESSING, -1, 0, 20);
                                    },
                                ))
                                .child(trainer_step_btn(
                                    "scadu-up",
                                    "+",
                                    can_scadu,
                                    p,
                                    move |_| {
                                        c_s_up.adjust_int(ids::SCADUTREE_BLESSING, 1, 0, 20);
                                    },
                                )),
                        ),
                )
            })
            .when(ash, |d| {
                d.child(
                    list_row_bordered("row-ash", p, false)
                        .tooltip(|w, cx| {
                            crate::shell::simple_tooltip(
                                "调整幽影之地中的骨灰和灵马庇佑等级。",
                                w,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .id("ash-tip-anchor")
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .tooltip(move |w, cx| {
                                    two_line_tooltip(ash_l1.clone(), ash_l2.clone(), w, cx)
                                })
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text)
                                        .child("灵灰庇佑"),
                                )
                                .child(icon(IconName::Info, 12.0, p.muted))
                                .child(
                                    div()
                                        .text_size(px(type_scale::CONTROL))
                                        .text_color(p.text_secondary)
                                        .child(if in_world {
                                            format!("{ash_lvl} / 10")
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(trainer_step_btn("ash-dn", "−", can_ash, p, move |_| {
                                    c_a_dn.adjust_int(ids::SPIRIT_ASH_BLESSING, -1, 0, 10);
                                }))
                                .child(trainer_step_btn("ash-up", "+", can_ash, p, move |_| {
                                    c_a_up.adjust_int(ids::SPIRIT_ASH_BLESSING, 1, 0, 10);
                                })),
                        ),
                )
            });
        Some(self.card(3, "stats", IconName::Crown, "角色", stats_body))
    }
}

pub(crate) fn submit_rune_target(
    input: &Entity<InputState>,
    client: &TrainerClient,
    window: &mut Window,
    cx: &mut App,
) {
    let raw = input.read(cx).value();
    match raw.trim().parse::<u32>() {
        Ok(n @ 0..=999_999_999) => {
            client.set_int(ids::RUNES, i64::from(n));
            window.blur(cx);
        }
        _ => client.show_error_toast("请输入 0 到 999999999 的整数"),
    }
}

fn rune_target_field(
    input: &Entity<InputState>,
    client: TrainerClient,
    enabled: bool,
    p: Palette,
) -> impl IntoElement + use<> {
    let field = input.clone();
    let apply = div()
        .id("rune-set")
        .flex_shrink_0()
        .flex()
        .items_center()
        .h(px(20.))
        .line_height(px(16.))
        .px(px(6.))
        .rounded(px(4.))
        .whitespace_nowrap()
        .text_size(px(type_scale::META))
        .text_color(if enabled { p.accent_ink } else { p.muted })
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|s| s.bg(p.accent_soft))
                .active(|s| s.bg(p.accent_border))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    submit_rune_target(&field, &client, window, cx);
                    cx.refresh_windows();
                })
        })
        .child("设置");
    let suffix = div()
        .flex()
        .items_center()
        .gap(px(3.))
        .child(div().w(px(1.)).h(px(14.)).bg(p.border_strong))
        .child(apply);

    // Input::h applies only to multiline fields. The suffix shares the input's focus ring.
    div()
        .w(px(144.))
        .flex_shrink_0()
        .on_mouse_down_out(crate::shell::blur_input_on_outside_press(input))
        .child(
            Styled::h(
                Input::new(input).with_size(Size::Small),
                px(TRAINER_ACTION_H),
            )
            .text_size(px(type_scale::META))
            .py_0()
            .suffix(suffix)
            .disabled(!enabled),
        )
}

#[cfg(test)]
mod tests {
    #[gpui_kit::test]
    fn rune_input_blurs_on_outside_clicks_and_valid_submit(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::collapsible::Collapsible;
        use gpui_kit::component::input::InputState;
        use gpui_kit::component::scroll::ScrollableElement;
        use gpui_kit::component::theme::{ActiveTheme as _, Theme};
        use gpui_kit::{
            AppContext as _, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
            IntoElement, Modifiers, MouseButton, ParentElement as _, Render, Styled as _, Window,
            div, point, px,
        };

        cx.update(|cx| cx.set_global(Theme::default()));
        let (client, _rx) = crate::ipc::tests::test_client();

        struct Harness {
            input: Entity<InputState>,
            other_focus: FocusHandle,
            client: crate::ipc::TrainerClient,
        }

        impl Render for Harness {
            fn render(
                &mut self,
                _window: &mut Window,
                cx: &mut gpui_kit::Context<Self>,
            ) -> impl IntoElement {
                let p = crate::shell::Palette::from_theme(cx.theme());
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scrollbar()
                    .child(
                        Collapsible::new()
                            .motion_id("test-rune-card")
                            .open(true)
                            .content(
                                div()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_4()
                                    .child(div().debug_selector(|| "test-rune-wrap".into()).child(
                                        super::rune_target_field(
                                            &self.input,
                                            self.client.clone(),
                                            true,
                                            p,
                                        ),
                                    ))
                                    .child(
                                        div()
                                            .id("test-blank-area")
                                            .debug_selector(|| "test-blank-area".into())
                                            .w(px(200.0))
                                            .h(px(40.0)),
                                    )
                                    .child(
                                        div()
                                            .id("test-other-btn")
                                            .debug_selector(|| "test-other-btn".into())
                                            .track_focus(&self.other_focus)
                                            .w(px(120.0))
                                            .h(px(32.0)),
                                    ),
                            ),
                    )
            }
        }

        let (view, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("目标卢恩"));
            let other_focus = cx.focus_handle();
            Harness {
                input,
                other_focus,
                client,
            }
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let input = view.read_with(cx, |h, _| h.input.clone());
        let other_focus = view.read_with(cx, |h, _| h.other_focus.clone());
        let is_input_focused = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| input.read(cx).focus_handle(cx).is_focused(window))
        };
        let blank_center = cx.debug_bounds("test-blank-area").unwrap().center();
        let other_center = cx.debug_bounds("test-other-btn").unwrap().center();
        let wrap_bounds = cx.debug_bounds("test-rune-wrap").unwrap();
        let set_btn_pos = point(
            wrap_bounds.left() + px(144.0) - px(18.0),
            wrap_bounds.center().y,
        );

        // 1. Focus input and left-click blank area -> blurs.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx));

        cx.simulate_click(blank_center, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "left-clicking outside must blur rune_input"
        );

        // 2. Focus input and right-click blank area -> blurs.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx));

        cx.simulate_mouse_down(blank_center, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(blank_center, MouseButton::Right, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "right-clicking outside must blur rune_input"
        );

        // 3. Focus input and click another focusable control -> moves focus cleanly.
        cx.update(|window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(other_center, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            !is_input_focused(cx),
            "clicking another control must blur rune_input"
        );
        assert!(cx.update(|window, _| other_focus.is_focused(window)));

        // 4. Invalid submit keeps focus; valid submit blurs.
        cx.update(|window, cx| {
            input.update(cx, |s, cx| {
                s.set_value("abc", window, cx);
                s.focus(window, cx);
            });
            window.draw(cx).clear(cx);
        });
        cx.simulate_click(set_btn_pos, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(is_input_focused(cx), "invalid submit should keep focus");

        cx.update(|window, cx| {
            input.update(cx, |s, cx| s.set_value("12345", window, cx));
            window.draw(cx).clear(cx);
        });
        cx.simulate_click(set_btn_pos, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(!is_input_focused(cx), "valid submit must blur rune_input");

        // 5. Direct helper (shared with PressEnter handler) preserves focus on invalid and blurs on valid.
        let tx = view.read_with(cx, |h, _| h.client.clone());
        cx.update(|window, cx| {
            input.update(cx, |s, cx| {
                s.set_value("xyz", window, cx);
                s.focus(window, cx);
            });
            super::submit_rune_target(&input, &tx, window, cx);
        });
        assert!(is_input_focused(cx), "helper invalid submit should keep focus");
        cx.update(|window, cx| {
            input.update(cx, |s, cx| s.set_value("67890", window, cx));
            super::submit_rune_target(&input, &tx, window, cx);
        });
        assert!(!is_input_focused(cx), "helper valid submit must blur rune_input");
    }
}
