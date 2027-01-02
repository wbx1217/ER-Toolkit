use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use gracevault_core::SystemClock;
use gracevault_core::service::{ProfileKey, ServiceConfig};
use gracevault_core::view_model::{TypeFilter, ViewKind};
use gracevault_model::{AppModel, ExportPick, SettingsSaveOutcome};

use crate::config;
use crate::panels::saves::SaveAction;
use crate::win32;

use super::{AppShell, SettingsTab};

pub(super) const KEEP_OPTIONS: [u32; 5] = [10, 20, 30, 50, 100];
pub(super) const INTERVAL_OPTIONS: [u32; 4] = [5, 10, 15, 30];

// Confirm the exact, unfiltered set again after dispatch. Never purge the pinned backup.
pub(crate) fn purge_confirmed_history(
    svc: &gracevault_core::service::AppService,
    key: &gracevault_core::service::ProfileKey,
    ids: &[i64],
) -> Result<(), String> {
    let data = svc.snapshot_data(key).map_err(|e| e.message)?;
    let deleted: std::collections::HashSet<_> = data
        .deleted
        .iter()
        .filter(|r| r.deleted)
        .map(|r| r.id)
        .collect();
    let requested: std::collections::HashSet<_> = ids.iter().copied().collect();
    if deleted != requested
        || requested.len() != ids.len()
        || data
            .restore_point
            .is_some_and(|r| requested.contains(&r.id))
    {
        return Err("回收站内容已变化，请重新确认".into());
    }
    for (n, &id) in ids.iter().enumerate() {
        svc.purge_snapshot(id)
            .map_err(|e| format!("已删除 {n} 条，清理中断。{}", e.message))?;
    }
    Ok(())
}

/// RAII guard for tracking background vault writes. Must be moved INTO the
/// `background_executor` closure so dropping it never depends on the UI thread
/// resuming (avoiding deadlock during synchronous exit draining).
pub(super) struct InFlightGuard(Arc<AtomicUsize>);

