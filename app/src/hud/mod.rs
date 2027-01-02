use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use er_protocol::TargetSnapshot;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::config::HudConfig;
use crate::ipc::TrainerClient;
use crate::win32;

const BASE_DRAG_HDR_H: f32 = 22.0;
const BASE_PAD: f32 = 3.0;

const BAR_TEXT_RGB: u32 = 0xdcd3be;
const STAGGER_TIMER_RGB: u32 = 0xe0b960;
const BAR_TEXT_SHADOW_BASE_ALPHA: u8 = 0xa8;
const OUTLINE_SHADOW_BASE_ALPHA: u8 = 0xd0;

fn with_alpha(rgb: u32, opacity_pct: f32) -> Rgba {
    let a = ((opacity_pct.clamp(30.0, 100.0) / 100.0) * 255.0).round() as u32;
    rgba((rgb << 8) | a)
}

fn scaled_black_alpha(base_alpha: u8, opacity_pct: f32) -> Rgba {
    let a = ((base_alpha as f32) * (opacity_pct.clamp(30.0, 100.0) / 100.0)).round() as u32;
    rgba(a)
}

fn shadow_text(
    text: impl Into<SharedString>,
    size_px: f32,
    line_h: f32,
    weight: FontWeight,
    color: Rgba,
    opacity_pct: f32,
) -> impl IntoElement {
    let s: SharedString = text.into();
    div()
        .relative()
        .flex_shrink_0()
        .text_size(px(size_px))
        .font_weight(weight)
        .line_height(px(line_h))
        .child(
            div()
                .absolute()
                .left(px(1.0))
                .top(px(1.0))
                .text_color(scaled_black_alpha(BAR_TEXT_SHADOW_BASE_ALPHA, opacity_pct))
                .child(s.clone()),
        )
        .child(div().relative().text_color(color).child(s))
}

fn outline_text(
    text: impl Into<SharedString>,
    size_px: f32,
    line_h: f32,
    weight: FontWeight,
    color: Rgba,
    opacity_pct: f32,
) -> impl IntoElement {
    let s: SharedString = text.into();
    let shadow = scaled_black_alpha(OUTLINE_SHADOW_BASE_ALPHA, opacity_pct);
    div()
        .relative()
        .flex_shrink_0()
        .text_size(px(size_px))
        .font_weight(weight)
        .line_height(px(line_h))
        .child(
            div()
                .absolute()
                .left(px(-1.0))
                .top_0()
                .text_color(shadow)
                .child(s.clone()),
        )
        .child(
            div()
                .absolute()
                .left(px(1.0))
                .top_0()
                .text_color(shadow)
                .child(s.clone()),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(-1.0))
                .text_color(shadow)
                .child(s.clone()),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(1.0))
                .text_color(shadow)
                .child(s.clone()),
        )
        .child(div().relative().text_color(color).child(s))
}

const DMG_ICONS: [&str; 8] = [
    "hud/std.png",
    "hud/slash.png",
    "hud/strike.png",
    "hud/pierce.png",
    "hud/magic.png",
    "hud/fire.png",
    "hud/lightning.png",
    "hud/holy.png",
];

const STATUS_ICONS: [&str; 7] = [
    "hud/poison.png",
    "hud/rot.png",
    "hud/bleed.png",
    "hud/blight.png",
    "hud/frost.png",
    "hud/sleep.png",
    "hud/madness.png",
];

