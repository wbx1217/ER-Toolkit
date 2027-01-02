use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use er_protocol::ActionCommand;
use gpui_kit::*;
use gracevault_core::auto_backup::{
    AutoAttemptResult, AutoBackupEngine, AutoTickInputs, detect_game_running,
};
use gracevault_core::desktop::{F9Outcome, F9Target};
use gracevault_core::service::{AutoSnapshotOutcome, ProfileKey};

use crate::desktop::save_hud::{self, SaveHudTone};
use crate::desktop::tray::{AppTrayState, TRAY_TOOLTIP, TrayController};
use crate::desktop::{DesktopEvent, autostart, thumbnail};
use crate::hotkeys::HotkeyAction;
use crate::panels::saves::SaveAction;
use crate::win32;

use super::saves_ops::InFlightGuard;
use super::{AppShell, ModuleId, count_active_mods};

pub(super) const MAX_THUMB_CACHE: usize = 8;

/// Bounded LRU cache for decoded snapshot thumbnails + failure/loading tracking.
#[derive(Default)]
pub(crate) struct ThumbLruCache {
    map: HashMap<i64, Arc<Image>>,
    order: VecDeque<i64>,
    failed: HashMap<i64, std::time::Instant>,
    generation: u64,
    loading: HashSet<i64>,
}

impl ThumbLruCache {
    pub(super) fn get(&mut self, id: i64) -> Option<Arc<Image>> {
        let image = self.map.get(&id)?.clone();
        self.order.retain(|&x| x != id);
        self.order.push_back(id);
        Some(image)
    }

    pub(super) fn failed(&self, id: i64) -> bool {
        self.failed.contains_key(&id) && !self.loading.contains(&id)
    }
    pub(super) fn should_load(&self, id: i64) -> bool {
        !self.map.contains_key(&id)
            && self
                .failed
                .get(&id)
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
            && !self.loading.contains(&id)
    }

    pub(super) fn mark_loading(&mut self, id: i64) {
        self.loading.insert(id);
    }

    pub(super) fn finish_ok(&mut self, id: i64, image: Arc<Image>) {
        self.loading.remove(&id);
        self.failed.remove(&id);
        self.order.retain(|&x| x != id);
        self.order.push_back(id);
        self.map.insert(id, image);
        while self.order.len() > MAX_THUMB_CACHE {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
    }

    pub(super) fn finish_miss(&mut self, id: i64) {
        self.loading.remove(&id);
        if self.failed.len() >= MAX_THUMB_CACHE
            && let Some((&old, _)) = self.failed.iter().min_by_key(|(_, t)| **t)
        {
            self.failed.remove(&old);
        }
        self.failed.insert(id, std::time::Instant::now());
    }

    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.map.clear();
        self.order.clear();
        self.failed.clear();
        self.loading.clear();
    }
}

impl AppShell {
    pub(super) fn init_desktop_tray(&mut self) {
        if self.desktop.tray_controller.is_some() {
            return;
        }
        if let Ok(controller) = TrayController::new(self.desktop.desktop_tx.clone(), TRAY_TOOLTIP) {
            self.desktop.tray_controller = Some(controller);
            self.sync_tray();
        }
    }

    pub(super) fn sync_tray(&mut self) {
        if self.desktop.tray_controller.is_none() {
            return;
        }
        let state = AppTrayState {
            window_visible: win32::is_window_visible(self.ensure_hwnd()),
            mini_mode: self.mini_mode,
            can_rollback: count_active_mods(&self.snap) > 0,
        };
        if let Some(tray) = self.desktop.tray_controller.as_mut() {
            let _ = tray.update(state);
        }
    }

