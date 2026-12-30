use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use er_trainer_core::FeatureRegistry;

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("ER-Toolkit"))
}

fn legacy_config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("ER-Modifier"))
}

fn read_config_file(name: &str) -> Option<String> {
    let primary = config_dir().map(|d| d.join(name))?;
    if primary.is_file() {
        return fs::read_to_string(primary).ok();
    }
    // One-time read fallback from the pre-rename config directory.
    let legacy = legacy_config_dir().map(|d| d.join(name))?;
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
    pub hotkey_mode: String,
    pub launch_mode: String,
    pub launch_custom_path: String,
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
            hotkey_mode: "alt".to_string(),
            launch_mode: "me3".to_string(),
            launch_custom_path: String::new(),
        }
    }
}

impl AppConfig {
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
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            match k {
                "hidden" => {
                    for name in v.split(',').filter(|s| !s.is_empty()) {
                        cfg.hidden_modules.insert(name.to_string());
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
                "hotkeys" => cfg.hotkey_mode = v.to_lowercase(),
                "launch_mode" => cfg.launch_mode = v.to_lowercase(),
                "launch_custom" => cfg.launch_custom_path = v.to_string(),
                _ => {}
            }
        }
        if !has_opacity && legacy_alpha {
            cfg.mini_opacity = 80;
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        let mut lines = Vec::new();
        if !self.hidden_modules.is_empty() {
            let mut hidden: Vec<&str> = self.hidden_modules.iter().map(String::as_str).collect();
            hidden.sort_unstable();
            lines.push(format!("hidden\t{}", hidden.join(",")));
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
        lines.push(format!("mini_opacity\t{}", self.mini_opacity.clamp(40, 100)));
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
        lines.push(format!("hotkeys\t{}", self.hotkey_mode));
        lines.push(format!("launch_mode\t{}", self.launch_mode));
        if !self.launch_custom_path.is_empty() {
            lines.push(format!("launch_custom\t{}", self.launch_custom_path));
        }
        lines.join("\n")
    }

    pub fn save(&self) {
        let Some(dir) = config_dir() else {
            return;
        };
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("config.tsv"), self.serialize());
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
        assert_eq!(cfg.hotkey_mode, "fn");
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
            hotkey_mode: "alt".into(),
            launch_mode: "steam".into(),
            launch_custom_path: "D:\\Tools\\mod.exe".into(),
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
    fn parse_pos_rejects_non_finite_and_zero() {
        assert_eq!(parse_pos("NaN,1.0,2.0,10"), None);
        assert_eq!(parse_pos("inf,1.0,2.0,10"), None);
        assert_eq!(parse_pos("0.0,0.0,0.0,10"), None);
        assert_eq!(parse_pos("1.0,2.0,3.0,10"), Some(([1.0, 2.0, 3.0], 10)));
    }
}
