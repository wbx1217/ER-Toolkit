use er_protocol::{FeatureId, ids};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeatureCategory {
    CombatCore,
    DamageMult,
    CombatAssist,
    AutoPickup,
    Stats,
    LightAndBuff,
    World,
    Travel,
}

impl FeatureCategory {
    pub const ALL: [FeatureCategory; 8] = [
        Self::CombatCore,
        Self::DamageMult,
        Self::CombatAssist,
        Self::AutoPickup,
        Self::Stats,
        Self::LightAndBuff,
        Self::World,
        Self::Travel,
    ];

    pub fn card_key(self) -> &'static str {
        match self {
            Self::CombatCore => "core",
            Self::DamageMult => "damage",
            Self::CombatAssist => "assist",
            Self::AutoPickup => "pickup",
            Self::Stats => "stats",
            Self::LightAndBuff => "light",
            Self::World => "world",
            Self::Travel => "travel",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlKind {
    Toggle,
    Slider {
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
    },
    Counter,
}

#[derive(Debug, Clone)]
pub struct FeatureSpec {
    pub id: FeatureId,
    pub category: FeatureCategory,
    pub title: &'static str,
    pub keywords: &'static str,
    pub control: ControlKind,
    pub persistent: bool,
    pub hotkey_slot: Option<usize>,
    pub mini_label: Option<&'static str>,
}

/// Patch 1.12.2+ Scadutree Blessing table: (damage boost %, effective damage negation %).
const SCADUTREE_BONUS: [(f32, f32); 21] = [
    (0.0, 0.0),
    (10.0, 9.1),
    (20.0, 16.7),
    (25.0, 20.0),
    (30.0, 23.1),
    (35.0, 26.0),
    (42.0, 29.9),
    (50.0, 33.4),
    (55.0, 35.5),
    (60.0, 37.5),
    (65.0, 39.4),
    (75.0, 42.9),
    (85.0, 46.0),
    (87.0, 46.7),
    (90.0, 47.4),
    (92.0, 48.1),
    (95.0, 48.8),
    (97.0, 49.4),
    (100.0, 50.0),
    (102.0, 50.7),
    (105.0, 51.3),
];

/// Patch 1.12.2+ Revered Spirit Ash Blessing table: (damage boost %, effective damage negation %).
const SPIRIT_ASH_BONUS: [(f32, f32); 11] = [
    (0.0, 0.0),
    (7.5, 6.9),
    (15.0, 12.5),
    (22.5, 17.4),
    (30.0, 21.5),
    (37.5, 25.0),
    (45.0, 28.2),
    (52.5, 30.9),
    (60.0, 33.4),
    (67.5, 35.6),
    (75.0, 37.5),
];

fn fmt_pct(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}%", v)
    } else {
        format!("{v:.1}%")
    }
}

pub fn scadutree_bonus(level: u8) -> (f32, f32) {
    SCADUTREE_BONUS[level.min(20) as usize]
}

pub fn scadutree_tooltip(level: u8) -> (String, String) {
    let lvl = level.min(20);
    let (atk, neg) = scadutree_bonus(lvl);
    let cap = match lvl {
        12 => "（软上限）",
        20 => "（满级）",
        _ => "",
    };
    let line1 = format!(
        "Lv.{lvl} 幽影之地：攻击 +{} · 减伤 +{neg:.1}%{cap}",
        fmt_pct(atk)
    );
    let (max_atk, max_neg) = scadutree_bonus(20);
    let line2 = if lvl < 20 {
        let (next_atk, next_neg) = scadutree_bonus(lvl + 1);
        format!(
            "下级 Lv.{}：+{} / +{next_neg:.1}% · 满级 Lv.20：+{} / +{max_neg:.1}%",
            lvl + 1,
            fmt_pct(next_atk),
            fmt_pct(max_atk)
        )
    } else {
        format!("已达满级 Lv.20：+{} / +{max_neg:.1}%", fmt_pct(max_atk))
    };
    (line1, line2)
}

pub fn spirit_ash_bonus(level: u8) -> (f32, f32) {
    SPIRIT_ASH_BONUS[level.min(10) as usize]
}

