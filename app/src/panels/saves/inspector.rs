use crate::shell::type_scale;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_core::service::RestoreDelta;
use gracevault_model::{
    AppState, ConfirmState, ErrorState, Inspector, SuccessState, display_title, format_playtime,
    format_signed_i64, format_signed_playtime, format_timestamp,
};

use crate::shell::{ControlColors, Palette, StateTone, control_colors, icon, state_message};

use super::{ActionCb, SaveAction};

#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    state: &AppState,
    note_input: &Entity<InputState>,
    selected_thumb: Option<Arc<Image>>,
    thumb_failed: bool,
    in_world: bool,
    wide_split: bool,
    inspector_w: f32,
    journal_focus: &FocusHandle,
    export_focus: &FocusHandle,
    lightbox_focus: &FocusHandle,
    purge_focus: &FocusHandle,
    detail_scroll: &ScrollHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let body: AnyElement = match &state.inspector {
        Inspector::Detail => render_detail(
            state,
            note_input,
            selected_thumb,
            thumb_failed,
            wide_split,
            inspector_w,
            journal_focus,
            export_focus,
            lightbox_focus,
            purge_focus,
            detail_scroll,
            p,
            cb,
        )
        .into_any_element(),
        Inspector::Confirm(c) => render_confirm(c, in_world, p, cb).into_any_element(),
        Inspector::Success(s) => render_success(s, p, cb).into_any_element(),
        Inspector::Error(e) => render_error(e, p, cb).into_any_element(),
    };

    let mut shell = div()
        .flex_shrink_0()
        .min_h_0()
        .rounded_lg()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .flex()
        .flex_col();
    if wide_split {
        shell = shell.w(px(inspector_w));
    } else {
        shell = shell.w_full().max_h(px(260.0));
    }
    shell.child(body)
}