impl InFlightGuard {
    pub(super) fn acquire(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(counter))
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl AppShell {
    fn is_shutting_down(&self) -> bool {
        self.saves.switching || self.desktop.allow_close.load(Ordering::Acquire)
    }

    /// Sync background vault writes into the UI model.
    pub(super) fn sync_vault_from_service(&mut self, cx: &mut Context<Self>) {
        if self.is_shutting_down() || self.saves.refreshing {
            return;
        }
        let Some(m) = self.saves.save_model.as_ref() else {
            return;
        };
        if m.is_busy() {
            return;
        }
        let svc = m.service();
        let Some(ver) = svc.try_state_version() else {
            return;
        };
        if ver == self.saves.last_vault_version {
            return;
        }
        let Some(key) = m.active_key() else {
            return;
        };
        self.saves.refreshing = true;
        let source = svc.clone();
        let reader = source.clone();
        cx.spawn(async move |this, cx| {
            let lookup = key.clone();
            let result = cx
                .background_executor()
                .spawn(async move { reader.snapshot_data(&lookup) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.saves.refreshing = false;
                let Some(m) = shell.saves.save_model.as_mut() else {
                    return;
                };
                if shell.saves.switching
                    || m.is_busy()
                    || !m.service().same_instance(&source)
                    || m.active_key() != Some(key.clone())
                    || source.try_state_version() != Some(ver)
                {
                    return;
                }
                shell.saves.last_vault_version = ver;
                m.apply_background_reload(&key, result);
                shell.sync_tray();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn current_vault_dir_path(&self) -> PathBuf {
        if let Some(m) = &self.saves.save_model {
            return m.service().vault_dir();
        }
        config::resolve_vault_dir_with(
            config::env_vault_dir_override(),
            &self.saves.vault_dir,
            config::default_vault_dir(),
        )
    }

    fn update_vault_settings(
        &mut self,
        mutate: impl FnOnce(&mut AppModel),
    ) -> Option<SettingsSaveOutcome> {
        if self.is_shutting_down()
            || self.saves.pending_max_keep_prune.is_some()
            || self.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0
        {
            return None;
        }
        let m = self.saves.save_model.as_mut()?;
        if m.is_busy() || !m.open_settings() {
            return None;
        }
        mutate(m);
        let outcome = m.save_settings();
        if !matches!(outcome, SettingsSaveOutcome::NeedsPruneConfirm(_)) {
            m.force_close_settings();
            self.saves.last_vault_version = m.service().state_version();
        }
        Some(outcome)
    }

    pub(super) fn live_session_id(&self) -> Option<u64> {
        self.snap.ready().then_some(self.snap.telemetry.session_id)
    }

    pub(super) fn trigger_save_current(&mut self, starred: bool, cx: &mut Context<Self>) {
        self.trigger_save_current_with_feedback(starred, false, cx);
    }

    pub(super) fn trigger_save_current_with_feedback(
        &mut self,
        starred: bool,
        allow_hud: bool,
        cx: &mut Context<Self>,
    ) {
        if self.is_shutting_down() {
            return;
        }
        let dpi = self.last_scale_factor;
        let Some(model) = self.saves.save_model.as_mut() else {
            if allow_hud
                && (!win32::is_window_visible(self.ensure_hwnd())
                    || win32::elden_ring_foreground_client_rect().is_some())
            {
                crate::desktop::save_hud::show(
                    cx,
                    dpi,
                    "无法保存",
                    "存档库尚未就绪",
                    crate::desktop::save_hud::SaveHudTone::Error,
                );
            } else {
                self.feedback.error("存档库尚未就绪");
            }
            cx.notify();
            return;
        };
        let Some(job) = model.begin_save(starred) else {
            let reason = model
                .state
                .toast
                .as_ref()
                .map(|t| t.text.clone())
                .unwrap_or_else(|| "当前无法保存，请先进入存档页查看".into());
            model.clear_toast();
            if allow_hud
                && (!win32::is_window_visible(self.ensure_hwnd())
                    || win32::elden_ring_foreground_client_rect().is_some())
            {
                crate::desktop::save_hud::show(
                    cx,
                    dpi,
                    "当前无法保存",
                    "请确认已进入存档目录并有可用档案",
                    crate::desktop::save_hud::SaveHudTone::Info,
                );
            } else {
                self.feedback.error(reason);
            }
            cx.notify();
            return;
        };
        let svc = model.service().clone();
        let live_session = self.live_session_id();
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
        let job_bg = job.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let _guard = guard;
                    let thumb = crate::desktop::thumbnail::capture_game_thumbnail();
                    svc.save_current_with_options(
                        &job_bg.key,
                        job_bg.starred,
                        thumb.as_deref(),
                        live_session,
                    )
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let win_visible = win32::is_window_visible(shell.ensure_hwnd())
                    && win32::elden_ring_foreground_client_rect().is_none();
                let dpi = shell.last_scale_factor;
                if let Some(m) = shell.saves.save_model.as_mut() {
                    match res {
                        Ok(outcome) => {
                            let label = if job.starred {
                                "已保存并收藏"
                            } else {
                                "已保存存档"
                            };
                            let title = outcome.snapshot.title.clone();
                            m.finish_save(job, Ok(outcome));
                            shell.saves.last_vault_version = m.service().state_version();
                            m.clear_toast();
                            shell.sync_tray();
                            if allow_hud && !win_visible {
                                crate::desktop::save_hud::show(
                                    cx,
                                    dpi,
                                    label,
                                    title,
                                    crate::desktop::save_hud::SaveHudTone::Success,
                                );
                            } else {
                                shell.feedback.success(label);
                            }
                        }
                        Err(e) => {
                            let msg = e.message.clone();
                            m.finish_save(job, Err(e));
                            m.clear_toast();
                            shell.saves.last_vault_version = m.service().state_version();
                            shell.sync_tray();
                            if allow_hud && !win_visible {
                                crate::desktop::save_hud::show(
                                    cx,
                                    dpi,
                                    "保存失败",
                                    msg,
                                    crate::desktop::save_hud::SaveHudTone::Error,
                                );
                            } else {
                                shell.feedback.error(msg);
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn select_save_view_tab_index(
        &mut self,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let (kind, filter) = match index % 5 {
            0 => (ViewKind::All, TypeFilter::All),
            1 => (ViewKind::All, TypeFilter::Manual),
            2 => (ViewKind::All, TypeFilter::Auto),
            3 => (ViewKind::All, TypeFilter::LaunchOrExit),
            _ => (ViewKind::Starred, TypeFilter::All),
        };
        self.handle_save_action(SaveAction::Filter(kind, filter), cx);
    }

    pub(super) fn save_toolbar_control_enabled(&self, index: usize) -> bool {
        let Some(m) = self.saves.save_model.as_ref() else {
            return false;
        };
        match index {
            0..=4 => true,
            5 => true,
            6 => m.state.view.kind != ViewKind::Recycle && !m.is_busy(),
            7 => m.state.active_profile.is_some() && !m.is_busy(),
            8 => !m.is_busy()
                && m.state
                    .active_profile
                    .as_ref()
                    .is_some_and(|pr| pr.on_disk),
            _ => false,
        }
    }

    pub(super) fn save_toolbar_focus_index(&self, window: &Window) -> Option<usize> {
        if let Some(index) = self
            .save_view_tabs_focus
            .iter()
            .position(|handle| handle.is_focused(window))
        {
            return Some(index);
        }
        if self.save_profile_focus.is_focused(window) {
            return Some(5);
        }
        if self.save_recycle_focus.is_focused(window) {
            return Some(6);
        }
        if self.save_import_focus.is_focused(window) {
            return Some(7);
        }
        if self.save_backup_focus.is_focused(window) {
            return Some(8);
        }
        None
    }

    pub(super) fn next_save_toolbar_focus(&self, from: usize, forward: bool) -> Option<usize> {
        for step in 1..=9 {
            let index = if forward {
                (from + step) % 9
            } else {
                (from + 9 - step) % 9
            };
            if self.save_toolbar_control_enabled(index) {
                return Some(index);
            }
        }
        None
    }

    pub(super) fn focus_save_toolbar_control(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = match index {
            0..=4 => self.save_view_tabs_focus[index % 5].clone(),
            5 => self.save_profile_focus.clone(),
            6 => self.save_recycle_focus.clone(),
            7 => self.save_import_focus.clone(),
            _ => self.save_backup_focus.clone(),
        };
        window.focus(&focus, cx);
    }

    pub(super) fn save_profile_menu_len(&self) -> usize {
        let Some(m) = self.saves.save_model.as_ref() else {
            return 0;
        };
        let can_readonly = m
            .state
            .active_profile
            .as_ref()
            .is_some_and(|pr| pr.on_disk);
        m.state.profiles.len() + usize::from(can_readonly) + 2
    }

    pub(super) fn activate_save_profile_menu_index(
        &mut self,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let action = match self.saves.save_model.as_ref() {
            None => {
                self.saves.profile_menu_open = false;
                return;
            }
            Some(m) => {
                let profiles_len = m.state.profiles.len();
                let can_readonly = m
                    .state
                    .active_profile
                    .as_ref()
                    .is_some_and(|pr| pr.on_disk);
                if index < profiles_len {
                    let pr = &m.state.profiles[index];
                    SaveAction::SelectProfile(ProfileKey::new(
                        pr.steam_id.clone(),
                        pr.filename.clone(),
                    ))
                } else {
                    let offset = index - profiles_len;
                    if can_readonly && offset == 0 {
                        SaveAction::ToggleProfileReadonly
                    } else if offset == usize::from(can_readonly) {
                        SaveAction::OpenLiveSaveDir
                    } else {
                        SaveAction::RefreshProfiles
                    }
                }
            }
        };
        self.saves.profile_menu_open = false;
        self.handle_save_action(action, cx);
    }

    pub(super) fn handle_save_action(&mut self, action: SaveAction, cx: &mut Context<Self>) {
        if self.is_shutting_down() {
            return;
        }
        if self.saves.empty_bin.is_some()
            && !matches!(action, SaveAction::ConfirmPurge | SaveAction::CancelPurge)
        {
            return;
        }

        match action {
            SaveAction::ImportSave => self.pick_backup(cx),
            SaveAction::RequestEmpty => {
                let mut opened = false;
                if let Some(m) = self.saves.save_model.as_ref()
                    && m.state.view.kind == ViewKind::Recycle
                    && !m.is_busy()
                {
                    let ids: Vec<_> = m
                        .state
                        .view_inputs
                        .deleted
                        .iter()
                        .filter(|r| r.deleted && !m.state.is_restore_point(r.id))
                        .map(|r| r.id)
                        .collect();
                    if !ids.is_empty() {
                        self.saves.empty_bin = Some(ids);
                        opened = true;
                    }
                }
                if opened {
                    self.modal_return_focus = Some(self.clear_recycle_focus.clone());
                }
            }

            SaveAction::SetView(kind) => {
                self.saves.profile_menu_open = false;
                if kind == ViewKind::Recycle && !self.search_query.is_empty() {
                    self.search_query.clear();
                    self.pending_sync_search = true;
                }
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.set_view(kind);
                }
            }
            SaveAction::Filter(kind, tf) => {
                self.saves.profile_menu_open = false;
                if let Some(m) = self.saves.save_model.as_mut() {
                    if m.state.view.kind != kind {
                        m.set_view(kind);
                    }
                    m.set_type_filter(tf);
                }
            }
            SaveAction::ToggleProfileMenu => {
                let opening = !self.saves.profile_menu_open;
                self.saves.profile_menu_open = opening;
                if opening {
                    self.saves.profile_menu_index = self
                        .saves
                        .save_model
                        .as_ref()
                        .and_then(|m| m.state.profiles.iter().position(|pr| pr.is_active))
                        .unwrap_or(0);
                }
            }
            SaveAction::SelectProfile(key) => {
                self.saves.profile_menu_open = false;
                self.feedback.clear_actions();
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.select_profile(&key);
                    self.saves.last_vault_version = m.service().state_version();
                }
                self.sync_tray();
            }
            SaveAction::ToggleProfileReadonly => {
                self.saves.profile_menu_open = false;
                let Some(m) = self.saves.save_model.as_mut() else {
                    return;
                };
                if let Some(job) = m.toggle_readonly() {
                    let svc = m.service().clone();
                    let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
                    let job_bg = job.clone();
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                let _guard = guard;
                                svc.set_profile_readonly(&job_bg.key, job_bg.desired)
                            })
                            .await;
                        let _ = this.update(cx, |shell, cx| {
                            if let Some(m) = shell.saves.save_model.as_mut() {
                                m.finish_toggle_readonly(job, res);
                                shell.saves.last_vault_version = m.service().state_version();
                            }
                            shell.sync_tray();
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            SaveAction::SaveCurrent { starred } => {
                self.saves.profile_menu_open = false;
                self.trigger_save_current(starred, cx);
                return;
            }
            SaveAction::DismissBanner => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.dismiss_banner();
                }
            }
            SaveAction::SelectSnapshot(id) => {
                self.saves.profile_menu_open = false;
                if let Some(m) = self.saves.save_model.as_mut() {
                    self.saves.history.select(m, id);
                }
            }

            SaveAction::ToggleStar(id) => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    if m.toggle_star(id) {
                        m.clear_toast();
                    }
                    self.saves.last_vault_version = m.service().state_version();
                }
                self.sync_tray();
            }
            SaveAction::BeginNoteEdit(id) => {
                let existing = self
                    .saves
                    .save_model
                    .as_ref()
                    .and_then(|m| m.state.record(id))
                    .map(|r| r.note.clone())
                    .unwrap_or_default();
                if let Some(m) = self.saves.save_model.as_mut()
                    && m.begin_note_edit(id)
                {
                    self.saves.pending_note_seed = Some(existing);
                    self.saves.pending_scroll_note = true;
                }
            }
            SaveAction::CommitNote => {
                let text = self.saves.note_input.read(cx).value().to_string();
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.commit_note(&text);
                    if m.state.note_error.is_some() {
                        self.saves.pending_scroll_note = true;
                    }
                    self.saves.last_vault_version = m.service().state_version();
                }
                self.sync_tray();
            }
            SaveAction::CancelNoteEdit => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.cancel_note_edit();
                }
            }
            SaveAction::BeginRestore(id) => {
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.begin_restore_preview(id)
                {
                    self.run_preview_job(job, cx);
                }
            }
            SaveAction::ConfirmRestore => {
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.begin_restore_confirm()
                {
                    self.run_restore_job(job, cx);
                }
            }
            SaveAction::CancelRestore => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.cancel_confirm();
                }
            }
            SaveAction::UndoRestore => {
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.begin_undo_restore()
                {
                    self.run_restore_job(job, cx);
                }
            }
            SaveAction::DismissRestoreResult => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    if m.state.success_state().is_some() {
                        m.success_done();
                    } else {
                        m.back_to_detail();
                    }
                }
            }
            SaveAction::RetryRestore => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    let job = if m.state.confirm_state().is_some() {
                        m.retry_preview()
                    } else {
                        m.retry_restore()
                    };
                    if let Some(j) = job {
                        self.run_preview_job(j, cx);
                    }
                }
            }
            SaveAction::GoToRecycle => {
                if !self.search_query.is_empty() {
                    self.search_query.clear();
                    self.pending_sync_search = true;
                }
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.go_to_recycle();
                }
            }
            SaveAction::DeleteSnapshot(id) => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.delete_snapshot(id);
                    self.saves.last_vault_version = m.service().state_version();
                }
                self.sync_tray();
            }
            SaveAction::RescueSnapshot(id) => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.rescue_snapshot(id);
                    self.saves.last_vault_version = m.service().state_version();
                }
                self.sync_tray();
            }
            SaveAction::RequestPurge(id) => {
                let opened = self
                    .saves
                    .save_model
                    .as_mut()
                    .is_some_and(|m| m.open_purge_confirm(id));
                if opened {
                    self.modal_return_focus = Some(self.save_purge_focus.clone());
                }
            }
            SaveAction::ConfirmPurge => {
                if let Some(ids) = self.saves.empty_bin.take() {
                    self.empty_recycle_bin(ids, cx);
                    cx.notify();
                    return;
                }
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.confirm_purge()
                {
                    let svc = m.service().clone();
                    let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                let _guard = guard;
                                svc.purge_snapshot(job.snapshot_id)
                            })
                            .await;
                        let _ = this.update(cx, |shell, cx| {
                            if let Some(m) = shell.saves.save_model.as_mut() {
                                m.finish_purge(job, res);
                                shell.saves.last_vault_version = m.service().state_version();
                            }
                            shell.sync_tray();
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            SaveAction::CancelPurge => {
                self.saves.empty_bin = None;
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.cancel_purge_confirm();
                }
            }
            SaveAction::OpenJournal(id) => {
                let mut opened = false;
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.open_journal_for(id)
                {
                    self.run_journal_job(job, cx);
                    opened = true;
                }
                if opened {
                    self.modal_return_focus = Some(self.save_journal_focus.clone());
                }
            }
            SaveAction::SelectJournalChar(idx) => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.journal_select_character(idx);
                }
            }
            SaveAction::RetryJournal => {
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.journal_retry()
                {
                    self.run_journal_job(job, cx);
                }
            }
            SaveAction::CloseJournal => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.close_journal();
                }
            }
            SaveAction::OpenLightbox(id) => {
                let mut opened = false;
                if let Some(m) = self.saves.save_model.as_mut()
                    && m.open_lightbox(id)
                {
                    self.ensure_thumb_loaded(id, cx);
                    opened = true;
                }
                if opened {
                    self.modal_return_focus = Some(self.save_lightbox_focus.clone());
                }
            }
            SaveAction::CloseLightbox => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.close_lightbox();
                }
            }
            SaveAction::ExportPickDir(id) => {
                let Some(m) = self.saves.save_model.as_mut() else {
                    return;
                };
                if m.state.selected_id() != Some(id) {
                    m.select(id);
                }
                let Some(pick) = m.begin_export_select() else {
                    return;
                };
                let hwnd = self.ensure_hwnd();
                cx.spawn(async move |this, cx| {
                    let picked = cx
                        .background_executor()
                        .spawn(async move { win32::pick_folder(hwnd, "选择存档导出目录") })
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        if shell.is_shutting_down() {
                            return;
                        }
                        if let Some(dest) = picked {
                            shell.start_export_to_dir(pick, dest, cx);
                        } else if let Some(m) = shell.saves.save_model.as_mut() {
                            m.cancel_export_select();
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            SaveAction::ConfirmExportOverwrite => {
                if let Some(m) = self.saves.save_model.as_mut()
                    && let Some(job) = m.confirm_export_overwrite()
                {
                    self.run_export_job(job, cx);
                }
            }
            SaveAction::CancelExportOverwrite => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.cancel_export_confirm();
                }
            }
            SaveAction::OpenLiveSaveDir => {
                self.saves.profile_menu_open = false;
                let dir = self
                    .saves
                    .save_model
                    .as_ref()
                    .and_then(|m| m.state.active_profile.as_ref())
                    .map(|p| config::default_save_root().join(&p.steam_id))
                    .unwrap_or_else(config::default_save_root);
                if let Err(err) = win32::open_folder_in_explorer(&dir) {
                    self.feedback.error(err);
                }
            }
            SaveAction::OpenVaultDir => {
                let dir = self.current_vault_dir_path();
                if let Err(err) = win32::open_folder_in_explorer(&dir) {
                    self.feedback.error(err);
                }
            }
            SaveAction::BeginResizeInspector(start_x) => {
                self.saves.resizing_inspector = Some((start_x, self.saves.inspector_w));
            }
            SaveAction::OpenSaveSettings => {
                self.saves.profile_menu_open = false;
                self.open_settings_modal_tab(SettingsTab::Saves, cx);
                return;
            }
            SaveAction::RetryVaultOpen => {
                let target = self.current_vault_dir_path();
                self.apply_vault_dir_switch(Some(target), false, cx);
                return;
            }
            SaveAction::RefreshProfiles => {
                self.saves.profile_menu_open = false;
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.refresh();
                    self.saves.last_vault_version = m.service().state_version();
                    self.feedback.success("已重新扫描存档");
                }
                self.sync_tray();
            }
        }
        self.collect_feedback();
        cx.notify();
    }

    fn empty_recycle_bin(&mut self, ids: Vec<i64>, cx: &mut Context<Self>) {
        let Some(m) = self.saves.save_model.as_ref() else {
            return;
        };
        let Some(key) = m.active_key() else { return };
        if m.is_busy()
            || m.state.view.kind != ViewKind::Recycle
            || self.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0
        {
            self.feedback.error("存档正在使用，请稍后再试");
            return;
        }
        let svc = m.service().clone();
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
        self.saves.switching = true;
        cx.spawn(async move |this, cx| {
            let lookup = key.clone();
            let (result, data) = cx
                .background_executor()
                .spawn(async move {
                    let _guard = guard;
                    let result = purge_confirmed_history(&svc, &lookup, &ids);
                    (result, svc.snapshot_data(&lookup))
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.saves.switching = false;
                if let Some(m) = shell.saves.save_model.as_mut() {
                    let loaded = data.is_ok();
                    m.apply_background_reload(&key, data);
                    shell.desktop.thumb_cache.clear();
                    if !loaded {
                        shell.feedback.error("未能刷新列表，请重新打开存档管理");
                    } else if let Err(message) = result {
                        shell.feedback.error(message);
                    } else {
                        shell.feedback.success("已清空回收站");
                    }
                }
                shell.sync_tray();
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_backup(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.saves.save_model.as_ref() else {
            return;
        };
        let Some(key) = model.active_key() else {
            return;
        };
        let svc = model.service().clone();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("导入当前账号的 .sl2 文件为新备份".into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match picker.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => {
                    let _ = this.update(cx, |shell, cx| {
                        shell.feedback.error("无法打开文件选择窗口");
                        cx.notify();
                    });
                    return;
                }
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |shell, cx| {
                if shell.is_shutting_down() {
                    return;
                }
                let Some(m) = shell.saves.save_model.as_ref() else {
                    return;
                };
                if m.active_key().as_ref() != Some(&key)
                    || !m.service().same_instance(&svc)
                    || m.is_busy()
                    || m.state.has_blocking_overlay()
                    || m.state.note_editing.is_some()
                    || shell.saves.refreshing
                    || shell.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0
                    || !shell.saves.vault_handle.try_suspend()
                {
                    shell.feedback.error("存档正在使用或已切换，请重新选择文件");
                    cx.notify();
                    return;
                }
                // Reserve the vault until the new manual snapshot is committed and reloaded.
                shell.saves.switching = true;
                let guard = InFlightGuard::acquire(&shell.saves.in_flight_vault_jobs);
                cx.spawn(async move |this, cx| {
                    let source = svc.clone();
                    let profile = key.clone();
                    let (result, data) = cx
                        .background_executor()
                        .spawn(async move {
                            let _guard = guard;
                            let result =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    crate::save_import::import(&source, &profile, &path)
                                }))
                                .unwrap_or(Err("导入中断，请检查备份列表"));
                            (result, source.snapshot_data(&profile))
                        })
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        shell.saves.switching = false;
                        shell.saves.vault_handle.set(Some(svc));
                        if let Some(m) = shell.saves.save_model.as_mut() {
                            let loaded = data.is_ok();
                            m.apply_background_reload(&key, data);
                            match result {
                                Ok(id) if loaded => {
                                    shell.search_query.clear();
                                    shell.pending_sync_search = true;
                                    m.set_query("");
                                    m.set_view(ViewKind::All);
                                    m.set_type_filter(gracevault_core::view_model::TypeFilter::All);
                                    m.select(id);
                                    shell.feedback.success("已导入为新备份，游戏存档未更改");
                                }
                                Ok(_) => shell.feedback.error("已导入，请重新打开存档列表"),
                                Err(msg) => shell.feedback.error(msg),
                            }
                        }
                        shell.sync_tray();
                        cx.notify();
                    });
                })
                .detach();
                cx.notify();
            });
        })
        .detach();
    }

    fn run_preview_job(&mut self, job: gracevault_model::PreviewJob, cx: &mut Context<Self>) {
        let Some(svc) = self.saves.save_model.as_ref().map(|m| m.service().clone()) else {
            return;
        };
        let live_session = self.live_session_id();
        let job_bg = job.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    svc.preview_restore_for_session(&job_bg.key, job_bg.target_id, live_session)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Some(m) = shell.saves.save_model.as_mut() {
                    m.finish_restore_preview(job, res);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_restore_job(&mut self, job: gracevault_model::RestoreJob, cx: &mut Context<Self>) {
        let Some(svc) = self.saves.save_model.as_ref().map(|m| m.service().clone()) else {
            return;
        };
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
        let live_session = self.live_session_id();
        let pause = self.client.pause_for_restore();
        cx.spawn(async move |this, cx| {
            let job_clone = job.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    let _guard = guard;
                    let _pause = pause;
                    _pause.wait().map_err(|e|gracevault_core::service::ServiceError::new(gracevault_core::service::ErrorKind::InvalidInput,e))?;
                    if matches!(job_clone.mode,gracevault_model::RestoreMode::Restore){
                        crate::save_import::verify_restore(&svc,&job_clone.key,job_clone.target_id)?;
                    }
                    match job_clone.mode {
                        gracevault_model::RestoreMode::Restore => svc.restore_for_session(
                            &job_clone.key,
                            job_clone.target_id,
                            job_clone.confirm.as_ref(),
                            live_session,
                        ),
                        gracevault_model::RestoreMode::Undo { bound_rp_id } => svc
                            .undo_restore_for_session(
                                &job_clone.key,
                                bound_rp_id,
                                job_clone.confirm.as_ref(),
                                live_session,
                            ),
                    }
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let repreview = shell.saves.save_model.as_mut().map(|m| {
                    let undo = matches!(job.mode, gracevault_model::RestoreMode::Undo { .. });
                    let out = m.finish_restore(job, res);
                    if matches!(out, gracevault_model::RestoreFinish::Success) {
                        let bound = m.state.success_state().and_then(|s| s.bound_rp_id);
                        shell.feedback.restored(undo, bound);
                    } else if matches!(out, gracevault_model::RestoreFinish::Error)
                        && let Some(error) = m.state.error_state()
                    {
                        shell.feedback.error(error.message.clone());
                    }
                    shell.saves.last_vault_version = m.service().state_version();
                    out
                });
                shell.sync_tray();
                if let Some(gracevault_model::RestoreFinish::Repreview(pj)) = repreview {
                    shell.run_preview_job(pj, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_journal_job(&mut self, job: gracevault_model::JournalJob, cx: &mut Context<Self>) {
        let Some(svc) = self.saves.save_model.as_ref().map(|m| m.service().clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { svc.inspect_snapshot(job.snapshot_id) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Some(m) = shell.saves.save_model.as_mut() {
                    m.finish_journal(&job, res);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_export_to_dir(&mut self, pick: ExportPick, dest: PathBuf, cx: &mut Context<Self>) {
        let Some(m) = self.saves.save_model.as_mut() else {
            return;
        };
        let svc = m.service().clone();
        let target_res = svc.export_target_path(pick.snapshot_id, &dest);
        match target_res {
            Ok(target_path) => {
                let exists = target_path.exists();
                let start = m.begin_export_target(&pick, dest, target_path, exists);
                match start {
                    gracevault_model::ExportStart::Started(job) => self.run_export_job(job, cx),
                    gracevault_model::ExportStart::NeedsConfirm => {
                        self.modal_return_focus = Some(self.save_export_focus.clone());
                    }
                    gracevault_model::ExportStart::Unavailable => {}
                }
            }
            Err(e) => {
                m.cancel_export_select();
                self.feedback.error(e.message);
            }
        }
    }

    fn run_export_job(&mut self, job: gracevault_model::ExportJob, cx: &mut Context<Self>) {
        let Some(svc) = self.saves.save_model.as_ref().map(|m| m.service().clone()) else {
            return;
        };
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
        let dest_bg = job.dest.clone();
        let snap_id_bg = job.snapshot_id;
        let overwrite_bg = job.overwrite;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let _guard = guard;
                    svc.export_snapshot(snap_id_bg, &dest_bg, overwrite_bg)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Some(m) = shell.saves.save_model.as_mut() {
                    match m.finish_export(&job, res) {
                        gracevault_model::ExportFinish::Success { filename, .. } => {
                            m.clear_toast();
                            shell.feedback.exported(filename, job.dest.clone());
                        }
                        gracevault_model::ExportFinish::Failed(_) => {}
                        gracevault_model::ExportFinish::Ignored => {}
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn pick_and_switch_vault_dir(&mut self, cx: &mut Context<Self>) {
        if self.saves.picking_vault_dir || self.is_shutting_down() {
            return;
        }
        if config::env_vault_dir_override().is_some() {
            self.saves.vault_switch_error =
                Some("当前由环境变量指定存档目录，清除后重启才能切换".into());
            cx.notify();
            return;
        }
        self.saves.picking_vault_dir = true;
        self.saves.vault_switch_error = None;
        let hwnd = self.ensure_hwnd();
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { win32::pick_folder(hwnd, "选择存档目录") })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.saves.picking_vault_dir = false;
                if let Some(dir) = picked {
                    shell.apply_vault_dir_switch(Some(dir), true, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn apply_vault_dir_switch(
        &mut self,
        custom_dir: Option<PathBuf>,
        persist_on_success: bool,
        cx: &mut Context<Self>,
    ) {
        if self.is_shutting_down() {
            return;
        }
        if persist_on_success && config::env_vault_dir_override().is_some() {
            self.saves.vault_switch_error =
                Some("当前由环境变量指定存档目录，清除后重启才能切换".into());
            cx.notify();
            return;
        }
        if self.saves.save_model.as_ref().is_some_and(|m| {
            m.is_busy()
                || m.state.has_blocking_overlay()
                || m.state.profile_menu.readonly_busy
                || m.state.note_editing.is_some()
        }) || self.saves.pending_max_keep_prune.is_some()
            || self.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0
        {
            self.saves.vault_switch_error =
                Some("有存档任务正在进行，请稍候再切换目录。".to_string());
            cx.notify();
            return;
        }
        let target_dir = custom_dir.clone().unwrap_or_else(config::default_vault_dir);
        let save_root = config::default_save_root();
        // The structured service validates the effective path on the worker, including on retry.
        if self
            .saves
            .save_model
            .as_ref()
            .is_some_and(|m| m.service().vault_dir() == target_dir)
        {
            if persist_on_success && custom_dir.is_none() {
                self.saves.vault_dir.clear();
                self.persist_config();
            }
            self.saves.vault_switch_error = None;
            cx.notify();
            return;
        }
        if !self.saves.vault_handle.try_suspend() {
            self.saves.vault_switch_error = Some("存档库正在使用，请稍后再切换".into());
            cx.notify();
            return;
        }
        self.saves.switching = true;
        self.saves.vault_switch_error = None;
        self.saves.vault_stats_loading = true;
        let cfg = ServiceConfig::structured(target_dir, save_root);
        let custom = custom_dir.is_some();
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);

        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move { AppModel::open(cfg, Arc::new(SystemClock)) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let _guard = guard;
                shell.saves.switching = false;
                shell.saves.vault_stats_loading = false;
                match opened {
                    Ok(model) => {
                        shell.saves.generation = shell.saves.generation.wrapping_add(1);
                        shell.saves.pending_note_seed = None;
                        shell.saves.vault_stats = None;
                        shell.saves.profile_menu_open = false;
                        shell.desktop.f9_timer = gracevault_core::desktop::F9Timer::new();
                        let svc = model.service().clone();
                        shell.saves.last_vault_version = svc.state_version();
                        shell.saves.vault_handle.set(Some(svc.clone()));
                        shell.saves.pending_max_keep_prune = None;
                        shell.feedback.clear_actions();
                        shell.desktop.thumb_cache.clear();
                        shell.saves.save_model = Some(model);
                        shell.saves.vault_init_error = None;
                        if persist_on_success {
                            shell.saves.vault_dir = if custom {
                                svc.vault_dir().to_string_lossy().into_owned()
                            } else {
                                String::new()
                            };
                            shell.persist_config();
                        }
                        shell.sync_tray();
                        shell.refresh_vault_stats(cx);
                    }
                    Err(e) => {
                        shell
                            .saves
                            .vault_handle
                            .set(shell.saves.save_model.as_ref().map(|m| m.service().clone()));
                        shell.saves.vault_switch_error = Some(e.message);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn refresh_vault_stats(&mut self, cx: &mut Context<Self>) {
        let Some(svc) = self.saves.save_model.as_ref().map(|m| m.service().clone()) else {
            self.saves.vault_stats = None;
            return;
        };
        self.saves.vault_stats_loading = true;
        cx.spawn(async move |this, cx| {
            let source = svc.clone();
            let stats = cx
                .background_executor()
                .spawn(async move { svc.storage_stats() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if !shell
                    .saves
                    .vault_handle
                    .get()
                    .is_some_and(|cur| cur.same_instance(&source))
                {
                    return;
                }
                shell.saves.vault_stats_loading = false;
                if let Ok(s) = stats {
                    shell.saves.vault_stats = Some(s);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_max_keep(&mut self, max_keep: u32, cx: &mut Context<Self>) {
        let outcome = self.update_vault_settings(|m| {
            m.set_max_keep_draft(max_keep);
        });
        match outcome {
            Some(SettingsSaveOutcome::NeedsPruneConfirm(preview)) => {
                self.saves.pending_max_keep_prune = Some((max_keep, preview.total_prune));
            }
            Some(SettingsSaveOutcome::Failed(e)) => {
                self.feedback.error(e.message);
            }
            Some(SettingsSaveOutcome::Saved(_)) => {
                self.refresh_vault_stats(cx);
            }
            None | Some(SettingsSaveOutcome::NoModal) => {
                self.client.show_info_toast("请先完成当前操作，上限未更改");
            }
        }
        cx.notify();
    }

    pub(super) fn open_current_vault_dir(&mut self, cx: &mut Context<Self>) {
        let dir = self.current_vault_dir_path();
        if let Err(err) = win32::open_folder_in_explorer(&dir) {
            self.feedback.error(err);
        }
        cx.notify();
    }

    pub(super) fn confirm_max_keep_prune(&mut self, cx: &mut Context<Self>) {
        let Some((keep, _)) = self.saves.pending_max_keep_prune else {
            return;
        };
        let Some(m) = self.saves.save_model.as_mut() else {
            return;
        };
        if m.is_busy() || self.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0 {
            self.client.show_info_toast("请稍后再确认");
            return;
        }
        if m.state
            .settings_modal
            .as_ref()
            .is_none_or(|modal| modal.draft.max_keep != keep || modal.confirm_prune.is_none())
        {
            self.feedback.error("确认已失效，请重新选择上限");
            self.cancel_max_keep_prune(cx);
            return;
        }
        match m.confirm_settings_prune() {
            SettingsSaveOutcome::Saved(_) => {
                self.refresh_vault_stats(cx);
            }
            SettingsSaveOutcome::NeedsPruneConfirm(p) => {
                self.saves.pending_max_keep_prune = Some((keep, p.total_prune));
                cx.notify();
                return;
            }
            SettingsSaveOutcome::Failed(e) => self.feedback.error(e.message),
            SettingsSaveOutcome::NoModal => self.feedback.error("确认已失效，请重新选择上限"),
        }
        self.cancel_max_keep_prune(cx);
        self.sync_tray();
    }

    pub(super) fn cancel_max_keep_prune(&mut self, cx: &mut Context<Self>) {
        self.saves.pending_max_keep_prune = None;
        if let Some(m) = self.saves.save_model.as_mut() {
            m.force_close_settings();
        }
        cx.notify();
    }

    pub(super) fn apply_auto_backup_settings(
        &mut self,
        enabled: bool,
        interval_minutes: u32,
        cx: &mut Context<Self>,
    ) {
        match self.update_vault_settings(|m| {
            m.set_auto_backup_draft(enabled);
            m.set_interval_draft(interval_minutes);
        }) {
            Some(SettingsSaveOutcome::Saved(_)) => self.sync_tray(),
            Some(SettingsSaveOutcome::Failed(e)) => self.feedback.error(e.message),
            Some(SettingsSaveOutcome::NeedsPruneConfirm(_)) => {
                self.cancel_max_keep_prune(cx);
                self.client.show_info_toast("请先确认备份保留上限");
            }
            _ => self
                .client
                .show_info_toast("请先完成当前操作，自动备份设置未更改"),
        }
        cx.notify();
    }

    pub(super) fn trigger_cleanup_expired(&mut self, cx: &mut Context<Self>) {
        if self.is_shutting_down() {
            return;
        }
        let Some(m) = self.saves.save_model.as_mut() else {
            return;
        };
        let Some(job) = m.begin_manual_cleanup() else {
            self.feedback.error("当前无法清理，请稍候重试");
            return;
        };
        let svc = m.service().clone();
        let guard = InFlightGuard::acquire(&self.saves.in_flight_vault_jobs);
        cx.spawn(async move |this, cx| {
            let (exp_res, gc_res) = cx
                .background_executor()
                .spawn(async move {
                    let _guard = guard;
                    let exp = svc.cleanup_expired();
                    let gc = svc.gc_orphan_blobs();
                    (exp, gc)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Some(m) = shell.saves.save_model.as_mut() {
                    match exp_res {
                        Ok(purged) => {
                            let blobs = gc_res.as_ref().map(|g| g.blobs_removed).unwrap_or(0);
                            m.finish_manual_cleanup(job, Ok(purged));
                            m.clear_toast();
                            shell.saves.last_vault_version = m.service().state_version();
                            shell.sync_tray();
                            if purged == 0 && blobs == 0 {
                                shell.feedback.success("当前没有需要清理的过期或冗余项");
                            } else {
                                shell.feedback.success(&format!(
                                    "已清理 {purged} 条过期记录与 {blobs} 个冗余文件"
                                ));
                            }
                            shell.refresh_vault_stats(cx);
                        }
                        Err(e) => {
                            let msg = e.message.clone();
                            m.finish_manual_cleanup(job, Err(e));
                            shell.saves.last_vault_version = m.service().state_version();
                            m.clear_toast();
                            shell.feedback.error(msg);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn ensure_save_note_input_sub(
        note_input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            note_input,
            window,
            |this, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(
                    ev,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    this.handle_save_action(SaveAction::CommitNote, cx);
                }
            },
        )
    }
}