const STATUS_BARS: [&str; 7] = [
    "hud/bar_poison.png",
    "hud/bar_rot.png",
    "hud/bar_bleed.png",
    "hud/bar_blight.png",
    "hud/bar_frost.png",
    "hud/bar_sleep.png",
    "hud/bar_madness.png",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultTier {
    Weak,
    Neutral,
    Resist,
}

impl MultTier {
    fn color(self, opacity_pct: f32) -> Rgba {
        let rgb = match self {
            Self::Weak => 0x4ade80,
            Self::Neutral => 0xfacc15,
            Self::Resist => 0xf85149,
        };
        with_alpha(rgb, opacity_pct)
    }
}

pub fn format_mult(v: f32) -> String {
    let val = if v.is_finite() && v >= 0.0 { v } else { 1.0 };
    let rounded = (val * 100.0).round() / 100.0;
    let s = format!("{rounded:.2}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}

// 3-color rule: >= 1.2 green, 0.8 < v < 1.2 yellow, <= 0.8 red.
pub fn classify_mult_tier(v: f32) -> MultTier {
    let val = if v.is_finite() && v >= 0.0 { v } else { 1.0 };
    let r = (val * 100.0).round() as i32;
    if r >= 120 {
        MultTier::Weak
    } else if r <= 80 {
        MultTier::Resist
    } else {
        MultTier::Neutral
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedStatus {
    pub best: Vec<usize>,
    pub immune: Vec<usize>,
    pub active_bars: Vec<(usize, i32, i32)>,
}

pub fn rank_status_effects(snap: &TargetSnapshot, hide_blight_madness: bool) -> RankedStatus {
    let mut best = Vec::with_capacity(7);
    let mut immune = Vec::with_capacity(7);
    let mut active_bars = Vec::with_capacity(7);

    for i in 0..7 {
        if snap.is_common_enemy && hide_blight_madness && matches!(i, 3 | 6) {
            continue;
        }
        if snap.status_immune[i] {
            immune.push(i);
        } else if snap.status_max[i] > 0 {
            best.push(i);
            let buildup = snap.status_max[i].saturating_sub(snap.status_cur[i]);
            if buildup > 0 {
                active_bars.push((i, buildup.min(snap.status_max[i]), snap.status_max[i]));
            }
        }
    }

    best.sort_by_key(|&i| snap.status_max[i]);
    RankedStatus {
        best,
        immune,
        active_bars,
    }
}

/// Sample target spanning all 3 resistance color tiers, stagger recovery countdown,
/// best/immune status icons, and one active buildup bar for offline drag-positioning preview.
pub fn sample_preview_target() -> TargetSnapshot {
    TargetSnapshot {
        hp: 18473,
        max_hp: 33251,
        fp: 0,
        max_fp: 0,
        stamina: 92,
        max_stamina: 140,
        stagger: 48.5,
        max_stagger: 80.0,
        stagger_recover_time: 4.2,
        damage_mults: [1.0, 1.2, 0.9, 1.35, 0.8, 1.4, 0.9, 0.6],
        base_damage_mults: [1.0, 1.2, 0.9, 1.35, 0.8, 1.4, 0.9, 0.6],
        status_cur: [540, 650, 420, 0, 116, 386, 0],
        status_max: [540, 650, 420, 0, 306, 386, 0],
        status_immune: [false, false, false, true, false, false, true],
        is_common_enemy: false,
    }
}

fn stat_bar_count(snap: &TargetSnapshot, cfg: &HudConfig) -> usize {
    usize::from(cfg.show_hp && snap.max_hp > 0)
        + usize::from(cfg.show_fp && snap.max_fp > 0)
        + usize::from(cfg.show_stamina && snap.max_stamina > 0)
        + usize::from(cfg.show_stagger && snap.max_stagger > 0.0)
}

fn stack_height(count: usize, item_h: f32, gap: f32) -> f32 {
    if count == 0 {
        0.0
    } else {
        (count as f32 * item_h + (count - 1) as f32 * gap).max(item_h)
    }
}

pub fn compute_hud_window_size(
    snap: &TargetSnapshot,
    cfg: &HudConfig,
    drag_mode: bool,
) -> (f32, f32) {
    let s = cfg.render_scale();
    let l = cfg.layout;
    let ranked = rank_status_effects(snap, cfg.hide_blight_madness);
    let stat_count = stat_bar_count(snap, cfg);
    let has_icons = (cfg.show_best_effects && !ranked.best.is_empty())
        || (cfg.show_immune_effects && !ranked.immune.is_empty());
    let bar_count = if cfg.show_effect_bars {
        ranked.active_bars.len()
    } else {
        0
    };

    let has_left = cfg.show_dmg_grid;
    let left_w = (l.dmg_icon_sz * 4.0 + l.dmg_gap * 3.0) * s;
    let left_h = (l.dmg_icon_sz * 2.0 + l.dmg_gap) * s;

    let mut right_sections = 0usize;
    let mut right_h = 0.0;
    if stat_count > 0 {
        right_h += stack_height(stat_count, l.bar_h, l.bar_gap) * s;
        right_sections += 1;
    }
    if has_icons {
        right_h += (l.status_icon_sz + 2.0) * s;
        right_sections += 1;
    }
    if bar_count > 0 {
        let eff_row_h = l.effect_bar_h.max(l.effect_icon_sz);
        right_h += stack_height(bar_count, eff_row_h, l.bar_gap) * s;
        right_sections += 1;
    }
    if right_sections > 1 {
        right_h += (right_sections - 1) as f32 * l.section_gap * s;
    }
    let has_right = right_sections > 0;
    let right_w = l.bar_w * s;

    let body_w = match (has_left, has_right) {
        (true, true) => left_w + l.col_gap * s + right_w,
        (true, false) => left_w,
        (false, _) => right_w,
    };
    let body_h = (if has_left { left_h } else { 0.0 }).max(if has_right { right_h } else { 0.0 });

    let mut h = BASE_PAD * 2.0 * s + body_h + if drag_mode { 2.0 } else { 0.0 };
    if drag_mode {
        h += BASE_DRAG_HDR_H + if body_h > 0.0 { l.section_gap * s } else { 0.0 };
    }
    // +2.0 accounts for drag border width (when active) plus safety rounding headroom.
    let w = body_w + BASE_PAD * 2.0 * s + if drag_mode { 2.0 } else { 0.0 } + 2.0;
    (w.ceil(), h.max(32.0 * s).ceil())
}

pub fn compute_hud_screen_origin(
    client_rect: (i32, i32, i32, i32),
    win_px: (i32, i32),
    pos_rel: Option<(f32, f32)>,
    scale: f32,
) -> (i32, i32) {
    let (cx, cy, cw, ch) = client_rect;
    let (ww, wh) = win_px;
    let max_x = (cx + cw - ww).max(cx);
    let max_y = (cy + ch - wh).max(cy);
    if let Some((rx, ry)) = pos_rel {
        let x = cx + (rx.clamp(0.0, 1.0) * cw as f32).round() as i32;
        let y = cy + (ry.clamp(0.0, 1.0) * ch as f32).round() as i32;
        (x.clamp(cx, max_x), y.clamp(cy, max_y))
    } else {
        let margin = (16.0 * scale).round() as i32;
        let x = (cx + cw - ww - margin).clamp(cx, max_x);
        let y = (cy + margin).clamp(cy, max_y);
        (x, y)
    }
}

fn anchor_rect_for_drag() -> (i32, i32, i32, i32) {
    win32::elden_ring_any_client_rect().unwrap_or_else(win32::primary_monitor_work_rect)
}

fn compute_relative_pos(screen_pos: (i32, i32), anchor: (i32, i32, i32, i32)) -> (f32, f32) {
    let (ax, ay, aw, ah) = anchor;
    let rx = ((screen_pos.0 - ax) as f32 / aw.max(1) as f32).clamp(0.0, 0.98);
    let ry = ((screen_pos.1 - ay) as f32 / ah.max(1) as f32).clamp(0.0, 0.98);
    (rx, ry)
}

fn wants_window(
    enabled: bool,
    preview: bool,
    in_world: bool,
    foreground: impl FnOnce() -> bool,
) -> bool {
    preview || (enabled && in_world && foreground())
}

struct HudRuntimeState {
    cfg: HudConfig,
    drag_mode: bool,
}

#[derive(Clone)]
struct SharedHudState {
    inner: Arc<Mutex<HudRuntimeState>>,
    version: Arc<AtomicU64>,
}

impl SharedHudState {
    fn new(cfg: HudConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HudRuntimeState {
                cfg,
                drag_mode: false,
            })),
            version: Arc::new(AtomicU64::new(0)),
        }
    }

    fn read(&self) -> (HudConfig, bool) {
        self.inner
            .lock()
            .map(|g| (g.cfg.clone(), g.drag_mode))
            .unwrap_or_else(|_| (HudConfig::default(), false))
    }

    fn update(&self, cfg: HudConfig, drag_mode: bool) {
        if let Ok(mut g) = self.inner.lock() {
            let changed = g.cfg != cfg || g.drag_mode != drag_mode;
            g.cfg = cfg;
            g.drag_mode = drag_mode;
            if changed {
                self.version.fetch_add(1, Ordering::Release);
            }
        }
    }

    fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }
}

pub type OnLockFn = Rc<dyn Fn(Option<(f32, f32)>, &mut App)>;

pub struct HudController {
    shared: SharedHudState,
    handle: Arc<Mutex<Option<WindowHandle<TargetHudView>>>>,
    opening: Arc<AtomicBool>,
    wanted_open: Arc<AtomicBool>,
    hwnd: Arc<AtomicIsize>,
}

impl HudController {
    pub fn new(initial_cfg: HudConfig) -> Self {
        Self {
            shared: SharedHudState::new(initial_cfg),
            handle: Arc::new(Mutex::new(None)),
            opening: Arc::new(AtomicBool::new(false)),
            wanted_open: Arc::new(AtomicBool::new(false)),
            hwnd: Arc::new(AtomicIsize::new(0)),
        }
    }

    pub fn capture_drag_rel_pos(&self) -> Option<(f32, f32)> {
        let hwnd = self.hwnd.load(Ordering::Acquire);
        let pos = win32::get_window_screen_pos(hwnd)?;
        let anchor = anchor_rect_for_drag();
        Some(compute_relative_pos(pos, anchor))
    }

    pub fn sync(
        &mut self,
        cfg: &HudConfig,
        drag_mode: bool,
        dpi: f32,
        client: &TrainerClient,
        on_lock: OnLockFn,
        cx: &mut App,
    ) {
        self.shared.update(cfg.clone(), drag_mode);
        let in_world = client.is_ready();
        let game_pid = client.game_pid();
        let mut fg_rect = None;
        let want_window = wants_window(cfg.enabled, drag_mode, in_world, || {
            fg_rect = win32::elden_ring_foreground_client_rect_for_pid(game_pid);
            fg_rect.is_some()
        });
        self.wanted_open.store(want_window, Ordering::Release);
        if !want_window {
            self.close(cx);
            return;
        }
        let existing = self.handle.lock().ok().and_then(|g| *g);
        if let Some(handle) = existing {
            if handle
                .update(cx, |view, _, cx| view.poll_and_sync(fg_rect, cx))
                .is_ok()
            {
                return;
            }
            self.close(cx);
            self.wanted_open.store(true, Ordering::Release);
        }
        if self.opening.load(Ordering::Acquire) {
            return;
        }

        let target = client.target_snapshot();
        let dpi = dpi.max(0.5);
        let preview = target
            .filter(|t| !drag_mode && t.max_hp > 0)
            .unwrap_or_else(sample_preview_target);
        let (log_w, log_h) = compute_hud_window_size(&preview, cfg, drag_mode);
        let win_px = ((log_w * dpi).round() as i32, (log_h * dpi).round() as i32);
        let anchor = if drag_mode {
            anchor_rect_for_drag()
        } else {
            fg_rect.unwrap_or_else(anchor_rect_for_drag)
        };
        let (ox, oy) = compute_hud_screen_origin(anchor, win_px, cfg.pos_rel, dpi);
        let bounds = Bounds {
            origin: point(px(ox as f32 / dpi), px(oy as f32 / dpi)),
            size: size(px(log_w), px(log_h)),
        };

        let shared = self.shared.clone();
        let client_clone = client.clone();
        let hwnd_ref = Arc::clone(&self.hwnd);
        let hwnd_store = Arc::clone(&self.hwnd);
        let handle_slot = Arc::clone(&self.handle);
        let opening_ref = Arc::clone(&self.opening);
        let wanted_ref = Arc::clone(&self.wanted_open);
        opening_ref.store(true, Ordering::Release);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            // GPUI presents on the first draw; window opens for drag preview or in-world foreground HUD.
            show: true,
            kind: WindowKind::PopUp,
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        let task = cx.open_window(options, move |window, cx| {
            window.set_window_title(win32::HUD_WINDOW_TITLE);
            let native = raw_window_handle::HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|h| match h.as_raw() {
                    raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .or_else(win32::find_hud_hwnd);
            let configured_click_through = native.is_some().then_some(!drag_mode);
            if let Some(h) = native {
                hwnd_ref.store(h, Ordering::Release);
                win32::configure_hud_overlay(h, !drag_mode);
            }
            cx.new(|_| {
                TargetHudView::new(
                    shared,
                    client_clone,
                    hwnd_ref,
                    on_lock,
                    window,
                    configured_click_through,
                )
            })
        });

        cx.spawn(async move |cx| {
            let res = task.await;
            opening_ref.store(false, Ordering::Release);
            if let Ok(handle) = res {
                if wanted_ref.load(Ordering::Acquire) {
                    cx.update(|cx| {
                        let _ = handle.update(cx, |view, _, cx| view.poll_and_sync(None, cx));
                    });
                    if let Ok(mut g) = handle_slot.lock() {
                        *g = Some(handle);
                    }
                } else {
                    cx.update(|cx| {
                        let _ = handle.update(cx, |_, window, _| {
                            window.remove_window();
                        });
                    });
                    hwnd_store.store(0, Ordering::Release);
                }
            }
        })
        .detach();
    }

    pub fn close(&mut self, cx: &mut App) {
        self.wanted_open.store(false, Ordering::Release);
        let existing = self.handle.lock().ok().and_then(|mut g| g.take());
        if let Some(handle) = existing {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
        self.hwnd.store(0, Ordering::Release);
    }
}

pub struct TargetHudView {
    shared: SharedHudState,
    client: TrainerClient,
    hwnd: Arc<AtomicIsize>,
    on_lock: OnLockFn,
    cfg: HudConfig,
    drag_mode: bool,
    target: Option<TargetSnapshot>,
    visible: bool,
    scale_factor: f32,
    last_target_ver: u64,
    last_cfg_ver: u64,
    last_geom: Option<(i32, i32, i32, i32)>,
    geom_seq: Arc<AtomicU64>,
    last_click_through: Option<bool>,
}

impl TargetHudView {
    fn new(
        shared: SharedHudState,
        client: TrainerClient,
        hwnd: Arc<AtomicIsize>,
        on_lock: OnLockFn,
        window: &mut Window,
        last_click_through: Option<bool>,
    ) -> Self {
        let (cfg, drag_mode) = shared.read();
        let last_target_ver = client.target_version();
        let last_cfg_ver = shared.version();
        let target = client.target_snapshot();
        let scale_factor = window.scale_factor().max(0.5);

        Self {
            shared,
            client,
            hwnd,
            on_lock,
            cfg,
            drag_mode,
            visible: drag_mode || target.as_ref().is_some_and(|t| t.max_hp > 0),
            target,
            scale_factor,
            last_target_ver,
            last_cfg_ver,
            last_geom: None,
            geom_seq: Arc::new(AtomicU64::new(0)),
            last_click_through,
        }
    }

    fn ensure_hwnd(&self) -> isize {
        let h = self.hwnd.load(Ordering::Acquire);
        if h != 0 {
            return h;
        }
        if let Some(found) = win32::find_hud_hwnd() {
            self.hwnd.store(found, Ordering::Release);
            found
        } else {
            0
        }
    }

    fn schedule_move_resize(
        &mut self,
        hwnd: isize,
        geom: (i32, i32, i32, i32),
        cx: &mut Context<Self>,
    ) {
        self.last_geom = Some(geom);
        let seq = self.geom_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let hwnd_ref = Arc::clone(&self.hwnd);
        let geom_seq = Arc::clone(&self.geom_seq);
        // Defer SetWindowPos outside App borrows so WM_SIZE -> bounds_changed updates viewport_size.
        cx.foreground_executor()
            .spawn(async move {
                if geom_seq.load(Ordering::Acquire) == seq
                    && hwnd_ref.load(Ordering::Acquire) == hwnd
                {
                    win32::move_resize_hud(hwnd, geom.0, geom.1, geom.2, geom.3);
                }
            })
            .detach();
    }

    fn poll_and_sync(
        &mut self,
        fg_rect: Option<(i32, i32, i32, i32)>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;

        let cfg_ver = self.shared.version();
        if cfg_ver != self.last_cfg_ver {
            let prev_drag = self.drag_mode;
            let prev_pos_rel = self.cfg.pos_rel;
            let (cfg, drag_mode) = self.shared.read();
            self.cfg = cfg;
            self.drag_mode = drag_mode;
            self.last_cfg_ver = cfg_ver;
            if prev_drag != drag_mode || (self.drag_mode && prev_pos_rel != self.cfg.pos_rel) {
                self.last_geom = None;
            }
            changed = true;
        }

        let target_ver = self.client.target_version();
        if target_ver != self.last_target_ver {
            self.target = self.client.target_snapshot();
            self.last_target_ver = target_ver;
            changed = true;
        }

        let hwnd = self.ensure_hwnd();
        let click_through = !self.drag_mode;
        if hwnd != 0 && self.last_click_through != Some(click_through) {
            win32::configure_hud_overlay(hwnd, click_through);
            self.last_click_through = Some(click_through);
        }

        let (should_show, anchor_opt, render_snap) = if self.drag_mode {
            (
                true,
                Some(anchor_rect_for_drag()),
                Some(sample_preview_target()),
            )
        } else if let Some(snap) = self.target.as_ref().filter(|t| t.max_hp > 0) {
            let rect = fg_rect
                .or_else(|| win32::elden_ring_foreground_client_rect_for_pid(self.client.game_pid()));
            (rect.is_some(), rect, Some(snap.clone()))
        } else {
            (false, None, None)
        };

        if should_show != self.visible {
            self.visible = should_show;
            changed = true;
        }

        if hwnd != 0
            && let (true, Some(anchor), Some(snap)) = (should_show, anchor_opt, render_snap)
        {
            let dpi = self.scale_factor.max(0.5);
            let (log_w, log_h) = compute_hud_window_size(&snap, &self.cfg, self.drag_mode);
            let win_px = ((log_w * dpi).round() as i32, (log_h * dpi).round() as i32);
            if self.drag_mode {
                match self.last_geom {
                    None => {
                        let (x, y) =
                            compute_hud_screen_origin(anchor, win_px, self.cfg.pos_rel, dpi);
                        let geom = (x, y, win_px.0, win_px.1);
                        self.schedule_move_resize(hwnd, geom, cx);
                    }
                    Some((prev_x, prev_y, prev_w, prev_h)) if (prev_w, prev_h) != win_px => {
                        let (cur_x, cur_y) =
                            win32::get_window_screen_pos(hwnd).unwrap_or((prev_x, prev_y));
                        let geom = (cur_x, cur_y, win_px.0, win_px.1);
                        self.schedule_move_resize(hwnd, geom, cx);
                    }
                    Some(_) => {}
                }
            } else {
                let (x, y) = compute_hud_screen_origin(anchor, win_px, self.cfg.pos_rel, dpi);
                let geom = (x, y, win_px.0, win_px.1);
                if self.last_geom != Some(geom) {
                    self.schedule_move_resize(hwnd, geom, cx);
                }
            }
        }

        if changed {
            cx.notify();
        }
    }

    fn render_stat_bar(
        &self,
        bar_tex: &'static str,
        cur: f32,
        max: f32,
        label: String,
        right_label: Option<String>,
        s: f32,
    ) -> impl IntoElement {
        let l = self.cfg.layout;
        let w = l.bar_w * s;
        let h = l.bar_h * s;
        let inner_x = (w * 0.032).round();
        let inner_w = (w * 0.936).round();
        // Align strictly to cropped buddy_waku.png inner slot between gold rails (18%..82%).
        let inner_y = (h * 0.18).round();
        let inner_h = (h * 0.64).round();
        let pct = if max > 0.0 {
            (cur / max).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill_w = (inner_w * pct).round();
        let edge_w = (h * 1.25).round();
        let edge_off = (h * 1.20).round();
        let label_sz = (l.bar_font_sz * s).max(7.0);
        let timer_sz = (l.timer_font_sz * s).max(7.0);

        div()
            .relative()
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .child(
                div()
                    .absolute()
                    .left(px(inner_x))
                    .top(px(inner_y))
                    .w(px(inner_w))
                    .h(px(inner_h))
                    .overflow_hidden()
                    .bg(rgba(0x090a0de6))
                    .when(fill_w > 0.5, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .w(px(fill_w))
                                .h_full()
                                .overflow_hidden()
                                .child(
                                    img(bar_tex)
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .w(px(inner_w))
                                        .h(px(inner_h))
                                        .object_fit(ObjectFit::Fill),
                                ),
                        )
                    })
                    .when(pct > 0.02 && pct < 0.995, |d| {
                        d.child(
                            img("hud/bar_edge.png")
                                .absolute()
                                .left(px(fill_w - edge_off))
                                .top_0()
                                .w(px(edge_w))
                                .h(px(inner_h))
                                .object_fit(ObjectFit::Fill),
                        )
                    }),
            )
            .child(
                img("hud/buddy_waku.png")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .when(!self.cfg.hide_bar_text, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .px(px(10.0 * s))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(shadow_text(
                            label,
                            label_sz,
                            label_sz + 1.0,
                            FontWeight::NORMAL,
                            with_alpha(BAR_TEXT_RGB, l.text_opacity),
                            l.text_opacity,
                        ))
                        .when_some(right_label, |row, txt| {
                            row.child(div().absolute().right(px(9.0 * s)).child(shadow_text(
                                txt,
                                timer_sz,
                                timer_sz + 1.0,
                                FontWeight::NORMAL,
                                with_alpha(STAGGER_TIMER_RGB, l.text_opacity),
                                l.text_opacity,
                            )))
                        }),
                )
            })
    }

    fn render_dmg_grid(&self, snap: &TargetSnapshot, s: f32) -> impl IntoElement {
        let l = self.cfg.layout;
        let mults = if self.cfg.use_dynamic_mults {
            snap.damage_mults
        } else {
            snap.base_damage_mults
        };
        let icon_sz = l.dmg_icon_sz * s;
        let gap = l.dmg_gap * s;
        let num_sz = (l.dmg_font_sz * s).max(6.0);

        let make_row = |start: usize| {
            let mut row = div().flex().items_center().gap(px(gap));
            for offset in 0..4 {
                let idx = start + offset;
                let val = mults[idx];
                let tier = classify_mult_tier(val);
                row = row.child(
                    div()
                        .relative()
                        .size(px(icon_sz))
                        .overflow_hidden()
                        .flex_shrink_0()
                        .child(
                            img(DMG_ICONS[idx])
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(l.dmg_inset_r * s))
                                .bottom(px(l.dmg_inset_b * s))
                                .child(outline_text(
                                    format_mult(val),
                                    num_sz,
                                    num_sz,
                                    FontWeight::SEMIBOLD,
                                    tier.color(l.text_opacity),
                                    l.text_opacity,
                                )),
                        ),
                );
            }
            row
        };

        div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .flex_shrink_0()
            .child(make_row(0))
            .child(make_row(4))
    }

    fn render_effect_bar(
        &self,
        status_idx: usize,
        buildup: i32,
        max_val: i32,
        s: f32,
    ) -> impl IntoElement {
        let l = self.cfg.layout;
        let w = l.bar_w * s;
        let row_h = l.effect_bar_h.max(l.effect_icon_sz) * s;
        let icon_sz = l.effect_icon_sz * s;
        let frame_x = (icon_sz + l.effect_icon_gap * s).max(0.0);
        let frame_w = (w - frame_x).max(20.0);
        let frame_h = (l.effect_bar_h * 0.84 * s).round();
        let frame_y = (row_h - frame_h) * 0.5;
        // Flush left fill (no inner dark gap on left edge); subtle gold cap closes open frame end.
        let inner_x = frame_x;
        let inner_w = (frame_w - 3.5 * s).max(1.0);
        let inner_y = frame_y + (frame_h * 0.15).round();
        let inner_h = (frame_h * 0.70).round();
        let pct = if max_val > 0 {
            (buildup as f32 / max_val as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill_w = (inner_w * pct).round();
        let edge_w = (frame_h * 1.25).round();
        let edge_off = (frame_h * 1.20).round();
        let label_sz = (l.bar_font_sz * s).max(7.0);

        div()
            .relative()
            .w(px(w))
            .h(px(row_h))
            .flex_shrink_0()
            .child(
                div()
                    .absolute()
                    .left(px(inner_x))
                    .top(px(inner_y))
                    .w(px(inner_w))
                    .h(px(inner_h))
                    .overflow_hidden()
                    .bg(rgba(0x090a0de6))
                    .when(l.effect_icon_gap > 0.0, |d| {
                        d.border_l_1().border_color(rgba(0x7d7154cc))
                    })
                    .when(fill_w > 0.5, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .w(px(fill_w))
                                .h_full()
                                .overflow_hidden()
                                .child(
                                    img(STATUS_BARS[status_idx])
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .w(px(inner_w))
                                        .h(px(inner_h))
                                        .object_fit(ObjectFit::Fill),
                                ),
                        )
                    })
                    .when(pct > 0.02 && pct < 0.995, |d| {
                        d.child(
                            img("hud/bar_edge.png")
                                .absolute()
                                .left(px(fill_w - edge_off))
                                .top_0()
                                .w(px(edge_w))
                                .h(px(inner_h))
                                .object_fit(ObjectFit::Fill),
                        )
                    }),
            )
            .child(
                img("hud/cond_waku.png")
                    .absolute()
                    .left(px(frame_x))
                    .top(px(frame_y))
                    .w(px(frame_w))
                    .h(px(frame_h))
                    .object_fit(ObjectFit::Fill),
            )
            .child(
                img(STATUS_ICONS[status_idx])
                    .absolute()
                    .left_0()
                    .top(px((row_h - icon_sz) * 0.5))
                    .size(px(icon_sz))
                    .object_fit(ObjectFit::Contain),
            )
            .when(!self.cfg.hide_bar_text, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(inner_x))
                        .top_0()
                        .w(px(inner_w))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(shadow_text(
                            format!("{buildup} / {max_val}"),
                            label_sz,
                            label_sz + 1.0,
                            FontWeight::NORMAL,
                            with_alpha(BAR_TEXT_RGB, l.text_opacity),
                            l.text_opacity,
                        )),
                )
            })
    }
}

