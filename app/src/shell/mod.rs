mod mini;
mod modals;
mod sidebar;
mod ui;

pub use ui::*;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::theme::{ActiveTheme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::catalog::SharedCatalogs;
use crate::config::{self, AppConfig, HUD_LAYOUT_FIELDS, HudConfig, HudLayout};
use crate::hotkeys::{HotkeyListener, HotkeyMode};
use crate::hud::HudController;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::launcher::{self, LaunchMode};
use crate::panels::{
    self,
    bosses::{BossFilterUpdate, BossViewState, PendingNightBoss},
    items::{ItemFilterUpdate, ItemViewState},
    trainer::{CARD_KEYS, TrainerAction, TrainerViewState, card_matches_query},
};
use crate::win32;

const FULL_SIZE: (f32, f32) = (1040.0, 680.0);

fn is_valid_screen_pos((x, y): (i32, i32)) -> bool {
    x > -10000 && y > -10000
}

fn make_hud_on_lock(weak: WeakEntity<AppShell>) -> crate::hud::OnLockFn {
    std::rc::Rc::new(move |rel: Option<(f32, f32)>, cx: &mut App| {
        let _ = weak.update(cx, |shell, cx| {
            if let Some(pos) = rel {
                shell.hud_cfg.pos_rel = Some(pos);
            }
            shell.hud_drag_mode = false;
            shell.sync_hud(cx);
            shell.persist_config();
            shell.client.show_toast("已锁定敌情面板位置");
            cx.notify();
        });
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    Trainer,
    ItemSpawner,
    BossRespawn,
    SaveVault,
    ModManager,
    Compendium,
}

impl ModuleId {
    fn key(self) -> &'static str {
        match self {
            ModuleId::Trainer => "trainer",
            ModuleId::ItemSpawner => "items",
            ModuleId::BossRespawn => "bosses",
            ModuleId::SaveVault => "saves",
            ModuleId::ModManager => "mods",
            ModuleId::Compendium => "compendium",
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            ModuleId::Trainer => "实时修改",
            ModuleId::ItemSpawner => "物品生成",
            ModuleId::BossRespawn => "Boss 挑战",
            ModuleId::SaveVault => "存档",
            ModuleId::ModManager => "Mod",
            ModuleId::Compendium => "抗性",
        }
    }

    pub(super) fn icon(self) -> IconName {
        match self {
            ModuleId::Trainer => IconName::SlidersHorizontal,
            ModuleId::ItemSpawner => IconName::Package,
            ModuleId::BossRespawn => IconName::Swords,
            ModuleId::SaveVault => IconName::Archive,
            ModuleId::ModManager => IconName::Layers,
            ModuleId::Compendium => IconName::BookOpen,
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Some(match k {
            "trainer" => ModuleId::Trainer,
            "items" => ModuleId::ItemSpawner,
            "bosses" => ModuleId::BossRespawn,
            "saves" => ModuleId::SaveVault,
            "mods" => ModuleId::ModManager,
            "compendium" => ModuleId::Compendium,
            _ => return None,
        })
    }
}

pub struct AppShell {
    pub(super) client: TrainerClient,
    pub(super) snap: ClientSnapshot,
    last_version: u64,
    last_names_version: u64,
    last_toast: Option<String>,
    toast_seq: u64,
    modal_seq: u64,
    pub(super) active_module: ModuleId,
    pub(super) hidden_modules: HashSet<ModuleId>,
    pub(super) hotkey_mode: HotkeyMode,
    pub(super) hotkeys: HotkeyListener,
    app_hwnd: Arc<AtomicIsize>,
    mini_mode: bool,
    mini_saved_pos: Option<(i32, i32)>,
    mini_entered_at: Option<Instant>,
    mini_transition_seq: Arc<AtomicU64>,
    last_scale_factor: f32,
    left_world_at: Option<Instant>,
    auto_mini_suppressed: bool,
    pub(super) mini_pinned: bool,
    pub(super) mini_opacity: u8,
    pub(super) mini_opacity_menu_open: bool,
    pub(super) theme_mode: ThemeMode,
    pub(super) mini_toggles: Vec<u16>,
    pub(super) mini_show_speed: bool,
    pub(super) mini_show_damage: bool,
    pub(super) mini_show_slots: bool,
    pub(super) show_mini_cfg_modal: bool,
    pub(super) auto_mini_in_world: bool,
    pub(super) launch_mode: LaunchMode,
    pub(super) launch_custom_path: String,
    launching: bool,
    picking_launcher: bool,
    pub(super) show_settings_modal: bool,
    pub(super) show_launch_modal: bool,
    pub(super) show_hud_cfg_modal: bool,
    pub(super) hud_cfg_tab: u8,
    pub(super) hud_cfg: HudConfig,
    pub(super) hud_drag_mode: bool,
    hud: HudController,
    pub(super) hud_layout_inputs: Vec<Entity<InputState>>,
    _hud_layout_subs: Vec<Subscription>,
    pub(super) pending_night_boss: Option<PendingNightBoss>,
    search_input: Entity<InputState>,
    rune_input: Entity<InputState>,
    search_query: String,
    pub(super) trainer_view: TrainerViewState,
    item_view: ItemViewState,
    boss_view: BossViewState,
    _input_sub: Subscription,
    _keystroke_sub: Subscription,
}

impl AppShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cfg = AppConfig::load();
        let cached_names = config::load_zhocn_cache();
        let catalogs = Arc::new(SharedCatalogs::default());
        let client = TrainerClient::start(cached_names.clone(), Arc::clone(&catalogs));
        let close_client = client.clone();
        let hud_cfg = cfg.hud.clone();
        client.set_hud_poll_hz(hud_cfg.poll_hz);
        client.set_hud_active(hud_cfg.enabled);
        let mut hud = HudController::new(hud_cfg.clone());
        let on_lock_init = make_hud_on_lock(cx.entity().downgrade());
        if hud_cfg.enabled {
            hud.sync(
                &hud_cfg,
                false,
                window.scale_factor(),
                &client,
                on_lock_init,
                cx,
            );
        }
        window.on_window_should_close(cx, move |_, cx| {
            close_client.set_hud_active(false);
            close_client.shutdown_and_rollback(Duration::from_millis(500));
            cx.quit();
            true
        });
        let snap = client.snapshot();
        let last_version = client.version();
        let app_hwnd = Arc::new(AtomicIsize::new(win32::find_app_hwnd().unwrap_or(0)));

        let hidden_modules: HashSet<ModuleId> = cfg
            .hidden_modules
            .iter()
            .filter_map(|k| ModuleId::from_key(k))
            .collect();
        let items_visible = !hidden_modules.contains(&ModuleId::ItemSpawner);
        let bosses_visible = !hidden_modules.contains(&ModuleId::BossRespawn);
        client.set_item_tab_enabled(items_visible);

        // True lazy loading: hidden modules never parse their static catalog at startup.
        let mut item_view = ItemViewState::new(Arc::clone(&catalogs), cfg.favorite_items, cached_names);
        if items_visible {
            item_view.rebuild_cache("");
        }
        let last_names_version = client.names_version();

        let mut boss_view = BossViewState::new(Arc::clone(&catalogs), cfg.favorite_bosses);
        if bosses_visible {
            boss_view.rebuild_cache("", &snap.defeated_flags);
        }

        let hotkey_mode = HotkeyMode::parse(&cfg.hotkey_mode);
        let hotkeys = HotkeyListener::new(client.clone(), hotkey_mode, Arc::clone(&app_hwnd));
        let launch_mode = LaunchMode::parse(&cfg.launch_mode);
        let launch_custom_path = cfg.launch_custom_path;

        let trainer_view = TrainerViewState {
            saved_slots: cfg.saved_slots,
            collapsed: cfg.collapsed_sections,
            hotkey_mode,
            hud_enabled: hud_cfg.enabled,
            ..Default::default()
        };

        let theme_mode = parse_theme_mode(&cfg.theme_mode);
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索… (Ctrl+K)"));
        let rune_input = cx.new(|cx| InputState::new(window, cx).placeholder("输入数量"));
        let mut hud_layout_inputs = Vec::with_capacity(HUD_LAYOUT_FIELDS.len());
        let mut hud_layout_subs = Vec::with_capacity(HUD_LAYOUT_FIELDS.len());
        for (idx, spec) in HUD_LAYOUT_FIELDS.iter().enumerate() {
            let init_val = HudLayout::format_val((spec.get)(&hud_cfg.layout));
            let inp = cx.new(|cx| InputState::new(window, cx).default_value(init_val));
            let sub = cx.subscribe_in(&inp, window, move |this, state, event: &InputEvent, window, cx| {
                let spec = &HUD_LAYOUT_FIELDS[idx];
                match event {
                    // Only apply live while typing when already in range so e.g. typing "320"
                    // does not clamp "3" and "32" down to min mid-keystroke.
                    InputEvent::Change => {
                        let raw = state.read(cx).value();
                        if let Ok(num) = raw.trim().parse::<f32>()
                            && num.is_finite()
                            && (spec.min..=spec.max).contains(&num)
                        {
                            let cur = (spec.get)(&this.hud_cfg.layout);
                            if (cur - num).abs() > 0.001 {
                                (spec.set)(&mut this.hud_cfg.layout, num);
                                this.sync_hud(cx);
                                this.persist_config();
                                cx.notify();
                            }
                        }
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        let raw = state.read(cx).value();
                        let cur = (spec.get)(&this.hud_cfg.layout);
                        let final_val = match raw.trim().parse::<f32>() {
                            Ok(num) if num.is_finite() => num.clamp(spec.min, spec.max),
                            _ => cur,
                        };
                        if (cur - final_val).abs() > 0.001 {
                            (spec.set)(&mut this.hud_cfg.layout, final_val);
                            this.sync_hud(cx);
                            this.persist_config();
                            cx.notify();
                        }
                        let formatted = HudLayout::format_val(final_val);
                        if raw.trim() != formatted {
                            state.update(cx, |s, cx| s.set_value(formatted, window, cx));
                        }
                    }
                    InputEvent::Focus => {}
                }
            });
            hud_layout_inputs.push(inp);
            hud_layout_subs.push(sub);
        }
        let input_sub = cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let prev_empty = this.search_query.trim().is_empty();
                let next_query = state.read(cx).value().to_string();
                let next_empty = next_query.trim().is_empty();

                if prev_empty && !next_empty {
                    this.trainer_view.pre_search_collapsed =
                        Some(this.trainer_view.collapsed.clone());
                    for key in CARD_KEYS {
                        if card_matches_query(key, &next_query, &this.trainer_view.registry) {
                            this.trainer_view.collapsed.remove(key);
                        }
                    }
                } else if !prev_empty && next_empty {
                    if let Some(prev) = this.trainer_view.pre_search_collapsed.take() {
                        this.trainer_view.collapsed = prev;
                    }
                } else if !next_empty {
                    for key in CARD_KEYS {
                        if card_matches_query(key, &next_query, &this.trainer_view.registry) {
                            this.trainer_view.collapsed.remove(key);
                        }
                    }
                }

                this.search_query = next_query;
                if !this.hidden_modules.contains(&ModuleId::ItemSpawner) {
                    this.item_view.rebuild_cache(&this.search_query);
                }
                if !this.hidden_modules.contains(&ModuleId::BossRespawn) {
                    this.boss_view
                        .rebuild_cache(&this.search_query, &this.snap.defeated_flags);
                }
                cx.notify();
            }
        });

        let weak_self = cx.entity().downgrade();
        let keystroke_sub = cx.intercept_keystrokes(move |event, window, cx| {
            let ks = &event.keystroke;
            if ks.modifiers.control && ks.key.eq_ignore_ascii_case("k") {
                let _ = weak_self.update(cx, |shell, cx| {
                    if !shell.mini_mode {
                        shell
                            .search_input
                            .update(cx, |input, cx| input.focus(window, cx));
                    }
                });
                cx.stop_propagation();
            } else if ks.key == "escape" {
                let _ = weak_self.update(cx, |shell, cx| {
                    if shell.show_settings_modal
                        || shell.show_launch_modal
                        || shell.show_mini_cfg_modal
                        || shell.show_hud_cfg_modal
                        || shell.pending_night_boss.is_some()
                    {
                        if shell.hud_drag_mode {
                            shell.set_hud_drag_mode(false, cx);
                        }
                        shell.show_settings_modal = false;
                        shell.show_launch_modal = false;
                        shell.show_mini_cfg_modal = false;
                        shell.show_hud_cfg_modal = false;
                        shell.pending_night_boss = None;
                        cx.notify();
                    } else if shell.mini_opacity_menu_open {
                        shell.mini_opacity_menu_open = false;
                        cx.notify();
                    } else if shell.item_view.weapon_menu_open {
                        shell.item_view.weapon_menu_open = false;
                        cx.notify();
                    }
                });
            }
        });

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let alive = this
                    .update(cx, |shell, cx| {
                        shell.client.expire_toast();
                        let mut changed = false;
                        if shell
                            .trainer_view
                            .confirm_unlock
                            .is_some_and(|(_, until)| Instant::now() >= until)
                        {
                            shell.trainer_view.confirm_unlock = None;
                            changed = true;
                        }
                        if shell.sync_from_client() {
                            changed = true;
                        }
                        if shell.mini_mode
                            && shell
                                .mini_entered_at
                                .is_some_and(|t| t.elapsed() >= Duration::from_millis(350))
                        {
                            let hwnd = shell.ensure_hwnd();
                            if let Some(pos) = win32::get_window_screen_pos(hwnd)
                                && is_valid_screen_pos(pos)
                                && shell.mini_saved_pos != Some(pos)
                            {
                                shell.mini_saved_pos = Some(pos);
                                shell.persist_config();
                            }
                        }
                        let connected = shell.snap.connected;
                        let in_world = connected && shell.snap.telemetry.in_world;
                        if !in_world && shell.pending_night_boss.is_some() {
                            shell.pending_night_boss = None;
                            changed = true;
                        }
                        if shell.auto_mini_in_world {
                            if in_world {
                                shell.left_world_at = None;
                                let any_modal = shell.show_settings_modal
                                    || shell.show_mini_cfg_modal
                                    || shell.show_hud_cfg_modal
                                    || shell.show_launch_modal
                                    || shell.pending_night_boss.is_some();
                                if !shell.mini_mode && !shell.auto_mini_suppressed && !any_modal {
                                    shell.set_mini_mode_inner(true, false, cx);
                                    changed = true;
                                }
                            } else if !connected {
                                shell.left_world_at = None;
                                shell.auto_mini_suppressed = false;
                                if shell.mini_mode {
                                    shell.set_mini_mode_inner(false, false, cx);
                                    changed = true;
                                }
                            } else {
                                // Only exit Mini Mode after prolonged non-world state (Title Screen),
                                // never bouncing during brief loading screens, deaths, or boss warps.
                                let left_at = *shell.left_world_at.get_or_insert_with(Instant::now);
                                if left_at.elapsed() >= Duration::from_secs(20) {
                                    shell.auto_mini_suppressed = false;
                                    if shell.mini_mode {
                                        shell.set_mini_mode_inner(false, false, cx);
                                        changed = true;
                                    }
                                }
                            }
                        } else {
                            shell.left_world_at = None;
                            shell.auto_mini_suppressed = false;
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();

        Self {
            client,
            snap,
            last_version,
            last_names_version,
            last_toast: None,
            toast_seq: 0,
            modal_seq: 0,
            active_module: ModuleId::Trainer,
            hidden_modules,
            hotkey_mode,
            hotkeys,
            app_hwnd,
            mini_mode: false,
            mini_saved_pos: cfg.mini_pos,
            mini_entered_at: None,
            mini_transition_seq: Arc::new(AtomicU64::new(0)),
            last_scale_factor: window.scale_factor(),
            left_world_at: None,
            auto_mini_suppressed: false,
            mini_pinned: true,
            mini_opacity: cfg.mini_opacity.clamp(40, 100),
            mini_opacity_menu_open: false,
            theme_mode,
            mini_toggles: cfg.mini_toggles,
            mini_show_speed: cfg.mini_show_speed,
            mini_show_damage: cfg.mini_show_damage,
            mini_show_slots: cfg.mini_show_slots,
            show_mini_cfg_modal: false,
            auto_mini_in_world: cfg.auto_mini_in_world,
            launch_mode,
            launch_custom_path,
            launching: false,
            picking_launcher: false,
            show_settings_modal: false,
            show_launch_modal: false,
            show_hud_cfg_modal: false,
            hud_cfg_tab: 0,
            hud_cfg,
            hud_drag_mode: false,
            hud,
            hud_layout_inputs,
            _hud_layout_subs: hud_layout_subs,
            pending_night_boss: None,
            search_input,
            rune_input,
            search_query: String::new(),
            trainer_view,
            item_view,
            boss_view,
            _input_sub: input_sub,
            _keystroke_sub: keystroke_sub,
        }
    }

    pub(super) fn ensure_module_cache(&mut self, module: ModuleId) {
        match module {
            ModuleId::ItemSpawner if !self.item_view.cache_ready => {
                self.item_view.rebuild_cache(&self.search_query);
            }
            ModuleId::BossRespawn if !self.boss_view.cache_ready => {
                self.boss_view
                    .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
            }
            _ => {}
        }
    }

    pub(super) fn persist_config(&self) {
        let collapsed_to_save = self
            .trainer_view
            .pre_search_collapsed
            .as_ref()
            .unwrap_or(&self.trainer_view.collapsed);
        let cfg = AppConfig {
            hidden_modules: self
                .hidden_modules
                .iter()
                .map(|m| m.key().to_string())
                .collect(),
            saved_slots: self.trainer_view.saved_slots,
            collapsed_sections: collapsed_to_save.clone(),
            favorite_items: self.item_view.favorites.clone(),
            favorite_bosses: self.boss_view.favorites.clone(),
            auto_mini_in_world: self.auto_mini_in_world,
            mini_opacity: self.mini_opacity,
            theme_mode: theme_mode_str(self.theme_mode).to_string(),
            mini_toggles: self.mini_toggles.clone(),
            mini_show_speed: self.mini_show_speed,
            mini_show_damage: self.mini_show_damage,
            mini_show_slots: self.mini_show_slots,
            hotkey_mode: self.hotkey_mode.as_str().to_string(),
            launch_mode: self.launch_mode.as_str().to_string(),
            launch_custom_path: self.launch_custom_path.clone(),
            mini_pos: self.mini_saved_pos,
            hud: self.hud_cfg.clone(),
        };
        cfg.save();
    }

    pub(super) fn sync_hud(&mut self, cx: &mut Context<Self>) {
        self.trainer_view.hud_enabled = self.hud_cfg.enabled;
        self.client.set_hud_poll_hz(self.hud_cfg.poll_hz);
        self.client.set_hud_active(self.hud_cfg.enabled);
        let on_lock = make_hud_on_lock(cx.entity().downgrade());
        self.hud.sync(
            &self.hud_cfg,
            self.hud_drag_mode,
            self.last_scale_factor,
            &self.client,
            on_lock,
            cx,
        );
    }

    fn finish_hud_drag_mode(&mut self) {
        if let Some(pos) = self.hud.capture_drag_rel_pos() {
            self.hud_cfg.pos_rel = Some(pos);
        }
        self.hud_drag_mode = false;
    }

    pub(super) fn toggle_hud(&mut self, cx: &mut Context<Self>) {
        self.hud_cfg.enabled = !self.hud_cfg.enabled;
        if !self.hud_cfg.enabled && self.hud_drag_mode {
            self.finish_hud_drag_mode();
        }
        self.sync_hud(cx);
        self.persist_config();
        self.client.show_toast(if self.hud_cfg.enabled {
            "敌情面板：已开启"
        } else {
            "敌情面板：已关闭"
        });
        cx.notify();
    }

    pub(super) fn set_hud_drag_mode(&mut self, drag: bool, cx: &mut Context<Self>) {
        if self.hud_drag_mode && !drag {
            self.finish_hud_drag_mode();
            self.sync_hud(cx);
            self.persist_config();
            self.client.show_toast("已锁定敌情面板位置");
        } else if !self.hud_drag_mode && drag {
            self.hud_drag_mode = true;
            self.sync_hud(cx);
        }
        cx.notify();
    }

    pub(super) fn open_hud_cfg_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_hud_cfg_modal = true;
        cx.notify();
    }

    pub(super) fn step_hud_layout_field(
        &mut self,
        idx: usize,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = HUD_LAYOUT_FIELDS.get(idx) else {
            return;
        };
        let cur = (spec.get)(&self.hud_cfg.layout);
        let next = (((cur + delta) * 10.0).round() / 10.0).clamp(spec.min, spec.max);
        (spec.set)(&mut self.hud_cfg.layout, next);
        if let Some(inp) = self.hud_layout_inputs.get(idx) {
            let formatted = HudLayout::format_val(next);
            inp.update(cx, |s, cx| s.set_value(formatted, window, cx));
        }
        self.sync_hud(cx);
        self.persist_config();
        cx.notify();
    }

    pub(super) fn reset_hud_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let defaults = HudLayout::default();
        self.hud_cfg.layout = defaults;
        for (idx, spec) in HUD_LAYOUT_FIELDS.iter().enumerate() {
            if let Some(inp) = self.hud_layout_inputs.get(idx) {
                let formatted = HudLayout::format_val((spec.get)(&defaults));
                inp.update(cx, |s, cx| s.set_value(formatted, window, cx));
            }
        }
        self.sync_hud(cx);
        self.persist_config();
        self.client.show_toast("已恢复默认布局参数");
        cx.notify();
    }

    pub(super) fn ensure_hwnd(&self) -> isize {
        let existing = self.app_hwnd.load(Ordering::Acquire);
        if existing != 0 {
            return existing;
        }
        if let Some(hwnd) = win32::find_app_hwnd() {
            self.app_hwnd.store(hwnd, Ordering::Release);
            hwnd
        } else {
            0
        }
    }

    fn sync_from_client(&mut self) -> bool {
        let mut changed = false;
        let ver = self.client.version();
        if ver != self.last_version {
            self.last_version = ver;
            let next_snap = self.client.snapshot();
            if next_snap.toast != self.last_toast {
                self.last_toast = next_snap.toast.clone();
                if self.last_toast.is_some() {
                    self.toast_seq = self.toast_seq.wrapping_add(1);
                }
            }
            let defeated_changed = next_snap.defeated_flags != self.snap.defeated_flags;
            self.snap = next_snap;
            if defeated_changed && !self.hidden_modules.contains(&ModuleId::BossRespawn) {
                self.boss_view
                    .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
            }
            changed = true;
        }
        let nver = self.client.names_version();
        if nver != self.last_names_version {
            self.last_names_version = nver;
            let names = self.client.localized_names();
            self.item_view.localized_names = names;
            if !self.hidden_modules.contains(&ModuleId::ItemSpawner) {
                self.item_view.rebuild_cache(&self.search_query);
            }
            changed = true;
        }
        changed
    }

    pub(super) fn set_mini_mode(
        &mut self,
        mini: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auto_mini_suppressed = !mini;
        self.last_scale_factor = window.scale_factor();
        self.set_mini_mode_inner(mini, true, cx);
    }

    pub(super) fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme_mode = mode;
        apply_app_theme(mode, cx);
        self.persist_config();
        cx.notify();
    }

    pub(super) fn current_mini_size(&self) -> (f32, f32) {
        let count = self
            .trainer_view
            .registry
            .resolve_mini_toggles(&self.mini_toggles)
            .len();
        mini::mini_window_size(
            count,
            self.mini_show_speed,
            self.mini_show_damage,
            self.mini_show_slots,
        )
    }

    pub(super) fn set_mini_mode_inner(
        &mut self,
        mini: bool,
        activate: bool,
        cx: &mut Context<Self>,
    ) {
        if self.mini_mode == mini {
            return;
        }
        self.mini_mode = mini;
        self.mini_opacity_menu_open = false;
        self.show_settings_modal = false;
        self.show_launch_modal = false;
        self.show_mini_cfg_modal = false;
        self.show_hud_cfg_modal = false;
        self.pending_night_boss = None;
        if self.hud_drag_mode {
            self.finish_hud_drag_mode();
            self.sync_hud(cx);
            self.persist_config();
        }
        self.client
            .set_boss_tab_active(self.active_module == ModuleId::BossRespawn && !mini);
        let hwnd = self.ensure_hwnd();
        if mini {
            self.mini_entered_at = Some(Instant::now());
        } else {
            self.mini_entered_at = None;
            if let Some(pos) = win32::get_window_screen_pos(hwnd)
                && is_valid_screen_pos(pos)
                && self.mini_saved_pos != Some(pos)
            {
                self.mini_saved_pos = Some(pos);
                self.persist_config();
            }
        }
        let saved_pos = self.mini_saved_pos;
        let scale = self.last_scale_factor;
        let pinned = self.mini_pinned;
        let alpha = mini::opacity_to_alpha(self.mini_opacity);
        let (mini_w, mini_h) = self.current_mini_size();
        let seq_ref = Arc::clone(&self.mini_transition_seq);
        let seq = seq_ref.fetch_add(1, Ordering::AcqRel) + 1;
        cx.spawn(async move |_, _| {
            if seq_ref.load(Ordering::Acquire) != seq {
                return;
            }
            if mini {
                win32::set_window_borderless(hwnd, true);
                if let Some((x, y)) = saved_pos {
                    win32::place_window_at(hwnd, x, y, mini_w, mini_h, scale, pinned);
                } else {
                    win32::place_window_top_right(
                        hwnd,
                        mini_w,
                        mini_h,
                        scale,
                        pinned,
                        mini::MINI_EDGE_MARGIN,
                    );
                }
                win32::set_window_opacity(hwnd, alpha);
            } else {
                win32::set_window_opacity(hwnd, 255);
                win32::set_window_borderless(hwnd, false);
                win32::place_window_centered(hwnd, FULL_SIZE.0, FULL_SIZE.1, scale, activate);
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn open_settings_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_settings_modal = true;
        cx.notify();
    }

    pub(super) fn open_mini_cfg_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_mini_cfg_modal = true;
        cx.notify();
    }

    pub(super) fn open_launch_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_launch_modal = true;
        cx.notify();
    }

    pub(super) fn toggle_fold_all(&mut self, cx: &mut Context<Self>) {
        let any_open = CARD_KEYS
            .iter()
            .any(|k| !self.trainer_view.collapsed.contains(*k));
        if any_open {
            for k in CARD_KEYS {
                self.trainer_view.collapsed.insert(k.to_string());
                if let Some(pre) = self.trainer_view.pre_search_collapsed.as_mut() {
                    pre.insert(k.to_string());
                }
            }
        } else {
            self.trainer_view.collapsed.clear();
            if let Some(pre) = self.trainer_view.pre_search_collapsed.as_mut() {
                pre.clear();
            }
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn start_game(&mut self, cx: &mut Context<Self>) {
        if self.launching {
            return;
        }
        let target = match launcher::resolve_launch_target(self.launch_mode, &self.launch_custom_path)
        {
            Ok(p) => p,
            Err(err) => {
                if self.launch_mode == LaunchMode::Custom {
                    self.open_launch_modal(cx);
                }
                self.client.show_toast(err);
                cx.notify();
                return;
            }
        };
        self.launching = true;
        cx.notify();
        let label = self.launch_mode.short_label();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { launcher::launch_game(&target) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.launching = false;
                match res {
                    Ok(()) => shell.client.show_toast(format!("已启动：{label}")),
                    Err(msg) => shell.client.show_toast(msg),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn pick_custom_launcher(&mut self, cx: &mut Context<Self>) {
        if self.picking_launcher {
            return;
        }
        self.picking_launcher = true;
        let hwnd = self.ensure_hwnd();
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { launcher::pick_launch_file(hwnd) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.picking_launcher = false;
                if let Some(path) = picked {
                    shell.launch_custom_path = path;
                    shell.launch_mode = LaunchMode::Custom;
                    shell.persist_config();
                    shell.client.show_toast("已绑定自定义启动文件");
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn toast_overlay(&self, p: Palette) -> Option<AnyElement> {
        let toast = self.snap.toast.clone()?;
        let el = div()
            .absolute()
            .bottom_3()
            .right_4()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py(px(6.0))
            .rounded_lg()
            .bg(p.toast_bg)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.toast_text)
            .child(icon(IconName::Check, 13.0, p.green))
            .child(toast);
        if win32::animations_enabled() {
            let seq = self.toast_seq;
            Some(
                el.with_animation(
                    ("toast-in", seq),
                    Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta).bottom(px(4.0 + 8.0 * delta)),
                )
                .into_any_element(),
            )
        } else {
            Some(el.into_any_element())
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = self.ensure_hwnd();
        self.last_scale_factor = window.scale_factor();

        // Version-gated sync keeps mouse-hover repaints completely lock-free.
        let _ = self.sync_from_client();

        let connected = self.snap.connected;
        let in_world = connected && self.snap.telemetry.in_world;

        let p = Palette::from_theme(cx.theme());
        if self.mini_mode {
            return self.render_mini(p, cx).into_any_element();
        }

        let viewport_w: f32 = window.viewport_size().width.into();
        let compact_sidebar = viewport_w < 700.0;
        let sidebar_w = if viewport_w >= 860.0 {
            208.0
        } else if !compact_sidebar {
            172.0
        } else {
            54.0
        };
        let main_w = (viewport_w - sidebar_w).max(300.0);
        let pad_x = if main_w >= 560.0 { 20.0 } else { 12.0 };

        let sidebar = self.render_sidebar(sidebar_w, compact_sidebar, connected, in_world, p, cx);
        let header = self.render_header(main_w, pad_x, connected, p, cx);

        let this_trainer = cx.entity().clone();
        let this_item = cx.entity().clone();
        let this_boss = cx.entity().clone();
        let body: AnyElement = match self.active_module {
            ModuleId::Trainer => panels::trainer::render(
                &self.snap,
                &self.trainer_view,
                &self.client,
                &self.rune_input,
                &self.search_query,
                main_w,
                p,
                move |action, cx| {
                    this_trainer.update(cx, |shell, cx| {
                        match action {
                            TrainerAction::SaveSlot(idx, pos, block) => {
                                shell.trainer_view.saved_slots[idx] = Some((pos, block));
                                shell.persist_config();
                            }
                            TrainerAction::ToggleCollapse(key) => {
                                if !shell.trainer_view.collapsed.remove(key) {
                                    shell.trainer_view.collapsed.insert(key.to_string());
                                    if let Some(pre) =
                                        shell.trainer_view.pre_search_collapsed.as_mut()
                                    {
                                        pre.insert(key.to_string());
                                    }
                                } else if let Some(pre) =
                                    shell.trainer_view.pre_search_collapsed.as_mut()
                                {
                                    pre.remove(key);
                                }
                                shell.persist_config();
                            }
                            TrainerAction::ArmConfirm(kind) => {
                                shell.trainer_view.confirm_unlock =
                                    Some((kind, Instant::now() + Duration::from_millis(2500)));
                            }
                            TrainerAction::ClearConfirm => {
                                shell.trainer_view.confirm_unlock = None;
                            }
                            TrainerAction::ToggleHud => {
                                shell.toggle_hud(cx);
                                return;
                            }
                            TrainerAction::OpenHudConfig => {
                                shell.open_hud_cfg_modal(cx);
                                return;
                            }
                        }
                        cx.notify();
                    });
                },
            )
            .into_any_element(),
            ModuleId::ItemSpawner => panels::items::render(
                &self.snap,
                &self.item_view,
                &self.client,
                main_w,
                p,
                move |upd, cx| {
                    this_item.update(cx, |shell, cx| {
                        match upd {
                            ItemFilterUpdate::Category(cat) => {
                                shell.item_view.category = cat;
                                if cat != Some(er_trainer_core::ItemCategory::Weapon) {
                                    shell.item_view.weapon_type = None;
                                    shell.item_view.weapon_menu_open = false;
                                    shell.item_view.infusion = 0;
                                    shell.item_view.infusion_open = false;
                                }
                                shell.item_view.rebuild_cache(&shell.search_query);
                            }
                            ItemFilterUpdate::WeaponType(wt) => {
                                shell.item_view.weapon_type = wt;
                                shell.item_view.weapon_menu_open = false;
                                shell.item_view.rebuild_cache(&shell.search_query);
                            }
                            ItemFilterUpdate::ToggleWeaponMenu => {
                                shell.item_view.weapon_menu_open =
                                    !shell.item_view.weapon_menu_open;
                            }
                            ItemFilterUpdate::ToggleInfusion => {
                                shell.item_view.infusion_open = !shell.item_view.infusion_open;
                            }
                            ItemFilterUpdate::Quantity(qty) => shell.item_view.quantity = qty,
                            ItemFilterUpdate::Upgrade(upg) => shell.item_view.upgrade = upg,
                            ItemFilterUpdate::Infusion(inf) => shell.item_view.infusion = inf,
                            ItemFilterUpdate::ToggleFavorite(id) => {
                                if !shell.item_view.favorites.remove(&id) {
                                    shell.item_view.favorites.insert(id);
                                }
                                shell.item_view.rebuild_cache(&shell.search_query);
                                shell.persist_config();
                            }
                        }
                        cx.notify();
                    });
                },
            )
            .into_any_element(),
            ModuleId::BossRespawn => panels::bosses::render(
                &self.snap,
                &self.boss_view,
                &self.client,
                main_w,
                p,
                move |upd, cx| {
                    this_boss.update(cx, |shell, cx| {
                        match upd {
                            BossFilterUpdate::Status(st) => {
                                shell.boss_view.status = st;
                                shell
                                    .boss_view
                                    .rebuild_cache(&shell.search_query, &shell.snap.defeated_flags);
                            }
                            BossFilterUpdate::Region(reg) => {
                                shell.boss_view.region = reg;
                                shell
                                    .boss_view
                                    .rebuild_cache(&shell.search_query, &shell.snap.defeated_flags);
                            }
                            BossFilterUpdate::ToggleRegionStrip => {
                                shell.boss_view.region_open = !shell.boss_view.region_open;
                            }
                            BossFilterUpdate::ToggleFavorite(id) => {
                                if !shell.boss_view.favorites.remove(&id) {
                                    shell.boss_view.favorites.insert(id);
                                }
                                shell
                                    .boss_view
                                    .rebuild_cache(&shell.search_query, &shell.snap.defeated_flags);
                                shell.persist_config();
                            }
                            BossFilterUpdate::RequestNightRespawn(pending) => {
                                shell.modal_seq = shell.modal_seq.wrapping_add(1);
                                shell.pending_night_boss = Some(pending);
                            }
                        }
                        cx.notify();
                    });
                },
            )
            .into_any_element(),
            ModuleId::SaveVault => panels::saves::render(p).into_any_element(),
            ModuleId::ModManager => panels::mods::render(p).into_any_element(),
            ModuleId::Compendium => panels::compendium::render(p).into_any_element(),
        };

        let mut main_col = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(body)
            .when_some(self.snap.last_notice.clone(), |this, notice| {
                let c_dismiss = self.client.clone();
                this.child(
                    div()
                        .mx_5()
                        .mb_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.danger_soft)
                        .border_1()
                        .border_color(p.danger_border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .text_color(p.red)
                        .child(div().flex_1().min_w_0().truncate().child(notice))
                        .child(
                            div()
                                .id("notice-dismiss-btn")
                                .flex_shrink_0()
                                .p(px(2.0))
                                .rounded_sm()
                                .hover(|s| s.bg(p.surface_hover))
                                .on_click(move |_, _, cx| {
                                    c_dismiss.dismiss_notice();
                                    cx.refresh_windows();
                                })
                                .child(icon(IconName::X, 12.0, p.red)),
                        ),
                )
            });
        if let Some(toast) = self.toast_overlay(p) {
            main_col = main_col.child(toast);
        }

        div()
            .id("app-shell-root")
            .relative()
            .size_full()
            .bg(p.bg)
            .flex()
            .child(sidebar)
            .child(main_col)
            .when(self.show_settings_modal, |this| {
                this.child(self.settings_modal(p, cx))
            })
            .when(self.show_mini_cfg_modal, |this| {
                this.child(self.mini_config_modal(p, cx))
            })
            .when(self.show_launch_modal, |this| {
                this.child(self.launch_modal(p, cx))
            })
            .when(self.show_hud_cfg_modal, |this| {
                this.child(self.hud_config_modal(p, cx))
            })
            .when_some(self.pending_night_boss.as_ref(), |this, pending| {
                this.child(self.night_boss_modal(pending, p, cx))
            })
            .into_any_element()
    }
}