#[allow(clippy::too_many_arguments)]
fn render_detail(
    state: &AppState,
    note_input: &Entity<InputState>,
    selected_thumb: Option<Arc<Image>>,
    thumb_failed: bool,
    wide_split: bool,
    inspector_w: f32,
    journal_focus: &FocusHandle,
    export_focus: &FocusHandle,
    lightbox_focus: &FocusHandle,
    purge_focus: &FocusHandle,
    detail_scroll: &ScrollHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let Some(rec) = state.selected_record() else {
        return div()
            .flex_1()
            .p_5()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .child(icon(IconName::Info, 18.0, p.muted))
            .child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("选择一个备份查看详情"),
            )
            .into_any_element();
    };

    let id = rec.id;
    let is_editing = state.note_editing == Some(id);
    let can_edit_note = state.can_edit_note(id);
    let can_star = state.can_toggle_star(id);
    let can_restore = state.can_restore(id) && !state.is_busy();
    let can_delete = state.can_delete(id) && !state.is_busy();
    let can_rescue = state.can_rescue(id) && !state.is_busy();
    let can_purge = state.can_purge(id) && !state.is_busy();
    let is_deleted = state.is_deleted(id);

    let cb_star = Rc::clone(&cb);
    let cb_edit = Rc::clone(&cb);
    let cb_commit = Rc::clone(&cb);
    let cb_cancel = Rc::clone(&cb);
    let cb_restore = Rc::clone(&cb);
    let cb_del = Rc::clone(&cb);
    let cb_rescue = Rc::clone(&cb);
    let cb_purge = Rc::clone(&cb);
    let cb_journal = Rc::clone(&cb);
    let export = Rc::clone(&cb);
    let folder = Rc::clone(&cb);

    let mut col = div().flex().flex_col().gap(px(10.0));

    let badge_text = if super::is_trainer_guard(&rec.category, &rec.title) {
        "修改前"
    } else {
        match rec.category.as_str() {
            "manual" => "手动",
            "auto" => "定时",
            "launch" => "进游戏",
            "exit" => "退游戏",
            "pre_restore" => "还原点",
            _ => "存档",
        }
    };

    // Header: title + meta + top-right icon actions
    col = col.child(
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(type_scale::SECTION))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.text)
                            .truncate()
                            .child(if super::is_trainer_guard(&rec.category, &rec.title) {
                                rec.title.clone()
                            } else {
                                display_title(rec).to_string()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .truncate()
                            .child(format!(
                                "{badge_text} · {}",
                                format_timestamp(rec.created_at)
                            )),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .id("detail-folder")
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .hover(|d| d.bg(p.surface_hover))
                            .tooltip(|w, cx| crate::shell::simple_tooltip("打开存档目录", w, cx))
                            .on_click(move |_, _, cx| folder(SaveAction::OpenVaultDir, cx))
                            .child(icon(IconName::FolderOpen, 14.0, p.text_secondary)),
                    )
                    .when(can_star, |d| {
                        let starred = rec.starred;
                        d.child(
                            div()
                                .id("save-detail-star")
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.0))
                                .hover(|s| s.bg(p.surface_hover))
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
                                .on_click(move |_, _, cx| cb_star(SaveAction::ToggleStar(id), cx))
                                .child(icon(
                                    if starred {
                                        IconName::StarFill
                                    } else {
                                        IconName::Star
                                    },
                                    14.0,
                                    if starred { p.amber } else { p.muted },
                                )),
                        )
                    }),
            ),
    );

    // Fixed 16:9 screenshot frame (kept even without screenshot to avoid layout jump)
    {
        let thumb_h = if wide_split {
            ((inspector_w - 28.0).max(200.0) * 9.0 / 16.0).round()
        } else {
            110.0
        };
        let thumb_box = div()
            .id("save-detail-thumb")
            .w_full()
            .h(px(thumb_h))
            .rounded(px(6.0))
            .bg(p.track)
            .border_1()
            .border_color(p.border_subtle)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center();
        let thumb_box = if let Some(image) = selected_thumb {
            thumb_box.child(img(image).size_full().object_fit(ObjectFit::Cover))
        } else {
            let (icon_name, title, tone) = if !rec.has_thumb {
                (IconName::Image, "暂无游戏截图", StateTone::Neutral)
            } else if thumb_failed {
                (IconName::ImageOff, "截图加载失败", StateTone::Error)
            } else {
                (IconName::LoaderCircle, "正在加载截图", StateTone::Loading)
            };
            thumb_box.child(state_message(icon_name, title, None, tone, p))
        };
        // A record with a thumbnail path can open the lightbox even while the
        // image is still decoding or after a load failure, so the lightbox can
        // show its loading/error placeholders and retry on the next open.
        let thumb_box = if rec.has_thumb {
            let cb_lb_click = Rc::clone(&cb);
            let cb_lb_key = Rc::clone(&cb);
            let lb_focus_click = lightbox_focus.clone();
            let lb_focus_key = lightbox_focus.clone();
            thumb_box
                .track_focus(lightbox_focus)
                .focus_visible(|s| s.border_color(p.accent))
                .hover(|s| s.border_color(p.accent))
                .on_click(move |_, window, cx| {
                    window.focus(&lb_focus_click, cx);
                    cb_lb_click(SaveAction::OpenLightbox(id), cx);
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                        cx.stop_propagation();
                        window.focus(&lb_focus_key, cx);
                        cb_lb_key(SaveAction::OpenLightbox(id), cx);
                    }
                })
        } else {
            thumb_box
        };
        col = col.child(thumb_box);
    }

    // Compact 2-line character summary
    let char_line = format_char_line(rec.char_name.as_deref(), rec.char_level);
    let playtime_str = rec.playtime_secs.map(format_playtime);
    let location_str = rec
        .location_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if char_line.is_some() || playtime_str.is_some() || location_str.is_some() {
        let mut summary = div().flex().flex_col().gap(px(4.0)).px(px(2.0));
        if char_line.is_some() || playtime_str.is_some() {
            summary = summary.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text)
                            .truncate()
                            .child(char_line.unwrap_or_default()),
                    )
                    .when_some(playtime_str, |d, pt| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_size(px(type_scale::META))
                                .text_color(p.text_secondary)
                                .child(pt),
                        )
                    }),
            );
        }
        if let Some(loc) = location_str {
            let loc_tip = loc.clone();
            summary = summary.child(
                div()
                    .id("save-detail-location")
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .tooltip(move |w, cx| crate::shell::simple_tooltip(loc_tip.clone(), w, cx))
                    .child(icon(IconName::MapPin, 12.0, p.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(type_scale::META))
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(loc),
                    ),
            );
        }
        col = col.child(summary);
    }

    // Inline note block: click anywhere to edit when allowed, auto-scrolls into view
    let note_card = div()
        .id("save-detail-note")
        .p(px(8.0))
        .rounded(px(6.0))
        .bg(p.bg)
        .border_1()
        .border_color(if is_editing {
            p.accent_border
        } else {
            p.border_subtle
        })
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when(can_edit_note && !is_editing, |d| {
            d.hover(|s| s.border_color(p.border_strong).bg(p.surface_hover))
                .on_click(move |_, _, cx| {
                    cb_edit(SaveAction::BeginNoteEdit(id), cx);
                })
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(type_scale::META))
                        .text_color(p.muted)
                        .child("备注"),
                )
                .when(can_edit_note && !is_editing, |d| {
                    d.child(
                        div()
                            .id("save-note-edit-btn")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(type_scale::META))
                            .text_color(p.accent_ink)
                            .child(icon(IconName::Pencil, 11.5, p.accent_ink))
                            .child("编辑"),
                    )
                }),
        )
        .child(if is_editing {
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .w_full()
                        .on_mouse_down_out(crate::shell::blur_input_on_outside_press(note_input))
                        .child(Input::new(note_input).with_size(Size::Small)),
                )
                .when_some(state.note_error.clone(), |d, err| {
                    d.child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.red)
                            .child(err),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(6.0))
                        .child(
                            footer_btn(
                                "save-note-cancel",
                                None,
                                "取消",
                                28.0,
                                FooterBtnTone::Secondary,
                                true,
                                None,
                                p,
                                move |_, cx| cb_cancel(SaveAction::CancelNoteEdit, cx),
                            )
                            .px(px(12.0)),
                        )
                        .child(
                            footer_btn(
                                "save-note-ok",
                                Some(IconName::Check),
                                "保存",
                                28.0,
                                FooterBtnTone::Primary,
                                true,
                                None,
                                p,
                                move |_, cx| cb_commit(SaveAction::CommitNote, cx),
                            )
                            .px(px(12.0)),
                        ),
                )
                .into_any_element()
        } else {
            let empty_text = if can_edit_note {
                "点击添加备注"
            } else {
                "暂无备注"
            };
            div()
                .text_size(px(type_scale::CONTROL))
                .text_color(if rec.note.trim().is_empty() {
                    p.muted
                } else {
                    p.text
                })
                .child(if rec.note.trim().is_empty() {
                    empty_text.to_string()
                } else {
                    rec.note.clone()
                })
                .into_any_element()
        });
    col = col.child(note_card);

    // Sticky bottom action bar: equal heights, easy to click
    let mut actions = div()
        .w_full()
        .flex_shrink_0()
        .pt(px(10.0))
        .border_t_1()
        .border_color(p.border_subtle)
        .flex()
        .flex_col()
        .gap(px(6.0));
    if !is_deleted {
        actions = actions
            .child(
                footer_btn(
                    "detail-restore",
                    Some(IconName::RotateCcw),
                    "还原此存档",
                    34.0,
                    FooterBtnTone::Primary,
                    can_restore,
                    None,
                    p,
                    move |_, cx| cb_restore(SaveAction::BeginRestore(id), cx),
                )
                .w_full(),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        footer_btn(
                            "detail-view",
                            Some(IconName::BookOpen),
                            "卷宗",
                            32.0,
                            FooterBtnTone::Secondary,
                            true,
                            Some(journal_focus),
                            p,
                            move |_, cx| cb_journal(SaveAction::OpenJournal(id), cx),
                        )
                        .flex_1()
                        .min_w_0()
                        .tooltip(|w, cx| crate::shell::simple_tooltip("查看角色卷宗", w, cx)),
                    )
                    .child(
                        footer_btn(
                            "detail-export",
                            Some(IconName::Download),
                            "导出",
                            32.0,
                            FooterBtnTone::Secondary,
                            true,
                            Some(export_focus),
                            p,
                            move |_, cx| export(SaveAction::ExportPickDir(id), cx),
                        )
                        .flex_1()
                        .min_w_0()
                        .tooltip(|w, cx| crate::shell::simple_tooltip("导出为独立存档文件", w, cx)),
                    )
                    .child(
                        footer_btn(
                            "detail-delete",
                            Some(IconName::Trash),
                            "删除",
                            32.0,
                            FooterBtnTone::DangerSubtle,
                            can_delete,
                            None,
                            p,
                            move |_, cx| cb_del(SaveAction::DeleteSnapshot(id), cx),
                        )
                        .flex_1()
                        .min_w_0()
                        .tooltip(|w, cx| crate::shell::simple_tooltip("移至回收站", w, cx)),
                    ),
            );
    } else {
        let row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(can_purge, |d| {
                d.child(
                    footer_btn(
                        "save-detail-purge",
                        Some(IconName::Trash),
                        "彻底删除",
                        34.0,
                        FooterBtnTone::DangerOutline,
                        true,
                        Some(purge_focus),
                        p,
                        move |_, cx| cb_purge(SaveAction::RequestPurge(id), cx),
                    )
                    .flex_1()
                    .min_w_0(),
                )
            })
            .child(
                footer_btn(
                    "save-detail-rescue",
                    Some(IconName::RotateCcw),
                    "救回存档",
                    34.0,
                    FooterBtnTone::Primary,
                    can_rescue,
                    None,
                    p,
                    move |_, cx| cb_rescue(SaveAction::RescueSnapshot(id), cx),
                )
                .flex_1()
                .min_w_0(),
            );
        actions = actions.child(row);
    }

    div()
        .p(px(14.0))
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .id("save-detail-info")
                .flex_1()
                .min_h_0()
                .pr(px(8.0))
                .track_scroll(detail_scroll)
                .overflow_y_scroll()
                .vertical_scrollbar(detail_scroll)
                .child(col),
        )
        .child(actions)
        .into_any_element()
}