impl Render for TargetHudView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.scale_factor = window.scale_factor().max(0.5);
        let snap = if self.drag_mode {
            sample_preview_target()
        } else if let Some(t) = self
            .target
            .as_ref()
            .filter(|t| self.visible && t.max_hp > 0)
        {
            t.clone()
        } else {
            return div().size_full().bg(rgba(0x00000000)).into_any_element();
        };

        let l = self.cfg.layout;
        let s = self.cfg.render_scale();
        let opacity = self.cfg.opacity.clamp(40, 100) as f32 / 100.0;
        let ranked = rank_status_effects(&snap, self.cfg.hide_blight_madness);

        let hud_drag_hwnd = self.ensure_hwnd();
        let mut content = div()
            .id("target-hud-root")
            .size_full()
            .p(px(BASE_PAD * s))
            .bg(if self.drag_mode {
                rgba(0x0b0e1455)
            } else {
                rgba(0x00000000)
            })
            .when(self.drag_mode, |d| {
                d.rounded(px(6.0))
                    .border_1()
                    .border_color(rgba(0xd4af37cc))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        win32::start_window_drag(hud_drag_hwnd);
                    })
            })
            .opacity(opacity)
            .flex()
            .flex_col()
            .gap(px(l.section_gap * s));

        if self.drag_mode {
            let hwnd = self.ensure_hwnd();
            let on_lock = Rc::clone(&self.on_lock);
            content = content.child(
                div()
                    .w_full()
                    .h(px(BASE_DRAG_HDR_H))
                    .px(px(6.0))
                    .rounded(px(4.0))
                    .bg(rgba(0x14171ee6))
                    .border_1()
                    .border_color(rgba(0xd4af3799))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(0xf3e4b2ff))
                            .child("拖动定位（示例数据）"),
                    )
                    .child(
                        div()
                            .id("hud-lock-btn")
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded_sm()
                            .bg(rgba(0xd4af37ff))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgba(0x121212ff))
                            .hover(|st| st.bg(rgba(0xe5c158ff)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, _, cx| {
                                let rel = win32::get_window_screen_pos(hwnd)
                                    .map(|p| compute_relative_pos(p, anchor_rect_for_drag()));
                                let on_lock = Rc::clone(&on_lock);
                                cx.defer(move |cx| on_lock(rel, cx));
                            })
                            .child("锁定"),
                    ),
            );
        }

        let push_bar = |mut col: Div, idx: usize, bar: AnyElement| {
            if idx > 0 && l.bar_gap < 0.0 {
                col = col.child(div().mt(px(l.bar_gap * s)).child(bar));
            } else {
                col = col.child(bar);
            }
            col
        };
        let mut stat_col = div()
            .flex()
            .flex_col()
            .when(l.bar_gap > 0.0, |d| d.gap(px(l.bar_gap * s)));
        let mut stat_idx = 0usize;
        if self.cfg.show_hp && snap.max_hp > 0 {
            let bar = self
                .render_stat_bar(
                    "hud/bar_red.png",
                    snap.hp as f32,
                    snap.max_hp as f32,
                    format!("{} / {}", snap.hp.max(0), snap.max_hp),
                    None,
                    s,
                )
                .into_any_element();
            stat_col = push_bar(stat_col, stat_idx, bar);
            stat_idx += 1;
        }
        if self.cfg.show_fp && snap.max_fp > 0 {
            let bar = self
                .render_stat_bar(
                    "hud/bar_blue.png",
                    snap.fp as f32,
                    snap.max_fp as f32,
                    format!("{} / {}", snap.fp.max(0), snap.max_fp),
                    None,
                    s,
                )
                .into_any_element();
            stat_col = push_bar(stat_col, stat_idx, bar);
            stat_idx += 1;
        }
        if self.cfg.show_stamina && snap.max_stamina > 0 {
            let bar = self
                .render_stat_bar(
                    "hud/bar_green.png",
                    snap.stamina as f32,
                    snap.max_stamina as f32,
                    format!("{} / {}", snap.stamina.max(0), snap.max_stamina),
                    None,
                    s,
                )
                .into_any_element();
            stat_col = push_bar(stat_col, stat_idx, bar);
            stat_idx += 1;
        }
        if self.cfg.show_stagger && snap.max_stagger > 0.0 {
            let timer = (self.cfg.show_stagger_timer
                && snap.stagger_recover_time > 0.05
                && snap.stagger < snap.max_stagger)
                .then(|| format!("{:.1}s", snap.stagger_recover_time));
            let bar = self
                .render_stat_bar(
                    "hud/bar_yellow.png",
                    snap.stagger,
                    snap.max_stagger,
                    format!("{:.1} / {:.1}", snap.stagger, snap.max_stagger),
                    timer,
                    s,
                )
                .into_any_element();
            stat_col = push_bar(stat_col, stat_idx, bar);
            stat_idx += 1;
        }
        let any_stat = stat_idx > 0;

        let show_best = self.cfg.show_best_effects && !ranked.best.is_empty();
        let show_imm = self.cfg.show_immune_effects && !ranked.immune.is_empty();
        let show_eff = self.cfg.show_effect_bars && !ranked.active_bars.is_empty();
        let has_right = any_stat || show_best || show_imm || show_eff;

        if self.cfg.show_dmg_grid || has_right {
            let mut body = div().flex().items_start().gap(px(l.col_gap * s));
            if self.cfg.show_dmg_grid {
                body = body.child(self.render_dmg_grid(&snap, s));
            }
            if has_right {
                let mut right_col = div()
                    .w(px(l.bar_w * s))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(l.section_gap * s));
                if any_stat {
                    right_col = right_col.child(stat_col);
                }
                if show_best || show_imm {
                    let st_sz = l.status_icon_sz * s;
                    let mut best_group = div().flex().items_center().gap(px(3.0 * s));
                    if show_best {
                        for idx in ranked.best {
                            best_group = best_group.child(
                                img(STATUS_ICONS[idx])
                                    .size(px(st_sz))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Contain),
                            );
                        }
                    }
                    let mut imm_group = div().flex().items_center().gap(px(3.0 * s));
                    if show_imm {
                        for idx in ranked.immune {
                            imm_group = imm_group.child(
                                img(STATUS_ICONS[idx])
                                    .size(px(st_sz))
                                    .flex_shrink_0()
                                    .grayscale(true)
                                    .opacity(0.42)
                                    .object_fit(ObjectFit::Contain),
                            );
                        }
                    }
                    right_col = right_col.child(
                        div()
                            .w(px(l.bar_w * s))
                            .h(px((l.status_icon_sz + 2.0) * s))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(best_group)
                            .child(imm_group),
                    );
                }
                if show_eff {
                    let mut eff_col = div()
                        .flex()
                        .flex_col()
                        .when(l.bar_gap > 0.0, |d| d.gap(px(l.bar_gap * s)));
                    for (eff_idx, (idx, buildup, max_val)) in
                        ranked.active_bars.into_iter().enumerate()
                    {
                        let bar = self
                            .render_effect_bar(idx, buildup, max_val, s)
                            .into_any_element();
                        eff_col = push_bar(eff_col, eff_idx, bar);
                    }
                    right_col = right_col.child(eff_col);
                }
                body = body.child(right_col);
            }
            content = content.child(body);
        }

        content.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HudConfig, MultTier, classify_mult_tier, compute_hud_screen_origin,
        compute_hud_window_size, format_mult, rank_status_effects, sample_preview_target,
    };

    #[test]
    fn formats_multipliers_without_trailing_zeros() {
        assert_eq!(format_mult(1.4), "1.4");
        assert_eq!(format_mult(1.2), "1.2");
        assert_eq!(format_mult(1.35), "1.35");
        assert_eq!(format_mult(1.0), "1.0");
        assert_eq!(format_mult(0.9), "0.9");
        assert_eq!(format_mult(0.6), "0.6");
        assert_eq!(format_mult(0.2), "0.2");
        assert_eq!(format_mult(0.0), "0.0");
        assert_eq!(format_mult(f32::NAN), "1.0");
    }

    #[test]
    fn window_opens_for_preview_or_in_world_foreground_only() {
        assert!(!super::wants_window(false, false, true, || panic!(
            "disabled foreground query"
        )));
        assert!(!super::wants_window(true, false, false, || panic!(
            "idle foreground query"
        )));
        assert!(super::wants_window(false, true, false, || false));
        assert!(!super::wants_window(true, false, true, || false));
        assert!(super::wants_window(true, false, true, || true));
    }

    #[test]
    fn hud_window_height_tracks_active_status_buildup_bars() {
        let cfg = HudConfig::default();
        let mut snap = sample_preview_target();
        snap.status_cur = snap.status_max;
        let h0 = compute_hud_window_size(&snap, &cfg, false).1;
        snap.status_cur[4] = snap.status_max[4] - 50;
        let h1 = compute_hud_window_size(&snap, &cfg, false).1;
        snap.status_cur[2] = snap.status_max[2] - 80;
        let h2 = compute_hud_window_size(&snap, &cfg, false).1;
        snap.status_cur = snap.status_max;
        let h_clear = compute_hud_window_size(&snap, &cfg, false).1;
        assert!(h0 < h1 && h1 < h2);
        assert_eq!(h0, h_clear);
    }

    #[test]
    fn classifies_three_multiplier_tiers_at_boundaries() {
        assert_eq!(classify_mult_tier(1.4), MultTier::Weak);
        assert_eq!(classify_mult_tier(1.2), MultTier::Weak);
        assert_eq!(classify_mult_tier(1.19), MultTier::Neutral);
        assert_eq!(classify_mult_tier(1.0), MultTier::Neutral);
        assert_eq!(classify_mult_tier(0.81), MultTier::Neutral);
        assert_eq!(classify_mult_tier(0.8), MultTier::Resist);
        assert_eq!(classify_mult_tier(0.65), MultTier::Resist);
        assert_eq!(classify_mult_tier(0.2), MultTier::Resist);
        assert_eq!(classify_mult_tier(0.0), MultTier::Resist);
    }

    #[test]
    fn ranks_status_effects_and_filters_immune_and_buildup() {
        let mut snap = sample_preview_target();
        let r = rank_status_effects(&snap, false);
        // Thresholds: frost=306, sleep=386, bleed=420, poison=540, rot=650
        assert_eq!(r.best, vec![4, 5, 2, 0, 1]);
        assert_eq!(r.immune, vec![3, 6]);
        // Only frost (306 - 116 = 190) has buildup > 0 in preview sample.
        assert_eq!(r.active_bars, vec![(4, 190, 306)]);

        // Common enemy + hide_blight_madness hides DeathBlight (3) and Madness (6).
        snap.is_common_enemy = true;
        let r2 = rank_status_effects(&snap, true);
        assert!(r2.immune.is_empty());
    }

    #[test]
    fn computes_default_top_right_and_clamped_relative_origin() {
        let rect = (100, 50, 1920, 1080);
        let win = (322, 200);
        assert_eq!(
            compute_hud_screen_origin(rect, win, None, 1.0),
            (100 + 1920 - 322 - 16, 50 + 16)
        );
        assert_eq!(
            compute_hud_screen_origin(rect, win, Some((0.5, 0.25)), 1.0),
            (100 + 960, 50 + 270)
        );
        // Clamped within client rect even if rel pos is near 1.0.
        assert_eq!(
            compute_hud_screen_origin(rect, win, Some((0.99, 0.99)), 1.0),
            (100 + 1920 - 322, 50 + 1080 - 200)
        );
    }

    #[test]
    fn hud_window_size_scales_monotonically_and_handles_drag_and_empty() {
        let snap = sample_preview_target();
        let mut cfg = HudConfig {
            scale: 80,
            ..Default::default()
        };
        let s80 = compute_hud_window_size(&snap, &cfg, false);
        cfg.scale = 100;
        let s100 = compute_hud_window_size(&snap, &cfg, false);
        let s100_drag = compute_hud_window_size(&snap, &cfg, true);
        cfg.scale = 130;
        let s130 = compute_hud_window_size(&snap, &cfg, false);

        assert!(s80.0 < s100.0 && s100.0 < s130.0);
        assert!(s80.1 < s100.1 && s100.1 < s130.1);
        assert!(s100.0 <= 450.0);
        assert!(s100_drag.0 > s100.0 && s100_drag.1 > s100.1);

        let no_grid_cfg = HudConfig {
            show_dmg_grid: false,
            ..Default::default()
        };
        let s100_no_grid = compute_hud_window_size(&snap, &no_grid_cfg, false);
        assert!(s100_no_grid.0 <= 306.0);

        let mut neg_gap_cfg = HudConfig::default();
        neg_gap_cfg.layout.bar_gap = -2.0;
        let s_neg = compute_hud_window_size(&snap, &neg_gap_cfg, false);
        assert!(s_neg.1 < s100.1);

        let empty_cfg = HudConfig {
            show_hp: false,
            show_fp: false,
            show_stamina: false,
            show_stagger: false,
            show_dmg_grid: false,
            show_best_effects: false,
            show_immune_effects: false,
            show_effect_bars: false,
            ..Default::default()
        };
        let empty = compute_hud_window_size(&snap, &empty_cfg, false);
        assert!(empty.1 >= 32.0);
    }

    #[test]
    fn scaled_shadow_alpha_tracks_text_opacity() {
        let a100 = super::scaled_black_alpha(super::BAR_TEXT_SHADOW_BASE_ALPHA, 100.0).a;
        let a65 = super::scaled_black_alpha(super::BAR_TEXT_SHADOW_BASE_ALPHA, 65.0).a;
        let a30 = super::scaled_black_alpha(super::BAR_TEXT_SHADOW_BASE_ALPHA, 30.0).a;
        assert!(a30 < a65 && a65 < a100);
        assert!(a65 <= 0.65);
    }
}
