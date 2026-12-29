use std::collections::HashMap;

const ITEMS_TSV: &str = include_str!("../data/items.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemCategory {
    Upgrade,
    AshOfWar,
    Weapon,
    Talisman,
    Armor,
    Consumable,
    Spell,
    SpiritAsh,
    CrystalTear,
    Material,
    KeyBook,
}

impl ItemCategory {
    pub const ALL: [ItemCategory; 11] = [
        ItemCategory::Upgrade,
        ItemCategory::AshOfWar,
        ItemCategory::Weapon,
        ItemCategory::Talisman,
        ItemCategory::Armor,
        ItemCategory::Consumable,
        ItemCategory::Spell,
        ItemCategory::SpiritAsh,
        ItemCategory::CrystalTear,
        ItemCategory::Material,
        ItemCategory::KeyBook,
    ];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            ItemCategory::Upgrade => "强化素材",
            ItemCategory::AshOfWar => "战灰",
            ItemCategory::Weapon => "武器",
            ItemCategory::Talisman => "护符",
            ItemCategory::Armor => "防具",
            ItemCategory::Consumable => "消耗与箭矢",
            ItemCategory::Spell => "魔法与祷告",
            ItemCategory::SpiritAsh => "骨灰",
            ItemCategory::CrystalTear => "灵药露滴",
            ItemCategory::Material => "制作素材",
            ItemCategory::KeyBook => "贵重与笔记",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponType {
    // 剑刃 (10)
    Dagger,
    StraightSword,
    Greatsword,
    ColossalSword,
    ThrustingSword,
    HeavyThrustingSword,
    CurvedSword,
    CurvedGreatsword,
    Katana,
    Twinblade,
    // 钝器斧矛 (13)
    Hammer,
    GreatHammer,
    Flail,
    Axe,
    Greataxe,
    Spear,
    GreatSpear,
    Halberd,
    Reaper,
    Whip,
    Fist,
    Claw,
    ColossalWeapon,
    // 远程与法器 (7)
    LightBow,
    Bow,
    Greatbow,
    Crossbow,
    Ballista,
    GlintstoneStaff,
    SacredSeal,
    // 盾牌与火把 (4)
    SmallShield,
    MediumShield,
    Greatshield,
    Torch,
    // 幽影之地新增 (8)
    LightGreatsword,
    GreatKatana,
    BackhandBlade,
    HandToHand,
    BeastClaw,
    PerfumeBottle,
    ThrowingBlade,
    ThrustingShield,
}

impl WeaponType {
    pub const GROUPS: &'static [(&'static str, &'static [WeaponType])] = &[
        (
            "剑刃",
            &[
                Self::Dagger,
                Self::StraightSword,
                Self::Greatsword,
                Self::ColossalSword,
                Self::ThrustingSword,
                Self::HeavyThrustingSword,
                Self::CurvedSword,
                Self::CurvedGreatsword,
                Self::Katana,
                Self::Twinblade,
            ],
        ),
        (
            "钝器斧矛",
            &[
                Self::Hammer,
                Self::GreatHammer,
                Self::Flail,
                Self::Axe,
                Self::Greataxe,
                Self::Spear,
                Self::GreatSpear,
                Self::Halberd,
                Self::Reaper,
                Self::Whip,
                Self::Fist,
                Self::Claw,
                Self::ColossalWeapon,
            ],
        ),
        (
            "远程与法器",
            &[
                Self::LightBow,
                Self::Bow,
                Self::Greatbow,
                Self::Crossbow,
                Self::Ballista,
                Self::GlintstoneStaff,
                Self::SacredSeal,
            ],
        ),
        (
            "盾牌与火把",
            &[
                Self::SmallShield,
                Self::MediumShield,
                Self::Greatshield,
                Self::Torch,
            ],
        ),
        (
            "幽影之地新增",
            &[
                Self::LightGreatsword,
                Self::GreatKatana,
                Self::BackhandBlade,
                Self::HandToHand,
                Self::BeastClaw,
                Self::PerfumeBottle,
                Self::ThrowingBlade,
                Self::ThrustingShield,
            ],
        ),
    ];

