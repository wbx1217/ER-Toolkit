mod mini;
mod modals;
mod ui;

pub use ui::*;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use er_protocol::ActionCommand;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable, Size};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::config::{self, AppConfig};
use crate::hotkeys::{HotkeyListener, HotkeyMode};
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

    fn title(self) -> &'static str {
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
    pub(super) mini_pinned: bool,
    pub(super) mini_opacity: u8,
    pub(super) mini_opacity_menu_open: bool,
    pub(super) auto_mini_in_world: bool,
    prev_in_world: bool,
    pub(super) launch_mode: LaunchMode,
    pub(super) launch_custom_path: String,
    launching: bool,
    pub(super) show_settings_modal: bool,
    pub(super) show_launch_modal: bool,
    pub(super) pending_night_boss: Option<PendingNightBoss>,
    search_input: Entity<InputState>,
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
        let client = TrainerClient::start(cached_names.clone());
        let snap = client.snapshot();
        let last_version = client.version();
        let app_hwnd = Arc::new(AtomicIsize::new(win32::find_app_hwnd().unwrap_or(0)));

        let mut item_view = ItemViewState {
            favorites: cfg.favorite_items,
            ..Default::default()
        };
        if !cached_names.is_empty() {
            item_view.catalog.apply_localized_names(&cached_names);
        }
        item_view.rebuild_cache("");
        let last_names_version = client.names_version();

        let mut boss_view = BossViewState {
            favorites: cfg.favorite_bosses,
            ..Default::default()
        };
        boss_view.rebuild_cache("", &snap.defeated_flags);

        let hotkey_mode = HotkeyMode::parse(&cfg.hotkey_mode);
        let hotkeys = HotkeyListener::new(client.clone(), hotkey_mode, Arc::clone(&app_hwnd));
        let launch_mode = LaunchMode::parse(&cfg.launch_mode);
        let launch_custom_path = cfg.launch_custom_path;

        let trainer_view = TrainerViewState {
            saved_slots: cfg.saved_slots,
            collapsed: cfg.collapsed_sections,
            hotkey_mode,
            ..Default::default()
        };

        let hidden_modules: HashSet<ModuleId> = cfg
            .hidden_modules
            .iter()
            .filter_map(|k| ModuleId::from_key(k))
            .collect();

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索... (Ctrl+K)"));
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
                this.item_view.rebuild_cache(&this.search_query);
                this.boss_view
                    .rebuild_cache(&this.search_query, &this.snap.defeated_flags);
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
                        || shell.pending_night_boss.is_some()
                    {
                        shell.show_settings_modal = false;
                        shell.show_launch_modal = false;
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

        let prev_in_world = snap.connected && snap.telemetry.in_world;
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
            mini_pinned: true,
            mini_opacity: cfg.mini_opacity.clamp(40, 100),
            mini_opacity_menu_open: false,
            auto_mini_in_world: cfg.auto_mini_in_world,
            prev_in_world,
            launch_mode,
            launch_custom_path,
            launching: false,
            show_settings_modal: false,
            show_launch_modal: false,
            pending_night_boss: None,
            search_input,
            search_query: String::new(),
            trainer_view,
            item_view,
            boss_view,
            _input_sub: input_sub,
            _keystroke_sub: keystroke_sub,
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
            hotkey_mode: self.hotkey_mode.as_str().to_string(),
            launch_mode: self.launch_mode.as_str().to_string(),
            launch_custom_path: self.launch_custom_path.clone(),
        };
        cfg.save();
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
            if defeated_changed {
                self.boss_view
                    .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
            }
            changed = true;
        }
        let nver = self.client.names_version();
        if nver != self.last_names_version {
            self.last_names_version = nver;
            let names = self.client.localized_names();
            self.item_view.catalog.apply_localized_names(&names);
            self.item_view.rebuild_cache(&self.search_query);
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
        if self.mini_mode == mini {
            return;
        }
        self.mini_mode = mini;
        self.mini_opacity_menu_open = false;
        self.show_settings_modal = false;
        self.show_launch_modal = false;
        self.pending_night_boss = None;
        let hwnd = self.ensure_hwnd();
        let scale = window.scale_factor();
        let pinned = self.mini_pinned;
        let alpha = mini::opacity_to_alpha(self.mini_opacity);
        // Dispatch atomic resize+move asynchronously to avoid re-entrant WM_SIZE borrow conflicts.
        cx.spawn(async move |_, _| {
            if mini {
                win32::place_window_top_right(
                    hwnd,
                    mini::MINI_SIZE.0,
                    mini::MINI_SIZE.1,
                    scale,
                    pinned,
                    mini::MINI_EDGE_MARGIN,
                );
                win32::set_window_opacity(hwnd, alpha);
            } else {
                win32::set_window_opacity(hwnd, 255);
                win32::place_window_centered(hwnd, FULL_SIZE.0, FULL_SIZE.1, scale);
            }
        })
        .detach();
        cx.notify();
    }

    fn open_settings_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_settings_modal = true;
        cx.notify();
    }

    fn open_launch_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.show_launch_modal = true;
        cx.notify();
    }

    fn toggle_fold_all(&mut self, cx: &mut Context<Self>) {
        let any_open = CARD_KEYS
            .iter()
            .any(|k| !self.trainer_view.collapsed.contains(*k));
        if any_open {
            for k in CARD_KEYS {
                self.trainer_view.collapsed.insert(k.to_string());
            }
        } else {
            self.trainer_view.collapsed.clear();
        }
        self.persist_config();
        cx.notify();
    }

    fn start_game(&mut self, cx: &mut Context<Self>) {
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
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { launcher::pick_launch_file() })
                .await;
            if let Some(path) = picked {
                let _ = this.update(cx, |shell, cx| {
                    shell.launch_custom_path = path;
                    shell.launch_mode = LaunchMode::Custom;
                    shell.persist_config();
                    shell.client.show_toast("已绑定自定义启动文件");
                    cx.notify();
                });
            }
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
            .child(icon(IconName::Check, 13.0, rgb(0x4ade80).into()))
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

    fn nav_item(
        &self,
        id: &'static str,
        module: ModuleId,
        compact: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.active_module == module;
        let mut el = div()
            .id(id)
            .flex()
            .items_center()
            .rounded_md()
            .cursor_pointer()
            .bg(if active {
                p.surface_active
            } else {
                rgba(0x00000000).into()
            })
            .text_color(if active { p.text } else { p.text_secondary })
            .hover(|s| s.bg(p.surface_active).text_color(p.text))
            .active(|s| s.bg(p.border_strong))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_module = module;
                this.client
                    .set_boss_tab_active(module == ModuleId::BossRespawn);
                cx.notify();
            }));

        if compact {
            el = el.justify_center().size(px(34.0)).child(icon(
                module.icon(),
                15.0,
                if active { p.accent } else { p.muted },
            ));
        } else {
            el = el
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(6.0))
                .child(icon(
                    module.icon(),
                    14.0,
                    if active { p.accent } else { p.muted },
                ))
                .child(
                    div()
                        .text_sm()
                        .whitespace_nowrap()
                        .font_weight(if active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(module.title()),
                );
        }
        el
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = self.ensure_hwnd();

        // Version-gated sync keeps mouse-hover repaints completely lock-free.
        let _ = self.sync_from_client();

        let connected = self.snap.connected;
        let in_world = connected && self.snap.telemetry.in_world;
        if in_world != self.prev_in_world {
            self.prev_in_world = in_world;
            if self.auto_mini_in_world {
                self.set_mini_mode(in_world, window, cx);
            }
        }

        let p = Palette::alabaster();
        if self.mini_mode {
            return self.render_mini(p, cx).into_any_element();
        }

        let (dot_color, status_text) = if !connected {
            (p.amber, "等待游戏启动")
        } else if in_world {
            (p.green, "已连接 · 游戏中")
        } else {
            (p.amber, "已连接 · 读取中")
        };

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

        let mut primary_nav = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(compact_sidebar, |d| d.items_center());
        if !compact_sidebar {
            primary_nav = primary_nav.child(
                div()
                    .px(px(10.0))
                    .pb_1()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child("常用"),
            );
        }
        primary_nav = primary_nav.child(self.nav_item(
            "nav-trainer",
            ModuleId::Trainer,
            compact_sidebar,
            p,
            cx,
        ));
        if !self.hidden_modules.contains(&ModuleId::ItemSpawner) {
            primary_nav = primary_nav.child(self.nav_item(
                "nav-items",
                ModuleId::ItemSpawner,
                compact_sidebar,
                p,
                cx,
            ));
        }
        if !self.hidden_modules.contains(&ModuleId::BossRespawn) {
            primary_nav = primary_nav.child(self.nav_item(
                "nav-boss",
                ModuleId::BossRespawn,
                compact_sidebar,
                p,
                cx,
            ));
        }

        let has_ext = !self.hidden_modules.contains(&ModuleId::SaveVault)
            || !self.hidden_modules.contains(&ModuleId::ModManager)
            || !self.hidden_modules.contains(&ModuleId::Compendium);

        let mut ext_nav = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(compact_sidebar, |d| {
                d.items_center().pt_1().border_t_1().border_color(p.border)
            });
        if has_ext {
            if !compact_sidebar {
                ext_nav = ext_nav.child(
                    div()
                        .px(px(10.0))
                        .pt_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .child("工具"),
                );
            }
            if !self.hidden_modules.contains(&ModuleId::SaveVault) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-saves",
                    ModuleId::SaveVault,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
            if !self.hidden_modules.contains(&ModuleId::ModManager) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-mods",
                    ModuleId::ModManager,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
            if !self.hidden_modules.contains(&ModuleId::Compendium) {
                ext_nav = ext_nav.child(self.nav_item(
                    "nav-comp",
                    ModuleId::Compendium,
                    compact_sidebar,
                    p,
                    cx,
                ));
            }
        }

        let sidebar = if compact_sidebar {
            div()
                .w(px(sidebar_w))
                .flex_shrink_0()
                .h_full()
                .bg(p.sidebar)
                .border_r_1()
                .border_color(p.border)
                .py_3()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(26.0))
                        .mb_1()
                        .rounded_md()
                        .bg(p.accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(IconName::Flame, 14.0, p.surface)),
                )
                .child(primary_nav)
                .child(ext_nav)
                .child(div().flex_1())
                .child({
                    let mut btn = div()
                        .id("btn-start-game-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center();
                    if connected {
                        btn = btn
                            .bg(p.green_soft)
                            .border_1()
                            .border_color(p.green_border)
                            .child(div().size(px(7.0)).rounded_full().bg(p.green));
                    } else {
                        btn = btn
                            .bg(p.accent)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.start_game(cx)))
                            .child(icon(IconName::Play, 13.0, p.surface));
                    }
                    btn
                })
                .child(
                    div()
                        .id("footer-launch-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_active))
                        .on_click(cx.listener(|this, _, _, cx| this.open_launch_modal(cx)))
                        .child(icon(IconName::ArrowLeftRight, 15.0, p.text_secondary)),
                )
                .child(
                    div()
                        .id("footer-settings-compact")
                        .size(px(34.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_active))
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings_modal(cx)))
                        .child(icon(IconName::Settings2, 15.0, p.text_secondary)),
                )
        } else {
            div()
                .w(px(sidebar_w))
                .flex_shrink_0()
                .h_full()
                .bg(p.sidebar)
                .border_r_1()
                .border_color(p.border)
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(6.0))
                        .py_1()
                        .mb_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .size(px(20.0))
                                        .rounded_md()
                                        .bg(p.accent)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icon(IconName::Flame, 12.0, p.surface)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text)
                                        .child("ER-Modifier"),
                                ),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .text_color(p.muted)
                                .child("2.7.2"),
                        ),
                )
                .child(primary_nav)
                .child(ext_nav)
                .child(div().flex_1())
                .child(
                    div()
                        .p(px(8.0))
                        .rounded_lg()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("sidebar-launch-switcher")
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px(px(5.0))
                                .py(px(4.0))
                                .rounded_md()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.surface_hover))
                                .active(|s| s.bg(p.surface_active))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.open_launch_modal(cx)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(1.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .size(px(6.0))
                                                        .rounded_full()
                                                        .bg(dot_color),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .whitespace_nowrap()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(p.text)
                                                        .child(self.launch_mode.short_label()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .pl(px(12.0))
                                                .text_xs()
                                                .whitespace_nowrap()
                                                .text_color(p.muted)
                                                .child(status_text),
                                        ),
                                )
                                .child(icon(IconName::ArrowLeftRight, 12.0, p.muted)),
                        )
                        .child({
                            let mut btn = div()
                                .id("btn-start-game")
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .h(px(28.0))
                                .rounded_md()
                                .text_xs()
                                .whitespace_nowrap()
                                .font_weight(FontWeight::MEDIUM);

                            if connected {
                                btn = btn
                                    .bg(p.green_soft)
                                    .border_1()
                                    .border_color(p.green_border)
                                    .text_color(p.green)
                                    .child(div().size(px(6.0)).rounded_full().bg(p.green))
                                    .child("游戏运行中");
                            } else if self.launching {
                                btn = btn
                                    .bg(p.surface_active)
                                    .text_color(p.text_secondary)
                                    .child("正在启动…");
                            } else {
                                btn = btn
                                    .bg(p.accent)
                                    .text_color(p.surface)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.accent_hover))
                                    .active(|s| s.bg(rgb(0x63411b)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_game(cx);
                                    }))
                                    .child(icon(IconName::Play, 11.0, p.surface))
                                    .child("开始游戏");
                            }
                            btn
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(px(2.0))
                                .child(
                                    div()
                                        .id("footer-hotkey-chip")
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .px(px(4.0))
                                        .py(px(2.0))
                                        .rounded_sm()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_settings_modal(cx)
                                        }))
                                        .child(icon(IconName::Keyboard, 11.0, p.muted))
                                        .child(
                                            div()
                                                .text_xs()
                                                .whitespace_nowrap()
                                                .text_color(p.muted)
                                                .child(self.hotkey_mode.footer_label()),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("footer-settings-btn")
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .rounded_sm()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_settings_modal(cx)
                                        }))
                                        .child(icon(IconName::Settings2, 11.0, p.text_secondary))
                                        .child(
                                            div()
                                                .text_xs()
                                                .whitespace_nowrap()
                                                .text_color(p.text_secondary)
                                                .child("设置"),
                                        ),
                                ),
                        ),
                )
        };

        let active_count = count_active_mods(&self.snap);
        let reset_label = if active_count > 0 {
            format!("还原 ({active_count})")
        } else {
            "还原".to_string()
        };
        let c_reset = self.client.clone();
        let ent_fold = cx.entity().clone();
        let compact_fold = main_w < 580.0;
        let compact_mini = main_w < 480.0;

        let mut header = div()
            .flex_shrink_0()
            .h(px(46.0))
            .px(px(pad_x))
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(self.active_module.icon(), 14.0, p.accent))
                    .child(
                        div()
                            .text_sm()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(self.active_module.title()),
                    ),
            )
            .child(div().flex_1().min_w(px(6.0)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(110.0))
                    .max_w(px(230.0))
                    .child(
                        Input::new(&self.search_input)
                            .with_size(Size::Small)
                            .cleanable(true),
                    ),
            )
            .child({
                let mut mini_btn = div()
                    .id("btn-enter-mini")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(if compact_mini { 6.0 } else { 8.0 }))
                    .py(px(if compact_mini { 4.5 } else { 3.5 }))
                    .rounded_md()
                    .border_1()
                    .border_color(p.border_strong)
                    .bg(p.surface)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .active(|s| s.bg(p.surface_active))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_mini_mode(true, window, cx);
                    }))
                    .child(icon(IconName::PictureInPicture2, 12.0, p.text_secondary));
                if !compact_mini {
                    mini_btn = mini_btn.child("迷你");
                }
                mini_btn
            });

        if self.active_module == ModuleId::Trainer {
            if compact_fold {
                header = header.child(
                    div()
                        .id("btn-fold-all")
                        .flex_shrink_0()
                        .px(px(6.0))
                        .py(px(4.5))
                        .rounded_md()
                        .border_1()
                        .border_color(p.border_strong)
                        .bg(p.surface)
                        .cursor_pointer()
                        .hover(|s| s.bg(p.surface_hover))
                        .active(|s| s.bg(p.surface_active))
                        .on_click(move |_, _, cx| {
                            ent_fold.update(cx, |this, cx| this.toggle_fold_all(cx));
                        })
                        .child(icon(IconName::ChevronsUpDown, 12.0, p.text_secondary)),
                );
            } else {
                header = header.child(action_btn(
                    "btn-fold-all",
                    Some(IconName::ChevronsUpDown),
                    "全部折/展",
                    true,
                    p,
                    move |cx| {
                        ent_fold.update(cx, |this, cx| this.toggle_fold_all(cx));
                    },
                ));
            }
        }

        header = header.child(action_btn(
            "btn-reset-all",
            Some(IconName::RotateCcw),
            reset_label,
            connected,
            p,
            move |_| {
                c_reset.run_action(ActionCommand::RollbackAll);
            },
        ));

        let this_trainer = cx.entity().clone();
        let this_item = cx.entity().clone();
        let this_boss = cx.entity().clone();
        let body: AnyElement = match self.active_module {
            ModuleId::Trainer => panels::trainer::render(
                &self.snap,
                &self.trainer_view,
                &self.client,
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
                this.child(
                    div()
                        .mx_5()
                        .mb_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(0xfef2f2))
                        .border_1()
                        .border_color(rgb(0xfecaca))
                        .text_xs()
                        .text_color(p.red)
                        .child(notice),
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
            .when(self.show_launch_modal, |this| {
                this.child(self.launch_modal(p, cx))
            })
            .when_some(self.pending_night_boss.as_ref(), |this, pending| {
                this.child(self.night_boss_modal(pending, p, cx))
            })
            .into_any_element()
    }
}
