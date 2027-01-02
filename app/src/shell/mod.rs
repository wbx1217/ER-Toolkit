mod desktop_ops;
mod feedback;
mod keybindings;
mod mini;
mod modals;
mod modals_hotkeys;
mod modals_overlays;
mod modals_saves;
mod saves_ops;
#[cfg(test)]
pub(crate) use saves_ops::purge_confirmed_history;
mod sidebar;
mod ui;

pub use ui::*;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gracevault_core::SystemClock;
use gracevault_core::desktop::{CloseBehavior, F9Timer};
use gracevault_core::service::ServiceConfig;
use gracevault_core::storage::VaultStorageStats;
use gracevault_model::AppModel;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::theme::{ActiveTheme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use er_protocol::ids;
use er_protocol::FeatureId;
use er_trainer_core::{
    BossRegion, BossStatusFilter, FeatureCategory, FeatureRegistry, ItemCategory, WeaponType,
};
use er_trainer_core::items::INFUSIONS;

use crate::catalog::SharedCatalogs;
use crate::config::{self, AppConfig, HUD_LAYOUT_FIELDS, HudConfig, HudLayout};
use crate::desktop::instance::InstanceGuard;
use crate::desktop::tray::TrayController;
use crate::desktop::{DesktopEventReceiver, DesktopEventSender};
use crate::hotkeys::{HotkeyAction, HotkeyListener, HotkeyMap};
use crate::hud::HudController;
use crate::ipc::{ClientSnapshot, TrainerClient};
use crate::launcher::{self, LaunchMode};
use crate::panels::{
    self,
    bosses::{BossFilterUpdate, BossViewState, PendingNightBoss},
    items::{ItemFilterUpdate, ItemViewState},
    trainer::{
        BUFF_VALUES, CARD_KEYS, DAMAGE_IN_VALUES, DAMAGE_OUT_VALUES, LIGHT_VALUES,
        PICKUP_MASK_BITS, PICKUP_RANGE_VALUES, SPEED_VALUES, TrainerAction, TrainerFocusHandles,
        TrainerViewState,
    },
};
use crate::vault_handle::SharedVaultHandle;
use crate::win32;

pub(crate) const FULL_SIZE: (f32, f32) = (1060.0, 700.0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemFocusTarget {
    Category(usize),
    WeaponTrigger,
    WeaponClear,
    WeaponChip(usize),
    Upgrade(usize),
    InfusionTrigger,
    Infusion(usize),
    Quantity(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrainerFocusTarget {
    DamageOut(usize),
    DamageIn(usize),
    Speed(usize),
    PickupMask(usize),
    PickupRange(usize),
    Light(usize),
    Buff(usize),
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SettingsTab {
    General,
    Trainer,
    Hotkeys,
    Saves,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsTrainerTarget {
    MemoryReset,
    MemoryGroup { page: usize, on: bool },
    MemoryFeature(FeatureId),
    AutoMini,
    MiniQuickSave,
    MiniConfig,
    HudConfig,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsHotkeyTarget {
    Master,
    Preset(usize),
    Search,
    BoundOnly,
    Binding(HotkeyAction),
    Clear(HotkeyAction),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsSavesTarget {
    VaultPick,
    VaultOpen,
    VaultReset,
    Keep(usize),
    PruneCancel,
    PruneOk,
    AutoBackup,
    Interval(usize),
    OpenHotkeys,
    StatsRefresh,
    CleanupExpired,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LaunchModalTarget {
    Mode(usize),
    Pick,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParryModalTarget {
    Mode(usize),
    Bit(usize),
    Records,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MiniConfigTarget {
    Preset(usize),
    Item(usize),
    Bar(usize),
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HudModalTarget {
    Tab(usize),
    ResetPos,
    DragToggle,
    Opacity(usize),
    Scale(usize),
    Flag(usize),
    CopyParams,
    ResetLayout,
    Dec(usize),
    Input(usize),
    Inc(usize),
    Done,
}

const MINI_PRESET_COMPACT: [u16; 6] = [1, 2, 3, 4, 7, 24];
const MINI_PRESET_FULL: [u16; 15] = [1, 2, 3, 4, 7, 10, 9, 24, 25, 16, 33, 15, 8, 5, 11];
const HUD_OPACITY_VALUES: [u8; 6] = [100, 90, 80, 70, 60, 50];
const HUD_SCALE_VALUES: [u8; 5] = [80, 90, 100, 115, 130];
const HUD_ANCHOR_POS: usize = 0;
const HUD_ANCHOR_TABS: usize = 1;
const HUD_ANCHOR_OPACITY: usize = 2;
const HUD_ANCHOR_SCALE: usize = 3;
const HUD_ANCHOR_FLAGS: usize = 4;
const HUD_ANCHOR_ACTIONS: usize = 10;
const HUD_ANCHOR_FIELDS: usize = 11;
const HUD_ANCHOR_COUNT: usize = 20;
const PARRY_BIT_FLAGS: [u8; 6] = [
    er_protocol::parry_display::PLAYER,
    er_protocol::parry_display::INTERCEPT,
    er_protocol::parry_display::ENEMY,
    er_protocol::parry_display::BLOCKED,
    er_protocol::parry_display::WINDOW,
    er_protocol::parry_display::UNKNOWN,
];

struct SettingsHotkeyActionFocus {
    action: HotkeyAction,
    binding: FocusHandle,
    clear: FocusHandle,
    anchor: ScrollAnchor,
}

pub(super) struct SaveUiState {
    pub(super) vault_dir: String,
    pub(super) vault_handle: SharedVaultHandle,
    pub(super) save_model: Option<AppModel>,
    pub(super) vault_init_error: Option<String>,
    pub(super) last_vault_version: u64,
    pub(super) in_flight_vault_jobs: Arc<AtomicUsize>,
    pub(super) history: panels::saves::SaveList,
    pub(super) empty_bin: Option<Vec<i64>>,
    pub(super) profile_menu_open: bool,
    pub(super) profile_menu_index: usize,
    pub(super) vault_stats: Option<VaultStorageStats>,
    pub(super) vault_stats_loading: bool,
    pub(super) vault_switch_error: Option<String>,
    pub(super) picking_vault_dir: bool,
    pub(super) switching: bool,
    pub(super) generation: u64,
    pub(super) refreshing: bool,
    pub(super) pending_max_keep_prune: Option<(u32, usize)>,
    pub(super) note_input: Entity<InputState>,
    pub(super) pending_note_seed: Option<String>,
    pub(super) pending_scroll_note: bool,
    pub(super) detail_scroll: ScrollHandle,
    pub(super) inspector_w: f32,
    pub(super) resizing_inspector: Option<(f32, f32)>,
}

pub(super) struct DesktopRuntime {
    pub(super) _instance_guard: Option<InstanceGuard>,
    pub(super) desktop_tx: DesktopEventSender,
    pub(super) desktop_rx: DesktopEventReceiver,
    pub(super) tray_controller: Option<TrayController>,
    pub(super) f9_timer: F9Timer,
    pub(super) allow_close: Arc<AtomicBool>,
    pub(super) close_behavior: CloseBehavior,
    pub(super) show_close_confirm_modal: bool,
    pub(super) close_confirm_remember: bool,
    pub(super) autostart_enabled: bool,
    pub(super) thumb_cache: desktop_ops::ThumbLruCache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    Trainer,

    ItemSpawner,
    BossRespawn,
    SaveVault,
}

impl ModuleId {
    fn key(self) -> &'static str {
        match self {
            ModuleId::Trainer => "trainer",

            ModuleId::ItemSpawner => "items",
            ModuleId::BossRespawn => "bosses",
            ModuleId::SaveVault => "saves",
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            ModuleId::Trainer => "游戏修改",

            ModuleId::ItemSpawner => "物品生成",
            ModuleId::BossRespawn => "Boss 挑战",
            ModuleId::SaveVault => "存档管理",
        }
    }

    pub(super) fn icon(self) -> IconName {
        match self {
            ModuleId::Trainer => IconName::SlidersHorizontal,

            ModuleId::ItemSpawner => IconName::Package,
            ModuleId::BossRespawn => IconName::Swords,
            ModuleId::SaveVault => IconName::Archive,
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Some(match k {
            "trainer" => ModuleId::Trainer,

            "items" => ModuleId::ItemSpawner,
            "bosses" => ModuleId::BossRespawn,
            "saves" => ModuleId::SaveVault,
            _ => return None,
        })
    }
}

pub struct AppShell {
    pub(super) client: TrainerClient,
    pub(super) snap: ClientSnapshot,
    last_version: u64,
    last_names_version: u64,
    feedback: feedback::Feedback,
    last_toast: Option<String>,
    toast_seq: u64,
    modal_seq: u64,
    pub(super) close_confirm_primary_focus: FocusHandle,
    pub(super) close_confirm_exit_focus: FocusHandle,
    close_confirm_return_focus: Option<FocusHandle>,
    close_confirm_was_open: bool,
    pub(super) launch_row_focus: FocusHandle,
    pub(super) mini_cfg_row_focus: FocusHandle,
    pub(super) hud_cfg_row_focus: FocusHandle,
    pub(super) parry_cfg_focus: FocusHandle,
    launch_mode_focus: [FocusHandle; 3],
    launch_pick_focus: FocusHandle,
    parry_mode_focus: [FocusHandle; 2],
    parry_bit_focus: [FocusHandle; 6],
    parry_records_focus: FocusHandle,
    hud_tab_focus: [FocusHandle; 2],
    hud_reset_pos_focus: FocusHandle,
    hud_drag_toggle_focus: FocusHandle,
    hud_opacity_focus: [FocusHandle; 6],
    hud_scale_focus: [FocusHandle; 5],
    hud_flag_focus: Vec<FocusHandle>,
    hud_copy_params_focus: FocusHandle,
    hud_reset_layout_focus: FocusHandle,
    hud_step_dec_focus: Vec<FocusHandle>,
    hud_step_inc_focus: Vec<FocusHandle>,
    hud_layout_input_focus: Vec<FocusHandle>,
    hud_cfg_scroll_handle: ScrollHandle,
    hud_modal_anchors: Vec<ScrollAnchor>,
    mini_preset_focus: [FocusHandle; 3],
    mini_item_focus: Vec<FocusHandle>,
    mini_bar_focus: [FocusHandle; 3],
    pub(super) mini_opacity_trigger_focus: FocusHandle,
    pub(super) mini_opacity_option_focus: [FocusHandle; mini::MINI_OPACITY_OPTIONS.len()],
    pub(super) settings_nav_focus: [FocusHandle; 4],
    pub(super) settings_theme_focus: [FocusHandle; 2],
    pub(super) settings_vis_items_focus: FocusHandle,
    pub(super) settings_vis_boss_focus: FocusHandle,
    pub(super) settings_autostart_focus: FocusHandle,
    pub(super) settings_close_behavior_focus: [FocusHandle; 3],
    settings_memory_reset_focus: FocusHandle,
    settings_memory_group_focus: Vec<FocusHandle>,
    settings_memory_feature_focus: Vec<FocusHandle>,
    settings_auto_mini_focus: FocusHandle,
    settings_mini_qsave_focus: FocusHandle,
    settings_hotkey_master_focus: FocusHandle,
    settings_hotkey_preset_focus: [FocusHandle; 3],
    settings_hotkey_search_focus: FocusHandle,
    settings_hotkey_bound_only_focus: FocusHandle,
    settings_hotkey_action_focus: Vec<SettingsHotkeyActionFocus>,
    settings_vault_pick_focus: FocusHandle,
    settings_vault_open_focus: FocusHandle,
    settings_vault_reset_focus: FocusHandle,
    settings_keep_focus: [FocusHandle; 5],
    settings_keep_prune_cancel_focus: FocusHandle,
    settings_keep_prune_ok_focus: FocusHandle,
    settings_auto_backup_focus: FocusHandle,
    settings_interval_focus: [FocusHandle; 4],
    settings_saves_hotkeys_focus: FocusHandle,
    settings_stats_refresh_focus: FocusHandle,
    settings_cleanup_expired_focus: FocusHandle,
    settings_scroll_handles: [ScrollHandle; 4],
    settings_general_anchors: Vec<ScrollAnchor>,
    settings_trainer_anchors: Vec<ScrollAnchor>,
    settings_hotkey_header_anchors: Vec<ScrollAnchor>,
    settings_saves_anchors: Vec<ScrollAnchor>,
    settings_focus_ready: bool,
    pub(super) settings_gear_focus: FocusHandle,
    pub(super) settings_return_to_gear: bool,
    pub(super) start_game_focus: FocusHandle,
    pub(super) launch_switcher_focus: FocusHandle,
    pub(super) modal_primary_focus: FocusHandle,
    pub(super) modal_confirm_focus: FocusHandle,
    modal_return_focus: Option<FocusHandle>,
    modal_was_open: bool,
    pub(super) save_journal_focus: FocusHandle,
    pub(super) save_export_focus: FocusHandle,
    pub(super) save_lightbox_focus: FocusHandle,
    pub(super) save_purge_focus: FocusHandle,
    pub(super) clear_recycle_focus: FocusHandle,
    pub(super) save_view_tabs_focus: [FocusHandle; 5],
    pub(super) save_profile_focus: FocusHandle,
    pub(super) save_recycle_focus: FocusHandle,
    pub(super) save_import_focus: FocusHandle,
    pub(super) save_backup_focus: FocusHandle,
    pub(super) trainer_actions_focus: [FocusHandle; 2],
    pub(super) trainer_filter_hovered: bool,
    pub(super) trainer_reset_hovered: bool,
    pub(super) settings_gear_hovered: bool,
    trainer_damage_out_focus: [FocusHandle; 4],
    trainer_damage_in_focus: [FocusHandle; 4],
    trainer_speed_focus: [FocusHandle; 5],
    trainer_pickup_mask_focus: [FocusHandle; 4],
    trainer_pickup_range_focus: [FocusHandle; 5],
    trainer_light_focus: [FocusHandle; 4],
    trainer_buff_focus: [FocusHandle; 4],
    pub(super) item_category_focus: [FocusHandle; 12],
    pub(super) item_weapon_type_focus: FocusHandle,
    pub(super) item_weapon_clear_focus: FocusHandle,
    pub(super) item_weapon_chip_focus: Vec<FocusHandle>,
    pub(super) item_upgrade_focus: [FocusHandle; 3],
    pub(super) item_infusion_trigger_focus: FocusHandle,
    pub(super) item_infusion_focus: [FocusHandle; 13],
    pub(super) item_quantity_focus: [FocusHandle; 3],
    pub(super) boss_status_focus: [FocusHandle; 3],
    pub(super) boss_region_focus: [FocusHandle; 8],
    pub(super) boss_region_toggle_focus: FocusHandle,
    pub(super) boss_refresh_focus: FocusHandle,
    pub(super) active_module: ModuleId,
    pub(super) hidden_modules: HashSet<ModuleId>,
    pub(super) hotkey_map: HotkeyMap,
    pub(super) hotkeys: HotkeyListener,
    pub(super) bound_only: bool,
    pub(super) hotkey_search_input: Entity<InputState>,
    pub(super) hotkey_search_query: String,
    pub(super) capturing_hotkey: Option<HotkeyAction>,
    pub(super) hotkey_capture_error: Option<String>,
    _hotkey_search_sub: Subscription,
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
    pub(super) mini_show_quick_save: bool,
    pub(super) show_mini_cfg_modal: bool,
    pub(super) auto_mini_in_world: bool,
    pub(super) settings_tab: SettingsTab,
    pub(super) pending_sync_search: bool,
    pub(super) saves: SaveUiState,
    pub(super) desktop: DesktopRuntime,
    _note_sub: Subscription,
    pub(super) launch_mode: LaunchMode,
    pub(super) launch_custom_path: String,
    launching: bool,
    picking_launcher: bool,
    pub(super) show_settings_modal: bool,
    pub(super) show_launch_modal: bool,
    pub(super) show_hud_cfg_modal: bool,
    pub(super) show_parry_cfg_modal: bool,
    pub(super) hud_cfg_tab: u8,
    pub(super) hud_cfg: HudConfig,
    pub(super) hud_drag_mode: bool,
    hud: HudController,
    pub(super) hud_layout_inputs: Vec<Entity<InputState>>,
    _hud_layout_subs: Vec<Subscription>,
    pub(super) pending_night_boss: Option<PendingNightBoss>,
    search_input: Entity<InputState>,
    rune_input: Entity<InputState>,
    queries: std::collections::HashMap<ModuleId, String>,
    search_query: String,
    pub(super) trainer_view: TrainerViewState,
    item_view: ItemViewState,
    boss_view: BossViewState,
    _input_sub: Subscription,
    _keystroke_sub: Subscription,
}

impl AppShell {
    pub fn new(
        window: &mut Window,
        instance_guard: InstanceGuard,
        desktop_tx: DesktopEventSender,
        desktop_rx: DesktopEventReceiver,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut cfg = AppConfig::load();
        if cfg.hud.enabled && cfg.memory.remembers(er_protocol::ids::TARGET_HUD) {
            cfg.memory.set(er_protocol::ids::TARGET_HUD, 1.);
        }
        let cached_names = config::load_zhocn_cache();
        let catalogs = Arc::new(SharedCatalogs::default());
        let vault_cfg =
            ServiceConfig::structured(cfg.resolved_vault_dir(), config::default_save_root());
        let (save_model, vault_init_error) = match AppModel::open(vault_cfg, Arc::new(SystemClock))
        {
            Ok(m) => (Some(m), None),
            Err(e) => (None, Some(e.message)),
        };
        let last_vault_version = save_model
            .as_ref()
            .map(|m| m.service().state_version())
            .unwrap_or(0);
        let in_flight_vault_jobs = Arc::new(AtomicUsize::new(0));
        let vault_handle = SharedVaultHandle::new(save_model.as_ref().map(|m| m.service().clone()));
        let (hud_wake, hud_events) = async_channel::bounded(1);
        let client = TrainerClient::start(
            cfg.memory.clone(),
            cached_names.clone(),
            Arc::clone(&catalogs),
            hud_wake,
        );
        let hud_cfg = cfg.hud.clone();
        client.set_hud_settings(&hud_cfg);
        client.set_hud_active(hud_cfg.enabled);
        let hud = HudController::new(hud_cfg.clone());
        cx.spawn(async move |this, cx| {
            while hud_events.recv().await.is_ok() {
                if this.update(cx, |shell, cx| shell.refresh_hud(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let allow_close = Arc::new(AtomicBool::new(false));
        let close_allow = Arc::clone(&allow_close);
        let close_weak = cx.entity().downgrade();
        let close_confirm_primary_focus = cx.focus_handle();
        let close_confirm_focus_for_window = close_confirm_primary_focus.clone();
        let close_confirm_exit_focus = cx.focus_handle();
        let launch_row_focus = cx.focus_handle();
        let mini_cfg_row_focus = cx.focus_handle();
        let hud_cfg_row_focus = cx.focus_handle();
        let parry_cfg_focus = cx.focus_handle();
        let launch_mode_focus = std::array::from_fn(|_| cx.focus_handle());
        let launch_pick_focus = cx.focus_handle();
        let parry_mode_focus = std::array::from_fn(|_| cx.focus_handle());
        let parry_bit_focus = std::array::from_fn(|_| cx.focus_handle());
        let parry_records_focus = cx.focus_handle();
        let hud_tab_focus = std::array::from_fn(|_| cx.focus_handle());
        let hud_reset_pos_focus = cx.focus_handle();
        let hud_drag_toggle_focus = cx.focus_handle();
        let hud_opacity_focus = std::array::from_fn(|_| cx.focus_handle());
        let hud_scale_focus = std::array::from_fn(|_| cx.focus_handle());
        let hud_flag_focus = (0..12).map(|_| cx.focus_handle()).collect();
        let hud_copy_params_focus = cx.focus_handle();
        let hud_reset_layout_focus = cx.focus_handle();
        let hud_step_dec_focus = (0..HUD_LAYOUT_FIELDS.len())
            .map(|_| cx.focus_handle())
            .collect();
        let hud_step_inc_focus = (0..HUD_LAYOUT_FIELDS.len())
            .map(|_| cx.focus_handle())
            .collect();
        let hud_cfg_scroll_handle = ScrollHandle::new();
        let hud_modal_anchors = (0..HUD_ANCHOR_COUNT)
            .map(|_| ScrollAnchor::for_handle(hud_cfg_scroll_handle.clone()))
            .collect();
        let mini_preset_focus = std::array::from_fn(|_| cx.focus_handle());
        let mini_item_focus = (0..FeatureRegistry::new().all_mini_candidates().len())
            .map(|_| cx.focus_handle())
            .collect();
        let mini_bar_focus = std::array::from_fn(|_| cx.focus_handle());
        let mini_opacity_trigger_focus = cx.focus_handle();
        let mini_opacity_option_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_nav_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_theme_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_vis_items_focus = cx.focus_handle();
        let settings_vis_boss_focus = cx.focus_handle();
        let settings_autostart_focus = cx.focus_handle();
        let settings_close_behavior_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_memory_reset_focus = cx.focus_handle();
        let settings_memory_group_focus = (0..crate::trainer_memory::PAGES.len() * 2)
            .map(|_| cx.focus_handle())
            .collect();
        let settings_memory_feature_focus = (0..crate::trainer_memory::features().count())
            .map(|_| cx.focus_handle())
            .collect();
        let settings_auto_mini_focus = cx.focus_handle();
        let settings_mini_qsave_focus = cx.focus_handle();
        let settings_vault_pick_focus = cx.focus_handle();
        let settings_vault_open_focus = cx.focus_handle();
        let settings_vault_reset_focus = cx.focus_handle();
        let settings_keep_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_keep_prune_cancel_focus = cx.focus_handle();
        let settings_keep_prune_ok_focus = cx.focus_handle();
        let settings_auto_backup_focus = cx.focus_handle();
        let settings_interval_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_saves_hotkeys_focus = cx.focus_handle();
        let settings_stats_refresh_focus = cx.focus_handle();
        let settings_cleanup_expired_focus = cx.focus_handle();
        let settings_scroll_handles: [ScrollHandle; 4] =
            std::array::from_fn(|_| ScrollHandle::new());
        let settings_general_anchors = (0..6)
            .map(|_| ScrollAnchor::for_handle(settings_scroll_handles[0].clone()))
            .collect();
        let settings_trainer_anchors = (0..5 + crate::trainer_memory::features().count() + 4)
            .map(|_| ScrollAnchor::for_handle(settings_scroll_handles[1].clone()))
            .collect();
        let settings_gear_focus = cx.focus_handle();
        let start_game_focus = cx.focus_handle();
        let launch_switcher_focus = cx.focus_handle();
        let modal_primary_focus = cx.focus_handle();
        let modal_confirm_focus = cx.focus_handle();
        let save_journal_focus = cx.focus_handle();
        let save_export_focus = cx.focus_handle();
        let save_lightbox_focus = cx.focus_handle();
        let save_purge_focus = cx.focus_handle();
        let clear_recycle_focus = cx.focus_handle();
        let save_view_tabs_focus = std::array::from_fn(|_| cx.focus_handle());
        let save_profile_focus = cx.focus_handle();
        let save_recycle_focus = cx.focus_handle();
        let save_import_focus = cx.focus_handle();
        let save_backup_focus = cx.focus_handle();
        let trainer_actions_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_damage_out_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_damage_in_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_speed_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_pickup_mask_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_pickup_range_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_light_focus = std::array::from_fn(|_| cx.focus_handle());
        let trainer_buff_focus = std::array::from_fn(|_| cx.focus_handle());
        let item_category_focus = std::array::from_fn(|_| cx.focus_handle());
        let item_weapon_type_focus = cx.focus_handle();
        let item_weapon_clear_focus = cx.focus_handle();
        let item_weapon_chip_count = WeaponType::GROUPS
            .iter()
            .map(|(_, types)| types.len())
            .sum();
        let item_weapon_chip_focus: Vec<FocusHandle> =
            (0..item_weapon_chip_count).map(|_| cx.focus_handle()).collect();
        let item_upgrade_focus = std::array::from_fn(|_| cx.focus_handle());
        let item_infusion_trigger_focus = cx.focus_handle();
        let item_infusion_focus = std::array::from_fn(|_| cx.focus_handle());
        let item_quantity_focus = std::array::from_fn(|_| cx.focus_handle());
        let boss_status_focus = std::array::from_fn(|_| cx.focus_handle());
        let boss_region_focus = std::array::from_fn(|_| cx.focus_handle());
        let boss_region_toggle_focus = cx.focus_handle();
        let boss_refresh_focus = cx.focus_handle();
        window.on_window_should_close(cx, move |window, cx| {
            if close_allow.load(Ordering::Acquire) {
                return false;
            }
            let return_focus = window.focused(cx);
            let mut focus_confirm = false;
            let should_close = close_weak
                .update(cx, |shell, cx| match shell.desktop.close_behavior {
                    CloseBehavior::Tray => {
                        shell.hide_to_tray();
                        cx.notify();
                        false
                    }
                    CloseBehavior::Exit => {
                        shell.perform_real_exit(cx);
                        false
                    }
                    CloseBehavior::Ask => {
                        shell.expand_for_confirmation(cx);
                        shell.modal_seq = shell.modal_seq.wrapping_add(1);
                        if !shell.desktop.show_close_confirm_modal {
                            shell.close_confirm_return_focus = return_focus.clone();
                        }
                        shell.desktop.show_close_confirm_modal = true;
                        focus_confirm = true;
                        cx.notify();
                        false
                    }
                })
                .unwrap_or(true);
            if focus_confirm {
                window.focus(&close_confirm_focus_for_window, cx);
            }
            should_close
        });
        let snap = client.snapshot();
        let last_version = client.version();
        let app_hwnd = Arc::new(AtomicIsize::new(win32::find_app_hwnd().unwrap_or(0)));

        let hidden_modules: HashSet<ModuleId> = cfg
            .hidden_modules
            .iter()
            .filter_map(|k| ModuleId::from_key(k))
            .filter(|m| !matches!(m, ModuleId::Trainer | ModuleId::SaveVault))
            .collect();
        let items_visible = !hidden_modules.contains(&ModuleId::ItemSpawner);
        let bosses_visible = !hidden_modules.contains(&ModuleId::BossRespawn);
        client.set_item_tab_enabled(items_visible);

        // True lazy loading: hidden modules never parse their static catalog at startup.
        let mut item_view =
            ItemViewState::new(Arc::clone(&catalogs), cfg.favorite_items, cached_names);
        if items_visible {
            item_view.rebuild_cache("");
        }
        let last_names_version = client.names_version();

        let mut boss_view = BossViewState::new(Arc::clone(&catalogs), cfg.favorite_bosses);
        if bosses_visible {
            boss_view.rebuild_cache("", &snap.defeated_flags);
        }

        let hotkey_map = cfg.hotkeys.clone();
        let hotkeys = HotkeyListener::new(client.clone(), hotkey_map.clone(), desktop_tx.clone());
        let autostart_enabled = crate::desktop::autostart::read_autostart(
            &crate::desktop::autostart::resolved_value_name(),
        )
        .unwrap_or(false);
        let launch_mode = LaunchMode::parse(&cfg.launch_mode);
        let launch_custom_path = cfg.launch_custom_path;

        let trainer_view = TrainerViewState {
            saved_slots: cfg.saved_slots,
            collapsed: cfg.collapsed_sections,
            hotkeys: hotkeys.effective_map(),
            hud_enabled: hud_cfg.enabled,
            ..Default::default()
        };

        let theme_mode = parse_theme_mode(&cfg.theme_mode);
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索"));
        let rune_input = cx.new(|cx| InputState::new(window, cx).placeholder("目标卢恩"));
        let note_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入备注（最多 40 字）"));
        let save_detail_scroll = ScrollHandle::new();
        let hotkey_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索功能名称或按键"));
        let settings_hotkey_search_focus = hotkey_search_input.read(cx).focus_handle(cx);
        let settings_hotkey_master_focus = cx.focus_handle();
        let settings_hotkey_preset_focus = std::array::from_fn(|_| cx.focus_handle());
        let settings_hotkey_bound_only_focus = cx.focus_handle();
        let settings_hotkey_action_focus: Vec<SettingsHotkeyActionFocus> =
            HotkeyAction::all_actions(&trainer_view.registry)
                .into_iter()
                .map(|action| SettingsHotkeyActionFocus {
                    action,
                    binding: cx.focus_handle(),
                    clear: cx.focus_handle(),
                    anchor: ScrollAnchor::for_handle(settings_scroll_handles[2].clone()),
                })
                .collect();
        let settings_hotkey_header_anchors = (0..6)
            .map(|_| ScrollAnchor::for_handle(settings_scroll_handles[2].clone()))
            .collect();
        let settings_saves_anchors = (0..7)
            .map(|_| ScrollAnchor::for_handle(settings_scroll_handles[3].clone()))
            .collect();
        let _hotkey_search_sub = cx.subscribe(
            &hotkey_search_input,
            |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.hotkey_search_query = state.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        let _note_sub = Self::ensure_save_note_input_sub(&note_input, window, cx);
        let mut hud_layout_inputs = Vec::with_capacity(HUD_LAYOUT_FIELDS.len());
        let mut hud_layout_input_focus = Vec::with_capacity(HUD_LAYOUT_FIELDS.len());
        let mut hud_layout_subs = Vec::with_capacity(HUD_LAYOUT_FIELDS.len());
        for (idx, spec) in HUD_LAYOUT_FIELDS.iter().enumerate() {
            let init_val = HudLayout::format_val((spec.get)(&hud_cfg.layout));
            let inp = cx.new(|cx| InputState::new(window, cx).default_value(init_val));
            hud_layout_input_focus.push(inp.read(cx).focus_handle(cx));
            let sub = cx.subscribe_in(
                &inp,
                window,
                move |this, state, event: &InputEvent, window, cx| {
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
                },
            );
            hud_layout_inputs.push(inp);
            hud_layout_subs.push(sub);
        }
        let input_sub = cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let next_query = state.read(cx).value().to_string();
                this.apply_search_query(next_query, cx);
            }
        });

        let keystroke_sub = keybindings::setup_keystroke_interceptor(cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let alive = this
                    .update(cx, |shell, cx| {
                        if shell.desktop.allow_close.load(Ordering::Acquire) {
                            return;
                        }
                        shell.client.expire_toast();
                        if shell.feedback.expire(Instant::now()) {
                            cx.notify();
                        }
                        let mut changed = false;
                        if shell
                            .trainer_view
                            .confirm_unlock
                            .is_some_and(|(_, until)| Instant::now() >= until)
                        {
                            shell.trainer_view.confirm_unlock = None;
                            changed = true;
                        }
                        if shell.sync_from_client(cx) {
                            changed = true;
                        }
                        // Recheck foreground and geometry while HUD is enabled and in-world.
                        if shell.hud_cfg.enabled
                            && !shell.hud_drag_mode
                            && shell.snap.ready()
                        {
                            shell.refresh_hud(cx);
                        }
                        shell.sync_vault_from_service(cx);
                        if shell.drain_desktop_events(cx) {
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
                                    || shell.show_parry_cfg_modal
                                    || shell.show_launch_modal
                                    || shell.saves.empty_bin.is_some()
                                    || shell.desktop.show_close_confirm_modal
                                    || shell.pending_night_boss.is_some()
                                    || shell.saves.profile_menu_open
                                    || shell
                                        .saves
                                        .save_model
                                        .as_ref()
                                        .is_some_and(|m| m.state.has_blocking_overlay());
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

        let mut shell = Self {
            client,
            snap,
            last_version,
            last_names_version,
            feedback: Default::default(),
            last_toast: None,
            toast_seq: 0,
            modal_seq: 0,
            close_confirm_primary_focus: close_confirm_primary_focus.clone(),
            close_confirm_exit_focus,
            close_confirm_return_focus: None,
            close_confirm_was_open: false,
            launch_row_focus,
            mini_cfg_row_focus,
            hud_cfg_row_focus,
            parry_cfg_focus,
            launch_mode_focus,
            launch_pick_focus,
            parry_mode_focus,
            parry_bit_focus,
            parry_records_focus,
            hud_tab_focus,
            hud_reset_pos_focus,
            hud_drag_toggle_focus,
            hud_opacity_focus,
            hud_scale_focus,
            hud_flag_focus,
            hud_copy_params_focus,
            hud_reset_layout_focus,
            hud_step_dec_focus,
            hud_step_inc_focus,
            hud_layout_input_focus,
            hud_cfg_scroll_handle,
            hud_modal_anchors,
            mini_preset_focus,
            mini_item_focus,
            mini_bar_focus,
            mini_opacity_trigger_focus,
            mini_opacity_option_focus,
            settings_nav_focus,
            settings_theme_focus,
            settings_vis_items_focus,
            settings_vis_boss_focus,
            settings_autostart_focus,
            settings_close_behavior_focus,
            settings_memory_reset_focus,
            settings_memory_group_focus,
            settings_memory_feature_focus,
            settings_auto_mini_focus,
            settings_mini_qsave_focus,
            settings_hotkey_master_focus,
            settings_hotkey_preset_focus,
            settings_hotkey_search_focus,
            settings_hotkey_bound_only_focus,
            settings_hotkey_action_focus,
            settings_vault_pick_focus,
            settings_vault_open_focus,
            settings_vault_reset_focus,
            settings_keep_focus,
            settings_keep_prune_cancel_focus,
            settings_keep_prune_ok_focus,
            settings_auto_backup_focus,
            settings_interval_focus,
            settings_saves_hotkeys_focus,
            settings_stats_refresh_focus,
            settings_cleanup_expired_focus,
            settings_scroll_handles,
            settings_general_anchors,
            settings_trainer_anchors,
            settings_hotkey_header_anchors,
            settings_saves_anchors,
            settings_focus_ready: false,
            settings_gear_focus,
            settings_return_to_gear: false,
            start_game_focus,
            launch_switcher_focus,
            modal_primary_focus,
            modal_confirm_focus,
            modal_return_focus: None,
            modal_was_open: false,
            save_journal_focus,
            save_export_focus,
            save_lightbox_focus,
            save_purge_focus,
            clear_recycle_focus,
            save_view_tabs_focus,
            save_profile_focus,
            save_recycle_focus,
            save_import_focus,
            save_backup_focus,
            trainer_actions_focus,
        trainer_filter_hovered: false,
        trainer_reset_hovered: false,
        settings_gear_hovered: false,
            trainer_damage_out_focus,
            trainer_damage_in_focus,
            trainer_speed_focus,
            trainer_pickup_mask_focus,
            trainer_pickup_range_focus,
            trainer_light_focus,
            trainer_buff_focus,
            item_category_focus,
            item_weapon_type_focus,
            item_weapon_clear_focus,
            item_weapon_chip_focus,
            item_upgrade_focus,
            item_infusion_trigger_focus,
            item_infusion_focus,
            item_quantity_focus,
            boss_status_focus,
            boss_region_focus,
            boss_region_toggle_focus,
            boss_refresh_focus,
            active_module: ModuleId::Trainer,
            hidden_modules,
            hotkey_map,
            hotkeys,
            bound_only: false,
            hotkey_search_input,
            hotkey_search_query: String::new(),
            capturing_hotkey: None,
            hotkey_capture_error: None,
            _hotkey_search_sub,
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
            mini_show_quick_save: cfg.mini_show_quick_save,
            show_mini_cfg_modal: false,
            auto_mini_in_world: cfg.auto_mini_in_world,
            settings_tab: SettingsTab::General,
            pending_sync_search: false,
            saves: SaveUiState {
                vault_dir: cfg.vault_dir,
                vault_handle,
                save_model,
                vault_init_error,
                last_vault_version,
                in_flight_vault_jobs,
                history: Default::default(),
                empty_bin: None,
                profile_menu_open: false,
                profile_menu_index: 0,
                vault_stats: None,
                vault_stats_loading: false,
                vault_switch_error: None,
                picking_vault_dir: false,
                switching: false,
                generation: 0,
                refreshing: false,
                pending_max_keep_prune: None,
                note_input,
                pending_note_seed: None,
                pending_scroll_note: false,
                detail_scroll: save_detail_scroll,
                inspector_w: cfg.save_inspector_w.clamp(260.0, 520.0),
                resizing_inspector: None,
            },
            desktop: DesktopRuntime {
                _instance_guard: Some(instance_guard),
                desktop_tx,
                desktop_rx,
                tray_controller: None,
                f9_timer: F9Timer::new(),
                allow_close,
                close_behavior: CloseBehavior::parse(&cfg.close_behavior)
                    .unwrap_or(CloseBehavior::Ask),
                show_close_confirm_modal: false,
                close_confirm_remember: false,
                autostart_enabled,
                thumb_cache: desktop_ops::ThumbLruCache::default(),
            },
            _note_sub,
            launch_mode,
            launch_custom_path,
            launching: false,
            picking_launcher: false,
            show_settings_modal: false,
            show_launch_modal: false,
            show_hud_cfg_modal: false,
            show_parry_cfg_modal: false,
            hud_cfg_tab: 0,
            hud_cfg,
            hud_drag_mode: false,
            hud,
            hud_layout_inputs,
            _hud_layout_subs: hud_layout_subs,
            pending_night_boss: None,
            search_input,
            rune_input,
            queries: Default::default(),
            search_query: String::new(),
            trainer_view,
            item_view,
            boss_view,
            _input_sub: input_sub,
            _keystroke_sub: keystroke_sub,
        };
        if !shell.hotkeys.failed.is_empty() || !shell.hotkey_map.migration_issues.is_empty() {
            shell
                .client
                .show_error_toast("部分快捷键未生效，请查看快捷键设置");
        }
        shell.init_desktop_tray();
        shell.start_auto_backup_worker(cx);
        shell
    }

    fn navigate(&mut self, module: ModuleId) {
        if module != self.active_module {
            self.queries
                .insert(self.active_module, std::mem::take(&mut self.search_query));
            self.search_query = self.queries.remove(&module).unwrap_or_default();
            self.pending_sync_search = true;
        }
        self.saves.empty_bin = None;
        self.active_module = module;
        self.ensure_module_cache(module);
        self.client
            .set_boss_tab_active(module == ModuleId::BossRespawn && !self.mini_mode);
    }

    /// Applies a global search query to the active view. Keeping this in one
    /// place makes both typed input and keyboard clearing update caches and
    /// Trainer card collapse state identically.
    pub(super) fn apply_search_query(&mut self, next_query: String, cx: &mut Context<Self>) {
        let prev_empty = self.search_query.trim().is_empty();
        if next_query == self.search_query {
            return;
        }
        if matches!(self.active_module, ModuleId::Trainer) {
            let next_empty = next_query.trim().is_empty();
            self.trainer_view.active_collapsed.clear();

            if prev_empty && !next_empty {
                self.trainer_view.pre_search_collapsed =
                    Some(self.trainer_view.collapsed.clone());
                for key in CARD_KEYS {
                    self.trainer_view.collapsed.remove(key);
                }
                self.trainer_view.collapsed.insert("permanent-open".into());
            } else if !prev_empty && next_empty {
                if let Some(prev) = self.trainer_view.pre_search_collapsed.take() {
                    self.trainer_view.collapsed = prev;
                }
            } else if !next_empty {
                for key in CARD_KEYS {
                    self.trainer_view.collapsed.remove(key);
                }
            }
        }
        self.search_query = next_query;
        match self.active_module {
            ModuleId::ItemSpawner => self.item_view.rebuild_cache(&self.search_query),
            ModuleId::BossRespawn => self
                .boss_view
                .rebuild_cache(&self.search_query, &self.snap.defeated_flags),
            ModuleId::SaveVault => {
                if let Some(m) = self.saves.save_model.as_mut() {
                    m.set_query(&self.search_query);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Escape on a non-empty global search clears both the visible input and
    /// the active view query. `InputState::set_value` does not emit
    /// `InputEvent::Change`, so apply the empty query explicitly.
    pub(super) fn clear_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.apply_search_query(String::new(), cx);
    }

    pub(super) fn ensure_module_cache(&mut self, module: ModuleId) {
        if self.active_module != module {
            return;
        }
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
        let memory = self.client.memory();
        let mut hud = self.hud_cfg.clone();
        hud.enabled = memory.remembers(er_protocol::ids::TARGET_HUD)
            && memory.enabled(er_protocol::ids::TARGET_HUD);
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
            mini_show_quick_save: self.mini_show_quick_save,
            hotkeys: self.hotkey_map.clone(),
            launch_mode: self.launch_mode.as_str().to_string(),
            launch_custom_path: self.launch_custom_path.clone(),
            mini_pos: self.mini_saved_pos,
            vault_dir: self.saves.vault_dir.clone(),
            close_behavior: self.desktop.close_behavior.as_str().to_string(),
            save_inspector_w: self.saves.inspector_w.clamp(260.0, 520.0),
            hud,
            memory,
        };
        if let Err(e) = cfg.save() {
            self.client
                .show_error_toast(format!("设置未写入，下次启动将使用旧配置：{e}"));
        }
    }

    pub(super) fn sync_hud(&mut self, cx: &mut Context<Self>) {
        self.trainer_view.hud_enabled = self.hud_cfg.enabled;
        self.client.set_hud_settings(&self.hud_cfg);
        self.client.set_hud_active(self.hud_cfg.enabled);
        self.refresh_hud(cx);
    }

    fn refresh_hud(&mut self, cx: &mut Context<Self>) {
        if self.desktop.allow_close.load(Ordering::Acquire) {
            self.hud.close(cx);
            return;
        }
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
        self.client.change_memory(|m| {
            m.set(
                er_protocol::ids::TARGET_HUD,
                self.hud_cfg.enabled as u8 as f32,
            )
        });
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
        self.modal_return_focus = None;
        self.hud_cfg_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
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

    fn sync_from_client(&mut self, cx: &mut Context<Self>) -> bool {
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
            if next_snap.telemetry.session_id != self.snap.telemetry.session_id {
                self.pending_night_boss = None;
            }
            let prev_ready = self.snap.ready();
            let defeated_changed = next_snap.defeated_flags != self.snap.defeated_flags;
            let memory_changed = self.snap.memory != next_snap.memory;
            self.snap = next_snap;
            if self.hud_cfg.enabled != self.snap.hud_enabled() {
                self.hud_cfg.enabled = self.snap.hud_enabled();
                if !self.hud_cfg.enabled && self.hud_drag_mode {
                    self.finish_hud_drag_mode();
                }
                self.sync_hud(cx);
            } else if prev_ready && !self.snap.ready() && self.hud_cfg.enabled && !self.hud_drag_mode
            {
                self.refresh_hud(cx);
            }
            if memory_changed {
                self.persist_config();
            }
            self.sync_tray();
            if defeated_changed && self.active_module != ModuleId::BossRespawn {
                self.boss_view.cache_ready = false;
            } else if defeated_changed {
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
            if self.active_module != ModuleId::ItemSpawner {
                self.item_view.cache_ready = false;
            } else {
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
        self.sync_tray();
        self.mini_opacity_menu_open = false;
        self.saves.profile_menu_open = false;
        if self.saves.pending_max_keep_prune.is_some() {
            self.cancel_max_keep_prune(cx);
        }
        self.saves.resizing_inspector = None;
        self.show_settings_modal = false;
        self.settings_return_to_gear = false;
        self.settings_focus_ready = false;

        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.show_launch_modal = false;
        self.show_mini_cfg_modal = false;
        self.show_hud_cfg_modal = false;
        self.show_parry_cfg_modal = false;
        self.desktop.show_close_confirm_modal = false;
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
        self.open_settings_modal_tab(SettingsTab::General, cx);
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        if !self.show_settings_modal {
            return;
        }
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.show_settings_modal = false;
        self.settings_focus_ready = false;
        self.settings_return_to_gear = true;
        self.cancel_max_keep_prune(cx);
        cx.notify();
    }

    pub(super) fn settings_tab_index(&self) -> usize {
        match self.settings_tab {
            SettingsTab::General => 0,
            SettingsTab::Trainer => 1,
            SettingsTab::Hotkeys => 2,
            SettingsTab::Saves => 3,
        }
    }

    pub(super) fn select_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.capturing_hotkey = None;
        self.hotkey_capture_error = None;
        self.settings_tab = tab;
        if tab == SettingsTab::Saves {
            self.refresh_vault_stats(cx);
        }
        cx.notify();
    }

    pub(super) fn select_settings_tab_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let tab = match index % 4 {
            0 => SettingsTab::General,
            1 => SettingsTab::Trainer,
            2 => SettingsTab::Hotkeys,
            _ => SettingsTab::Saves,
        };
        self.select_settings_tab(tab, cx);
    }

    pub(super) fn general_settings_focus_order(&self) -> Vec<FocusHandle> {
        vec![
            self.settings_theme_focus[0].clone(),
            self.settings_theme_focus[1].clone(),
            self.launch_row_focus.clone(),
            self.settings_vis_items_focus.clone(),
            self.settings_vis_boss_focus.clone(),
            self.settings_autostart_focus.clone(),
            self.settings_close_behavior_focus[0].clone(),
            self.settings_close_behavior_focus[1].clone(),
            self.settings_close_behavior_focus[2].clone(),
        ]
    }

    pub(super) fn trainer_settings_focus_order(&self) -> Vec<FocusHandle> {
        let mut order = Vec::with_capacity(5 + self.settings_memory_feature_focus.len() + 4);
        order.push(self.settings_memory_reset_focus.clone());
        order.extend(self.settings_memory_group_focus.iter().cloned());
        order.extend(self.settings_memory_feature_focus.iter().cloned());
        order.push(self.settings_auto_mini_focus.clone());
        order.push(self.settings_mini_qsave_focus.clone());
        order.push(self.mini_cfg_row_focus.clone());
        order.push(self.hud_cfg_row_focus.clone());
        order
    }

    pub(super) fn hotkey_action_visible(&self, action: HotkeyAction) -> bool {
        if self.bound_only && self.hotkey_map.binding(action).is_none() {
            return false;
        }
        let query = self.hotkey_search_query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let label = action
            .label(&self.trainer_view.registry)
            .to_lowercase();
        let key = self
            .hotkey_map
            .binding(action)
            .unwrap_or("")
            .to_lowercase();
        label.contains(&query) || key.contains(&query)
    }

    pub(super) fn hotkeys_settings_items(
        &self,
    ) -> Vec<(SettingsHotkeyTarget, FocusHandle)> {
        let mut items = vec![
            (
                SettingsHotkeyTarget::Master,
                self.settings_hotkey_master_focus.clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(0),
                self.settings_hotkey_preset_focus[0].clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(1),
                self.settings_hotkey_preset_focus[1].clone(),
            ),
            (
                SettingsHotkeyTarget::Preset(2),
                self.settings_hotkey_preset_focus[2].clone(),
            ),
            (
                SettingsHotkeyTarget::Search,
                self.settings_hotkey_search_focus.clone(),
            ),
            (
                SettingsHotkeyTarget::BoundOnly,
                self.settings_hotkey_bound_only_focus.clone(),
            ),
        ];
        for focus in &self.settings_hotkey_action_focus {
            let action = focus.action;
            if !self.hotkey_action_visible(action) {
                continue;
            }
            items.push((
                SettingsHotkeyTarget::Binding(action),
                focus.binding.clone(),
            ));
            if self.hotkey_map.binding(action).is_some() {
                items.push((SettingsHotkeyTarget::Clear(action), focus.clear.clone()));
            }
        }
        items
    }

    pub(super) fn hotkeys_scroll_anchor(
        &self,
        target: SettingsHotkeyTarget,
    ) -> Option<ScrollAnchor> {
        match target {
            SettingsHotkeyTarget::Master => self.settings_hotkey_header_anchors.first().cloned(),
            SettingsHotkeyTarget::Preset(index) => self
                .settings_hotkey_header_anchors
                .get(1 + index)
                .cloned(),
            SettingsHotkeyTarget::Search => self.settings_hotkey_header_anchors.get(4).cloned(),
            SettingsHotkeyTarget::BoundOnly => self.settings_hotkey_header_anchors.get(5).cloned(),
            SettingsHotkeyTarget::Binding(action) | SettingsHotkeyTarget::Clear(action) => self
                .settings_hotkey_action_focus
                .iter()
                .find(|focus| focus.action == action)
                .map(|focus| focus.anchor.clone()),
        }
    }

    pub(super) fn hotkeys_settings_orphaned_focus(&self, window: &Window) -> bool {
        let items = self.hotkeys_settings_items();
        if items
            .iter()
            .any(|(_, handle)| handle.is_focused(window))
        {
            return false;
        }
        self.settings_hotkey_master_focus.is_focused(window)
            || self
                .settings_hotkey_preset_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_hotkey_search_focus.is_focused(window)
            || self.settings_hotkey_bound_only_focus.is_focused(window)
            || self
                .settings_hotkey_action_focus
                .iter()
                .any(|focus| focus.binding.is_focused(window) || focus.clear.is_focused(window))
    }

    pub(super) fn saves_settings_items(&self) -> Vec<(SettingsSavesTarget, FocusHandle)> {
        let mut items = Vec::new();
        if !self.saves.picking_vault_dir {
            items.push((
                SettingsSavesTarget::VaultPick,
                self.settings_vault_pick_focus.clone(),
            ));
        }
        items.push((
            SettingsSavesTarget::VaultOpen,
            self.settings_vault_open_focus.clone(),
        ));
        if !self.saves.vault_dir.trim().is_empty() {
            items.push((
                SettingsSavesTarget::VaultReset,
                self.settings_vault_reset_focus.clone(),
            ));
        }
        for index in 0..saves_ops::KEEP_OPTIONS.len() {
            items.push((
                SettingsSavesTarget::Keep(index),
                self.settings_keep_focus[index].clone(),
            ));
        }
        if self.saves.pending_max_keep_prune.is_some() {
            items.push((
                SettingsSavesTarget::PruneCancel,
                self.settings_keep_prune_cancel_focus.clone(),
            ));
            items.push((
                SettingsSavesTarget::PruneOk,
                self.settings_keep_prune_ok_focus.clone(),
            ));
        }
        items.push((
            SettingsSavesTarget::AutoBackup,
            self.settings_auto_backup_focus.clone(),
        ));
        let auto_enabled = self
            .saves
            .save_model
            .as_ref()
            .is_some_and(|m| m.state.settings.auto_backup_enabled);
        if auto_enabled {
            for index in 0..saves_ops::INTERVAL_OPTIONS.len() {
                items.push((
                    SettingsSavesTarget::Interval(index),
                    self.settings_interval_focus[index].clone(),
                ));
            }
        }
        items.push((
            SettingsSavesTarget::OpenHotkeys,
            self.settings_saves_hotkeys_focus.clone(),
        ));
        if !self.saves.vault_stats_loading {
            items.push((
                SettingsSavesTarget::StatsRefresh,
                self.settings_stats_refresh_focus.clone(),
            ));
        }
        if self.saves.save_model.is_some() {
            items.push((
                SettingsSavesTarget::CleanupExpired,
                self.settings_cleanup_expired_focus.clone(),
            ));
        }
        items
    }

    pub(super) fn saves_scroll_anchor(&self, target: SettingsSavesTarget) -> Option<ScrollAnchor> {
        let index = match target {
            SettingsSavesTarget::VaultPick
            | SettingsSavesTarget::VaultOpen
            | SettingsSavesTarget::VaultReset => 0,
            SettingsSavesTarget::Keep(_) => 1,
            SettingsSavesTarget::PruneCancel | SettingsSavesTarget::PruneOk => 2,
            SettingsSavesTarget::AutoBackup => 3,
            SettingsSavesTarget::Interval(_) => 4,
            SettingsSavesTarget::OpenHotkeys => 5,
            SettingsSavesTarget::StatsRefresh | SettingsSavesTarget::CleanupExpired => 6,
        };
        self.settings_saves_anchors.get(index).cloned()
    }

    pub(super) fn saves_settings_orphaned_focus(&self, window: &Window) -> bool {
        let items = self.saves_settings_items();
        if items.iter().any(|(_, handle)| handle.is_focused(window)) {
            return false;
        }
        self.settings_vault_pick_focus.is_focused(window)
            || self.settings_vault_open_focus.is_focused(window)
            || self.settings_vault_reset_focus.is_focused(window)
            || self
                .settings_keep_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_keep_prune_cancel_focus.is_focused(window)
            || self.settings_keep_prune_ok_focus.is_focused(window)
            || self.settings_auto_backup_focus.is_focused(window)
            || self
                .settings_interval_focus
                .iter()
                .any(|handle| handle.is_focused(window))
            || self.settings_saves_hotkeys_focus.is_focused(window)
            || self.settings_stats_refresh_focus.is_focused(window)
            || self.settings_cleanup_expired_focus.is_focused(window)
    }

    pub(super) fn current_keep_focus_index(&self) -> usize {
        let keep = self
            .saves
            .save_model
            .as_ref()
            .map(|m| m.state.settings.max_keep)
            .unwrap_or(saves_ops::KEEP_OPTIONS[1]);
        saves_ops::KEEP_OPTIONS
            .iter()
            .position(|value| *value == keep)
            .unwrap_or(1)
    }

    pub(super) fn general_settings_anchor_index(index: usize) -> usize {
        match index {
            0 | 1 => 0,
            2 => 1,
            3 => 2,
            4 => 3,
            5 => 4,
            _ => 5,
        }
    }

    pub(super) fn settings_scroll_anchor(
        &self,
        trainer: bool,
        index: usize,
    ) -> Option<ScrollAnchor> {
        if trainer {
            self.settings_trainer_anchors.get(index).cloned()
        } else {
            self.settings_general_anchors
                .get(Self::general_settings_anchor_index(index))
                .cloned()
        }
    }

    pub(super) fn trainer_settings_target_at(
        &self,
        index: usize,
    ) -> Option<SettingsTrainerTarget> {
        if index == 0 {
            return Some(SettingsTrainerTarget::MemoryReset);
        }
        if (1..=4).contains(&index) {
            let action = index - 1;
            return Some(SettingsTrainerTarget::MemoryGroup {
                page: action / 2,
                on: action % 2 == 0,
            });
        }
        let feature_count = self.settings_memory_feature_focus.len();
        if index >= 5 && index < 5 + feature_count {
            let id = crate::trainer_memory::features().nth(index - 5)?;
            return Some(SettingsTrainerTarget::MemoryFeature(id));
        }
        match index.checked_sub(5 + feature_count)? {
            0 => Some(SettingsTrainerTarget::AutoMini),
            1 => Some(SettingsTrainerTarget::MiniQuickSave),
            2 => Some(SettingsTrainerTarget::MiniConfig),
            3 => Some(SettingsTrainerTarget::HudConfig),
            _ => None,
        }
    }

    pub(super) fn reset_memory_defaults(&mut self, cx: &mut Context<Self>) {
        self.client.change_memory(|m| m.defaults());
        self.client.show_toast("已恢复默认记忆设置，当前功能保持不变");
        cx.notify();
    }

    pub(super) fn toggle_memory_group(
        &mut self,
        page_index: usize,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = crate::trainer_memory::PAGES.get(page_index).copied() else {
            return;
        };
        self.client.change_memory(|m| {
            for &id in page.features() {
                m.remember(id, on);
            }
        });
        cx.notify();
    }

    pub(super) fn toggle_memory_feature(&mut self, id: FeatureId, cx: &mut Context<Self>) {
        self.client
            .change_memory(|m| m.remember(id, !m.remembers(id)));
        cx.notify();
    }

    pub(super) fn toggle_auto_mini_in_world(&mut self, cx: &mut Context<Self>) {
        self.auto_mini_in_world = !self.auto_mini_in_world;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_quick_save(&mut self, cx: &mut Context<Self>) {
        self.mini_show_quick_save = !self.mini_show_quick_save;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_settings_module(
        &mut self,
        module: ModuleId,
        cx: &mut Context<Self>,
    ) {
        if self.hidden_modules.contains(&module) {
            self.hidden_modules.remove(&module);
            self.ensure_module_cache(module);
        } else {
            self.hidden_modules.insert(module);
            if self.active_module == module {
                self.navigate(ModuleId::Trainer);
            }
        }
        if module == ModuleId::ItemSpawner {
            self.client
                .set_item_tab_enabled(!self.hidden_modules.contains(&module));
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn select_close_behavior(
        &mut self,
        behavior: CloseBehavior,
        cx: &mut Context<Self>,
    ) {
        self.desktop.close_behavior = behavior;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn select_item_category(
        &mut self,
        category: Option<ItemCategory>,
        cx: &mut Context<Self>,
    ) {
        self.item_view.category = category;
        if category != Some(ItemCategory::Weapon) {
            self.item_view.weapon_type = None;
            self.item_view.weapon_menu_open = false;
            self.item_view.infusion = 0;
            self.item_view.infusion_open = false;
        }
        self.item_view.rebuild_cache(&self.search_query);
        cx.notify();
    }

    pub(super) fn select_item_category_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(category) = (if index == 0 {
            Some(None)
        } else {
            ItemCategory::ALL.get(index - 1).copied().map(Some)
        }) else {
            return;
        };
        self.select_item_category(category, cx);
    }

    pub(super) fn item_focus_order(&self) -> Vec<(ItemFocusTarget, FocusHandle)> {
        let mut order = Vec::new();
        for (index, handle) in self.item_category_focus.iter().enumerate() {
            order.push((ItemFocusTarget::Category(index), handle.clone()));
        }
        match self.item_view.category {
            Some(ItemCategory::Weapon) => {
                order.push((
                    ItemFocusTarget::WeaponTrigger,
                    self.item_weapon_type_focus.clone(),
                ));
                for (index, handle) in self.item_upgrade_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Upgrade(index), handle.clone()));
                }
                order.push((
                    ItemFocusTarget::InfusionTrigger,
                    self.item_infusion_trigger_focus.clone(),
                ));
                if self.item_view.weapon_menu_open {
                    order.push((
                        ItemFocusTarget::WeaponClear,
                        self.item_weapon_clear_focus.clone(),
                    ));
                    for (index, handle) in self.item_weapon_chip_focus.iter().enumerate() {
                        order.push((ItemFocusTarget::WeaponChip(index), handle.clone()));
                    }
                }
                if self.item_view.infusion_open {
                    for (index, handle) in self.item_infusion_focus.iter().enumerate() {
                        order.push((ItemFocusTarget::Infusion(index), handle.clone()));
                    }
                }
            }
            None => {
                for (index, handle) in self.item_quantity_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Quantity(index), handle.clone()));
                }
                for (index, handle) in self.item_upgrade_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Upgrade(index), handle.clone()));
                }
            }
            Some(category)
                if matches!(
                    category,
                    ItemCategory::Upgrade
                        | ItemCategory::Consumable
                        | ItemCategory::Material
                        | ItemCategory::KeyBook
                ) =>
            {
                for (index, handle) in self.item_quantity_focus.iter().enumerate() {
                    order.push((ItemFocusTarget::Quantity(index), handle.clone()));
                }
            }
            Some(_) => {}
        }
        order
    }

    pub(super) fn item_focused_target(&self, window: &Window) -> Option<ItemFocusTarget> {
        self.item_focus_order()
            .into_iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(target, _)| target)
    }

    pub(super) fn focus_item_target(
        &self,
        target: ItemFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, handle)) = self
            .item_focus_order()
            .into_iter()
            .find(|(candidate, _)| *candidate == target)
        {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn next_item_focus(
        &self,
        current: ItemFocusTarget,
        forward: bool,
    ) -> Option<ItemFocusTarget> {
        let order = self.item_focus_order();
        let index = order
            .iter()
            .position(|(target, _)| *target == current)?;
        let len = order.len();
        let next = if forward {
            (index + 1) % len
        } else {
            (index + len - 1) % len
        };
        Some(order[next].0)
    }

    pub(super) fn activate_item_focus(
        &mut self,
        target: ItemFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const UPGRADES: [u8; 3] = [0, 10, 25];
        const QUANTITIES: [u32; 3] = [1, 10, 99];
        match target {
            ItemFocusTarget::Category(index) => {
                self.select_item_category_index(index, cx);
                self.focus_item_target(ItemFocusTarget::Category(index), window, cx);
                return;
            }
            ItemFocusTarget::WeaponTrigger => {
                let opening = !self.item_view.weapon_menu_open;
                self.item_view.weapon_menu_open = opening;
                if opening {
                    self.focus_item_target(ItemFocusTarget::WeaponClear, window, cx);
                }
            }
            ItemFocusTarget::WeaponClear => {
                self.item_view.weapon_type = None;
                self.item_view.weapon_menu_open = false;
                self.item_view.rebuild_cache(&self.search_query);
                self.focus_item_target(ItemFocusTarget::WeaponTrigger, window, cx);
            }
            ItemFocusTarget::WeaponChip(index) => {
                if let Some(wt) = WeaponType::GROUPS
                    .iter()
                    .flat_map(|(_, types)| types.iter())
                    .nth(index)
                    .copied()
                {
                    self.item_view.weapon_type = Some(wt);
                    self.item_view.weapon_menu_open = false;
                    self.item_view.rebuild_cache(&self.search_query);
                    self.focus_item_target(ItemFocusTarget::WeaponTrigger, window, cx);
                }
            }
            ItemFocusTarget::Upgrade(index) => {
                if let Some(upgrade) = UPGRADES.get(index) {
                    self.item_view.upgrade = *upgrade;
                }
            }
            ItemFocusTarget::InfusionTrigger => {
                let opening = !self.item_view.infusion_open;
                self.item_view.infusion_open = opening;
                if opening {
                    let index = (self.item_view.infusion as usize).min(INFUSIONS.len() - 1);
                    self.focus_item_target(ItemFocusTarget::Infusion(index), window, cx);
                }
            }
            ItemFocusTarget::Infusion(index) => {
                if let Some((id, _)) = INFUSIONS.get(index) {
                    self.item_view.infusion = *id;
                }
            }
            ItemFocusTarget::Quantity(index) => {
                if let Some(quantity) = QUANTITIES.get(index) {
                    self.item_view.quantity = *quantity;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn trainer_focus_order(&self) -> Vec<(TrainerFocusTarget, FocusHandle)> {
        let view = &self.trainer_view;
        let q = self.search_query.trim().to_lowercase();
        let visible = |id, aliases: &str| {
            (!view.active_only || self.snap.feature_active(id))
                && panels::trainer::matches_row(&view.registry, id, &q, aliases)
        };
        let is_open = |key: &str| {
            if view.active_only {
                !view.active_collapsed.contains(key)
            } else {
                !view.collapsed.contains(key)
            }
        };
        let mut order = Vec::new();
        let show_dmg_out = visible(ids::OUTGOING_DAMAGE_MULT, "伤害调整 伤害倍率 增伤 输出");
        let show_dmg_in = visible(ids::INCOMING_DAMAGE_MULT, "伤害调整 受伤倍率 减伤 承伤");
        if (show_dmg_out || show_dmg_in) && is_open("damage") {
            if show_dmg_out {
                for (index, handle) in self.trainer_damage_out_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::DamageOut(index), handle.clone()));
                }
            }
            if show_dmg_in {
                for (index, handle) in self.trainer_damage_in_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::DamageIn(index), handle.clone()));
                }
            }
        }
        let show_speed = visible(ids::PLAYER_SPEED, "角色速度");
        let runes = visible(ids::RUNES, "角色 卢恩");
        let tree = visible(ids::SCADUTREE_BLESSING, "角色 dlc 幽影树庇佑");
        let ash = visible(ids::SPIRIT_ASH_BLESSING, "角色 dlc 灵灰庇佑");
        if show_speed && (show_speed || runes || tree || ash) && is_open("stats") {
            for (index, handle) in self.trainer_speed_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::Speed(index), handle.clone()));
            }
        }
        let show_pickup = (!view.active_only || self.snap.feature_active(ids::AUTO_PICKUP))
            && view.registry.card_matches(
                FeatureCategory::AutoPickup,
                &self.search_query,
                "自动拾取 捡 范围",
            );
        if show_pickup && is_open("pickup") {
            for (index, handle) in self.trainer_pickup_mask_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::PickupMask(index), handle.clone()));
            }
            for (index, handle) in self.trainer_pickup_range_focus.iter().enumerate() {
                order.push((TrainerFocusTarget::PickupRange(index), handle.clone()));
            }
        }
        let light_visible = |id| visible(id, "常驻与照明");
        let show_light = [
            ids::INFINITE_GREAT_RUNE,
            ids::LIGHT_MODE,
            ids::SENTRY_TORCH_REVEAL,
            ids::BUFF_DURATION_MULT,
        ]
        .into_iter()
        .any(light_visible);
        if show_light && is_open("light") {
            if light_visible(ids::LIGHT_MODE) {
                for (index, handle) in self.trainer_light_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::Light(index), handle.clone()));
                }
            }
            if light_visible(ids::BUFF_DURATION_MULT) {
                for (index, handle) in self.trainer_buff_focus.iter().enumerate() {
                    order.push((TrainerFocusTarget::Buff(index), handle.clone()));
                }
            }
        }
        order
    }

    pub(super) fn trainer_focused_target(
        &self,
        window: &Window,
    ) -> Option<TrainerFocusTarget> {
        self.trainer_focus_order()
            .into_iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(target, _)| target)
    }

    /// True when a Trainer control still owns focus but its card was hidden,
    /// collapsed, or filtered out of the current focus order.
    pub(super) fn trainer_focus_orphaned(&self, window: &Window) -> bool {
        self.trainer_focused_target(window).is_none()
            && (self
                .trainer_damage_out_focus
                .iter()
                .any(|handle| handle.is_focused(window))
                || self
                    .trainer_damage_in_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_speed_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_pickup_mask_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_pickup_range_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_light_focus
                    .iter()
                    .any(|handle| handle.is_focused(window))
                || self
                    .trainer_buff_focus
                    .iter()
                    .any(|handle| handle.is_focused(window)))
    }

    pub(super) fn focus_trainer_target(
        &self,
        target: TrainerFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, handle)) = self
            .trainer_focus_order()
            .into_iter()
            .find(|(candidate, _)| *candidate == target)
        {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn next_trainer_focus(
        &self,
        current: TrainerFocusTarget,
        forward: bool,
    ) -> Option<TrainerFocusTarget> {
        let order = self.trainer_focus_order();
        let index = order
            .iter()
            .position(|(target, _)| *target == current)?;
        let len = order.len();
        let next = if forward {
            (index + 1) % len
        } else {
            (index + len - 1) % len
        };
        Some(order[next].0)
    }

    pub(super) fn step_trainer_focus(
        &self,
        target: TrainerFocusTarget,
        forward: bool,
    ) -> Option<TrainerFocusTarget> {
        let step = |index: usize, count: usize| {
            if forward {
                (index + 1) % count
            } else {
                (index + count - 1) % count
            }
        };
        Some(match target {
            TrainerFocusTarget::DamageOut(index) => {
                TrainerFocusTarget::DamageOut(step(index, 4))
            }
            TrainerFocusTarget::DamageIn(index) => {
                TrainerFocusTarget::DamageIn(step(index, 4))
            }
            TrainerFocusTarget::Speed(index) => TrainerFocusTarget::Speed(step(index, 5)),
            TrainerFocusTarget::PickupMask(index) => {
                TrainerFocusTarget::PickupMask(step(index, 4))
            }
            TrainerFocusTarget::PickupRange(index) => {
                TrainerFocusTarget::PickupRange(step(index, 5))
            }
            TrainerFocusTarget::Light(index) => TrainerFocusTarget::Light(step(index, 4)),
            TrainerFocusTarget::Buff(index) => TrainerFocusTarget::Buff(step(index, 4)),
        })
    }

    pub(super) fn edge_trainer_focus(
        &self,
        target: TrainerFocusTarget,
        end: bool,
    ) -> Option<TrainerFocusTarget> {
        let edge = |count: usize| if end { count - 1 } else { 0 };
        Some(match target {
            TrainerFocusTarget::DamageOut(_) => TrainerFocusTarget::DamageOut(edge(4)),
            TrainerFocusTarget::DamageIn(_) => TrainerFocusTarget::DamageIn(edge(4)),
            TrainerFocusTarget::Speed(_) => TrainerFocusTarget::Speed(edge(5)),
            TrainerFocusTarget::PickupMask(_) => TrainerFocusTarget::PickupMask(edge(4)),
            TrainerFocusTarget::PickupRange(_) => TrainerFocusTarget::PickupRange(edge(5)),
            TrainerFocusTarget::Light(_) => TrainerFocusTarget::Light(edge(4)),
            TrainerFocusTarget::Buff(_) => TrainerFocusTarget::Buff(edge(4)),
        })
    }

    pub(super) fn activate_trainer_focus(
        &mut self,
        target: TrainerFocusTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            TrainerFocusTarget::DamageOut(index) => {
                if let Some(value) = DAMAGE_OUT_VALUES.get(index) {
                    self.client.set_float(ids::OUTGOING_DAMAGE_MULT, *value);
                }
            }
            TrainerFocusTarget::DamageIn(index) => {
                if let Some(value) = DAMAGE_IN_VALUES.get(index) {
                    self.client.set_float(ids::INCOMING_DAMAGE_MULT, *value);
                }
            }
            TrainerFocusTarget::Speed(index) => {
                if let Some(value) = SPEED_VALUES.get(index) {
                    self.client.set_float(ids::PLAYER_SPEED, *value);
                }
            }
            TrainerFocusTarget::PickupMask(index) => {
                if let Some(bit) = PICKUP_MASK_BITS.get(index) {
                    self.client.toggle_pickup_mask_bit(*bit);
                }
            }
            TrainerFocusTarget::PickupRange(index) => {
                if let Some(value) = PICKUP_RANGE_VALUES.get(index) {
                    self.client.set_float(ids::AUTO_PICKUP_RANGE, *value);
                }
            }
            TrainerFocusTarget::Light(index) => {
                if let Some(value) = LIGHT_VALUES.get(index) {
                    self.client.set_int(ids::LIGHT_MODE, *value);
                }
            }
            TrainerFocusTarget::Buff(index) => {
                if let Some(value) = BUFF_VALUES.get(index) {
                    self.client.set_float(ids::BUFF_DURATION_MULT, *value);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn select_boss_status_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let status = match index {
            0 => BossStatusFilter::All,
            1 => BossStatusFilter::Defeated,
            2 => BossStatusFilter::Alive,
            _ => return,
        };
        self.boss_view.status = status;
        self.boss_view
            .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
        cx.notify();
    }

    pub(super) fn select_boss_region_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let region = if index == 0 {
            None
        } else {
            let Some(region) = BossRegion::ALL.get(index - 1).copied() else {
                return;
            };
            Some(region)
        };
        self.boss_view.region = region;
        self.boss_view
            .rebuild_cache(&self.search_query, &self.snap.defeated_flags);
        cx.notify();
    }

    pub(super) fn open_settings_modal_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.settings_tab = tab;
        self.settings_focus_ready = false;
        self.settings_return_to_gear = false;
        if self.saves.pending_max_keep_prune.is_some() {
            self.cancel_max_keep_prune(cx);
        }
        self.show_settings_modal = true;
        if tab == SettingsTab::Saves {
            self.refresh_vault_stats(cx);
        }
        cx.notify();
    }

    pub(super) fn open_mini_cfg_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.modal_return_focus = None;
        self.show_mini_cfg_modal = true;
        cx.notify();
    }

    pub(super) fn open_launch_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_seq = self.modal_seq.wrapping_add(1);
        self.modal_return_focus = None;
        self.show_launch_modal = true;
        cx.notify();
    }

    pub(super) fn launch_modal_focus_order(&self) -> Vec<(LaunchModalTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(5);
        for index in 0..3 {
            order.push((
                LaunchModalTarget::Mode(index),
                self.launch_mode_focus[index].clone(),
            ));
        }
        order.push((LaunchModalTarget::Pick, self.launch_pick_focus.clone()));
        order.push((LaunchModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_launch_modal_target(
        &self,
        target: LaunchModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            LaunchModalTarget::Mode(index) => self.launch_mode_focus.get(index).cloned(),
            LaunchModalTarget::Pick => Some(self.launch_pick_focus.clone()),
            LaunchModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn select_launch_mode(&mut self, mode: LaunchMode, cx: &mut Context<Self>) {
        self.launch_mode = mode;
        self.persist_config();
        cx.notify();
    }

    pub(super) fn parry_modal_focus_order(&self) -> Vec<(ParryModalTarget, FocusHandle)> {
        let ready =
            !self.snap.ready() || self.snap.is_feature_available(ids::PARRY_DISPLAY);
        let mut order = Vec::with_capacity(10);
        if ready {
            for index in 0..2 {
                order.push((
                    ParryModalTarget::Mode(index),
                    self.parry_mode_focus[index].clone(),
                ));
            }
            for index in 0..6 {
                order.push((
                    ParryModalTarget::Bit(index),
                    self.parry_bit_focus[index].clone(),
                ));
            }
        }
        order.push((
            ParryModalTarget::Records,
            self.parry_records_focus.clone(),
        ));
        order.push((ParryModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_parry_modal_target(
        &self,
        target: ParryModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            ParryModalTarget::Mode(index) => self.parry_mode_focus.get(index).cloned(),
            ParryModalTarget::Bit(index) => self.parry_bit_focus.get(index).cloned(),
            ParryModalTarget::Records => Some(self.parry_records_focus.clone()),
            ParryModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn set_parry_preset(&mut self, value: u8, cx: &mut Context<Self>) {
        self.client
            .set_int(ids::PARRY_DISPLAY, i64::from(value));
        cx.notify();
    }

    pub(super) fn toggle_parry_display_bit(&mut self, bit: u8, cx: &mut Context<Self>) {
        self.client.toggle_parry_bit(bit);
        cx.notify();
    }

    pub(super) fn parry_bit_flag(index: usize) -> Option<u8> {
        PARRY_BIT_FLAGS.get(index).copied()
    }

    pub(super) fn open_parry_records(&self) {
        let path = std::env::temp_dir().join("er_parry.csv");
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg("/select,").arg(path);
        } else {
            self.client.show_info_toast("暂无记录，请先开启分析并进行弹反");
            return;
        }
        if let Err(err) = cmd.spawn() {
            self.client.show_error_toast(format!("打开记录失败：{err}"));
        }
    }

    pub(super) fn hud_modal_focus_order(&self) -> Vec<(HudModalTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(64);
        if self.hud_cfg.pos_rel.is_some() {
            order.push((HudModalTarget::ResetPos, self.hud_reset_pos_focus.clone()));
        }
        order.push((
            HudModalTarget::DragToggle,
            self.hud_drag_toggle_focus.clone(),
        ));
        for index in 0..2 {
            order.push((
                HudModalTarget::Tab(index),
                self.hud_tab_focus[index].clone(),
            ));
        }
        if self.hud_cfg_tab == 0 {
            for index in 0..HUD_OPACITY_VALUES.len() {
                order.push((
                    HudModalTarget::Opacity(index),
                    self.hud_opacity_focus[index].clone(),
                ));
            }
            for index in 0..HUD_SCALE_VALUES.len() {
                order.push((
                    HudModalTarget::Scale(index),
                    self.hud_scale_focus[index].clone(),
                ));
            }
            for (index, handle) in self.hud_flag_focus.iter().enumerate() {
                order.push((HudModalTarget::Flag(index), handle.clone()));
            }
        } else {
            order.push((
                HudModalTarget::CopyParams,
                self.hud_copy_params_focus.clone(),
            ));
            order.push((
                HudModalTarget::ResetLayout,
                self.hud_reset_layout_focus.clone(),
            ));
            for index in 0..HUD_LAYOUT_FIELDS.len() {
                order.push((
                    HudModalTarget::Dec(index),
                    self.hud_step_dec_focus[index].clone(),
                ));
                order.push((
                    HudModalTarget::Input(index),
                    self.hud_layout_input_focus[index].clone(),
                ));
                order.push((
                    HudModalTarget::Inc(index),
                    self.hud_step_inc_focus[index].clone(),
                ));
            }
        }
        order.push((HudModalTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    fn hud_modal_anchor_index(target: HudModalTarget) -> Option<usize> {
        match target {
            HudModalTarget::ResetPos | HudModalTarget::DragToggle => Some(HUD_ANCHOR_POS),
            HudModalTarget::Tab(_) => Some(HUD_ANCHOR_TABS),
            HudModalTarget::Opacity(_) => Some(HUD_ANCHOR_OPACITY),
            HudModalTarget::Scale(_) => Some(HUD_ANCHOR_SCALE),
            HudModalTarget::Flag(index) => Some(HUD_ANCHOR_FLAGS + index / 2),
            HudModalTarget::CopyParams | HudModalTarget::ResetLayout => {
                Some(HUD_ANCHOR_ACTIONS)
            }
            HudModalTarget::Dec(index)
            | HudModalTarget::Input(index)
            | HudModalTarget::Inc(index) => Some(HUD_ANCHOR_FIELDS + index / 2),
            HudModalTarget::Done => None,
        }
    }

    pub(super) fn focus_hud_modal_target(
        &self,
        target: HudModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            HudModalTarget::Tab(index) => self.hud_tab_focus.get(index).cloned(),
            HudModalTarget::ResetPos => Some(self.hud_reset_pos_focus.clone()),
            HudModalTarget::DragToggle => Some(self.hud_drag_toggle_focus.clone()),
            HudModalTarget::Opacity(index) => self.hud_opacity_focus.get(index).cloned(),
            HudModalTarget::Scale(index) => self.hud_scale_focus.get(index).cloned(),
            HudModalTarget::Flag(index) => self.hud_flag_focus.get(index).cloned(),
            HudModalTarget::CopyParams => Some(self.hud_copy_params_focus.clone()),
            HudModalTarget::ResetLayout => Some(self.hud_reset_layout_focus.clone()),
            HudModalTarget::Dec(index) => self.hud_step_dec_focus.get(index).cloned(),
            HudModalTarget::Input(index) => self.hud_layout_input_focus.get(index).cloned(),
            HudModalTarget::Inc(index) => self.hud_step_inc_focus.get(index).cloned(),
            HudModalTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            if let Some(anchor_index) = Self::hud_modal_anchor_index(target)
                && let Some(anchor) = self.hud_modal_anchors.get(anchor_index)
            {
                anchor.scroll_to(window, cx);
                let scroll_handle = self.hud_cfg_scroll_handle.clone();
                window.on_next_frame(move |_, cx| {
                    let y = scroll_handle.offset().y;
                    scroll_handle.set_offset(point(px(0.0), y));
                    cx.refresh_windows();
                });
            }
            window.focus(&handle, cx);
        }
    }

    fn toggle_hud_flag(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => self.hud_cfg.show_hp = !self.hud_cfg.show_hp,
            1 => self.hud_cfg.show_fp = !self.hud_cfg.show_fp,
            2 => self.hud_cfg.show_stamina = !self.hud_cfg.show_stamina,
            3 => self.hud_cfg.show_stagger = !self.hud_cfg.show_stagger,
            4 => self.hud_cfg.show_stagger_timer = !self.hud_cfg.show_stagger_timer,
            5 => self.hud_cfg.hide_bar_text = !self.hud_cfg.hide_bar_text,
            6 => self.hud_cfg.show_dmg_grid = !self.hud_cfg.show_dmg_grid,
            7 => self.hud_cfg.use_dynamic_mults = !self.hud_cfg.use_dynamic_mults,
            8 => self.hud_cfg.show_best_effects = !self.hud_cfg.show_best_effects,
            9 => self.hud_cfg.show_immune_effects = !self.hud_cfg.show_immune_effects,
            10 => self.hud_cfg.show_effect_bars = !self.hud_cfg.show_effect_bars,
            11 => self.hud_cfg.hide_blight_madness = !self.hud_cfg.hide_blight_madness,
            _ => return,
        }
        self.sync_hud(cx);
        self.persist_config();
        cx.notify();
    }

    pub(super) fn activate_hud_modal_target(
        &mut self,
        target: HudModalTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            HudModalTarget::Tab(index) => {
                self.hud_cfg_tab = index.min(1) as u8;
            }
            HudModalTarget::ResetPos => {
                self.hud_cfg.pos_rel = None;
                self.sync_hud(cx);
                self.persist_config();
                self.client.show_toast("已重置敌情面板到右上角");
                window.focus(&self.hud_drag_toggle_focus, cx);
            }
            HudModalTarget::DragToggle => {
                self.set_hud_drag_mode(!self.hud_drag_mode, cx);
            }
            HudModalTarget::Opacity(index) => {
                if let Some(value) = HUD_OPACITY_VALUES.get(index).copied() {
                    self.hud_cfg.opacity = value;
                    self.sync_hud(cx);
                    self.persist_config();
                }
            }
            HudModalTarget::Scale(index) => {
                if let Some(value) = HUD_SCALE_VALUES.get(index).copied() {
                    self.hud_cfg.scale = value;
                    self.sync_hud(cx);
                    self.persist_config();
                }
            }
            HudModalTarget::Flag(index) => self.toggle_hud_flag(index, cx),
            HudModalTarget::CopyParams => {
                let summary = self
                    .hud_cfg
                    .layout
                    .summary_text(self.hud_cfg.scale, self.hud_cfg.opacity);
                cx.write_to_clipboard(ClipboardItem::new_string(summary));
                self.client.show_toast("已复制当前参数到剪贴板");
            }
            HudModalTarget::ResetLayout => self.reset_hud_layout(window, cx),
            HudModalTarget::Dec(index) => {
                if let Some(spec) = HUD_LAYOUT_FIELDS.get(index) {
                    self.step_hud_layout_field(index, -spec.step, window, cx);
                }
            }
            HudModalTarget::Input(_) => {}
            HudModalTarget::Inc(index) => {
                if let Some(spec) = HUD_LAYOUT_FIELDS.get(index) {
                    self.step_hud_layout_field(index, spec.step, window, cx);
                }
            }
            HudModalTarget::Done => {
                if self.hud_drag_mode {
                    self.set_hud_drag_mode(false, cx);
                }
                self.show_hud_cfg_modal = false;
            }
        }
        cx.notify();
    }

    pub(super) fn mini_config_focus_order(&self) -> Vec<(MiniConfigTarget, FocusHandle)> {
        let mut order = Vec::with_capacity(self.mini_item_focus.len() + 7);
        for index in 0..3 {
            order.push((
                MiniConfigTarget::Preset(index),
                self.mini_preset_focus[index].clone(),
            ));
        }
        for (index, handle) in self.mini_item_focus.iter().enumerate() {
            order.push((MiniConfigTarget::Item(index), handle.clone()));
        }
        for index in 0..3 {
            order.push((
                MiniConfigTarget::Bar(index),
                self.mini_bar_focus[index].clone(),
            ));
        }
        order.push((MiniConfigTarget::Done, self.modal_primary_focus.clone()));
        order
    }

    pub(super) fn focus_mini_config_target(
        &self,
        target: MiniConfigTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match target {
            MiniConfigTarget::Preset(index) => self.mini_preset_focus.get(index).cloned(),
            MiniConfigTarget::Item(index) => self.mini_item_focus.get(index).cloned(),
            MiniConfigTarget::Bar(index) => self.mini_bar_focus.get(index).cloned(),
            MiniConfigTarget::Done => Some(self.modal_primary_focus.clone()),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub(super) fn mini_candidate_raw_id(&self, index: usize) -> Option<u16> {
        self.trainer_view
            .registry
            .all_mini_candidates()
            .get(index)
            .map(|spec| spec.id.0)
    }

    pub(super) fn apply_mini_preset(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => {
                self.mini_toggles = MINI_PRESET_COMPACT.to_vec();
                self.mini_show_speed = false;
                self.mini_show_damage = false;
                self.mini_show_slots = true;
            }
            1 => {
                self.mini_toggles = FeatureRegistry::default_mini_ids();
                self.mini_show_speed = true;
                self.mini_show_damage = true;
                self.mini_show_slots = true;
            }
            2 => {
                self.mini_toggles = MINI_PRESET_FULL.to_vec();
                self.mini_show_speed = true;
                self.mini_show_damage = true;
                self.mini_show_slots = true;
            }
            _ => return,
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_feature(&mut self, raw_id: u16, cx: &mut Context<Self>) {
        if let Some(pos) = self.mini_toggles.iter().position(|&id| id == raw_id) {
            self.mini_toggles.remove(pos);
        } else {
            self.mini_toggles.push(raw_id);
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn toggle_mini_bar(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => self.mini_show_speed = !self.mini_show_speed,
            1 => self.mini_show_damage = !self.mini_show_damage,
            2 => self.mini_show_slots = !self.mini_show_slots,
            _ => return,
        }
        self.persist_config();
        cx.notify();
    }

    pub(super) fn start_game(&mut self, cx: &mut Context<Self>) {
        if self.launching {
            return;
        }
        let target =
            match launcher::resolve_launch_target(self.launch_mode, &self.launch_custom_path) {
                Ok(p) => p,
                Err(err) => {
                    if self.launch_mode == LaunchMode::Custom {
                        self.open_launch_modal(cx);
                        self.modal_return_focus = Some(self.start_game_focus.clone());
                    }
                    self.client.show_error_toast(err);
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
                    Err(msg) => shell.client.show_error_toast(msg),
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

}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = self.ensure_hwnd();
        self.last_scale_factor = window.scale_factor();

        // Version-gated sync keeps mouse-hover repaints completely lock-free.
        if self.desktop.allow_close.load(Ordering::Acquire) || self.saves.switching {
            let status = if self.saves.switching {
                "正在处理存档"
            } else {
                "正在等待存档写入和修改还原完成"
            };
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(Palette::from_theme(cx.theme()).surface)
                .child(status)
                .into_any_element();
        }
        if self.hotkeys.set_paused(self.capturing_hotkey.is_some()) {
            self.trainer_view.hotkeys = self.hotkeys.effective_map();
        }
        let _ = self.sync_from_client(cx);
        self.collect_feedback();
        if let Some(seed) = self.saves.pending_note_seed.take() {
            self.saves.note_input.update(cx, |s, cx| {
                s.set_value(seed, window, cx);
                s.focus(window, cx);
            });
        }
        if self.saves.pending_scroll_note && self.active_module == ModuleId::SaveVault {
            self.saves.pending_scroll_note = false;
            self.saves.detail_scroll.scroll_to_bottom();
        }
        if self.active_module == ModuleId::SaveVault
            && let Some(m) = self.saves.save_model.as_ref()
            && self.search_query != m.state.view.query
        {
            self.search_query.clone_from(&m.state.view.query);
            self.pending_sync_search = true;
        }
        if self.pending_sync_search {
            self.pending_sync_search = false;
            self.search_input.update(cx, |s, cx| {
                s.set_value(self.search_query.clone(), window, cx)
            });
        }

        let connected = self.snap.connected;
        let in_world = connected && self.snap.telemetry.in_world;

        let p = Palette::from_theme(cx.theme());
        if self.mini_mode {
            return self.render_mini(p, cx).into_any_element();
        }

        let shell_modal_open = self.show_launch_modal
            || self.show_mini_cfg_modal
            || self.show_parry_cfg_modal
            || self.show_hud_cfg_modal
            || self.pending_night_boss.is_some();
        let saves_modal_open = self.saves.empty_bin.is_some()
            || (self.active_module == ModuleId::SaveVault
                && self.saves.save_model.as_ref().is_some_and(|m| {
                    m.state.purge_confirm.is_some()
                        || m.state.export_confirm.is_some()
                        || m.state.journal.is_some()
                        || m.state.lightbox.is_some()
                }));
        let focus_modal_open = shell_modal_open || saves_modal_open;
        if focus_modal_open && !self.modal_was_open {
            window.focus(&self.modal_primary_focus, cx);
        }
        if !focus_modal_open
            && self.modal_was_open
            && let Some(return_focus) = self.modal_return_focus.take()
        {
            window.focus(&return_focus, cx);
        }
        self.modal_was_open = focus_modal_open;
        let close_confirm_open = self.desktop.show_close_confirm_modal;
        if !close_confirm_open
            && self.close_confirm_was_open
            && let Some(return_focus) = self.close_confirm_return_focus.take()
        {
            window.focus(&return_focus, cx);
        }
        self.close_confirm_was_open = close_confirm_open;
        if self.show_settings_modal && !focus_modal_open && !self.settings_focus_ready {
            let index = self.settings_tab_index();
            window.focus(&self.settings_nav_focus[index], cx);
            self.settings_focus_ready = true;
        }
        if !self.show_settings_modal && self.settings_return_to_gear {
            window.focus(&self.settings_gear_focus, cx);
            self.settings_return_to_gear = false;
        }

        let viewport_w: f32 = window.viewport_size().width.into();
        let compact_sidebar = viewport_w < 700.0;
        let sidebar_w = if viewport_w >= 860.0 {
            188.0
        } else if !compact_sidebar {
            172.0
        } else {
            54.0
        };
        let main_w = (viewport_w - sidebar_w).max(300.0);
        let pad_x = if main_w >= 560.0 { 20.0 } else { 12.0 };

        let sidebar = self.render_sidebar(sidebar_w, compact_sidebar, connected, in_world, p, cx);
        let header = self.render_header(viewport_w, window.is_maximized(), p, cx);

        let this_trainer = cx.entity().clone();
        let this_item = cx.entity().clone();
        let this_boss = cx.entity().clone();
        let lb_thumb = (self.active_module == ModuleId::SaveVault)
            .then(|| self.lightbox_thumb_image())
            .flatten();
        let lb_thumb_failed = self.active_module == ModuleId::SaveVault
            && self.lightbox_thumb_failed();
        let body: AnyElement = if self.show_settings_modal {
            self.settings_page(main_w, p, cx).into_any_element()
        } else {
            match self.active_module {
            ModuleId::Trainer => panels::trainer::render(
                &self.snap,
                &self.trainer_view,
                &self.client,
                &TrainerFocusHandles {
                    damage_out: &self.trainer_damage_out_focus,
                    damage_in: &self.trainer_damage_in_focus,
                    speed: &self.trainer_speed_focus,
                    pickup_mask: &self.trainer_pickup_mask_focus,
                    pickup_range: &self.trainer_pickup_range_focus,
                    light: &self.trainer_light_focus,
                    buff: &self.trainer_buff_focus,
                },
                &self.rune_input,
                &self.search_query,
                main_w,
                p,
                &self.parry_cfg_focus,
                &self.hud_cfg_row_focus,
                move |action, cx| {
                    this_trainer.update(cx, |shell, cx| {
                        match action {
                            TrainerAction::SaveSlot(idx, pos, block) => {
                                shell.trainer_view.saved_slots[idx] = Some((pos, block));
                                shell.persist_config();
                            }
                            TrainerAction::ToggleCollapse(key) => {
                                if shell.trainer_view.active_only {
                                    let folded = &mut shell.trainer_view.active_collapsed;
                                    if !folded.remove(key) {
                                        folded.insert(key.to_string());
                                    }
                                } else if !shell.trainer_view.collapsed.remove(key) {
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
                            TrainerAction::ToggleHud => {
                                shell.toggle_hud(cx);
                                return;
                            }
                            TrainerAction::OpenParryConfig => {
                                shell.modal_seq = shell.modal_seq.wrapping_add(1);
                                shell.show_parry_cfg_modal = true;
                                shell.modal_return_focus =
                                    Some(shell.parry_cfg_focus.clone());
                            }
                            TrainerAction::OpenHudConfig => {
                                shell.open_hud_cfg_modal(cx);
                                shell.modal_return_focus =
                                    Some(shell.hud_cfg_row_focus.clone());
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
                &panels::items::ItemFocusHandles {
                    category: &self.item_category_focus,
                    weapon_type: &self.item_weapon_type_focus,
                    weapon_clear: &self.item_weapon_clear_focus,
                    weapon_chips: &self.item_weapon_chip_focus,
                    upgrade: &self.item_upgrade_focus,
                    infusion_trigger: &self.item_infusion_trigger_focus,
                    infusion: &self.item_infusion_focus,
                    quantity: &self.item_quantity_focus,
                },
                main_w,
                p,
                move |upd, cx| {
                    this_item.update(cx, |shell, cx| {
                        match upd {
                            ItemFilterUpdate::Category(cat) => {
                                shell.select_item_category(cat, cx);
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
                &self.boss_status_focus,
                &self.boss_region_focus,
                &self.boss_region_toggle_focus,
                &self.boss_refresh_focus,
                main_w,
                p,
                move |upd, cx| {
                    this_boss.update(cx, |shell, cx| {
                        match upd {
                            BossFilterUpdate::Status(st) => {
                                let index = match st {
                                    BossStatusFilter::All => 0,
                                    BossStatusFilter::Defeated => 1,
                                    BossStatusFilter::Alive => 2,
                                };
                                shell.select_boss_status_index(index, cx);
                            }
                            BossFilterUpdate::Region(reg) => {
                                let index = reg
                                    .and_then(|region| {
                                        BossRegion::ALL
                                            .iter()
                                            .position(|candidate| *candidate == region)
                                    })
                                    .map(|idx| idx + 1)
                                    .unwrap_or(0);
                                shell.select_boss_region_index(index, cx);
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
            ModuleId::SaveVault => {
                self.ensure_selected_thumb_loaded(cx);
                let selected_thumb = self.selected_thumb_image();
                let this_save = cx.entity().clone();
                let ctx = panels::saves::SavePanelCtx {
                    state: self.saves.save_model.as_ref().map(|m| &m.state),
                    init_error: self.saves.vault_init_error.as_deref(),
                    note_input: &self.saves.note_input,
                    in_world,
                    list: &mut self.saves.history,
                    generation: self.saves.generation,
                    profile_menu_open: self.saves.profile_menu_open,
                    profile_menu_index: self.saves.profile_menu_index,
                    thumb_failed: self
                        .saves
                        .save_model
                        .as_ref()
                        .and_then(|m| m.state.selected_id())
                        .is_some_and(|id| self.desktop.thumb_cache.failed(id)),
                    selected_thumb,
                    main_w,
                    inspector_w: self.saves.inspector_w,
                    resizing_inspector: self.saves.resizing_inspector.is_some(),
                    journal_focus: &self.save_journal_focus,
                    export_focus: &self.save_export_focus,
                    lightbox_focus: &self.save_lightbox_focus,
                    purge_focus: &self.save_purge_focus,
                    detail_scroll: &self.saves.detail_scroll,
                    clear_recycle_focus: &self.clear_recycle_focus,
                    view_tabs_focus: &self.save_view_tabs_focus,
                    profile_focus: &self.save_profile_focus,
                    recycle_focus: &self.save_recycle_focus,
                    import_focus: &self.save_import_focus,
                    backup_focus: &self.save_backup_focus,
                };
                panels::saves::render(ctx, p, move |action, cx| {
                    this_save.update(cx, |shell, cx| {
                        shell.handle_save_action(action, cx);
                    });
                })
                .into_any_element()
            }
        }};

        let trainer_actions_visible =
            !self.show_settings_modal && self.active_module == ModuleId::Trainer;
        let focus_tip = topbar_focus_tooltip(
            trainer_actions_visible,
            count_active_mods(&self.snap),
            self.trainer_actions_focus[0].is_focused(window),
            self.trainer_filter_hovered,
            self.trainer_actions_focus[1].is_focused(window),
            self.trainer_reset_hovered,
        )
        .map(|text| simple_tooltip(text, window, cx));
        let tip_right = pad_x;
        let sidebar_tip = sidebar_focus_tooltip(
            self.settings_gear_focus.is_focused(window),
            self.settings_gear_hovered,
        )
        .map(|text| simple_tooltip(text, window, cx));

        let main_col = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(trainer_actions_visible, |d| d.child(self.trainer_toolbar(main_w, pad_x, p, cx)))
            .child(body)
            .when_some(self.snap.last_notice.clone(), |this, notice| {
                let c_dismiss = self.client.clone();
                this.child(
                    notice_bar("notice-dismiss-btn", notice, p, move |_, _| {
                        c_dismiss.dismiss_notice();
                    })
                    .mx_5()
                    .mb_3(),
                )
            })
            .when_some(focus_tip, |this, tip| {
                this.child(
                    div()
                        .id("topbar-focus-tip")
                        .absolute()
                        .top(px(36.0))
                        .right(px(tip_right))
                        .max_w(px(280.0))
                        .child(tip),
                )
            });

        div()
            .id("app-shell-root")
            .relative()
            .size_full()
            .bg(p.bg)
            .font(Font {
                fallbacks: Some(FontFallbacks(Arc::new(vec![
                    "Microsoft YaHei UI".into(),
                    "Microsoft YaHei".into(),
                ]))),
                ..font("Segoe UI")
            })
            .text_size(px(type_scale::BODY))
            .flex()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some((start_x, start_w)) = this.saves.resizing_inspector {
                    let cur_x: f32 = ev.position.x.into();
                    let delta = start_x - cur_x;
                    let next = (start_w + delta).clamp(260.0, 520.0);
                    if (next - this.saves.inspector_w).abs() > 0.5 {
                        this.saves.inspector_w = next;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.saves.resizing_inspector.take().is_some() {
                        this.persist_config();
                        cx.notify();
                    }
                }),
            )
            .flex_col()
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(main_col))
            .when_some(sidebar_tip, |this, tip| {
                this.child(
                    div()
                        .id("sidebar-focus-tip")
                        .absolute()
                        .top(px(36.0))
                        .right(px(164.))
                        .max_w(px(160.0))
                        .child(tip),
                )
            })
            .when(self.show_mini_cfg_modal, |this| {
                this.child(self.mini_config_modal(p, cx))
            })
            .when(self.show_launch_modal, |this| {
                this.child(self.launch_modal(p, cx))
            })
            .when(self.show_parry_cfg_modal, |this| {
                this.child(self.parry_config_modal(p, cx))
            })
            .when(self.show_hud_cfg_modal, |this| {
                this.child(self.hud_config_modal(p, cx))
            })
            .when(self.desktop.show_close_confirm_modal, |this| {
                this.child(self.close_confirm_modal(p, cx))
            })
            .when_some(self.pending_night_boss.as_ref(), |this, pending| {
                this.child(self.night_boss_modal(pending, p, cx))
            })
            .when_some(
                (self.active_module == ModuleId::SaveVault)
                    .then_some(self.saves.save_model.as_ref())
                    .flatten()
                    .and_then(|m| {
                        let this_sm = cx.entity().clone();
                        panels::saves::render_save_modals(
                            &m.state,
                            self.saves.empty_bin.as_ref().map(Vec::len),
                            lb_thumb,
                            lb_thumb_failed,
                            &self.modal_primary_focus,
                            &self.modal_confirm_focus,
                            p,
                            move |action, cx| {
                                this_sm.update(cx, |shell, cx| {
                                    shell.handle_save_action(action, cx);
                                });
                            },
                        )
                    }),
                |this, modal| this.child(modal),
            )
            .when_some(self.toast_overlay(p, cx), |root, toast| root.child(toast))
            .into_any_element()
    }
}