    pub(super) fn drain_desktop_events(&mut self, cx: &mut Context<Self>) -> bool {
        let mut events = Vec::new();
        while let Ok(ev) = self.desktop.desktop_rx.try_recv() {
            events.push(ev);
        }
        if events.is_empty() {
            return false;
        }
        let hwnd = self.ensure_hwnd();
        let dpi = self.last_scale_factor;
        for ev in events {
            match ev {
                DesktopEvent::SecondInstance | DesktopEvent::TrayLeftClick => {
                    win32::show_and_activate_window(hwnd);
                    self.sync_tray();
                }
                DesktopEvent::TrayToggle => {
                    if win32::is_window_visible(hwnd) {
                        self.hide_to_tray();
                    } else {
                        win32::show_and_activate_window(hwnd);
                        self.sync_tray();
                    }
                }
                DesktopEvent::HotkeyToggleMini => {
                    self.auto_mini_suppressed = self.mini_mode;
                    self.set_mini_mode_inner(!self.mini_mode, true, cx);
                }
                DesktopEvent::HotkeyToggleHud => {
                    self.toggle_hud(cx);
                }
                DesktopEvent::TrayRollbackAll => {
                    if count_active_mods(&self.snap) > 0 {
                        self.client
                            .run_action_with_toast(ActionCommand::RollbackAll, "已还原全部修改");
                    }
                }
                DesktopEvent::HotkeySave => {
                    self.trigger_save_current_with_feedback(false, true, cx);
                }
                DesktopEvent::HotkeyStarSave => {
                    self.trigger_save_current_with_feedback(true, true, cx);
                }
                DesktopEvent::HotkeyRestore => {
                    if self.saves.switching
                        || self.show_settings_modal
                        || self.show_launch_modal
                        || self.show_mini_cfg_modal
                        || self.show_hud_cfg_modal
                        || self.show_parry_cfg_modal
                        || self.desktop.show_close_confirm_modal
                        || self.pending_night_boss.is_some()
                        || self
                            .saves
                            .save_model
                            .as_ref()
                            .is_some_and(|m| m.is_busy() || m.state.has_blocking_overlay())
                    {
                        self.desktop.f9_timer = gracevault_core::desktop::F9Timer::new();
                        save_hud::show(
                            cx,
                            dpi,
                            "暂时无法还原",
                            "请先完成当前操作",
                            SaveHudTone::Info,
                        );
                        continue;
                    }
                    let target = self.current_f9_target();
                    let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
                    let restore_lbl = self
                        .hotkey_map
                        .active_binding(HotkeyAction::QuickRestore)
                        .unwrap_or("F9");
                    match self.desktop.f9_timer.press(now_ms, target) {
                        F9Outcome::FirstPress { target } => {
                            save_hud::show(
                                cx,
                                dpi,
                                format!("再按一次 {restore_lbl} 打开还原确认"),
                                format!("目标：{}", target.label),
                                SaveHudTone::Info,
                            );
                        }
                        F9Outcome::Confirm { target } => {
                            save_hud::destroy(cx);
                            win32::show_and_activate_window(hwnd);
                            self.expand_for_confirmation(cx);
                            self.navigate(ModuleId::SaveVault);
                            if let Some(m) = self.saves.save_model.as_mut() {
                                let key =
                                    ProfileKey::new(target.profile_key.0, target.profile_key.1);
                                m.select_profile(&key);
                                m.select(target.snapshot_id);
                            }
                            self.handle_save_action(
                                SaveAction::BeginRestore(target.snapshot_id),
                                cx,
                            );
                            self.sync_tray();
                        }
                        F9Outcome::NoTarget => {
                            save_hud::show(
                                cx,
                                dpi,
                                "暂无可还原快照",
                                "请先保存至少一份存档",
                                SaveHudTone::Info,
                            );
                        }
                    }
                }
                DesktopEvent::TrayQuit => {
                    self.perform_real_exit(cx);
                    return true;
                }
            }
        }
        true
    }

    pub(super) fn expand_for_confirmation(&mut self, cx: &mut Context<Self>) {
        self.auto_mini_suppressed = true;
        if self.mini_mode {
            self.set_mini_mode_inner(false, true, cx);
        }
    }

    fn current_f9_target(&self) -> Option<F9Target> {
        let m = self.saves.save_model.as_ref()?;
        let active = m.state.active_profile.as_ref()?;
        let rec = m
            .state
            .selected_record()
            .filter(|r| !r.deleted && r.category != "pre_restore")
            .cloned()
            .or_else(|| m.latest_visible_restore_target())?;
        Some(F9Target::new(
            (active.steam_id.clone(), active.filename.clone()),
            rec.id,
            gracevault_model::display_title(&rec).to_string(),
        ))
    }