pub fn spirit_ash_tooltip(level: u8) -> (String, String) {
    let lvl = level.min(10);
    let (atk, neg) = spirit_ash_bonus(lvl);
    let cap = if lvl == 10 { "（满级）" } else { "" };
    let line1 = format!(
        "Lv.{lvl} 骨灰/灵马：攻击 +{} · 减伤 +{neg:.1}%{cap}",
        fmt_pct(atk)
    );
    let (max_atk, max_neg) = spirit_ash_bonus(10);
    let line2 = if lvl < 10 {
        let (next_atk, next_neg) = spirit_ash_bonus(lvl + 1);
        format!(
            "下级 Lv.{}：+{} / +{next_neg:.1}% · 满级 Lv.10：+{} / +{max_neg:.1}%",
            lvl + 1,
            fmt_pct(next_atk),
            fmt_pct(max_atk)
        )
    } else {
        format!("已达满级 Lv.10：+{} / +{max_neg:.1}%", fmt_pct(max_atk))
    };
    (line1, line2)
}

pub struct FeatureRegistry {
    features: Vec<FeatureSpec>,
}

impl Default for FeatureRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureRegistry {
    pub const DEFAULT_MINI_IDS: [u16; 12] = [1, 2, 3, 4, 7, 10, 9, 24, 25, 16, 33, 15];

    pub fn default_mini_ids() -> Vec<u16> {
        Self::DEFAULT_MINI_IDS.to_vec()
    }