    pub fn from_item_id(id: u32) -> Option<Self> {
        Some(match id / 1_000_000 {
            1 => Self::Dagger,
            2 => Self::StraightSword,
            3 => Self::Greatsword,
            4 => Self::ColossalSword,
            5 => Self::ThrustingSword,
            6 => Self::HeavyThrustingSword,
            7 => Self::CurvedSword,
            8 => Self::CurvedGreatsword,
            9 => Self::Katana,
            10 => Self::Twinblade,
            11 => Self::Hammer,
            12 => Self::GreatHammer,
            13 => Self::Flail,
            14 => Self::Axe,
            15 => Self::Greataxe,
            16 => Self::Spear,
            17 => Self::GreatSpear,
            18 => Self::Halberd,
            19 => Self::Reaper,
            20 => Self::Whip,
            21 => Self::Fist,
            22 => Self::Claw,
            23 => Self::ColossalWeapon,
            24 => Self::Torch,
            30 => Self::SmallShield,
            31 => Self::MediumShield,
            32 => Self::Greatshield,
            33 => Self::GlintstoneStaff,
            34 => Self::SacredSeal,
            40 => Self::LightBow,
            41 => Self::Bow,
            42 => Self::Greatbow,
            43 => Self::Crossbow,
            44 => Self::Ballista,
            60 => Self::HandToHand,
            61 => Self::PerfumeBottle,
            62 => Self::ThrustingShield,
            63 => Self::ThrowingBlade,
            64 => Self::BackhandBlade,
            66 => Self::GreatKatana,
            67 => Self::LightGreatsword,
            68 => Self::BeastClaw,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dagger => "短剑",
            Self::StraightSword => "直剑",
            Self::Greatsword => "大剑",
            Self::ColossalSword => "特大剑",
            Self::ThrustingSword => "刺剑",
            Self::HeavyThrustingSword => "重刺剑",
            Self::CurvedSword => "曲剑",
            Self::CurvedGreatsword => "大曲剑",
            Self::Katana => "刀",
            Self::Twinblade => "双头剑",
            Self::Hammer => "槌",
            Self::GreatHammer => "大槌",
            Self::Flail => "连枷",
            Self::Axe => "斧",
            Self::Greataxe => "大斧",
            Self::Spear => "矛",
            Self::GreatSpear => "大矛",
            Self::Halberd => "戟",
            Self::Reaper => "镰刀",
            Self::Whip => "软鞭",
            Self::Fist => "拳头",
            Self::Claw => "钩爪",
            Self::ColossalWeapon => "特大武器",
            Self::Torch => "火把",
            Self::SmallShield => "小盾",
            Self::MediumShield => "中盾",
            Self::Greatshield => "大盾",
            Self::GlintstoneStaff => "手杖",
            Self::SacredSeal => "圣印记",
            Self::LightBow => "小弓",
            Self::Bow => "长弓",
            Self::Greatbow => "大弓",
            Self::Crossbow => "弩",
            Self::Ballista => "弩炮",
            Self::HandToHand => "格斗术",
            Self::PerfumeBottle => "调香瓶",
            Self::ThrustingShield => "突刺盾",
            Self::ThrowingBlade => "投掷剑",
            Self::BackhandBlade => "反手剑",
            Self::GreatKatana => "大刀",
            Self::LightGreatsword => "轻大剑",
            Self::BeastClaw => "兽爪",
        }
    }

    pub fn aliases(self) -> &'static str {
        match self {
            Self::Dagger => "匕首 dagger",
            Self::Katana => "太刀 katana",
            Self::Hammer => "锤 hammer",
            Self::GreatHammer => "大锤 great hammer",
            Self::GlintstoneStaff => "法杖 辉石杖 staff",
            Self::Bow => "弓 bow",
            Self::LightGreatsword => "light greatsword dlc",
            Self::GreatKatana => "great katana dlc",
            Self::BackhandBlade => "backhand blade dlc",
            Self::HandToHand => "hand to hand dlc",
            Self::BeastClaw => "beast claw dlc",
            Self::PerfumeBottle => "perfume bottle dlc",
            Self::ThrowingBlade => "throwing blade dlc",
            Self::ThrustingShield => "thrusting shield dlc",
            _ => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemSpec {
    pub id: u32,
    pub name: String,
    pub category: ItemCategory,
    pub keywords: String,
    pub max_stack: u32,
    pub max_upgrade: u8,
}

impl ItemSpec {
    pub fn weapon_type(&self) -> Option<WeaponType> {
        if self.category == ItemCategory::Weapon {
            WeaponType::from_item_id(self.id)
        } else {
            None
        }
    }
}

const ILLEGAL_ITEM_IDS: &[u32] = &[
    0x101DD050, // Deathbed Smalls (cut)
    0x101DD051,
    0x101DC880, // Brave's cut armor set
    0x101DC881,
    0x101DC882,
    0x101DC883,
];

pub fn validate_item_gib(item_id: u32, count: u32, upgrade: u8) -> Result<(), &'static str> {
    if item_id == 0 {
        return Err("无效的物品 ID");
    }
    if ILLEGAL_ITEM_IDS.contains(&item_id) {
        return Err("已拦截废案/异常物品");
    }
    let category = item_id >> 28;
    if !matches!(category, 0 | 1 | 2 | 4 | 8) {
        return Err("不支持的物品类别");
    }
    if !(1..=999).contains(&count) {
        return Err("物品数量必须在 1~999 之间");
    }
    if upgrade > 25 {
        return Err("强化等级不能超过 +25");
    }
    Ok(())
}

pub struct ItemCatalog {
    items: Vec<ItemSpec>,
}

impl Default for ItemCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemCatalog {
    pub fn new() -> Self {
        let mut items = Vec::with_capacity(2700);
        for line in ITEMS_TSV.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 6 {
                continue;
            }
            let (Ok(id), Ok(cat_idx), Ok(max_stack), Ok(max_upgrade)) = (
                u32::from_str_radix(cols[0], 16),
                cols[2].parse::<usize>(),
                cols[4].parse::<u32>(),
                cols[5].parse::<u8>(),
            ) else {
                continue;
            };
            let Some(category) = ItemCategory::from_index(cat_idx) else {
                continue;
            };
            items.push(ItemSpec {
                id,
                name: cols[1].to_string(),
                category,
                keywords: cols[3].to_string(),
                max_stack,
                max_upgrade,
            });
        }
        Self { items }
    }

    pub fn all(&self) -> &[ItemSpec] {
        &self.items
    }

    pub fn apply_localized_names(&mut self, names: &HashMap<u32, String>) {
        for item in &mut self.items {
            if let Some(zh) = names.get(&item.id)
                && !zh.is_empty()
                && item.name != *zh
            {
                let old = std::mem::replace(&mut item.name, zh.clone());
                if !item.keywords.contains(&old) {
                    if !item.keywords.is_empty() {
                        item.keywords.push(' ');
                    }
                    item.keywords.push_str(&old);
                }
            }
        }
    }

    pub fn filter(&self, category: Option<ItemCategory>, query: &str) -> Vec<&ItemSpec> {
        let q = query.trim().to_lowercase();
        self.items
            .iter()
            .filter(|i| category.is_none_or(|c| i.category == c))
            .filter(|i| {
                if q.is_empty() {
                    return true;
                }
                if i.name.to_lowercase().contains(&q)
                    || i.category.label().to_lowercase().contains(&q)
                    || i.keywords.to_lowercase().contains(&q)
                {
                    return true;
                }
                if let Some(wt) = i.weapon_type() {
                    return wt.label().contains(&q) || wt.aliases().contains(&q);
                }
                false
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_item_ids_and_bounds() {
        assert!(validate_item_gib(0, 1, 0).is_err());
        assert!(validate_item_gib(0x101DD050, 1, 0).is_err());
        assert!(validate_item_gib(0x30000001, 1, 0).is_err());
        assert!(validate_item_gib(0x40000B67, 0, 0).is_err());
        assert!(validate_item_gib(9_000_000, 1, 26).is_err());

        assert!(validate_item_gib(0x401E9010, 99, 0).is_ok());
        assert!(validate_item_gib(9_000_000, 1, 25).is_ok());
    }

    #[test]
    fn loads_full_catalog_and_filters() {
        let cat = ItemCatalog::new();
        assert!(
            cat.all().len() >= 2400,
            "expected >= 2400 items, got {}",
            cat.all().len()
        );
        assert!(cat.filter(Some(ItemCategory::AshOfWar), "").len() >= 100);
        assert!(cat.filter(Some(ItemCategory::Weapon), "").len() >= 450);
        assert!(cat.filter(Some(ItemCategory::Armor), "").len() >= 700);
        assert_eq!(cat.filter(None, "锻造石").len(), 23);

        let moonveil = cat.filter(Some(ItemCategory::Weapon), "yueyin");
        assert_eq!(moonveil.len(), 1);
        assert_eq!(moonveil[0].id, 9_060_000);
        let moonveil_en = cat.filter(Some(ItemCategory::Weapon), "moonveil");
        assert_eq!(moonveil_en.len(), 1);
    }

    #[test]
    fn classifies_every_weapon_in_catalog() {
        let cat = ItemCatalog::new();
        let mut count = 0usize;
        for item in cat.all().iter().filter(|i| i.category == ItemCategory::Weapon) {
            count += 1;
            assert!(
                item.weapon_type().is_some(),
                "unclassified weapon: {} (0x{:X}, prefix {})",
                item.name,
                item.id,
                item.id / 1_000_000
            );
        }
        assert!(count >= 450);
        assert_eq!(WeaponType::GROUPS.iter().map(|g| g.1.len()).sum::<usize>(), 42);
        assert!(
            cat.filter(Some(ItemCategory::Weapon), "匕首")
                .iter()
                .any(|w| w.weapon_type() == Some(WeaponType::Dagger))
        );
        assert!(
            cat.filter(Some(ItemCategory::Weapon), "太刀")
                .iter()
                .any(|w| w.id == 9_060_000)
        );
        assert!(
            cat.filter(Some(ItemCategory::Weapon), "调香瓶")
                .iter()
                .any(|w| w.weapon_type() == Some(WeaponType::PerfumeBottle))
        );
        assert!(
            cat.filter(Some(ItemCategory::Weapon), "轻大剑")
                .iter()
                .any(|w| w.weapon_type() == Some(WeaponType::LightGreatsword))
        );
    }

    #[test]
    fn every_item_has_chinese_name() {
        let cat = ItemCatalog::new();
        let non_zh: Vec<String> = cat
            .all()
            .iter()
            .filter(|i| !i.name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)))
            .map(|i| format!("0x{:X}: {}", i.id, i.name))
            .collect();
        assert!(
            non_zh.is_empty(),
            "found {} non-Chinese items: {:?}",
            non_zh.len(),
            non_zh.iter().take(10).collect::<Vec<_>>()
        );
    }
}
