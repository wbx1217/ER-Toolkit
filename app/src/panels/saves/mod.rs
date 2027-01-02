mod inspector;
mod list;
pub use list::SaveList;
pub mod modals;
mod toolbar;

use crate::shell::type_scale;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use gracevault_core::service::ProfileKey;
use gracevault_core::view_model::{TypeFilter, ViewKind};
use gracevault_model::AppState;

use crate::shell::{Palette, action_btn, icon};

pub use modals::render_save_modals;

fn is_trainer_guard(category: &str, title: &str) -> bool {
    use gracevault_core::service::TRAINER_GUARD_TITLE;
    category == "auto"
        && title
            .strip_prefix(TRAINER_GUARD_TITLE)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(" · "))
}

/// User intents emitted by the SaveVault panel and handled by `AppShell`.
#[derive(Debug, Clone)]
pub enum SaveAction {
    SetView(ViewKind),
    Filter(ViewKind, TypeFilter),
    RequestEmpty,
    ImportSave,
    ToggleProfileMenu,
    SelectProfile(ProfileKey),
    ToggleProfileReadonly,
    SaveCurrent { starred: bool },
    DismissBanner,
    SelectSnapshot(i64),

    ToggleStar(i64),
    BeginNoteEdit(i64),
    CommitNote,
    CancelNoteEdit,
    BeginRestore(i64),
    ConfirmRestore,
    CancelRestore,
    UndoRestore,
    DismissRestoreResult,
    RetryRestore,
    GoToRecycle,
    DeleteSnapshot(i64),
    RescueSnapshot(i64),
    RequestPurge(i64),
    ConfirmPurge,
    CancelPurge,
    OpenJournal(i64),
    SelectJournalChar(usize),
    RetryJournal,
    CloseJournal,
    OpenLightbox(i64),
    CloseLightbox,
    ExportPickDir(i64),
    ConfirmExportOverwrite,
    CancelExportOverwrite,
    OpenLiveSaveDir,
    OpenVaultDir,
    OpenSaveSettings,
    RetryVaultOpen,
    RefreshProfiles,
    BeginResizeInspector(f32),
}

pub struct SavePanelCtx<'a> {
    pub state: Option<&'a AppState>,
    pub init_error: Option<&'a str>,
    pub note_input: &'a Entity<InputState>,
    pub in_world: bool,
    pub profile_menu_open: bool,
    pub profile_menu_index: usize,
    pub list: &'a mut SaveList,
    pub generation: u64,
    pub selected_thumb: Option<Arc<Image>>,
    pub thumb_failed: bool,
    pub main_w: f32,
    pub inspector_w: f32,
    pub resizing_inspector: bool,
    pub journal_focus: &'a FocusHandle,
    pub export_focus: &'a FocusHandle,
    pub lightbox_focus: &'a FocusHandle,
    pub purge_focus: &'a FocusHandle,
    pub detail_scroll: &'a ScrollHandle,
    pub clear_recycle_focus: &'a FocusHandle,
    pub view_tabs_focus: &'a [FocusHandle; 5],
    pub profile_focus: &'a FocusHandle,
    pub recycle_focus: &'a FocusHandle,
    pub import_focus: &'a FocusHandle,
    pub backup_focus: &'a FocusHandle,
}

pub type ActionCb = Rc<dyn Fn(SaveAction, &mut App) + 'static>;

