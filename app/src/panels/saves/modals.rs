use crate::shell::type_scale;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_model::{
    AppState, ExportConfirmModal, JournalModal, PurgeConfirm, format_playtime, format_timestamp,
};

use crate::shell::{
    DialogTone, ModalSize, Palette, StateTone, action_btn, dialog_btn, modal_card_backdrop,
    modal_footer, seg_item, segmented_shell, state_message,
};

use super::{ActionCb, SaveAction};

pub fn render_save_modals(
    state: &AppState,
    empty_count: Option<usize>,
    lightbox_thumb: Option<Arc<Image>>,
    lightbox_thumb_failed: bool,
    focus: &FocusHandle,
    confirm_focus: &FocusHandle,
    p: Palette,
    on_action: impl Fn(SaveAction, &mut App) + 'static,
) -> Option<AnyElement> {
    let cb: ActionCb = Rc::new(on_action);
    if let Some(n) = empty_count {
        return Some(render_purge(None, n, focus, confirm_focus, p, cb).into_any_element());
    }
    if let Some(purge) = &state.purge_confirm {
        return Some(render_purge(Some(purge), 1, focus, confirm_focus, p, cb).into_any_element());
    }
    if let Some(exp) = &state.export_confirm {
        return Some(render_export_confirm(exp, focus, confirm_focus, p, cb).into_any_element());
    }
    if let Some(journal) = &state.journal {
        return Some(render_journal(journal, focus, p, cb).into_any_element());
    }
    if let Some(lb) = &state.lightbox {
        let rec = state.record(lb.snapshot_id);
        return Some(
            render_lightbox(rec, lightbox_thumb, lightbox_thumb_failed, focus, p, cb)
                .into_any_element(),
        );
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn overlay_card(
    id_prefix: &'static str,
    size: ModalSize,
    header_icon: IconName,
    icon_color: Hsla,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    p: Palette,
    on_close: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    modal_card_backdrop(
        id_prefix,
        size,
        header_icon,
        icon_color,
        title,
        body,
        None,
        p,
        on_close,
    )
}

fn render_purge(
    purge: Option<&PurgeConfirm>,
    count: usize,
    focus: &FocusHandle,
    confirm_focus: &FocusHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let cb_ok = Rc::clone(&cb);
    let cb_cancel = Rc::clone(&cb);
    let cb_close = Rc::clone(&cb);
    let content = div()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
.child(if purge.is_none(){ format!("将永久删除回收站中的 {count} 条备份，包括筛选后未显示的条目。保留上次还原前的存档。此操作无法撤销。") }else{ "此操作无法撤销，备份文件将从硬盘永久删除。".to_string() }),
        );
    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(content)
        .child(
            modal_footer(p)
                .justify_end()
                .child(
                    dialog_btn(
                        "save-purge-cancel",
                        "取消",
                        DialogTone::Secondary,
                        true,
                        p,
                        move |cx| {
                            cb_cancel(SaveAction::CancelPurge, cx);
                        },
                    )
                    .track_focus(focus),
                )
                .child(
                    dialog_btn(
                        "save-purge-ok",
                        if purge.is_some() { "彻底删除" } else { "全部删除" },
                        DialogTone::Danger,
                        true,
                        p,
                        move |cx| cb_ok(SaveAction::ConfirmPurge, cx),
                    )
                    .track_focus(confirm_focus),
                ),
        );

    overlay_card(
        "save-purge-modal",
        ModalSize::Compact,
        IconName::TriangleAlert,
        p.red,
        purge
            .map(|r| format!("彻底删除「{}」？", r.title))
            .unwrap_or_else(|| "清空回收站？".to_string()),
        body,
        p,
        move |cx| cb_close(SaveAction::CancelPurge, cx),
    )
}

fn render_export_confirm(
    exp: &ExportConfirmModal,
    focus: &FocusHandle,
    confirm_focus: &FocusHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let cb_ok = Rc::clone(&cb);
    let cb_cancel = Rc::clone(&cb);
    let cb_close = Rc::clone(&cb);
    let content = div()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
                .child("目标位置已存在同名文件。"),
        )
        .child(
            div()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child(exp.path.display().to_string()),
        );
    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(content)
        .child(
            modal_footer(p)
                .justify_end()
                .child(
                    dialog_btn(
                        "save-exp-cancel",
                        "取消",
                        DialogTone::Secondary,
                        true,
                        p,
                        move |cx| cb_cancel(SaveAction::CancelExportOverwrite, cx),
                    )
                    .track_focus(focus),
                )
                .child(dialog_btn(
                    "save-exp-ok",
                    "覆盖导出",
                    DialogTone::Primary,
                    true,
                    p,
                    move |cx| cb_ok(SaveAction::ConfirmExportOverwrite, cx),
                )
                .track_focus(confirm_focus)),
        );

    overlay_card(
        "save-export-modal",
        ModalSize::Compact,
        IconName::Download,
        p.accent,
        format!("覆盖「{}」？", exp.filename),
        body,
        p,
        move |cx| cb_close(SaveAction::CancelExportOverwrite, cx),
    )
}