fn render_confirm(c: &ConfirmState, in_world: bool, p: Palette, cb: ActionCb) -> impl IntoElement {
    let cb_ok = Rc::clone(&cb);
    let cb_cancel = Rc::clone(&cb);
    let cb_retry = Rc::clone(&cb);

    let mut col = div().flex().flex_col().gap(px(10.0)).child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(icon(IconName::ShieldCheck, 15.0, p.accent))
            .child(
                div()
                    .text_size(px(type_scale::BODY))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text)
                    .child(if c.is_rebuild() {
                        "重建存档"
                    } else {
                        "还原存档"
                    }),
            ),
    );

    if in_world {
        col = col.child(
            div()
                .p(px(8.0))
                .rounded_md()
                .bg(p.amber_soft)
                .border_1()
                .border_color(p.amber_border)
                .flex()
                .items_start()
                .gap(px(6.0))
                .child(
                    div()
                        .pt(px(2.0))
                        .flex_shrink_0()
                        .child(icon(IconName::TriangleAlert, 13.0, p.amber)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(type_scale::META))
                        .text_color(p.text_secondary)
                        .child("请先退回标题界面再还原，以免被游戏自动保存覆盖"),
                ),
        );
    }

    if c.loading {
        col = col.child(
            div()
                .py_4()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child("正在生成还原对比"),
        );
    } else if let Some(err) = &c.preview_error {
        col = col
            .child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.red)
                    .child(err.clone()),
            )
            .child(footer_btn(
                "save-confirm-retry-preview",
                Some(IconName::RefreshCw),
                "重试预览",
                32.0,
                FooterBtnTone::Secondary,
                true,
                None,
                p,
                move |_, cx| cb_retry(SaveAction::RetryRestore, cx),
            ));
    } else if let Some(prev) = &c.preview {
        // Card 1: Current live save
        let current_card = div()
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .child("当前存档"),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.amber)
                            .whitespace_nowrap()
                            .child("将被覆盖"),
                    ),
            )
            .child(if let Some(cur) = prev.current.as_ref() {
                let who = format_char_line(cur.char_name.as_deref(), cur.char_level)
                    .unwrap_or_else(|| "当前存档".to_string());
                let meta = join_non_empty([
                    cur.playtime_secs.map(format_playtime),
                    cur.location_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                ]);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(type_scale::CONTROL))
                            .text_color(p.text)
                            .truncate()
                            .child(who),
                    )
                    .when_some(meta, |d, m| {
                        d.child(
                            div()
                                .text_size(px(type_scale::META))
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(m),
                        )
                    })
                    .into_any_element()
            } else if let Some(err) = prev.current_error.as_deref() {
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.amber)
                    .child(err.to_string())
                    .into_any_element()
            } else {
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("暂无当前存档信息")
                    .into_any_element()
            });

        // Transition bar + compact delta summary
        let delta_summary = prev.delta.as_ref().map(summarize_restore_deltas);
        let transition_bar = div()
            .px(px(2.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child(icon(IconName::ChevronDown, 12.0, p.muted))
                    .child("还原为"),
            )
            .when_some(delta_summary, |d, summary| match summary {
                RestoreDeltaSummary::Changed(chips) => {
                    let mut row = d;
                    for (label, value) in chips {
                        row = row.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(p.track)
                                .border_1()
                                .border_color(p.border_subtle)
                                .text_size(px(type_scale::META))
                                .text_color(p.text_secondary)
                                .whitespace_nowrap()
                                .child(format!("{label} {value}")),
                        );
                    }
                    row
                }
                RestoreDeltaSummary::Unchanged => d.child(
                    div()
                        .text_size(px(type_scale::META))
                        .text_color(p.muted)
                        .child("角色进度无变化"),
                ),
                RestoreDeltaSummary::Empty => d,
            });

        let has_current = prev.current.is_some() || prev.current_error.is_some();

        // Card 2: Target snapshot
        let target_who = join_non_empty([
            format_char_line(prev.target.char_name.as_deref(), prev.target.char_level),
            prev.target.playtime_secs.map(format_playtime),
        ]);
        let target_card = div()
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.accent_border)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.accent_ink)
                            .child("目标快照"),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.muted)
                            .whitespace_nowrap()
                            .child(format_timestamp(prev.target.created_at)),
                    ),
            )
            .child(
                div()
                    .text_size(px(type_scale::CONTROL))
                    .text_color(p.text)
                    .truncate()
                    .child(display_title(&prev.target).to_string()),
            )
            .when_some(target_who, |d, line| {
                d.child(
                    div()
                        .text_size(px(type_scale::META))
                        .text_color(p.text_secondary)
                        .truncate()
                        .child(line),
                )
            });

        col = col
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when(has_current, |d| {
                        d.child(current_card).child(transition_bar)
                    })
                    .child(target_card),
            )
            .child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child(if c.is_rebuild() || !has_current {
                        "原存档文件不存在，将用此快照重建"
                    } else {
                        "还原前将自动备份当前存档，可撤销本次还原"
                    }),
            );
    }

    let footer = div()
        .w_full()
        .flex_shrink_0()
        .pt(px(10.0))
        .border_t_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            footer_btn(
                "save-confirm-cancel",
                None,
                "取消",
                34.0,
                FooterBtnTone::Secondary,
                !c.busy,
                None,
                p,
                move |_, cx| cb_cancel(SaveAction::CancelRestore, cx),
            )
            .flex_1()
            .min_w_0(),
        )
        .child(
            footer_btn(
                "save-confirm-ok",
                Some(IconName::Check),
                if c.busy { "正在还原" } else { "确认还原" },
                34.0,
                FooterBtnTone::Primary,
                c.can_confirm(),
                None,
                p,
                move |_, cx| cb_ok(SaveAction::ConfirmRestore, cx),
            )
            .flex_1()
            .min_w_0(),
        );

    div()
        .p(px(14.0))
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(col),
        )
        .child(footer)
}

