use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use er_trainer_core::FeatureRegistry;

use crate::hotkeys::HotkeyMap;

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("ER-Toolkit"))
}

pub fn env_vault_dir_override() -> Option<PathBuf> {
    std::env::var_os("ER_TOOLKIT_VAULT_DIR")
        .filter(|ov| !ov.is_empty())
        .map(PathBuf::from)
}

pub fn default_vault_dir() -> PathBuf {
    if let Some(ov) = env_vault_dir_override() {
        return ov;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        && !local.is_empty()
    {
        return PathBuf::from(local).join("ER-Toolkit").join("SaveVault");
    }
    PathBuf::from("SaveVault")
}

pub(crate) fn resolve_vault_dir_with(
    env_override: Option<PathBuf>,
    configured: &str,
    fallback: PathBuf,
) -> PathBuf {
    if let Some(ov) = env_override {
        return ov;
    }
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        PathBuf::from(trimmed)
    }
}

pub fn default_save_root() -> PathBuf {
    if let Some(ov) = std::env::var_os("ER_TOOLKIT_SAVE_ROOT")
        && !ov.is_empty()
    {
        return PathBuf::from(ov);
    }
    if let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("EldenRing");
    }
    PathBuf::from("EldenRing")
}

fn read_config_file(name: &str) -> Option<String> {
    let primary = config_dir().map(|d| d.join(name))?;
    if primary.is_file() {
        return fs::read_to_string(primary).ok();
    }
    // One-time read fallback from the pre-rename config directory.
    let legacy =
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("ER-Modifier").join(name))?;
    fs::read_to_string(legacy).ok()
}

fn parse_pos(v: &str) -> Option<([f32; 3], i32)> {
    let parts: Vec<&str> = v.split(',').collect();
    if parts.len() == 4
        && let (Ok(x), Ok(y), Ok(z), Ok(block)) = (
            parts[0].parse::<f32>(),
            parts[1].parse::<f32>(),
            parts[2].parse::<f32>(),
            parts[3].parse::<i32>(),
        )
        && x.is_finite()
        && y.is_finite()
        && z.is_finite()
        && !(x.abs() < 0.001 && y.abs() < 0.001 && z.abs() < 0.001)
    {
        Some(([x, y, z], block))
    } else {
        None
    }
}

fn parse_screen_pos(v: &str) -> Option<(i32, i32)> {
    let (xs, ys) = v.split_once(',')?;
    let x = xs.parse::<i32>().ok()?;
    let y = ys.parse::<i32>().ok()?;
    (x > -10000 && y > -10000).then_some((x, y))
}