fn render_journal(
    j: &JournalModal,
    focus: &FocusHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let cb_close = Rc::clone(&cb);
    let cb_btn = Rc::clone(&cb);
    let cb_retry = Rc::clone(&cb);
    let mut body = div()
        .flex_1()
        .min_h_0()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child(format!(
                    "{} · {} · {}",
                    j.snapshot_title,
                    j.filename,
                    format_timestamp(j.snapshot_created_at)
                )),
        );

    if j.loading {
        body = body.child(
            div()
                .py_6()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child("正在解析存档角色信息…"),
        );
    } else if let Some(err) = &j.error {
        body = body
            .child(
                div()
                    .text_size(px(type_scale::META))
                    .text_color(p.red)
                    .child(err.clone()),
            )
            .child(action_btn(
                "save-journal-retry",
                Some(IconName::RefreshCw),
                "重试",
                true,
                p,
                move |cx| cb_retry(SaveAction::RetryJournal, cx),
            ));
    } else if let Some(details) = &j.details {
        if details.characters.is_empty() {
            body = body.child(
                div()
                    .py_4()
                    .text_size(px(type_scale::META))
                    .text_color(p.muted)
                    .child("未解析到有效角色槽位。"),
            );
        } else {
            let mut slot_seg = segmented_shell(p);
            for (idx, ch) in details.characters.iter().enumerate() {
                let cb_ch = Rc::clone(&cb);
                let label = if ch.name.trim().is_empty() {
                    format!("角色 {}", ch.slot_index)
                } else {
                    format!("{} Lv.{}", ch.name, ch.level)
                };
                slot_seg = slot_seg.child(seg_item(
                    ("save-journal-ch", idx),
                    label,
                    j.selected_character == idx,
                    true,
                    p,
                    move |cx| cb_ch(SaveAction::SelectJournalChar(idx), cx),
                ));
            }
            body = body.child(slot_seg);

            if let Some(ch) = details.characters.get(j.selected_character) {
                let mut info = div()
                    .p_3()
                    .rounded_md()
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(14.0))
                            .text_size(px(type_scale::META))
                            .child(stat_chip("等级", format!("Lv.{}", ch.level), p))
                            .child(stat_chip("游玩时长", format_playtime(ch.playtime_secs), p))
                            .when_some(ch.runes, |d, r| {
                                d.child(stat_chip("卢恩", r.to_string(), p))
                            })
                            .when_some(ch.death_count, |d, dc| {
                                d.child(stat_chip("死亡次数", dc.to_string(), p))
                            })
                            .when(!ch.location_name.trim().is_empty(), |d| {
                                d.child(stat_chip("位置", ch.location_name.clone(), p))
                            }),
                    );

                if let Some(st) = &ch.stats {
                    info = info.child(
                        div()
                            .pt_1()
                            .border_t_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .flex_wrap()
                            .gap(px(10.0))
                            .text_size(px(type_scale::META))
                            .child(stat_chip("生命", st.vigor.to_string(), p))
                            .child(stat_chip("集中", st.mind.to_string(), p))
                            .child(stat_chip("耐力", st.endurance.to_string(), p))
                            .child(stat_chip("力气", st.strength.to_string(), p))
                            .child(stat_chip("灵巧", st.dexterity.to_string(), p))
                            .child(stat_chip("智力", st.intelligence.to_string(), p))
                            .child(stat_chip("信仰", st.faith.to_string(), p))
                            .child(stat_chip("感应", st.arcane.to_string(), p)),
                    );
                }

                let eq = &ch.equipment;
                if !eq.weapons.is_empty() || !eq.armor.is_empty() || !eq.talismans.is_empty() {
                    let mut eq_col = div()
                        .pt_1()
                        .border_t_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .text_size(px(type_scale::META));
                    if !eq.weapons.is_empty() {
                        let names = eq
                            .weapons
                            .iter()
                            .map(|w| w.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" / ");
                        eq_col = eq_col.child(eq_line("武器", names, p));
                    }
                    if !eq.armor.is_empty() {
                        let names = eq
                            .armor
                            .iter()
                            .map(|a| a.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" / ");
                        eq_col = eq_col.child(eq_line("护甲", names, p));
                    }
                    if !eq.talismans.is_empty() {
                        eq_col = eq_col.child(eq_line("护符", eq.talismans.join(" / "), p));
                    }
                    info = info.child(eq_col);
                }

                body = body.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .max_h(px(320.0))
                        .overflow_y_scrollbar()
                        .child(info),
                );
            }
        }
    }

    overlay_card(
        "save-journal-modal",
        ModalSize::Standard,
        IconName::BookOpen,
        p.accent,
        "角色详情",
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(body)
            .child(
                modal_footer(p).justify_end().child(
                    dialog_btn(
                        "save-journal-close",
                        "关闭",
                        DialogTone::Secondary,
                        true,
                        p,
                        move |cx| cb_btn(SaveAction::CloseJournal, cx),
                    )
                    .track_focus(focus),
                ),
            ),
        p,
        move |cx| cb_close(SaveAction::CloseJournal, cx),
    )
}