fn render_success(s: &SuccessState, p: Palette, cb: ActionCb) -> impl IntoElement {
    let cb_undo = Rc::clone(&cb);
    let cb_done = Rc::clone(&cb);
    let can_undo = s.can_undo_restore();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(IconName::Check, 15.0, p.green))
                .child(
                    div()
                        .text_size(px(type_scale::BODY))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text)
                        .child(if s.is_rebuild() {
                            "存档已重建"
                        } else {
                            "还原完成"
                        }),
                ),
        )
        .child(
            div()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
                .child(format!("已恢复「{}」。", s.target_title)),
        )
        .when(can_undo, |d| {
            d.child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("已自动备份还原前的存档，可撤销本次还原。"),
            )
        });

    let footer = div()
        .w_full()
        .flex_shrink_0()
        .pt(px(10.0))
        .border_t_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(can_undo, |d| {
            d.child(
                footer_btn(
                    "save-success-undo",
                    Some(IconName::RotateCcw),
                    "撤销还原",
                    34.0,
                    FooterBtnTone::Secondary,
                    true,
                    None,
                    p,
                    move |_, cx| cb_undo(SaveAction::UndoRestore, cx),
                )
                .flex_1()
                .min_w_0(),
            )
        })
        .child(
            footer_btn(
                "save-success-done",
                Some(IconName::Check),
                "完成",
                34.0,
                FooterBtnTone::Primary,
                true,
                None,
                p,
                move |_, cx| cb_done(SaveAction::DismissRestoreResult, cx),
            )
            .flex_1()
            .min_w_0(),
        );

    div()
        .p(px(14.0))
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(footer)
}

