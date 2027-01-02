use crate::shell::type_scale;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gracevault_core::service::ProfileKey;
use gracevault_core::view_model::{TypeFilter, ViewKind};
use gracevault_model::AppState;

use crate::shell::{
    Palette, action_btn_focus, icon, menu_surface, seg_tab_count_focus, segmented_shell,
};

use super::{ActionCb, SaveAction};

#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    state: &AppState,
    profile_menu_open: bool,
    profile_menu_index: usize,
    clear_recycle_focus: &FocusHandle,
    view_tabs_focus: &[FocusHandle; 5],
    profile_focus: &FocusHandle,
    recycle_focus: &FocusHandle,
    import_focus: &FocusHandle,
    backup_focus: &FocusHandle,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let counts = state.output.counts.sidebar;
    let kind = state.view.kind;
    let busy = state.is_busy();
    let has_profile = state.active_profile.is_some();
    let can_save =
        has_profile && !busy && state.active_profile.as_ref().is_some_and(|pr| pr.on_disk);

    let mut view_seg = segmented_shell(p).h(px(34.0)).items_center();
    let filter = state.output.filter.unwrap_or(TypeFilter::All);
    let active = &state.view_inputs.active;
    let count = |tf: TypeFilter| {
        active
            .iter()
            .filter(|r| !r.deleted && r.category != "pre_restore" && tf.matches(&r.category))
            .count()
    };
    for (idx, (vk, tf, label, n)) in [
        (ViewKind::All, TypeFilter::All, "全部", counts.all),
        (
            ViewKind::All,
            TypeFilter::Manual,
            "手动",
            count(TypeFilter::Manual),
        ),
        (
            ViewKind::All,
            TypeFilter::Auto,
            "自动",
            count(TypeFilter::Auto),
        ),
        (
            ViewKind::All,
            TypeFilter::LaunchOrExit,
            "进退游戏",
            count(TypeFilter::LaunchOrExit),
        ),
        (ViewKind::Starred, TypeFilter::All, "收藏", counts.starred),
    ]
    .into_iter()
    .enumerate()
    {
        let click = cb.clone();
        view_seg = view_seg.child(seg_tab_count_focus(
            ("save-view-tab", idx),
            label,
            n,
            kind == vk && filter == tf,
            true,
            p,
            &view_tabs_focus[idx],
            move |cx| click(SaveAction::Filter(vk, tf), cx),
        ));
    }

    let profile_label = state
        .active_profile
        .as_ref()
        .map(|pr| {
            let prefix = if pr.is_readonly { "[只读] " } else { "" };
            format!("{prefix}{}", pr.display_name)
        })
        .unwrap_or_else(|| "未发现存档".to_string());

    let cb_menu = Rc::clone(&cb);
    let profile_focus_click = profile_focus.clone();
    let profile_btn = div()
        .relative()
        .child(
            div()
                .id("save-profile-trigger")
                .flex_shrink_0()
                .h(px(34.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(p.surface)
                .border_1()
                .border_color(if profile_menu_open {
                    p.accent_border
                } else {
                    p.border_strong
                })
                .track_focus(profile_focus)
                .focus(|s| s.bg(p.surface_hover).border_color(p.accent_ink))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text)
                .hover(|s| s.bg(p.surface_hover))
                .on_click(move |_, window, cx| {
                    window.focus(&profile_focus_click, cx);
                    cb_menu(SaveAction::ToggleProfileMenu, cx);
                })
                .child(icon(IconName::HardDrive, 14.0, p.muted))
                .child(
                    div()
                        .max_w(px(108.0))
                        .truncate()
                        .whitespace_nowrap()
                        .child(profile_label),
                )
                .child(icon(IconName::ChevronDown, 13.0, p.muted)),
        )
        .when(profile_menu_open, |d| {
            d.child(
                deferred(profile_dropdown(
                    state,
                    profile_menu_index,
                    p,
                    Rc::clone(&cb),
                ))
                .with_priority(2),
            )
        });

    let cb_save = Rc::clone(&cb);
    let import = cb.clone();
    let recycle_n = state
        .view_inputs
        .deleted
        .iter()
        .filter(|r| r.deleted)
        .count();
    let recycle_enabled = kind != ViewKind::Recycle && !busy;
    let recycle_focus_track = recycle_focus.clone();
    let recycle_focus_click = recycle_focus.clone();
    let recycle_focus_key = recycle_focus.clone();
    let recycle_cb = Rc::clone(&cb);
    let recycle_cb_key = Rc::clone(&cb);

    let top_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(view_seg)
                .child(profile_btn),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("save-recycle")
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .h(px(34.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(gpui_kit::transparent_black())
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(type_scale::CONTROL))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if recycle_enabled {
                            p.text_secondary
                        } else {
                            p.muted
                        })
                        .when(recycle_enabled, move |d| {
                            d.track_focus(&recycle_focus_track)
                                .focus(|s| {
                                    s.bg(p.surface_hover).border_color(p.accent_ink)
                                })
                                .hover(|s| s.bg(p.surface_hover))
                                .active(|s| s.bg(p.surface_active))
                                .on_click(move |_, window, cx| {
                                    window.focus(&recycle_focus_click, cx);
                                    recycle_cb(SaveAction::SetView(ViewKind::Recycle), cx)
                                })
                                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "enter"
                                        || event.keystroke.key == "space"
                                    {
                                        cx.stop_propagation();
                                        window.focus(&recycle_focus_key, cx);
                                        recycle_cb_key(
                                            SaveAction::SetView(ViewKind::Recycle),
                                            cx,
                                        );
                                    }
                                })
                        })
                        .child(icon(
                            IconName::Trash,
                            14.0,
                            if recycle_enabled {
                                p.muted
                            } else {
                                p.muted
                            },
                        ))
                        .child(format!("回收站 {recycle_n}")),
                )
                .child(div().w(px(1.0)).h(px(16.0)).bg(p.border))
                .child(action_btn_focus(
                    "save-import",
                    Some(IconName::Upload),
                    "导入存档",
                    has_profile && !busy,
                    p,
                    import_focus,
                    move |cx| import(SaveAction::ImportSave, cx),
                ))
                .child({
                    let mut btn = div()
                        .id("save-btn-now")
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .h(px(34.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(gpui_kit::transparent_black())
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(type_scale::CONTROL))
                        .font_weight(FontWeight::NORMAL);
                    if can_save {
                        let backup_focus_track = backup_focus.clone();
                        let backup_focus_click = backup_focus.clone();
                        let backup_focus_key = backup_focus.clone();
                        let cb_save_click = Rc::clone(&cb_save);
                        let cb_save_key = Rc::clone(&cb_save);
                        btn = btn
                            .bg(p.accent)
                            .text_color(p.primary_fg)
                            .track_focus(&backup_focus_track)
                            .focus(|s| {
                                s.bg(p.accent_hover).border_color(p.accent_ink)
                            })
                            .hover(|s| s.bg(p.accent_hover))
                            .active(|s| s.bg(p.accent_active))
                            .on_click(move |_, window, cx| {
                                window.focus(&backup_focus_click, cx);
                                cb_save_click(
                                    SaveAction::SaveCurrent { starred: false },
                                    cx,
                                );
                            })
                            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    || event.keystroke.key == "space"
                                {
                                    cx.stop_propagation();
                                    window.focus(&backup_focus_key, cx);
                                    cb_save_key(
                                        SaveAction::SaveCurrent { starred: false },
                                        cx,
                                    );
                                }
                            });
                    } else {
                        btn = btn.bg(p.track).text_color(p.muted);
                    }
                    btn.child(icon(
                        IconName::Save,
                        14.0,
                        if can_save { p.primary_fg } else { p.muted },
                    ))
                    .child("立即备份")
                })
        );
    let mut toolbar = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_2()
        .child(top_row);
    if kind == ViewKind::Recycle {
        let n = state
            .view_inputs
            .deleted
            .iter()
            .filter(|r| r.deleted)
            .count();
        let clear_focus_track = clear_recycle_focus.clone();
        let clear_focus_click = clear_recycle_focus.clone();
        let clear_focus_key = clear_recycle_focus.clone();
        let clear_cb_click = Rc::clone(&cb);
        let clear_cb_key = Rc::clone(&cb);
        toolbar = toolbar.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(type_scale::BODY))
                .child(format!("回收站 · {n} 条已删除"))
                .child(
                    div()
                        .id("clear-recycle")
                        .flex()
                        .items_center()
                        .gap_1()
                        .rounded_md()
                        .h(px(32.))
                        .px_3()
                        .text_size(px(type_scale::CONTROL))
                        .text_color(p.red)
                        .child(icon(IconName::Trash, 14., p.red))
                        .child("清空回收站")
                        .when(n == 0 || busy, |d| d.opacity(0.45))
                        .when(n > 0 && !busy, move |d| {
                            d.track_focus(&clear_focus_track)
                                .focus(|s| s.bg(p.danger_soft))
                                .hover(|s| s.bg(p.danger_soft))
                                .on_click(move |_, window, cx| {
                                    window.focus(&clear_focus_click, cx);
                                    clear_cb_click(SaveAction::RequestEmpty, cx);
                                })
                                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "enter"
                                        || event.keystroke.key == "space"
                                    {
                                        cx.stop_propagation();
                                        window.focus(&clear_focus_key, cx);
                                        clear_cb_key(SaveAction::RequestEmpty, cx);
                                    }
                                })
                        }),
                ),
        );
    }
    toolbar
}