fn parse_rel_pos(v: &str) -> Option<(f32, f32)> {
    let (xs, ys) = v.split_once(',')?;
    let x = xs.parse::<f32>().ok()?;
    let y = ys.parse::<f32>().ok()?;
    if x.is_finite() && y.is_finite() {
        Some((x.clamp(0.0, 0.98), y.clamp(0.0, 0.98)))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudLayout {
    pub bar_w: f32,
    pub bar_h: f32,
    pub bar_gap: f32,
    pub section_gap: f32,
    pub bar_font_sz: f32,
    pub timer_font_sz: f32,
    pub text_opacity: f32,
    pub dmg_icon_sz: f32,
    pub dmg_gap: f32,
    pub col_gap: f32,
    pub dmg_font_sz: f32,
    pub dmg_inset_r: f32,
    pub dmg_inset_b: f32,
    pub status_icon_sz: f32,
    pub effect_bar_h: f32,
    pub effect_icon_sz: f32,
    pub effect_icon_gap: f32,
}

impl Default for HudLayout {
    fn default() -> Self {
        // User-tuned baseline normalized from scale=115% to 100% (x1.15);
        // text_opacity stays a raw percentage.
        Self {
            bar_w: 252.0,
            bar_h: 23.0,
            bar_gap: -0.5,
            section_gap: 0.0,
            bar_font_sz: 11.0,
            timer_font_sz: 11.0,
            text_opacity: 90.0,
            dmg_icon_sz: 30.0,
            dmg_gap: 0.5,
            col_gap: 2.0,
            dmg_font_sz: 7.5,
            dmg_inset_r: 1.0,
            dmg_inset_b: 3.0,
            status_icon_sz: 26.0,
            effect_bar_h: 26.0,
            effect_icon_sz: 35.0,
            effect_icon_gap: 0.5,
        }
    }
}

pub struct LayoutFieldSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub get: fn(&HudLayout) -> f32,
    pub set: fn(&mut HudLayout, f32),
}

pub const HUD_LAYOUT_FIELDS: &[LayoutFieldSpec] = &[
    LayoutFieldSpec {
        key: "bar_w",
        label: "长条宽度",
        min: 160.0,
        max: 480.0,
        step: 4.0,
        get: |l| l.bar_w,
        set: |l, v| l.bar_w = v,
    },
    LayoutFieldSpec {
        key: "bar_h",
        label: "状态条高度",
        min: 14.0,
        max: 48.0,
        step: 1.0,
        get: |l| l.bar_h,
        set: |l, v| l.bar_h = v,
    },
    LayoutFieldSpec {
        key: "bar_gap",
        label: "长条间距",
        min: -4.0,
        max: 12.0,
        step: 0.5,
        get: |l| l.bar_gap,
        set: |l, v| l.bar_gap = v,
    },
    LayoutFieldSpec {
        key: "section_gap",
        label: "区块间距",
        min: 0.0,
        max: 16.0,
        step: 0.5,
        get: |l| l.section_gap,
        set: |l, v| l.section_gap = v,
    },
    LayoutFieldSpec {
        key: "bar_font_sz",
        label: "条内字号",
        min: 7.0,
        max: 22.0,
        step: 0.5,
        get: |l| l.bar_font_sz,
        set: |l, v| l.bar_font_sz = v,
    },
    LayoutFieldSpec {
        key: "timer_font_sz",
        label: "回韧字号",
        min: 7.0,
        max: 20.0,
        step: 0.5,
        get: |l| l.timer_font_sz,
        set: |l, v| l.timer_font_sz = v,
    },
    LayoutFieldSpec {
        key: "text_opacity",
        label: "文字不透明%",
        min: 30.0,
        max: 100.0,
        step: 5.0,
        get: |l| l.text_opacity,
        set: |l, v| l.text_opacity = v,
    },
    LayoutFieldSpec {
        key: "dmg_icon_sz",
        label: "抗性图标",
        min: 18.0,
        max: 56.0,
        step: 1.0,
        get: |l| l.dmg_icon_sz,
        set: |l, v| l.dmg_icon_sz = v,
    },
    LayoutFieldSpec {
        key: "dmg_gap",
        label: "抗性间距",
        min: 0.0,
        max: 10.0,
        step: 0.5,
        get: |l| l.dmg_gap,
        set: |l, v| l.dmg_gap = v,
    },
    LayoutFieldSpec {
        key: "col_gap",
        label: "抗性与条间距",
        min: 0.0,
        max: 24.0,
        step: 1.0,
        get: |l| l.col_gap,
        set: |l, v| l.col_gap = v,
    },
    LayoutFieldSpec {
        key: "dmg_font_sz",
        label: "抗性字号",
        min: 6.0,
        max: 16.0,
        step: 0.5,
        get: |l| l.dmg_font_sz,
        set: |l, v| l.dmg_font_sz = v,
    },
    LayoutFieldSpec {
        key: "dmg_inset_r",
        label: "抗性字右边距",
        min: 0.0,
        max: 12.0,
        step: 0.5,
        get: |l| l.dmg_inset_r,
        set: |l, v| l.dmg_inset_r = v,
    },
    LayoutFieldSpec {
        key: "dmg_inset_b",
        label: "抗性字底边距",
        min: 0.0,
        max: 12.0,
        step: 0.5,
        get: |l| l.dmg_inset_b,
        set: |l, v| l.dmg_inset_b = v,
    },
    LayoutFieldSpec {
        key: "status_icon_sz",
        label: "异常图标大小",
        min: 14.0,
        max: 48.0,
        step: 1.0,
        get: |l| l.status_icon_sz,
        set: |l, v| l.status_icon_sz = v,
    },
    LayoutFieldSpec {
        key: "effect_bar_h",
        label: "异常条高度",
        min: 14.0,
        max: 48.0,
        step: 1.0,
        get: |l| l.effect_bar_h,
        set: |l, v| l.effect_bar_h = v,
    },
    LayoutFieldSpec {
        key: "effect_icon_sz",
        label: "异常条图标",
        min: 16.0,
        max: 52.0,
        step: 1.0,
        get: |l| l.effect_icon_sz,
        set: |l, v| l.effect_icon_sz = v,
    },
    LayoutFieldSpec {
        key: "effect_icon_gap",
        label: "图标与条间距",
        min: -6.0,
        max: 12.0,
        step: 0.5,
        get: |l| l.effect_icon_gap,
        set: |l, v| l.effect_icon_gap = v,
    },
];

impl HudLayout {
    pub fn format_val(v: f32) -> String {
        let rounded = (v * 10.0).round() / 10.0;
        let s = format!("{rounded:.1}");
        s.strip_suffix(".0").unwrap_or(&s).to_string()
    }

    pub fn to_kv_csv(self) -> String {
        HUD_LAYOUT_FIELDS
            .iter()
            .map(|f| format!("{}={}", f.key, Self::format_val((f.get)(&self))))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn apply_kv_csv(&mut self, csv: &str) {
        for tok in csv.split(',').filter(|s| !s.is_empty()) {
            let Some((k, v)) = tok.split_once('=') else {
                continue;
            };
            let Ok(num) = v.trim().parse::<f32>() else {
                continue;
            };
            if !num.is_finite() {
                continue;
            }
            if let Some(spec) = HUD_LAYOUT_FIELDS.iter().find(|f| f.key == k) {
                (spec.set)(self, num.clamp(spec.min, spec.max));
            }
        }
    }

    pub fn summary_text(&self, scale: u8, opacity: u8) -> String {
        let mut lines = vec![format!("scale={scale}%, opacity={opacity}%")];
        for f in HUD_LAYOUT_FIELDS {
            lines.push(format!("{}={}", f.key, Self::format_val((f.get)(self))));
        }
        lines.join(", ")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HudConfig {
    pub enabled: bool,
    pub pos_rel: Option<(f32, f32)>,
    pub opacity: u8,
    pub scale: u8,
    pub show_hp: bool,
    pub show_fp: bool,
    pub show_stamina: bool,
    pub show_stagger: bool,
    pub show_stagger_timer: bool,
    pub show_dmg_grid: bool,
    pub use_dynamic_mults: bool,
    pub show_best_effects: bool,
    pub show_immune_effects: bool,
    pub show_effect_bars: bool,
    pub hide_blight_madness: bool,
    pub hide_bar_text: bool,
    pub layout: HudLayout,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pos_rel: Some((0.7391, 0.0028)),
            opacity: 100,
            scale: 100,
            show_hp: true,
            show_fp: true,
            show_stamina: true,
            show_stagger: true,
            show_stagger_timer: true,
            show_dmg_grid: true,
            use_dynamic_mults: true,
            show_best_effects: true,
            show_immune_effects: true,
            show_effect_bars: true,
            hide_blight_madness: false,
            hide_bar_text: false,
            layout: HudLayout::default(),
        }
    }
}

type HudFlagField = (
    &'static str,
    fn(&HudConfig) -> bool,
    fn(&mut HudConfig, bool),
);

const HUD_FLAG_FIELDS: &[HudFlagField] = &[
    ("hp", |c| c.show_hp, |c, v| c.show_hp = v),
    ("fp", |c| c.show_fp, |c, v| c.show_fp = v),
    ("stamina", |c| c.show_stamina, |c, v| c.show_stamina = v),
    ("stagger", |c| c.show_stagger, |c, v| c.show_stagger = v),
    (
        "stagger_timer",
        |c| c.show_stagger_timer,
        |c, v| c.show_stagger_timer = v,
    ),
    ("dmg_grid", |c| c.show_dmg_grid, |c, v| c.show_dmg_grid = v),
    (
        "dynamic_mults",
        |c| c.use_dynamic_mults,
        |c, v| c.use_dynamic_mults = v,
    ),
    (
        "best_effects",
        |c| c.show_best_effects,
        |c, v| c.show_best_effects = v,
    ),
    (
        "immune_effects",
        |c| c.show_immune_effects,
        |c, v| c.show_immune_effects = v,
    ),
    (
        "effect_bars",
        |c| c.show_effect_bars,
        |c, v| c.show_effect_bars = v,
    ),
    (
        "hide_blight_madness",
        |c| c.hide_blight_madness,
        |c, v| c.hide_blight_madness = v,
    ),
    (
        "hide_bar_text",
        |c| c.hide_bar_text,
        |c, v| c.hide_bar_text = v,
    ),
];

impl HudConfig {
    pub fn render_scale(&self) -> f32 {
        self.scale.clamp(75, 140) as f32 / 100.0 * 1.15
    }

    fn flags_csv(&self) -> String {
        HUD_FLAG_FIELDS
            .iter()
            .filter_map(|&(name, get, _)| get(self).then_some(name))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn apply_flags_csv(&mut self, csv: &str) {
        for &(_, _, set) in HUD_FLAG_FIELDS {
            set(self, false);
        }
        for tok in csv.split(',').filter(|s| !s.is_empty()) {
            if let Some(&(_, _, set)) = HUD_FLAG_FIELDS.iter().find(|&&(name, _, _)| name == tok) {
                set(self, true);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub hidden_modules: HashSet<String>,
    pub saved_slots: [Option<([f32; 3], i32)>; 3],
    pub collapsed_sections: HashSet<String>,
    pub favorite_items: HashSet<u32>,
    pub favorite_bosses: HashSet<u32>,
    pub auto_mini_in_world: bool,
    pub mini_opacity: u8,
    pub theme_mode: String,
    pub mini_toggles: Vec<u16>,
    pub mini_show_speed: bool,
    pub mini_show_damage: bool,
    pub mini_show_slots: bool,
    pub hotkeys: HotkeyMap,
    pub launch_mode: String,
    pub launch_custom_path: String,
    pub mini_pos: Option<(i32, i32)>,
    pub vault_dir: String,
    pub mini_show_quick_save: bool,
    pub close_behavior: String,
    pub save_inspector_w: f32,
    pub hud: HudConfig,
    pub memory: crate::trainer_memory::TrainerMemory,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hidden_modules: HashSet::new(),
            saved_slots: [None, None, None],
            collapsed_sections: HashSet::new(),
            favorite_items: HashSet::new(),
            favorite_bosses: HashSet::new(),
            auto_mini_in_world: false,
            mini_opacity: 90,
            theme_mode: "dark".to_string(),
            mini_toggles: FeatureRegistry::default_mini_ids(),
            mini_show_speed: true,
            mini_show_damage: true,
            mini_show_slots: true,
            hotkeys: HotkeyMap::default(),
            launch_mode: "me3".to_string(),
            launch_custom_path: String::new(),
            mini_pos: None,
            vault_dir: String::new(),
            mini_show_quick_save: true,
            close_behavior: "ask".to_string(),
            save_inspector_w: 288.0,
            hud: HudConfig::default(),
            memory: Default::default(),
        }
    }
}

impl AppConfig {
    pub fn resolved_vault_dir(&self) -> PathBuf {
        resolve_vault_dir_with(
            env_vault_dir_override(),
            &self.vault_dir,
            default_vault_dir(),
        )
    }

    pub fn load() -> Self {
        let Some(raw) = read_config_file("config.tsv") else {
            return Self::default();
        };
        Self::parse(&raw)
    }

    pub fn parse(raw: &str) -> Self {
        let mut cfg = Self::default();
        let mut has_opacity = false;
        let mut legacy_alpha = false;
        let mut has_new_hotkey_map = false;
        let mut has_legacy_hotkeys = false;
        let mut legacy_hk_mode = "alt".to_string();
        let mut legacy_save_hk_enabled = true;
        let mut legacy_save_hk = "F8".to_string();
        let mut legacy_star_hk = "Shift+F8".to_string();
        let mut legacy_restore_hk = "F9".to_string();
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            match k {
                "hidden" => {
                    for name in v.split(',').filter(|s| !s.is_empty()) {
                        // `saves` is a non-hideable foundational module.
                        if name != "saves" {
                            cfg.hidden_modules.insert(name.to_string());
                        }
                    }
                }
                // Intentionally ignore legacy Havok-space `saved_pos` / `slot_0..2` keys.
                "bpos_0" => cfg.saved_slots[0] = parse_pos(v),
                "bpos_1" => cfg.saved_slots[1] = parse_pos(v),
                "bpos_2" => cfg.saved_slots[2] = parse_pos(v),
                "collapsed" => {
                    for name in v.split(',').filter(|s| !s.is_empty()) {
                        cfg.collapsed_sections.insert(name.to_string());
                    }
                }
                "fav_items" => {
                    for hex in v.split(',').filter(|s| !s.is_empty()) {
                        if let Ok(id) = u32::from_str_radix(hex, 16) {
                            cfg.favorite_items.insert(id);
                        }
                    }
                }
                "fav_bosses" => {
                    for num in v.split(',').filter(|s| !s.is_empty()) {
                        if let Ok(id) = num.parse::<u32>() {
                            cfg.favorite_bosses.insert(id);
                        }
                    }
                }
                "auto_mini" => cfg.auto_mini_in_world = v == "1" || v == "true",
                "mini_opacity" => {
                    if let Ok(pct) = v.parse::<u8>() {
                        cfg.mini_opacity = pct.clamp(40, 100);
                        has_opacity = true;
                    }
                }
                "mini_alpha" => legacy_alpha = v == "1" || v == "true",
                "theme_mode" => {
                    cfg.theme_mode = if v.eq_ignore_ascii_case("light") {
                        "light".to_string()
                    } else {
                        "dark".to_string()
                    };
                }
                "mini_toggles" => {
                    let mut parsed = Vec::new();
                    for tok in v.split(',').filter(|s| !s.is_empty()) {
                        if let Ok(id) = tok.parse::<u16>()
                            && !parsed.contains(&id)
                        {
                            parsed.push(id);
                        }
                    }
                    cfg.mini_toggles = parsed;
                }
                "mini_bars" => {
                    cfg.mini_show_speed = false;
                    cfg.mini_show_damage = false;
                    cfg.mini_show_slots = false;
                    for tok in v.split(',').filter(|s| !s.is_empty()) {
                        match tok {
                            "speed" => cfg.mini_show_speed = true,
                            "damage" => cfg.mini_show_damage = true,
                            "slots" => cfg.mini_show_slots = true,
                            _ => {}
                        }
                    }
                }
                "hotkeys_enabled" => cfg.hotkeys.enabled = v != "0" && v != "false",
                "hotkey_map" => {
                    has_new_hotkey_map = true;
                    cfg.hotkeys.bindings = HotkeyMap::parse_bindings(v);
                }
                "save_inspector_w" => {
                    if let Ok(w) = v.parse::<f32>()
                        && w.is_finite()
                    {
                        cfg.save_inspector_w = w.clamp(260.0, 520.0);
                    }
                }
                "hotkeys" => {
                    has_legacy_hotkeys = true;
                    legacy_hk_mode = v.to_lowercase();
                }
                "launch_mode" => cfg.launch_mode = v.to_lowercase(),
                "launch_custom" => cfg.launch_custom_path = v.to_string(),
                "mini_pos" => cfg.mini_pos = parse_screen_pos(v),
                "vault_dir" => cfg.vault_dir = v.trim().to_string(),
                "mini_quick_save" => cfg.mini_show_quick_save = v != "0" && v != "false",
                "close_behavior" => {
                    cfg.close_behavior = match v {
                        "tray" | "exit" => v.to_string(),
                        _ => "ask".to_string(),
                    };
                }
                "save_hk_enabled" => {
                    has_legacy_hotkeys = true;
                    legacy_save_hk_enabled = v != "0" && v != "false";
                }
                "save_hk_save" => {
                    has_legacy_hotkeys = true;
                    if !v.trim().is_empty() {
                        legacy_save_hk = v.trim().to_string();
                    }
                }
                "save_hk_star" => {
                    has_legacy_hotkeys = true;
                    if !v.trim().is_empty() {
                        legacy_star_hk = v.trim().to_string();
                    }
                }
                "save_hk_restore" => {
                    has_legacy_hotkeys = true;
                    if !v.trim().is_empty() {
                        legacy_restore_hk = v.trim().to_string();
                    }
                }
                "trainer_memory" => cfg.memory = crate::trainer_memory::TrainerMemory::decode(v),
                "hud_enabled" => cfg.hud.enabled = v == "1" || v == "true",
                "hud_pos" => cfg.hud.pos_rel = parse_rel_pos(v),
                "hud_opacity" => {
                    if let Ok(pct) = v.parse::<u8>() {
                        cfg.hud.opacity = pct.clamp(40, 100);
                    }
                }
                "hud_scale" | "hud_scale_pct" => {
                    if let Ok(pct) = v.parse::<u16>() {
                        // Legacy percentages used a smaller base. Save under a new key to convert once.
                        let pct = if k == "hud_scale" {
                            (pct as f32 / 1.15).round() as u16
                        } else {
                            pct
                        };
                        cfg.hud.scale = pct.clamp(75, 140) as u8;
                    }
                }
                "hud_poll_hz" => {}
                "hud_flags" => cfg.hud.apply_flags_csv(v),
                "hud_layout" => cfg.hud.layout.apply_kv_csv(v),
                _ => {}
            }
        }
        if !has_opacity && legacy_alpha {
            cfg.mini_opacity = 80;
        }
        if !has_new_hotkey_map && has_legacy_hotkeys {
            cfg.hotkeys = HotkeyMap::from_legacy(
                &legacy_hk_mode,
                legacy_save_hk_enabled,
                &legacy_save_hk,
                &legacy_star_hk,
                &legacy_restore_hk,
            );
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        let mut lines = vec![format!("trainer_memory\t{}", self.memory.encode())];
        if !self.hidden_modules.is_empty() {
            let mut hidden: Vec<&str> = self
                .hidden_modules
                .iter()
                .map(String::as_str)
                .filter(|s| *s != "saves")
                .collect();
            hidden.sort_unstable();
            if !hidden.is_empty() {
                lines.push(format!("hidden\t{}", hidden.join(",")));
            }
        }
        for (idx, slot) in self.saved_slots.iter().enumerate() {
            if let Some(([x, y, z], block)) = slot {
                lines.push(format!("bpos_{idx}\t{x:.4},{y:.4},{z:.4},{block}"));
            }
        }
        if !self.collapsed_sections.is_empty() {
            let mut col: Vec<&str> = self.collapsed_sections.iter().map(String::as_str).collect();
            col.sort_unstable();
            lines.push(format!("collapsed\t{}", col.join(",")));
        }
        if !self.favorite_items.is_empty() {
            let mut ids: Vec<u32> = self.favorite_items.iter().copied().collect();
            ids.sort_unstable();
            let joined = ids
                .into_iter()
                .map(|id| format!("{id:X}"))
                .collect::<Vec<_>>()
                .join(",");
            lines.push(format!("fav_items\t{joined}"));
        }
        if !self.favorite_bosses.is_empty() {
            let mut ids: Vec<u32> = self.favorite_bosses.iter().copied().collect();
            ids.sort_unstable();
            let joined = ids
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            lines.push(format!("fav_bosses\t{joined}"));
        }
        lines.push(format!(
            "auto_mini\t{}",
            if self.auto_mini_in_world { "1" } else { "0" }
        ));
        lines.push(format!(
            "mini_opacity\t{}",
            self.mini_opacity.clamp(40, 100)
        ));
        lines.push(format!(
            "theme_mode\t{}",
            if self.theme_mode.eq_ignore_ascii_case("light") {
                "light"
            } else {
                "dark"
            }
        ));
        let mini_joined = self
            .mini_toggles
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",");
        lines.push(format!("mini_toggles\t{mini_joined}"));
        let mut bars = Vec::new();
        if self.mini_show_speed {
            bars.push("speed");
        }
        if self.mini_show_damage {
            bars.push("damage");
        }
        if self.mini_show_slots {
            bars.push("slots");
        }
        lines.push(format!("mini_bars\t{}", bars.join(",")));
        lines.push(format!(
            "hotkeys_enabled\t{}",
            if self.hotkeys.enabled { "1" } else { "0" }
        ));
        lines.push(format!("hotkey_map\t{}", self.hotkeys.serialize_bindings()));
        lines.push(format!(
            "save_inspector_w\t{:.0}",
            self.save_inspector_w.clamp(260.0, 520.0)
        ));
        lines.push(format!("launch_mode\t{}", self.launch_mode));
        if !self.launch_custom_path.is_empty() {
            lines.push(format!("launch_custom\t{}", self.launch_custom_path));
        }
        if let Some((x, y)) = self.mini_pos {
            lines.push(format!("mini_pos\t{x},{y}"));
        }
        if !self.vault_dir.trim().is_empty() {
            lines.push(format!("vault_dir\t{}", self.vault_dir.trim()));
        }
        lines.push(format!(
            "mini_quick_save\t{}",
            if self.mini_show_quick_save { "1" } else { "0" }
        ));
        lines.push(format!(
            "close_behavior\t{}",
            match self.close_behavior.as_str() {
                "tray" | "exit" => self.close_behavior.as_str(),
                _ => "ask",
            }
        ));
        lines.push(format!(
            "hud_enabled\t{}",
            if self.hud.enabled { "1" } else { "0" }
        ));
        if let Some((rx, ry)) = self.hud.pos_rel {
            lines.push(format!("hud_pos\t{rx:.4},{ry:.4}"));
        } else {
            lines.push("hud_pos\tauto".into());
        }
        lines.push(format!("hud_opacity\t{}", self.hud.opacity.clamp(40, 100)));
        lines.push(format!("hud_scale_pct\t{}", self.hud.scale.clamp(75, 140)));
        lines.push(format!("hud_flags\t{}", self.hud.flags_csv()));
        lines.push(format!("hud_layout\t{}", self.hud.layout.to_kv_csv()));
        lines.join("\n")
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = config_dir().ok_or("找不到配置目录")?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        gracevault_core::storage::atomic_write(&dir.join("config.tsv"), self.serialize().as_bytes())
            .map_err(|e| e.to_string())
    }
}

pub fn load_zhocn_cache() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let Some(raw) = read_config_file("zhocn-cache.tsv") else {
        return out;
    };
    for line in raw.lines() {
        if let Some((hex, name)) = line.split_once('\t')
            && let Ok(id) = u32::from_str_radix(hex, 16)
            && name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        {
            out.insert(id, name.to_string());
        }
    }
    out
}

pub fn save_zhocn_cache(map: &HashMap<u32, String>) {
    let Some(dir) = config_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let mut entries: Vec<(u32, &str)> = map.iter().map(|(&id, s)| (id, s.as_str())).collect();
    entries.sort_unstable_by_key(|(id, _)| *id);
    let mut content = String::with_capacity(entries.len() * 24);
    for (id, name) in entries {
        let clean = name.replace(['\t', '\r', '\n'], " ");
        content.push_str(&format!("{id:X}\t{clean}\n"));
    }
    let _ = fs::write(dir.join("zhocn-cache.tsv"), content);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_legacy_havok_saved_pos_and_migrates_alpha() {
        let raw = "saved_pos\t12.5000,-3.2500,88.0000,60423600\nslot_0\t1,2,3,10\nmini_alpha\t1\nhotkeys\tfn\n";
        let cfg = AppConfig::parse(raw);
        assert_eq!(cfg.saved_slots[0], None);
        assert_eq!(cfg.saved_slots[1], None);
        assert_eq!(cfg.mini_opacity, 80);
        assert_eq!(
            cfg.hotkeys.binding(crate::hotkeys::HotkeyAction::Feature(
                er_protocol::ids::GOD_MODE.0
            )),
            Some("F1")
        );
    }

    #[test]
    fn round_trips_full_config() {
        let mut cfg = AppConfig {
            saved_slots: [
                Some(([1.0, 2.0, 3.0], 11000000)),
                None,
                Some(([-5.5, 10.25, 99.0], 15000000)),
            ],
            auto_mini_in_world: true,
            mini_opacity: 70,
            theme_mode: "light".into(),
            mini_toggles: vec![1, 2, 16, 33],
            mini_show_speed: true,
            mini_show_damage: false,
            mini_show_slots: true,
            save_inspector_w: 380.0,
            launch_mode: "steam".into(),
            launch_custom_path: "D:\\Tools\\mod.exe".into(),
            mini_pos: Some((120, 480)),
            ..Default::default()
        };
        cfg.hidden_modules.insert("mods".into());
        cfg.collapsed_sections.insert("light".into());
        cfg.collapsed_sections.insert("stats".into());
        cfg.favorite_items.insert(0x8A3EA0);
        cfg.favorite_bosses.insert(101);

        let parsed = AppConfig::parse(&cfg.serialize());
        assert_eq!(parsed.saved_slots, cfg.saved_slots);
        assert_eq!(parsed.hidden_modules, cfg.hidden_modules);
        assert_eq!(parsed.collapsed_sections, cfg.collapsed_sections);
        assert_eq!(parsed.favorite_items, cfg.favorite_items);
        assert_eq!(parsed.favorite_bosses, cfg.favorite_bosses);
        assert!(parsed.auto_mini_in_world);
        assert_eq!(parsed.mini_opacity, 70);
        assert_eq!(parsed.theme_mode, "light");
        assert_eq!(parsed.mini_toggles, vec![1, 2, 16, 33]);
        assert!(parsed.mini_show_speed);
        assert!(!parsed.mini_show_damage);
        assert!(parsed.mini_show_slots);
        assert_eq!(parsed.launch_mode, "steam");
        assert_eq!(parsed.launch_custom_path, "D:\\Tools\\mod.exe");
        assert_eq!(parsed.mini_pos, Some((120, 480)));
    }

    #[test]
    fn empty_mini_lists_and_legacy_defaults_are_preserved() {
        let empty = AppConfig::parse("mini_toggles\t\nmini_bars\t\ntheme_mode\tunknown\n");
        assert!(empty.mini_toggles.is_empty());
        assert!(!empty.mini_show_speed);
        assert!(!empty.mini_show_damage);
        assert!(!empty.mini_show_slots);
        assert_eq!(empty.theme_mode, "dark");

        let legacy = AppConfig::parse("hotkeys\talt\n");
        assert_eq!(legacy.mini_toggles, FeatureRegistry::default_mini_ids());
        assert!(legacy.mini_show_speed && legacy.mini_show_damage && legacy.mini_show_slots);
        assert_eq!(legacy.mini_opacity, 90);
        assert_eq!(legacy.theme_mode, "dark");

        let deduped = AppConfig::parse("mini_toggles\t1,2,1,bad,33\n");
        assert_eq!(deduped.mini_toggles, vec![1, 2, 33]);
    }

    #[test]
    fn saves_module_is_never_hidden() {
        let mut cfg = AppConfig::parse("hidden\tmods,saves,compendium\n");
        assert!(!cfg.hidden_modules.contains("saves"));
        assert!(cfg.hidden_modules.contains("mods"));
        assert!(cfg.hidden_modules.contains("compendium"));

        cfg.hidden_modules.insert("saves".into());
        let saved = cfg.serialize();
        assert!(!saved.contains("saves"));
        assert!(saved.contains("compendium"));

        let parsed = AppConfig::parse(&format!(
            "{saved}\nvault_dir\tD:\\Backups\\ER\ntrainer_guard_backup\t0\nmini_quick_save\t0\nclose_behavior\ttray\nsave_inspector_w\t999\n"
        ));
        assert_eq!(parsed.vault_dir, r"D:\Backups\ER");
        assert!(!parsed.serialize().contains("trainer_guard_backup"));
        assert!(!parsed.mini_show_quick_save);
        assert_eq!(parsed.close_behavior, "tray");
        assert_eq!(parsed.save_inspector_w, 520.0);
        assert!(parsed.hotkeys.enabled);
        assert_eq!(
            AppConfig::parse("close_behavior\tbogus\n").close_behavior,
            "ask"
        );
        assert_eq!(
            AppConfig::parse("save_inspector_w\t12\n").save_inspector_w,
            260.0
        );
    }

    #[test]
    fn env_vault_dir_override_takes_precedence_over_configured_path() {
        let fallback = PathBuf::from(r"C:\Default\SaveVault");
        let env_dir = PathBuf::from(r"D:\Sandbox\Vault");
        assert_eq!(
            resolve_vault_dir_with(Some(env_dir.clone()), r"E:\Custom\Vault", fallback.clone()),
            env_dir
        );
        assert_eq!(
            resolve_vault_dir_with(None, r"E:\Custom\Vault", fallback.clone()),
            PathBuf::from(r"E:\Custom\Vault")
        );
        assert_eq!(
            resolve_vault_dir_with(None, "   ", fallback.clone()),
            fallback
        );
    }

    #[test]
    fn parse_pos_rejects_non_finite_and_zero() {
        assert_eq!(parse_pos("NaN,1.0,2.0,10"), None);
        assert_eq!(parse_pos("inf,1.0,2.0,10"), None);
        assert_eq!(parse_pos("0.0,0.0,0.0,10"), None);
        assert_eq!(parse_pos("1.0,2.0,3.0,10"), Some(([1.0, 2.0, 3.0], 10)));
    }

    #[test]
    fn hud_config_roundtrips_and_clamps() {
        let mut cfg = AppConfig::default();
        assert!(cfg.hud.enabled);
        assert_eq!(cfg.hud.pos_rel, Some((0.7391, 0.0028)));
        assert_eq!(cfg.hud.render_scale(), 1.15);
        assert_eq!(AppConfig::parse("hud_scale\t115").hud.scale, 100);
        assert_eq!(cfg.hud.opacity, 100);
        assert_eq!(cfg.hud.scale, 100);
        assert!(cfg.hud.show_hp && cfg.hud.show_fp && cfg.hud.show_stamina && cfg.hud.show_stagger);
        assert!(cfg.hud.show_stagger_timer && cfg.hud.show_dmg_grid && cfg.hud.use_dynamic_mults);
        assert!(!cfg.hud.hide_blight_madness && !cfg.hud.hide_bar_text);
        assert_eq!(cfg.hud.layout, HudLayout::default());
        assert_eq!(
            cfg.hud.layout.summary_text(cfg.hud.scale, cfg.hud.opacity),
            "scale=100%, opacity=100%, bar_w=252, bar_h=23, bar_gap=-0.5, section_gap=0, bar_font_sz=11, timer_font_sz=11, text_opacity=90, dmg_icon_sz=30, dmg_gap=0.5, col_gap=2, dmg_font_sz=7.5, dmg_inset_r=1, dmg_inset_b=3, status_icon_sz=26, effect_bar_h=26, effect_icon_sz=35, effect_icon_gap=0.5"
        );

        cfg.hud = HudConfig {
            enabled: true,
            pos_rel: Some((0.725, 0.125)),
            opacity: 75,
            scale: 115,
            show_hp: true,
            show_fp: false,
            show_stamina: false,
            show_stagger: true,
            show_stagger_timer: true,
            show_dmg_grid: true,
            use_dynamic_mults: false,
            show_best_effects: true,
            show_immune_effects: false,
            show_effect_bars: true,
            hide_blight_madness: true,
            hide_bar_text: true,
            layout: HudLayout {
                bar_w: 300.0,
                bar_h: 31.0,
                bar_gap: -1.5,
                text_opacity: 75.0,
                effect_icon_gap: 4.5,
                ..Default::default()
            },
        };
        let parsed = AppConfig::parse(&cfg.serialize());
        assert_eq!(parsed.hud, cfg.hud);

        let clamped = AppConfig::parse(
            "hud_enabled\t1\nhud_pos\t1.5,-0.2\nhud_opacity\t10\nhud_scale\t300\nhud_poll_hz\t99\nhud_flags\t\nhud_layout\tbar_w=9999,bar_gap=-99,text_opacity=5,bad_key=42,dmg_icon_sz=abc\n",
        );
        assert!(clamped.hud.enabled);
        assert_eq!(clamped.hud.pos_rel, Some((0.98, 0.0)));
        assert_eq!(clamped.hud.opacity, 40);
        assert_eq!(clamped.hud.scale, 140);
        assert!(!clamped.hud.show_hp && !clamped.hud.show_dmg_grid);
        assert_eq!(clamped.hud.layout.bar_w, 480.0);
        assert_eq!(clamped.hud.layout.bar_gap, -4.0);
        assert_eq!(clamped.hud.layout.text_opacity, 30.0);
        assert_eq!(
            clamped.hud.layout.dmg_icon_sz,
            HudLayout::default().dmg_icon_sz
        );
    }
}