    pub fn new() -> Self {
        let features = vec![
            // Core Combat (10 toggles mapped to Alt+1~0 / F1~F10 / Num1~Num0)
            FeatureSpec {
                id: ids::GOD_MODE,
                category: FeatureCategory::CombatCore,
                title: "无敌模式",
                keywords: "wudi god nohit 透明 免疫受击 不受攻击 无视攻击 不死",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(0),
                mini_label: Some("无敌模式"),
            },
            FeatureSpec {
                id: ids::INF_HP,
                category: FeatureCategory::CombatCore,
                title: "无限生命",
                keywords: "wuxian hp shengming 血量 回血",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(1),
                mini_label: Some("无限生命"),
            },
            FeatureSpec {
                id: ids::INF_FP,
                category: FeatureCategory::CombatCore,
                title: "无限专注",
                keywords: "wuxian fp zhuanzhu 蓝量 魔法",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(2),
                mini_label: Some("无限专注"),
            },
            FeatureSpec {
                id: ids::INF_STAMINA,
                category: FeatureCategory::CombatCore,
                title: "无限精力",
                keywords: "wuxian sp jingli naili 耐力 体力",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(3),
                mini_label: Some("无限精力"),
            },
            FeatureSpec {
                id: ids::INF_GOODS,
                category: FeatureCategory::CombatCore,
                title: "无限消耗品",
                keywords: "wuxian wupin xiaohao 道具 圣杯瓶 喝药",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(4),
                mini_label: Some("无限消耗"),
            },
            FeatureSpec {
                id: ids::INF_ARROWS,
                category: FeatureCategory::CombatCore,
                title: "无限箭矢",
                keywords: "wuxian jianshi gongjian 弩箭",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(5),
                mini_label: Some("无限箭矢"),
            },
            FeatureSpec {
                id: ids::HORSE_NO_DEAD,
                category: FeatureCategory::CombatCore,
                title: "灵马无敌",
                keywords: "lingma ma horse 托雷特 无限血",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(6),
                mini_label: Some("灵马无敌"),
            },
            FeatureSpec {
                id: ids::NO_FALL_DAMAGE,
                category: FeatureCategory::CombatCore,
                title: "免疫坠落伤害",
                keywords: "摔伤 摔死 坠落 掉落 跳崖 防摔 灵马 zhuiluo fall damage",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("免疫坠落"),
            },
            FeatureSpec {
                id: ids::IMMUNE_STATUS,
                category: FeatureCategory::CombatCore,
                title: "免疫异常状态",
                keywords: "mianyi yichang 中毒 猩红腐败 出血 冻伤 催眠 发狂 咒死",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(7),
                mini_label: Some("免疫异常"),
            },
            FeatureSpec {
                id: ids::STEALTH_MODE,
                category: FeatureCategory::CombatCore,
                title: "潜行模式",
                keywords: "qianxing yinshen stealth hide 潜行 隐身 敌人 发现",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(8),
                mini_label: Some("潜行模式"),
            },
            FeatureSpec {
                id: ids::ONE_HIT_KILL,
                category: FeatureCategory::CombatCore,
                title: "一击必杀",
                keywords: "yiji bisha miaosha 秒杀 超级伤害",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: Some(9),
                mini_label: Some("一击必杀"),
            },
            // Combat Assist
            FeatureSpec {
                id: ids::DISABLE_ENEMY_AI,
                category: FeatureCategory::CombatAssist,
                title: "禁用敌人 AI",
                keywords: "diren ai dongjie tingzhi 站桩 发呆 冻结 停止攻击",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("禁敌 AI"),
            },
            FeatureSpec {
                id: ids::PARRY_ASSIST,
                category: FeatureCategory::CombatAssist,
                title: "弹反判定框",
                keywords: "tanfan pandingkuang parry hitbox 弹反 盾反 判定框 线框 格挡 辅助",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("弹反判框"),
            },
            FeatureSpec {
                id: ids::FULL_FRAME_PARRY,
                category: FeatureCategory::CombatAssist,
                title: "全帧弹反",
                keywords: "quanzhen tanfan dunfan parry easy 弹反 盾反 全帧 卡反 宽松 格挡",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("全帧弹反"),
            },
            FeatureSpec {
                id: ids::TARGET_HUD,
                category: FeatureCategory::CombatAssist,
                title: "敌情面板",
                keywords: "diqing hud souls vision 敌人 抗性 韧性 失衡 血条 弱点 异常 悬浮",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("敌情面板"),
            },
            // Damage Multipliers
            FeatureSpec {
                id: ids::OUTGOING_DAMAGE_MULT,
                category: FeatureCategory::DamageMult,
                title: "伤害倍率",
                keywords: "shanghai beilv gongji damage 增伤 倍率 输出",
                control: ControlKind::Slider {
                    min: 1.0,
                    max: 10.0,
                    step: 1.0,
                    unit: "x",
                },
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::INCOMING_DAMAGE_MULT,
                category: FeatureCategory::DamageMult,
                title: "受伤倍率",
                keywords: "shoushang beilv jianshang defense 减伤 承伤",
                control: ControlKind::Slider {
                    min: 0.0,
                    max: 1.0,
                    step: 0.1,
                    unit: "x",
                },
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            // Auto Pickup (standalone card with header master switch)
            FeatureSpec {
                id: ids::AUTO_PICKUP,
                category: FeatureCategory::AutoPickup,
                title: "自动拾取",
                keywords: "zidong shiqu pickup loot 捡 材料 掉落 卢恩",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("自动拾取"),
            },
            FeatureSpec {
                id: ids::AUTO_PICKUP_RANGE,
                category: FeatureCategory::AutoPickup,
                title: "拾取范围",
                keywords: "shiqu fanwei range juli 距离 半径 自动拾取",
                control: ControlKind::Slider {
                    min: 1.0,
                    max: 8.0,
                    step: 0.5,
                    unit: "x",
                },
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::AUTO_PICKUP_SKIP_MINE_STONES,
                category: FeatureCategory::AutoPickup,
                title: "跳过矿洞锻造石",
                keywords: "tiaoguo kuangdong duanzaoshi kuanggong 矿工 坑道 结晶 失色 锻造石",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("跳锻造石"),
            },
            FeatureSpec {
                id: ids::AUTO_PICKUP_MASK,
                category: FeatureCategory::AutoPickup,
                title: "拾取类型",
                keywords: "shiqu leixing sucai zhanlipin guangdian diaoluo luen 素材 战利品 敌人掉落 场景光点 掉落卢恩 自动拾取",
                control: ControlKind::Counter,
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            // Stats & DLC blessings (right column top)
            FeatureSpec {
                id: ids::RUNES,
                category: FeatureCategory::Stats,
                title: "编辑卢恩",
                keywords: "luen runes 魂 钱",
                control: ControlKind::Counter,
                persistent: true,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::NO_RUNE_LOSS,
                category: FeatureCategory::Stats,
                title: "死亡不掉卢恩",
                keywords: "siwang budiao luen rune 保护",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("不掉卢恩"),
            },
            FeatureSpec {
                id: ids::INFINITE_GREAT_RUNE,
                category: FeatureCategory::LightAndBuff,
                title: "大卢恩常驻",
                keywords: "daluen rune arc great 大卢恩 弯弧 常驻 激活",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("大卢恩"),
            },
            FeatureSpec {
                id: ids::SCADUTREE_BLESSING,
                category: FeatureCategory::Stats,
                title: "幽影树庇佑",
                keywords: "youyingshu dlc biyou 庇佑 scadu",
                control: ControlKind::Counter,
                persistent: true,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::SPIRIT_ASH_BLESSING,
                category: FeatureCategory::Stats,
                title: "灵灰庇佑",
                keywords: "linghui dlc biyou 骨灰 灵马",
                control: ControlKind::Counter,
                persistent: true,
                hotkey_slot: None,
                mini_label: None,
            },
            // Light & Buffs
            FeatureSpec {
                id: ids::LIGHT_MODE,
                category: FeatureCategory::LightAndBuff,
                title: "随身照明",
                keywords: "xingguang tideng zhaomingshi light 星光 提灯 照明石 照明",
                control: ControlKind::Counter,
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::SENTRY_TORCH_REVEAL,
                category: FeatureCategory::LightAndBuff,
                title: "哨兵火把显隐",
                keywords: "shaobing huoba xianyin yinshen heidao 哨兵火把 隐身 黑刀",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("哨兵显隐"),
            },
            FeatureSpec {
                id: ids::BUFF_DURATION_MULT,
                category: FeatureCategory::LightAndBuff,
                title: "附魔时长",
                keywords: "fumo buff shichang yongjiu 永久 武器附魔 油脂",
                control: ControlKind::Slider {
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    unit: "x",
                },
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            // World & movement
            FeatureSpec {
                id: ids::PLAYER_SPEED,
                category: FeatureCategory::World,
                title: "角色速度",
                keywords: "juese wanjia yisu sudu jiasu 玩家加速 自身加速 动作速度 移动速度 跑图 加速 变速",
                control: ControlKind::Slider {
                    min: 0.5,
                    max: 3.0,
                    step: 0.5,
                    unit: "x",
                },
                persistent: false,
                hotkey_slot: None,
                mini_label: None,
            },
            FeatureSpec {
                id: ids::FREEZE_TIME,
                category: FeatureCategory::World,
                title: "锁定时间",
                keywords: "shijian time dongjie 白天 夜晚",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("锁定时间"),
            },
            // Map & travel
            FeatureSpec {
                id: ids::SHOW_ALL_MAPS,
                category: FeatureCategory::Travel,
                title: "临时解锁全地图",
                keywords: "ditu map quanbu 地图 迷雾 临时",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("临时地图"),
            },
            FeatureSpec {
                id: ids::SHOW_ALL_GRACES,
                category: FeatureCategory::Travel,
                title: "临时解锁全赐福",
                keywords: "cifu grace chuansong 赐福 篝火 临时",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("临时赐福"),
            },
            FeatureSpec {
                id: ids::FORCE_FAST_TRAVEL,
                category: FeatureCategory::Travel,
                title: "随时快速传送",
                keywords: "suishi kuaisu chuansong zhandou 战斗中 地牢 禁传",
                control: ControlKind::Toggle,
                persistent: false,
                hotkey_slot: None,
                mini_label: Some("随时传送"),
            },
        ];
        Self { features }
    }

    pub fn all(&self) -> &[FeatureSpec] {
        &self.features
    }

    pub fn get(&self, id: FeatureId) -> Option<&FeatureSpec> {
        self.features.iter().find(|f| f.id == id)
    }

    pub fn by_category(&self, category: FeatureCategory) -> Vec<&FeatureSpec> {
        self.features
            .iter()
            .filter(|f| f.category == category)
            .collect()
    }

    pub fn hotkey_toggles(&self) -> Vec<(usize, &FeatureSpec)> {
        let mut out: Vec<(usize, &FeatureSpec)> = self
            .features
            .iter()
            .filter_map(|f| f.hotkey_slot.map(|slot| (slot, f)))
            .collect();
        out.sort_by_key(|(slot, _)| *slot);
        out
    }

    pub fn all_mini_candidates(&self) -> Vec<&FeatureSpec> {
        self.features
            .iter()
            .filter(|f| matches!(f.control, ControlKind::Toggle))
            .collect()
    }

    pub fn resolve_mini_toggles(&self, ids: &[u16]) -> Vec<&FeatureSpec> {
        let mut out = Vec::with_capacity(ids.len());
        let mut seen = Vec::with_capacity(ids.len());
        for &raw in ids {
            if seen.contains(&raw) {
                continue;
            }
            if let Some(spec) = self.features.iter().find(|f| {
                f.id.0 == raw && matches!(f.control, ControlKind::Toggle)
            }) {
                seen.push(raw);
                out.push(spec);
            }
        }
        out
    }

    pub fn card_matches(
        &self,
        category: FeatureCategory,
        query: &str,
        extra_keywords: &str,
    ) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        if extra_keywords.to_lowercase().contains(&q) {
            return true;
        }
        self.features.iter().any(|f| {
            f.category == category
                && (f.title.to_lowercase().contains(&q) || f.keywords.to_lowercase().contains(&q))
        })
    }

    pub fn search(&self, query: &str) -> Vec<&FeatureSpec> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.features.iter().collect();
        }
        self.features
            .iter()
            .filter(|f| {
                f.title.to_lowercase().contains(&q) || f.keywords.to_lowercase().contains(&q)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_and_mini_toggles_are_ordered_and_complete() {
        let reg = FeatureRegistry::new();
        let hks = reg.hotkey_toggles();
        assert_eq!(hks.len(), 10);
        for (idx, (slot, _)) in hks.iter().enumerate() {
            assert_eq!(*slot, idx);
        }
        assert_eq!(hks[0].1.id, ids::GOD_MODE);
        assert_eq!(hks[8].1.id, ids::STEALTH_MODE);
        assert_eq!(hks[9].1.id, ids::ONE_HIT_KILL);

        let candidates = reg.all_mini_candidates();
        assert_eq!(candidates.len(), 24);
        assert!(candidates.iter().all(|s| s.mini_label.is_some()));

        let minis = reg.resolve_mini_toggles(&FeatureRegistry::default_mini_ids());
        assert_eq!(minis.len(), 12);
        assert_eq!(minis[0].id, ids::GOD_MODE);
        assert_eq!(minis[11].id, ids::FULL_FRAME_PARRY);

        let resolved = reg.resolve_mini_toggles(&[1, 9999, 1, 40, 33]);
        assert_eq!(resolved.len(), 2);
        assert_eq!(resolved[0].id, ids::GOD_MODE);
        assert_eq!(resolved[1].id, ids::INFINITE_GREAT_RUNE);
    }

    #[test]
    fn card_matches_uses_registry_categories_and_keywords() {
        let reg = FeatureRegistry::new();
        assert!(reg.card_matches(FeatureCategory::CombatCore, "god", ""));
        assert!(reg.card_matches(FeatureCategory::CombatCore, "潜行", ""));
        assert!(reg.card_matches(FeatureCategory::DamageMult, "伤害", ""));
        assert!(reg.card_matches(FeatureCategory::CombatAssist, "弹反", ""));
        assert!(reg.card_matches(FeatureCategory::CombatAssist, "敌情", ""));
        assert!(reg.card_matches(FeatureCategory::AutoPickup, "矿洞锻造石", ""));
        assert!(reg.card_matches(FeatureCategory::LightAndBuff, "light", ""));
        assert!(reg.card_matches(FeatureCategory::LightAndBuff, "大卢恩", ""));
        assert!(reg.card_matches(FeatureCategory::Stats, "scadu", ""));
        assert!(reg.card_matches(FeatureCategory::World, "time", ""));
        assert!(reg.card_matches(FeatureCategory::Travel, "战斗中", ""));
        assert!(!reg.card_matches(FeatureCategory::CombatCore, "nonexistent_xyz", ""));
    }

    #[test]
    fn blessing_lookup_and_tooltips_match_patch_1122() {
        assert_eq!(scadutree_bonus(0), (0.0, 0.0));
        assert_eq!(scadutree_bonus(12), (85.0, 46.0));
        assert_eq!(scadutree_bonus(20), (105.0, 51.3));
        assert_eq!(scadutree_bonus(99), (105.0, 51.3));

        let (l1, l2) = scadutree_tooltip(12);
        assert!(l1.contains("软上限") && l1.contains("+85%") && l1.contains("+46.0%"));
        assert!(l2.contains("Lv.13") && l2.contains("Lv.20"));

        let (m1, m2) = scadutree_tooltip(20);
        assert!(m1.contains("满级"));
        assert!(m2.contains("已达满级"));

        assert_eq!(spirit_ash_bonus(0), (0.0, 0.0));
        assert_eq!(spirit_ash_bonus(10), (75.0, 37.5));
        assert_eq!(spirit_ash_bonus(25), (75.0, 37.5));
        let (a1, a2) = spirit_ash_tooltip(8);
        assert!(a1.contains("+60%") && a1.contains("+33.4%"));
        assert!(a2.contains("Lv.9") && a2.contains("Lv.10"));
    }
}