fn profile_dropdown(
    state: &AppState,
    profile_menu_index: usize,
    p: Palette,
    cb: ActionCb,
) -> impl IntoElement {
    let profiles_len = state.profiles.len();
    let can_readonly = state.active_profile.as_ref().is_some_and(|pr| pr.on_disk);
    let readonly_index = profiles_len;
    let open_index = profiles_len + usize::from(can_readonly);
    let refresh_index = open_index + 1;
    let menu_len = refresh_index + 1;
    let focused_index = profile_menu_index.min(menu_len.saturating_sub(1));
    let readonly_focused = focused_index == readonly_index;
    let open_focused = focused_index == open_index;
    let refresh_focused = focused_index == refresh_index;
    let mut menu = menu_surface(p)
        .id("save-profile-menu")
        .absolute()
        .top(px(30.0))
        .left_0()
        .w(px(260.0))
        .occlude()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    if state.profiles.is_empty() {
        menu = menu.child(
            div()
                .px_2()
                .py_2()
                .text_size(px(type_scale::CONTROL))
                .text_color(p.muted)
                .child("未发现可用游戏存档"),
        );
    } else {
        for (idx, pr) in state.profiles.iter().enumerate() {
            let key = ProfileKey::new(pr.steam_id.clone(), pr.filename.clone());
            let selected = pr.is_active;
            let focused = focused_index == idx;
            let cb_sel = Rc::clone(&cb);
            let sub = if pr.on_disk {
                pr.filename.clone()
            } else {
                format!("{}（原文件已移除）", pr.filename)
            };
            menu = menu.child(
                div()
                    .id(("save-profile-opt", idx))
                    .px_2()
                    .py(px(5.0))
                    .rounded_md()
                    .border_1()
                    .border_color(if focused {
                        p.accent_border
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .bg(if selected {
                        p.accent_soft
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.text_color(p.text))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(move |_, _, cx| {
                        cb_sel(SaveAction::SelectProfile(key.clone()), cx);
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(type_scale::CONTROL))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .truncate()
                                    .child(pr.display_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(type_scale::CONTROL))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .when(selected, |d| d.child(icon(IconName::Check, 12.0, p.accent))),
            );
        }
    }

    let is_readonly = state
        .active_profile
        .as_ref()
        .is_some_and(|pr| pr.is_readonly);
    let cb_ro = Rc::clone(&cb);
    let cb_live = Rc::clone(&cb);
    let cb_ref = Rc::clone(&cb);

    menu.child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
        .when(can_readonly, |d| {
            d.child(
                div()
                    .id("save-toggle-readonly")
                    .px_2()
                    .h(px(30.0))
                    .rounded_md()
                    .border_1()
                    .border_color(if readonly_focused {
                        p.accent_border
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .when(readonly_focused, |d| d.bg(p.surface_hover))
                    .hover(|s| s.bg(p.surface_hover))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(type_scale::CONTROL))
                    .text_color(p.text)
                    .on_click(move |_, _, cx| cb_ro(SaveAction::ToggleProfileReadonly, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(IconName::Shield, 12.0, p.muted))
                            .child(if is_readonly {
                                "取消只读保护"
                            } else {
                                "设为只读（练 Boss）"
                            }),
                    )
                    .when(is_readonly, |d| {
                        d.child(icon(IconName::Check, 12.0, p.green))
                    }),
            )
        })
        .child(
            div()
                .id("save-open-live-dir")
                .px_2()
                .h(px(30.0))
                .rounded_md()
                .border_1()
                .border_color(if open_focused {
                    p.accent_border
                } else {
                    gpui_kit::transparent_black()
                })
                .when(open_focused, |d| d.bg(p.surface_hover))
                .hover(|s| s.bg(p.surface_hover))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
                .on_click(move |_, _, cx| cb_live(SaveAction::OpenLiveSaveDir, cx))
                .child(icon(IconName::FolderOpen, 12.0, p.muted))
                .child("打开游戏存档位置"),
        )
        .child(
            div()
                .id("save-refresh-profiles")
                .px_2()
                .h(px(30.0))
                .rounded_md()
                .border_1()
                .border_color(if refresh_focused {
                    p.accent_border
                } else {
                    gpui_kit::transparent_black()
                })
                .when(refresh_focused, |d| d.bg(p.surface_hover))
                .hover(|s| s.bg(p.surface_hover))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(type_scale::CONTROL))
                .text_color(p.text_secondary)
                .on_click(move |_, _, cx| cb_ref(SaveAction::RefreshProfiles, cx))
                .child(icon(IconName::RefreshCw, 12.0, p.muted))
                .child("重新扫描存档"),
        )
}