    /// Hide the main window to the tray while keeping Trainer hooks, Enemy HUD,
    /// and background auto-backup running. Only clears evictable thumbnail memory.
    pub(super) fn hide_to_tray(&mut self) {
        if self.desktop.tray_controller.is_none() {
            self.client.show_error_toast("托盘不可用，窗口已保持打开");
            return;
        }
        self.desktop.thumb_cache.clear();
        win32::hide_window(self.ensure_hwnd());
        self.sync_tray();
    }

    /// True exit sequence with dual protection:
    /// 1. Drain in-flight vault writes (decremented by `InFlightGuard` on background threads).
    /// 2. Run non-cancellable trainer `RollbackAll`.
    /// 3. Tear down popup HUD, tray icon, and single-instance lock.
    pub(super) fn perform_real_exit(&mut self, cx: &mut Context<Self>) {
        if self.desktop.allow_close.swap(true, Ordering::AcqRel) {
            return;
        }
        self.expand_for_confirmation(cx);
        self.client.set_hud_active(false);
        self.hud.close(cx);
        self.hotkeys.set_paused(true);
        self.client.set_closing(true);
        self.persist_config();
        win32::show_and_activate_window(self.ensure_hwnd());
        cx.notify();
        let counter = Arc::clone(&self.saves.in_flight_vault_jobs);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            while counter.load(Ordering::Acquire) != 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { client.shutdown_and_rollback() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Err(message) = result {
                    shell.client.set_closing(false);
                    shell.desktop.allow_close.store(false, Ordering::Release);
                    shell.sync_hud(cx);
                    shell.hotkeys.set_paused(false);
                    shell
                        .client
                        .show_error_toast(format!("未确认还原，请重试退出：{message}"));
                    cx.notify();
                    return;
                }
                save_hud::destroy(cx);
                let _ = shell.desktop.tray_controller.take();
                cx.quit();
            });
        })
        .detach();
    }

    pub(super) fn selected_thumb_image(&mut self) -> Option<Arc<Image>> {
        let id = self.saves.save_model.as_ref()?.state.selected_id()?;
        self.desktop.thumb_cache.get(id)
    }

    pub(super) fn lightbox_thumb_image(&mut self) -> Option<Arc<Image>> {
        let id = self
            .saves
            .save_model
            .as_ref()?
            .state
            .lightbox
            .as_ref()?
            .snapshot_id;
        self.desktop.thumb_cache.get(id)
    }

    pub(super) fn lightbox_thumb_failed(&self) -> bool {
        let Some(id) = self
            .saves
            .save_model
            .as_ref()
            .and_then(|m| m.state.lightbox.as_ref())
            .map(|lb| lb.snapshot_id)
        else {
            return false;
        };
        self.desktop.thumb_cache.failed(id)
    }

    pub(super) fn ensure_selected_thumb_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(rec) = self
            .saves
            .save_model
            .as_ref()
            .and_then(|m| m.state.selected_record())
        else {
            return;
        };
        if !rec.has_thumb {
            return;
        }
        self.ensure_thumb_loaded(rec.id, cx);
    }

    pub(super) fn ensure_thumb_loaded(&mut self, snapshot_id: i64, cx: &mut Context<Self>) {
        if !self.desktop.thumb_cache.should_load(snapshot_id) {
            return;
        }
        let Some(svc) = self.saves.vault_handle.get() else {
            return;
        };
        let generation = self.desktop.thumb_cache.generation;
        self.desktop.thumb_cache.mark_loading(snapshot_id);
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move {
                    let raw = svc.thumbnail_bytes(snapshot_id).ok().flatten()?;
                    ::image::load_from_memory_with_format(&raw, ::image::ImageFormat::Jpeg).ok()?;
                    Some(raw)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if generation != shell.desktop.thumb_cache.generation {
                    return;
                }
                if let Some(raw) = bytes {
                    let image = Arc::new(Image::from_bytes(ImageFormat::Jpeg, raw));
                    shell.desktop.thumb_cache.finish_ok(snapshot_id, image);
                    cx.notify();
                } else {
                    shell.desktop.thumb_cache.finish_miss(snapshot_id);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn start_auto_backup_worker(&mut self, cx: &mut Context<Self>) {
        let vault_handle = self.saves.vault_handle.clone();
        let in_flight = Arc::clone(&self.saves.in_flight_vault_jobs);
        let allow_close = Arc::clone(&self.desktop.allow_close);
        cx.spawn(async move |this, cx| {
            let mut engine = AutoBackupEngine::new();
            let mut previous = None;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(3000))
                    .await;
                if allow_close.load(Ordering::Acquire) {
                    continue;
                }
                let Some(svc) = vault_handle.get() else {
                    continue;
                };
                let (generation, key_hint, enabled, interval_min, busy) =
                    match this.read_with(cx, |shell, _| {
                        let Some(m) = shell.saves.save_model.as_ref() else {
                            return (0, None, false, 10, true);
                        };
                        (
                            shell.saves.generation,
                            m.state.active_key(),
                            m.state.settings.auto_backup_enabled,
                            m.state.settings.interval_minutes,
                            m.is_busy()
                                || m.state.profile_menu.readonly_busy
                                || shell.saves.pending_max_keep_prune.is_some()
                                || shell.saves.in_flight_vault_jobs.load(Ordering::Acquire) > 0,
                        )
                    }) {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                if busy {
                    continue;
                }

                let svc_probe = svc.clone();
                let probe = InFlightGuard::acquire(&in_flight);
                let (running, last_auto, profiles, active) = cx
                    .background_executor()
                    .spawn(async move {
                        let _probe = probe;
                        let running = detect_game_running();
                        let profiles = svc_probe.refresh_profiles();
                        let active = svc_probe.active_profile();
                        let last = if running && enabled {
                            active.as_ref().and_then(|p| {
                                svc_probe.last_auto_at(&ProfileKey::new(
                                    p.steam_id.clone(),
                                    p.filename.clone(),
                                ))
                            })
                        } else {
                            None
                        };
                        (running, last, profiles, active)
                    })
                    .await;
                if allow_close.load(Ordering::Acquire)
                    || !vault_handle
                        .get()
                        .is_some_and(|cur| cur.same_instance(&svc))
                {
                    continue;
                }
                let save_exists = active.as_ref().is_some_and(|p| p.on_disk);
                let Ok(Some((key_hint, live_session))) = this.update(cx, |shell, cx| {
                    let m = shell.saves.save_model.as_mut()?;
                    if m.is_busy()
                        || m.state.active_key() != key_hint
                        || m.state.settings.auto_backup_enabled != enabled
                        || m.state.settings.interval_minutes != interval_min
                        || in_flight.load(Ordering::Acquire) > 0
                        || svc.try_state_version().is_none()
                    {
                        return None;
                    }
                    if m.apply_background_profiles(profiles, active) {
                        cx.notify();
                    }
                    Some((m.state.active_key(), shell.live_session_id()))
                }) else {
                    continue;
                };
                if previous.as_ref() != Some(&(generation, key_hint.clone())) {
                    engine = AutoBackupEngine::new();
                    previous = Some((generation, key_hint.clone()));
                }

                let inputs = AutoTickInputs {
                    enabled,
                    interval_minutes: interval_min,
                    game_running: running,
                    now_ms: chrono::Utc::now().timestamp_millis(),
                    has_active_profile: key_hint.is_some(),
                    save_exists,
                    last_auto_at: last_auto,
                };
                let out = engine.tick(&inputs);
                let Some(kind) = out.action.kind() else {
                    continue;
                };
                let Some(key) = key_hint else {
                    continue;
                };

                let guard = InFlightGuard::acquire(&in_flight);
                let svc_run = svc.clone();
                let key_run = key.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let _guard = guard;
                        let thumb = thumbnail::capture_game_thumbnail();
                        svc_run.auto_snapshot_for_session(
                            &key_run,
                            kind,
                            thumb.as_deref(),
                            live_session,
                        )
                    })
                    .await;

                let now_ms = chrono::Utc::now().timestamp_millis();
                let report = engine.report_result(
                    kind,
                    AutoAttemptResult::from_service_result(&result),
                    now_ms,
                );
                let saved = matches!(&result, Ok(AutoSnapshotOutcome::Saved { .. }));
                if !vault_handle
                    .get()
                    .is_some_and(|cur| cur.same_instance(&svc))
                {
                    continue;
                }
                let _ = this.update(cx, |shell, cx| {
                    let dpi = shell.last_scale_factor;
                    if saved {
                        if let Some(m) = shell.saves.save_model.as_mut() {
                            m.refresh_after_auto();
                            shell.saves.last_vault_version = m.service().state_version();
                        }
                        shell.sync_tray();
                        cx.notify();
                    } else if report.notify_failure {
                        let cause = report
                            .failure_message
                            .unwrap_or_else(|| "自动备份失败".to_string());
                        if !win32::is_window_visible(shell.ensure_hwnd())
                            || win32::elden_ring_foreground_client_rect().is_some()
                        {
                            save_hud::show(cx, dpi, "自动备份失败", cause, SaveHudTone::Error);
                        } else {
                            shell.feedback.error(format!("自动备份失败：{cause}"));
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        let next = !self.desktop.autostart_enabled;
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                self.client.show_error_toast(format!("无法获取程序路径：{e}"));
                cx.notify();
                return;
            }
        };
        let value_name = autostart::resolved_value_name();
        match autostart::apply_autostart(&value_name, next, &exe) {
            Ok(()) => {
                self.desktop.autostart_enabled = next;
                self.client.show_toast(if next {
                    "已开启开机自启动"
                } else {
                    "已关闭开机自启动"
                });
            }
            Err(e) => {
                self.client.show_error_toast(e);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::super::saves_ops::InFlightGuard;

    #[test]
    fn thumbnail_hits_promote_and_misses_expire() {
        let mut cache = super::ThumbLruCache::default();
        let image = Arc::new(super::Image::from_bytes(super::ImageFormat::Jpeg, vec![1]));
        for i in 0..8 {
            cache.finish_ok(i, image.clone());
        }
        assert!(cache.get(0).is_some());
        cache.finish_ok(8, image);
        assert!(cache.get(0).is_some());
        assert!(cache.get(1).is_none());
        for i in 10..40 {
            cache.finish_miss(i);
        }
        assert_eq!(cache.failed.len(), super::MAX_THUMB_CACHE);
        assert!(!cache.should_load(39));
        cache
            .failed
            .insert(39, Instant::now() - Duration::from_secs(16));
        assert!(cache.should_load(39));
        cache.clear();
        assert!(cache.map.is_empty() && cache.failed.is_empty());
    }

    #[test]
    fn exit_drains_background_write_before_rollback_all() {
        let counter = Arc::new(AtomicUsize::new(0));
        let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let guard = InFlightGuard::acquire(&counter);
        let worker_log = Arc::clone(&log);
        let start = Instant::now();
        std::thread::spawn(move || {
            let _guard = guard;
            std::thread::sleep(Duration::from_millis(60));
            worker_log.lock().unwrap().push("write_done");
        });
        while counter.load(Ordering::Acquire) > 0 {
            std::thread::yield_now();
        }
        log.lock().unwrap().push("rollback_all");
        assert_eq!(counter.load(Ordering::Acquire), 0);
        assert!(start.elapsed() >= Duration::from_millis(45));
        assert_eq!(*log.lock().unwrap(), vec!["write_done", "rollback_all"]);
    }

    #[test]
    fn in_flight_guard_decrements_even_on_panic() {
        let counter = Arc::new(AtomicUsize::new(0));
        let guard = InFlightGuard::acquire(&counter);
        assert_eq!(counter.load(Ordering::Acquire), 1);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = guard;
            panic!("boom");
        }));
        assert!(res.is_err());
        assert_eq!(counter.load(Ordering::Acquire), 0);
    }
}