pub fn render(
    ctx: SavePanelCtx<'_>,
    p: Palette,
    on_action: impl Fn(SaveAction, &mut App) + 'static,
) -> impl IntoElement {
    let cb: ActionCb = Rc::new(on_action);

    let Some(state) = ctx.state else {
        let err_msg = ctx
            .init_error
            .unwrap_or("存档库尚未就绪，请检查目录权限后重试。")
            .to_string();
        let cb_retry = Rc::clone(&cb);
        let cb_cfg = Rc::clone(&cb);
        return div()
            .flex_1()
            .size_full()
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(440.0))
                    .max_w(relative(0.92))
                    .p_5()
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::CircleAlert, 16.0, p.red))
                            .child(
                                div()
                                    .text_size(px(type_scale::BODY))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.text)
                                    .child("存档库打开失败"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::META))
                            .text_color(p.text_secondary)
                            .child(err_msg),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(action_btn(
                                "save-retry-open",
                                Some(IconName::RefreshCw),
                                "重试打开",
                                true,
                                p,
                                move |cx| cb_retry(SaveAction::RetryVaultOpen, cx),
                            ))
                            .child(action_btn(
                                "save-open-cfg-err",
                                Some(IconName::Settings2),
                                "更改存档目录",
                                true,
                                p,
                                move |cx| cb_cfg(SaveAction::OpenSaveSettings, cx),
                            )),
                    ),
            )
            .into_any_element();
    };

    let pad_x = if ctx.main_w >= 560.0 { 20.0 } else { 12.0 };
    let wide_split = ctx.main_w >= 760.0;

    let mut root = div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .px(px(pad_x))
        .pt(px(14.0))
        .pb(px(16.0))
        .child(toolbar::render(
            state,
            ctx.profile_menu_open,
            ctx.profile_menu_index,
            ctx.clear_recycle_focus,
            ctx.view_tabs_focus,
            ctx.profile_focus,
            ctx.recycle_focus,
            ctx.import_focus,
            ctx.backup_focus,
            p,
            Rc::clone(&cb),
        ));

    if ctx.profile_menu_open {
        let cb_close = Rc::clone(&cb);
        root = root.child(
            deferred(
                div()
                    .id("save-profile-backdrop")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cb_close(SaveAction::ToggleProfileMenu, cx);
                    }),
            )
            .with_priority(1),
        );
    }

    if let Some(banner) = &state.banner {
        let cb_dismiss = Rc::clone(&cb);
        let (bg, border, fg) = match banner.tone {
            gracevault_model::BannerTone::Error => (p.danger_soft, p.danger_border, p.red),
            gracevault_model::BannerTone::Warning => (p.amber_soft, p.amber_border, p.amber),
            gracevault_model::BannerTone::Success => (p.green_soft, p.green_border, p.green),
            gracevault_model::BannerTone::Info => (p.accent_soft, p.border_strong, p.accent),
        };
        root = root.child(
            div()
                .flex_shrink_0()
                .px_3()
                .py(px(7.0))
                .rounded_md()
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(type_scale::META))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(fg)
                                .child(banner.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(type_scale::META))
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(banner.message.clone()),
                        ),
                )
                .child(
                    div()
                        .id("save-banner-dismiss")
                        .flex_shrink_0()
                        .p(px(2.0))
                        .rounded_sm()
                        .hover(|s| s.bg(p.surface_hover))
                        .tooltip(|w, cx| crate::shell::simple_tooltip("关闭提示", w, cx))
                        .on_click(move |_, _, cx| cb_dismiss(SaveAction::DismissBanner, cx))
                        .child(icon(IconName::X, 12.0, fg)),
                ),
        );
    }

    let list_el = list::render(state, ctx.list, ctx.generation, p, Rc::clone(&cb));
    let inspector_el = inspector::render(
        state,
        ctx.note_input,
        ctx.selected_thumb,
        ctx.thumb_failed,
        ctx.in_world,
        wide_split,
        ctx.inspector_w.min((ctx.main_w - 354.0).max(260.0)),
        ctx.journal_focus,
        ctx.export_focus,
        ctx.lightbox_focus,
        ctx.purge_focus,
        ctx.detail_scroll,
        p,
        Rc::clone(&cb),
    );

    let body = if wide_split {
        let cb_drag = Rc::clone(&cb);
        let resizing = ctx.resizing_inspector;
        let splitter = div()
            .id("save-splitter")
            .w(px(4.0))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                cb_drag(SaveAction::BeginResizeInspector(ev.position.x.into()), cx);
            })
            .child(
                div()
                    .w(px(if resizing { 2.0 } else { 1.0 }))
                    .h(relative(0.65))
                    .rounded_full()
                    .bg(if resizing { p.accent } else { p.border_subtle }),
            );
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .gap(px(4.0))
            .child(list_el)
            .child(splitter)
            .child(inspector_el)
    } else {
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(list_el)
            .child(inspector_el)
    };

    root.child(body).into_any_element()
}

#[cfg(test)]
mod hygiene_tests {
    use std::fs;
    use std::path::Path;

    #[test]
    fn saves_and_save_hud_follow_color_cursor_and_isolation_rules() {
        let app_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let saves_dir = app_src.join("panels").join("saves");
        let mut files = vec![app_src.join("desktop").join("save_hud.rs")];
        for entry in fs::read_dir(&saves_dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                files.push(p);
            }
        }
        for file in files {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let raw = fs::read_to_string(&file).unwrap();
            let code = raw.split("#[cfg(test)]").next().unwrap_or(&raw);
            assert!(
                !code.contains("rgb(0x") && !code.contains("rgba(0x"),
                "{name} contains hardcoded hex color literal"
            );
            assert!(
                !code.contains("cursor_pointer"),
                "{name} uses web cursor_pointer instead of native arrow cursor"
            );
            if file.starts_with(&saves_dir) {
                for line in code.lines() {
                    let t = line.trim();
                    assert!(
                        !t.starts_with("use crate::panels::")
                            || t.starts_with("use crate::panels::saves"),
                        "{name} has cross-panel import: {t}"
                    );
                }
            }
        }
    }
}