fn render_lightbox(
    rec: Option<&gracevault_core::storage::SnapshotRecord>,
    thumb: Option<Arc<Image>>,
    thumb_failed: bool,
    focus: &FocusHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let cb_close = Rc::clone(&cb);
    let cb_btn = Rc::clone(&cb);
    let meta = rec
        .map(gracevault_model::snapshot_meta)
        .unwrap_or_else(|| "游戏截图预览".to_string());
    let body = div()
        .flex_1()
        .min_h_0()
        .p_3()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(type_scale::META))
                .text_color(p.muted)
                .child(meta),
        )
        .child(
            div()
                .w_full()
                .flex_1()
                .min_h(px(160.0))
                .rounded_md()
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(if let Some(image) = thumb {
                    img(image)
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    let placeholder = match rec {
                        Some(rec) if !rec.has_thumb => state_message(
                            IconName::Image,
                            "暂无游戏截图",
                            None,
                            StateTone::Neutral,
                            p,
                        ),
                        Some(_) if thumb_failed => state_message(
                            IconName::ImageOff,
                            "截图加载失败",
                            Some("可稍后重新打开预览重试"),
                            StateTone::Error,
                            p,
                        ),
                        Some(_) => state_message(
                            IconName::LoaderCircle,
                            "正在加载截图",
                            Some("截图加载完成后会自动显示"),
                            StateTone::Loading,
                            p,
                        ),
                        None => state_message(
                            IconName::ImageOff,
                            "截图不可用",
                            Some("这条存档记录当前无法预览"),
                            StateTone::Error,
                            p,
                        ),
                    };
                    placeholder.into_any_element()
                }),
        );

    overlay_card(
        "save-lightbox-modal",
        ModalSize::Large,
        IconName::Image,
        p.accent,
        "截图预览",
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(body)
            .child(
                modal_footer(p).justify_end().child(
                    dialog_btn(
                        "save-lightbox-close",
                        "关闭",
                        DialogTone::Secondary,
                        true,
                        p,
                        move |cx| cb_btn(SaveAction::CloseLightbox, cx),
                    )
                    .track_focus(focus),
                ),
            ),
        p,
        move |cx| cb_close(SaveAction::CloseLightbox, cx),
    )
}

fn stat_chip(label: &'static str, value: String, p: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(div().text_color(p.muted).child(label))
        .child(
            div()
                .font_weight(FontWeight::NORMAL)
                .text_color(p.text)
                .child(value),
        )
}

fn eq_line(label: &'static str, value: String, p: Palette) -> impl IntoElement {
    div()
        .flex()
        .gap(px(8.0))
        .child(
            div()
                .flex_shrink_0()
                .w(px(36.0))
                .text_color(p.muted)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(p.text_secondary)
                .child(value),
        )
}
