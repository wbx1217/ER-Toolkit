//! Only reversible features may appear here. Never replay actions or character writes.
use er_protocol::{FeatureId, FeatureValue, TelemetrySnapshot, ids::*, parry_display, pickup_mask};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainerTab {
    Basic,
    Enhancements,
}

pub const PAGES: [TrainerTab; 2] = [TrainerTab::Basic, TrainerTab::Enhancements];
impl TrainerTab {
    pub fn features(self) -> &'static [FeatureId] {
        match self {
            Self::Basic => &[
                GOD_MODE,
                INF_HP,
                INF_FP,
                INF_STAMINA,
                INF_GOODS,
                INF_ARROWS,
                ONE_HIT_KILL,
                HORSE_NO_DEAD,
                IMMUNE_STATUS,
                NO_FALL_DAMAGE,
                STEALTH_MODE,
                OUTGOING_DAMAGE_MULT,
                INCOMING_DAMAGE_MULT,
                NO_RUNE_LOSS,
                PLAYER_SPEED,
                FREEZE_TIME,
            ],
            Self::Enhancements => &[
                DISABLE_ENEMY_AI,
                PARRY_ASSIST,
                FULL_FRAME_PARRY,
                TARGET_HUD,
                AUTO_PICKUP,
                INFINITE_GREAT_RUNE,
                LIGHT_MODE,
                SENTRY_TORCH_REVEAL,
                BUFF_DURATION_MULT,
                FORCE_FAST_TRAVEL,
                SHOW_ALL_MAPS,
                SHOW_ALL_GRACES,
            ],
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Basic => "战斗与角色",
            Self::Enhancements => "辅助与探索",
        }
    }
}
pub fn features() -> impl Iterator<Item = FeatureId> {
    PAGES
        .into_iter()
        .flat_map(|page| page.features().iter().copied())
}
pub fn configurable(id: FeatureId) -> bool {
    features().any(|f| f == id)
        || matches!(
            id,
            AUTO_PICKUP_RANGE | AUTO_PICKUP_MASK | AUTO_PICKUP_SKIP_MINE_STONES | PARRY_DISPLAY
        )
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrainerMemory {
    remember: BTreeSet<u16>,
    // Includes session-only selections until leaving the world. Filter before saving.
    enabled: BTreeSet<u16>,
    values: BTreeMap<u16, f32>,
}
impl Default for TrainerMemory {
    fn default() -> Self {
        Self {
            remember: [
                NO_RUNE_LOSS,
                TARGET_HUD,
                AUTO_PICKUP,
                INFINITE_GREAT_RUNE,
                LIGHT_MODE,
                SENTRY_TORCH_REVEAL,
                BUFF_DURATION_MULT,
                FORCE_FAST_TRAVEL,
            ]
            .map(|f| f.0)
            .into(),
            enabled: Default::default(),
            values: Default::default(),
        }
    }
}
impl TrainerMemory {
    pub fn remembers(&self, id: FeatureId) -> bool {
        self.remember.contains(&id.0)
    }
    pub fn enabled(&self, id: FeatureId) -> bool {
        self.enabled.contains(&id.0)
    }
    pub fn remember(&mut self, id: FeatureId, on: bool) {
        if on {
            self.remember.insert(id.0);
        } else {
            self.remember.remove(&id.0);
        }
    }
    pub fn defaults(&mut self) {
        self.remember = Self::default().remember;
    }
    pub fn leave_world(&mut self) {
        self.enabled.retain(|id| self.remember.contains(id));
    }
    pub fn clear(&mut self, page: Option<TrainerTab>) {
        self.enabled
            .retain(|id| page.is_some_and(|p| !p.features().contains(&FeatureId(*id))));
    }
    pub fn set(&mut self, id: FeatureId, val: f32) {
        if !val.is_finite() {
            return;
        }
        let active = match id {
            AUTO_PICKUP_RANGE | AUTO_PICKUP_MASK | AUTO_PICKUP_SKIP_MINE_STONES | PARRY_DISPLAY => {
                self.values.insert(id.0, val);
                return;
            }
            LIGHT_MODE | PLAYER_SPEED | OUTGOING_DAMAGE_MULT | INCOMING_DAMAGE_MULT
            | BUFF_DURATION_MULT => {
                let active = val != if id == LIGHT_MODE { 0.0 } else { 1.0 };
                if active {
                    self.values.insert(id.0, val);
                }
                active
            }
            _ if features().any(|f| f == id) => val != 0.0,
            _ => return,
        };
        if active {
            self.enabled.insert(id.0);
        } else {
            self.enabled.remove(&id.0);
        }
    }
    pub fn reject_enable(&mut self, id: FeatureId, attempted: &FeatureValue) {
        if self.enabled(id) && self.value(id, true) == *attempted {
            self.enabled.remove(&id.0);
        }
    }

    pub fn last(&self, id: FeatureId) -> Option<f32> {
        self.values.get(&id.0).copied()
    }
    pub fn value(&self, id: FeatureId, on: bool) -> FeatureValue {
        match id {
            LIGHT_MODE => FeatureValue::Int(if on {
                self.last(id).unwrap_or(1.) as i64
            } else {
                0
            }),
            PLAYER_SPEED | OUTGOING_DAMAGE_MULT | INCOMING_DAMAGE_MULT | BUFF_DURATION_MULT => {
                FeatureValue::Float(if on { self.last(id).unwrap_or(1.) } else { 1. })
            }
            _ => FeatureValue::Bool(on),
        }
    }
    pub fn project(&self, t: &mut TelemetrySnapshot, offline: bool) {
        t.auto_pickup_range = self.last(AUTO_PICKUP_RANGE).unwrap_or(2.);
        t.auto_pickup_mask = self
            .last(AUTO_PICKUP_MASK)
            .unwrap_or(pickup_mask::DEFAULT as f32) as u8;
        t.parry_display = self
            .last(PARRY_DISPLAY)
            .unwrap_or(parry_display::PRACTICE as f32) as u8;
        t.active_toggles
            .retain(|id| *id != AUTO_PICKUP_SKIP_MINE_STONES);
        if self.last(AUTO_PICKUP_SKIP_MINE_STONES) == Some(1.) {
            t.active_toggles.push(AUTO_PICKUP_SKIP_MINE_STONES);
        }
        if offline {
            for id in features() {
                if self.enabled(id) && id != TARGET_HUD {
                    self.apply(t, id, true);
                }
            }
        }
    }
    pub fn apply(&self, t: &mut TelemetrySnapshot, id: FeatureId, on: bool) {
        match (id, self.value(id, on)) {
            (LIGHT_MODE, FeatureValue::Int(v)) => t.light_mode = v as u8,
            (PLAYER_SPEED, FeatureValue::Float(v)) => t.player_speed = v,
            (OUTGOING_DAMAGE_MULT, FeatureValue::Float(v)) => t.damage_out_mult = v,
            (INCOMING_DAMAGE_MULT, FeatureValue::Float(v)) => t.damage_in_mult = v,
            (BUFF_DURATION_MULT, FeatureValue::Float(v)) => t.buff_duration_mult = v,
            _ => {
                t.active_toggles.retain(|x| *x != id);
                if on {
                    t.active_toggles.push(id);
                }
            }
        }
    }
    // Loading screens can leave hook-side toggles intact. Only send differences,
    // including explicit off selections made at the title screen.
    pub fn changes(&self, t: &TelemetrySnapshot) -> Vec<(FeatureId, bool)> {
        let mut target = t.clone();
        self.project(&mut target, false);
        features()
            .filter(|&id| id != TARGET_HUD)
            .filter_map(|id| {
                let on = self.enabled(id);
                let different = match (id, self.value(id, on)) {
                    (LIGHT_MODE, FeatureValue::Int(v)) => t.light_mode as i64 != v,
                    (OUTGOING_DAMAGE_MULT, FeatureValue::Float(v)) => t.damage_out_mult != v,
                    (INCOMING_DAMAGE_MULT, FeatureValue::Float(v)) => t.damage_in_mult != v,
                    (PLAYER_SPEED, FeatureValue::Float(v)) => t.player_speed != v,
                    (BUFF_DURATION_MULT, FeatureValue::Float(v)) => t.buff_duration_mult != v,
                    _ => active(t, id) != on,
                };
                let parameters_changed = on
                    && match id {
                        AUTO_PICKUP => {
                            target.auto_pickup_mask != t.auto_pickup_mask
                                || target.auto_pickup_range != t.auto_pickup_range
                                || active(&target, AUTO_PICKUP_SKIP_MINE_STONES)
                                    != active(t, AUTO_PICKUP_SKIP_MINE_STONES)
                        }
                        PARRY_ASSIST => target.parry_display != t.parry_display,
                        _ => false,
                    };
                (different || parameters_changed).then_some((id, on))
            })
            .collect()
    }
    pub fn parameters(&self) -> Vec<(FeatureId, FeatureValue)> {
        let mut t = TelemetrySnapshot::default();
        self.project(&mut t, false);
        vec![
            (AUTO_PICKUP_RANGE, FeatureValue::Float(t.auto_pickup_range)),
            (
                AUTO_PICKUP_MASK,
                FeatureValue::Int(t.auto_pickup_mask.into()),
            ),
            (
                AUTO_PICKUP_SKIP_MINE_STONES,
                FeatureValue::Bool(t.active_toggles.contains(&AUTO_PICKUP_SKIP_MINE_STONES)),
            ),
            (PARRY_DISPLAY, FeatureValue::Int(t.parry_display.into())),
        ]
    }
    pub fn encode(&self) -> String {
        features()
            .chain([
                AUTO_PICKUP_RANGE,
                AUTO_PICKUP_MASK,
                AUTO_PICKUP_SKIP_MINE_STONES,
                PARRY_DISPLAY,
            ])
            .map(|id| {
                format!(
                    "{}:{}:{}:{}",
                    id.0,
                    self.remembers(id) as u8,
                    (self.enabled(id) && self.remembers(id)) as u8,
                    self.last(id)
                        .map(|v| if id == PARRY_DISPLAY {
                            format!("v2/{v}")
                        } else {
                            v.to_string()
                        })
                        .unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    }
    pub fn decode(raw: &str) -> Self {
        let mut prefs = Self::default();
        for item in raw.split(',') {
            let fields: Vec<_> = item.split(':').collect();
            let [key, remember, on, value] = fields.as_slice() else {
                continue;
            };
            let Ok(n) = key.parse() else { continue };
            let id = FeatureId(n);
            if !configurable(id) {
                continue;
            }
            let is_feature = features().any(|f| f == id);
            if is_feature {
                prefs.remember(id, *remember == "1");
            }
            // Older profiles used one switch for both melee and interception.
            let v = if id == PARRY_DISPLAY && !value.starts_with("v2/") {
                let Ok(mut mask) = value.parse::<u8>() else {
                    continue;
                };
                if mask & parry_display::PLAYER != 0 {
                    mask |= parry_display::INTERCEPT;
                }
                f32::from(mask)
            } else {
                let raw = if id == PARRY_DISPLAY {
                    value.trim_start_matches("v2/")
                } else {
                    value
                };
                raw.parse::<f32>().unwrap_or(f32::NAN)
            };
            let valid = match id {
                PLAYER_SPEED => (0.5..=4.).contains(&v),
                OUTGOING_DAMAGE_MULT | INCOMING_DAMAGE_MULT => (0.0..=100.).contains(&v),
                BUFF_DURATION_MULT => v == 0. || (1.0..=10.).contains(&v),
                LIGHT_MODE => matches!(v, 1. | 2. | 3.),
                AUTO_PICKUP_RANGE => (1.0..=10.).contains(&v),
                AUTO_PICKUP_MASK => v == ((v as u8) & pickup_mask::ALL) as f32,
                AUTO_PICKUP_SKIP_MINE_STONES => matches!(v, 0. | 1.),
                PARRY_DISPLAY => v == ((v as u8) & parry_display::ANALYSIS) as f32,
                _ => false,
            };
            if valid {
                prefs.values.insert(n, v);
            }
            if is_feature
                && prefs.remembers(id)
                && *on == "1"
                && (matches!(prefs.value(id, true), FeatureValue::Bool(_)) || valid)
            {
                prefs.enabled.insert(n);
            }
        }
        prefs
    }
}

pub fn active(t: &TelemetrySnapshot, id: FeatureId) -> bool {
    match id {
        LIGHT_MODE => t.light_mode != 0,
        PLAYER_SPEED => t.player_speed != 1.,
        OUTGOING_DAMAGE_MULT => t.damage_out_mult != 1.,
        INCOMING_DAMAGE_MULT => t.damage_in_mult != 1.,
        BUFF_DURATION_MULT => t.buff_duration_mult != 1.,
        _ => t.active_toggles.contains(&id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    #[test]
    fn whitelist_has_one_page_per_reversible_control_and_no_writes() {
        let registry = er_trainer_core::FeatureRegistry::new();
        let mut seen = BTreeSet::new();
        for id in features() {
            assert!(seen.insert(id.0));
            assert!(!er_protocol::ids::is_persistent_feature(id));
            assert!(!registry.get(id).unwrap().persistent);
        }
        assert_eq!(seen.len(), 28);
        for id in [
            SCADUTREE_BLESSING,
            SPIRIT_ASH_BLESSING,
            RUNES,
            LEVEL,
            FeatureId(999),
        ] {
            assert!(!configurable(id));
            let m = TrainerMemory::decode(&format!("{}:1:1:1", id.0));
            assert!(!m.enabled(id));
            assert!(m.changes(&Default::default()).is_empty());
        }
    }
    #[test]
    fn old_parry_presets_keep_interception_until_disabled() {
        for (old, new) in [
            (3, parry_display::PRACTICE),
            (63, parry_display::ANALYSIS),
            (1, 1),
        ] {
            let mut prefs = TrainerMemory::decode(&format!("{}:0:0:{old}", PARRY_DISPLAY.0));
            assert_eq!(prefs.last(PARRY_DISPLAY), Some(new.into()));
            let melee = new & !parry_display::INTERCEPT;
            prefs.set(PARRY_DISPLAY, melee.into());
            assert_eq!(
                TrainerMemory::decode(&prefs.encode()).last(PARRY_DISPLAY),
                Some(melee.into())
            );
        }
    }

    #[test]
    fn defaults_only_change_future_replay_and_never_discard_parameters() {
        let mut cfg = AppConfig::default();
        cfg.memory.remember(GOD_MODE, true);
        cfg.memory.set(GOD_MODE, 1.);
        cfg.memory.set(OUTGOING_DAMAGE_MULT, 5.);
        cfg.memory.set(NO_RUNE_LOSS, 1.);
        cfg.memory.set(AUTO_PICKUP_RANGE, 8.);
        cfg.memory.set(AUTO_PICKUP_MASK, 0.);
        cfg.memory.set(BUFF_DURATION_MULT, 0.);
        cfg.memory
            .set(PARRY_DISPLAY, parry_display::ANALYSIS.into());
        assert!(AppConfig::parse(&cfg.serialize()).memory.enabled(GOD_MODE));
        cfg.memory.defaults();
        assert!(cfg.memory.enabled(GOD_MODE));
        let loaded = AppConfig::parse(&cfg.serialize()).memory;
        assert!(!loaded.enabled(GOD_MODE));
        assert!(!loaded.enabled(OUTGOING_DAMAGE_MULT));
        assert_eq!(loaded.last(OUTGOING_DAMAGE_MULT), Some(5.));
        assert!(loaded.enabled(NO_RUNE_LOSS));
        assert!(loaded.enabled(BUFF_DURATION_MULT));
        assert!(loaded.remembers(FORCE_FAST_TRAVEL));
        assert!(TrainerMemory::default().remembers(FORCE_FAST_TRAVEL));
        let mut t = TelemetrySnapshot::default();
        loaded.project(&mut t, true);
        assert_eq!(
            (t.auto_pickup_range, t.auto_pickup_mask, t.parry_display),
            (8., 0, parry_display::ANALYSIS)
        );
        assert_eq!(t.buff_duration_mult, 0.);
        assert_eq!(t.damage_out_mult, 1.);
    }
    #[test]
    fn page_clear_and_disconnect_preserve_other_page_and_last_choice() {
        let mut m = TrainerMemory::default();
        m.set(GOD_MODE, 1.);
        m.set(LIGHT_MODE, 2.);
        m.set(TARGET_HUD, 1.);
        m.set(AUTO_PICKUP, 1.);
        m.set(AUTO_PICKUP_SKIP_MINE_STONES, 1.);
        m.set(NO_RUNE_LOSS, 1.);
        m.leave_world();
        assert!(!m.enabled(GOD_MODE));
        assert!(m.enabled(NO_RUNE_LOSS));
        m.clear(Some(TrainerTab::Basic));
        assert!(!m.enabled(NO_RUNE_LOSS));
        assert!(m.enabled(TARGET_HUD));
        assert!(m.enabled(LIGHT_MODE));
        m.clear(None);
        assert!(features().all(|id| !m.enabled(id)));
        assert_eq!(m.last(LIGHT_MODE), Some(2.));
        assert_eq!(m.last(AUTO_PICKUP_SKIP_MINE_STONES), Some(1.));
        assert!(m.remembers(AUTO_PICKUP));
    }
    #[test]
    fn replay_skips_matching_values_and_only_reconciles_changed_features() {
        let mut m = TrainerMemory::default();
        m.set(AUTO_PICKUP, 1.);
        m.set(PLAYER_SPEED, 1.5);
        m.set(TARGET_HUD, 1.);
        let mut t = TelemetrySnapshot::default();
        m.project(&mut t, true);
        assert!(m.changes(&t).is_empty());
        m.set(AUTO_PICKUP_RANGE, 5.);
        m.set(PLAYER_SPEED, 1.);
        assert_eq!(
            m.changes(&t),
            vec![(PLAYER_SPEED, false), (AUTO_PICKUP, true)]
        );
        assert_eq!(m.last(PLAYER_SPEED), Some(1.5));
    }
    #[test]
    fn failed_enable_keeps_parameters_and_respects_newer_choices() {
        let mut m = TrainerMemory::default();
        m.set(LIGHT_MODE, 2.);
        m.reject_enable(LIGHT_MODE, &FeatureValue::Int(1));
        assert!(m.enabled(LIGHT_MODE));
        m.reject_enable(LIGHT_MODE, &FeatureValue::Int(2));
        assert!(!m.enabled(LIGHT_MODE));
        assert_eq!(m.last(LIGHT_MODE), Some(2.));
        assert!(m.remembers(LIGHT_MODE));
    }

    #[test]
    fn invalid_saved_numbers_cannot_enable_multipliers() {
        let m = TrainerMemory::decode(
            "12:1:1:NaN,13:1:1:inf,21:1:1:10000,26:0:0:-10,30:1:1:42,31:1:1:-1",
        );
        assert!(m.changes(&Default::default()).is_empty());
        assert_eq!(m.last(AUTO_PICKUP_RANGE), None);
    }
}