fn render_error(e: &ErrorState, p: Palette, cb: ActionCb) -> impl IntoElement {
    let cb_retry = Rc::clone(&cb);
    let cb_rec = Rc::clone(&cb);
    let cb_back = Rc::clone(&cb);

    let body = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(IconName::CircleAlert, 15.0, p.red))
                .child(
                    div()
                        .text_size(px(type_scale::BODY))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.red)
                        .child("还原失败"),
                ),
        )
        .child(
            div()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
                .child(e.message.clone()),
        );

    let footer = div()
        .w_full()
        .flex_shrink_0()
        .pt(px(10.0))
        .border_t_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            footer_btn(
                "save-error-back",
                None,
                "返回",
                34.0,
                FooterBtnTone::Secondary,
                true,
                None,
                p,
                move |_, cx| cb_back(SaveAction::DismissRestoreResult, cx),
            )
            .flex_1()
            .min_w_0(),
        )
        .when(e.suggests_recycle(), |d| {
            d.child(
                footer_btn(
                    "save-error-recycle",
                    Some(IconName::Trash),
                    "去回收站",
                    34.0,
                    FooterBtnTone::Secondary,
                    true,
                    None,
                    p,
                    move |_, cx| cb_rec(SaveAction::GoToRecycle, cx),
                )
                .flex_1()
                .min_w_0(),
            )
        })
        .when(e.retryable, |d| {
            d.child(
                footer_btn(
                    "save-error-retry",
                    Some(IconName::RefreshCw),
                    "重试",
                    34.0,
                    FooterBtnTone::Primary,
                    true,
                    None,
                    p,
                    move |_, cx| cb_retry(SaveAction::RetryRestore, cx),
                )
                .flex_1()
                .min_w_0(),
            )
        });

    div()
        .p(px(14.0))
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(footer)
}

#[derive(Debug, PartialEq, Eq)]
enum RestoreDeltaSummary {
    Changed(Vec<(&'static str, String)>),
    Unchanged,
    Empty,
}

fn summarize_restore_deltas(delta: &RestoreDelta) -> RestoreDeltaSummary {
    let mut has_any = false;
    let mut chips = Vec::new();
    if let Some(lv) = delta.level_delta {
        has_any = true;
        if lv != 0 {
            chips.push(("等级", format_signed_i64(lv)));
        }
    }
    if let Some(pt) = delta.playtime_delta_secs {
        has_any = true;
        if pt != 0 {
            chips.push(("时长", format_signed_playtime(pt)));
        }
    }
    if let Some(r) = delta.runes_delta {
        has_any = true;
        if r != 0 {
            chips.push(("卢恩", format_signed_i64(r)));
        }
    }
    if !chips.is_empty() {
        RestoreDeltaSummary::Changed(chips)
    } else if has_any {
        RestoreDeltaSummary::Unchanged
    } else {
        RestoreDeltaSummary::Empty
    }
}

fn format_char_line(name: Option<&str>, level: Option<u32>) -> Option<String> {
    match (name.map(str::trim).filter(|s| !s.is_empty()), level) {
        (Some(n), Some(lv)) => Some(format!("{n} · Lv.{lv}")),
        (Some(n), None) => Some(n.to_string()),
        (None, Some(lv)) => Some(format!("Lv.{lv}")),
        (None, None) => None,
    }
}

fn join_non_empty<const N: usize>(parts: [Option<String>; N]) -> Option<String> {
    let joined: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect();
    (!joined.is_empty()).then(|| joined.join(" · "))
}

#[derive(Clone, Copy)]
enum FooterBtnTone {
    Primary,
    Secondary,
    DangerSubtle,
    DangerOutline,
}

type FooterClick = Rc<dyn Fn(&mut Window, &mut App)>;

#[allow(clippy::too_many_arguments)]
fn footer_btn(
    id: &'static str,
    ic: Option<IconName>,
    label: &'static str,
    height: f32,
    tone: FooterBtnTone,
    enabled: bool,
    focus: Option<&FocusHandle>,
    p: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let action: FooterClick = Rc::new(on_click);
    let (enabled_colors, hover_bg, active_bg, focus_border) = match tone {
        FooterBtnTone::Primary => (
            ControlColors {
                fg: p.primary_fg,
                icon: p.primary_fg,
                bg: p.accent,
                border: gpui_kit::transparent_black(),
            },
            p.accent_hover,
            p.accent_active,
            p.accent_ink,
        ),
        FooterBtnTone::Secondary => (
            ControlColors {
                fg: p.text,
                icon: p.text,
                bg: p.surface,
                border: p.border_strong,
            },
            p.surface_hover,
            p.surface_active,
            p.accent_ink,
        ),
        FooterBtnTone::DangerSubtle => (
            ControlColors {
                fg: p.red,
                icon: p.red,
                bg: p.surface,
                border: p.border_strong,
            },
            p.danger_soft,
            p.danger_soft,
            p.red,
        ),
        FooterBtnTone::DangerOutline => (
            ControlColors {
                fg: p.red,
                icon: p.red,
                bg: p.danger_soft,
                border: p.danger_border,
            },
            p.surface_hover,
            p.danger_soft,
            p.red,
        ),
    };
    let colors = control_colors(enabled, p, enabled_colors);
    let mut btn = div()
        .id(id)
        .h(px(height))
        .px(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .text_size(px(type_scale::CONTROL))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.fg)
        .whitespace_nowrap()
        .when_some(ic, |d, ic_name| d.child(icon(ic_name, 13.5, colors.icon)))
        .child(label);
    if enabled {
        btn = btn
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg));
        if let Some(fh) = focus {
            let fh_click = fh.clone();
            let fh_key = fh.clone();
            let a_click = Rc::clone(&action);
            let a_key = Rc::clone(&action);
            btn = btn
                .track_focus(fh)
                .focus_visible(move |s| s.border_color(focus_border))
                .on_click(move |_, window, cx| {
                    window.focus(&fh_click, cx);
                    a_click(window, cx);
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                        cx.stop_propagation();
                        window.focus(&fh_key, cx);
                        a_key(window, cx);
                    }
                });
        } else {
            btn = btn.on_click(move |_, window, cx| action(window, cx));
        }
    }
    btn
}

#[cfg(test)]
mod tests {
    use super::{RestoreDeltaSummary, format_char_line, summarize_restore_deltas};
    use gracevault_core::service::RestoreDelta;

    #[test]
    fn restore_delta_summary_collapses_zeros_and_keeps_changes() {
        let zero = RestoreDelta {
            level_delta: Some(0),
            playtime_delta_secs: Some(0),
            runes_delta: Some(0),
            death_delta: None,
            location_changed: false,
            is_regression: false,
        };
        assert_eq!(
            summarize_restore_deltas(&zero),
            RestoreDeltaSummary::Unchanged
        );

        let empty = RestoreDelta {
            level_delta: None,
            playtime_delta_secs: None,
            runes_delta: None,
            death_delta: None,
            location_changed: false,
            is_regression: false,
        };
        assert_eq!(summarize_restore_deltas(&empty), RestoreDeltaSummary::Empty);

        let changed = RestoreDelta {
            level_delta: Some(-3),
            playtime_delta_secs: Some(0),
            runes_delta: Some(5000),
            death_delta: None,
            location_changed: true,
            is_regression: true,
        };
        match summarize_restore_deltas(&changed) {
            RestoreDeltaSummary::Changed(chips) => {
                assert_eq!(chips.len(), 2);
                assert_eq!(chips[0].0, "等级");
                assert_eq!(chips[0].1, "-3");
                assert_eq!(chips[1].0, "卢恩");
                assert_eq!(chips[1].1, "+5000");
            }
            other => panic!("expected Changed, got {other:?}"),
        }
    }

    #[test]
    fn char_line_handles_missing_name_or_level() {
        assert_eq!(
            format_char_line(Some("W"), Some(216)).as_deref(),
            Some("W · Lv.216")
        );
        assert_eq!(format_char_line(Some("  "), Some(12)).as_deref(), Some("Lv.12"));
        assert_eq!(format_char_line(Some("Hero"), None).as_deref(), Some("Hero"));
        assert_eq!(format_char_line(None, None), None);
    }
}
