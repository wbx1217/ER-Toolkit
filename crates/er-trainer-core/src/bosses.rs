use std::collections::HashSet;

use er_protocol::BlockWarpTarget;

const BOSSES_TSV: &str = include_str!("../data/bosses.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BossRegion {
    Limgrave,
    Liurnia,
    Caelid,
    AltusLeyndell,
    MountaintopsHaligtree,
    Underground,
    ShadowRealm,
}

impl BossRegion {
    pub const ALL: [BossRegion; 7] = [
        BossRegion::Limgrave,
        BossRegion::Liurnia,
        BossRegion::Caelid,
        BossRegion::AltusLeyndell,
        BossRegion::MountaintopsHaligtree,
        BossRegion::Underground,
        BossRegion::ShadowRealm,
    ];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            BossRegion::Limgrave => "宁姆格福",
            BossRegion::Liurnia => "利耶尼亚",
            BossRegion::Caelid => "盖利德",
            BossRegion::AltusLeyndell => "亚坛王城",
            BossRegion::MountaintopsHaligtree => "雪山圣树",
            BossRegion::Underground => "地下世界",
            BossRegion::ShadowRealm => "幽影之地",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossStatusFilter {
    All,
    Defeated,
    Alive,
}

pub fn is_night_hour(hour: u32) -> bool {
    !(5..20).contains(&(hour % 24))
}

#[derive(Debug, Clone)]
pub struct BossSpec {
    pub id: u32,
    pub name: String,
    pub region: BossRegion,
    pub night_only: bool,
    pub keywords: String,
    pub defeat_flag: u32,
    pub reset_flags: Vec<(u32, bool)>,
    pub fog_gate_warp: BlockWarpTarget,
}

pub struct BossCatalog {
    bosses: Vec<BossSpec>,
}

impl Default for BossCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl BossCatalog {
    pub fn new() -> Self {
        let mut bosses = Vec::with_capacity(220);
        for line in BOSSES_TSV.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 11 {
                continue;
            }
            let (Ok(id), Ok(region_idx), Ok(defeat_flag), Ok(block_id), Ok(x), Ok(y), Ok(z), Ok(angle)) = (
                cols[0].parse::<u32>(),
                cols[2].parse::<usize>(),
                cols[4].parse::<u32>(),
                cols[6].parse::<u32>(),
                cols[7].parse::<f32>(),
                cols[8].parse::<f32>(),
                cols[9].parse::<f32>(),
                cols[10].parse::<f32>(),
            ) else {
                continue;
            };
            let Some(region) = BossRegion::from_index(region_idx) else {
                continue;
            };
            let mut reset_flags = Vec::new();
            for pair in cols[5].split('|') {
                if let Some((fid_s, val_s)) = pair.split_once(':')
                    && let Ok(fid) = fid_s.parse::<u32>()
                {
                    reset_flags.push((fid, val_s == "1"));
                }
            }
            if reset_flags.is_empty() {
                reset_flags.push((defeat_flag, false));
            }
            let name = cols[1];
            let night_only = region != BossRegion::ShadowRealm
                && (name.contains("铃珠猎人")
                    || name.contains("黑夜骑兵")
                    || name.contains("死之鸟")
                    || name.contains("死亡仪式鸟"));
            bosses.push(BossSpec {
                id,
                name: name.to_string(),
                region,
                night_only,
                keywords: cols[3].to_string(),
                defeat_flag,
                reset_flags,
                fog_gate_warp: BlockWarpTarget {
                    block_id,
                    pos: [x, y, z],
                    angle,
                },
            });
        }
        Self { bosses }
    }

    pub fn all(&self) -> &[BossSpec] {
        &self.bosses
    }

    pub fn defeat_flags(&self) -> Vec<u32> {
        self.bosses.iter().map(|b| b.defeat_flag).collect()
    }

    pub fn filter(
        &self,
        region: Option<BossRegion>,
        status: BossStatusFilter,
        query: &str,
        defeated: &HashSet<u32>,
    ) -> Vec<&BossSpec> {
        let q = query.trim().to_lowercase();
        self.bosses
            .iter()
            .filter(|b| region.is_none_or(|r| b.region == r))
            .filter(|b| match status {
                BossStatusFilter::All => true,
                BossStatusFilter::Defeated => defeated.contains(&b.defeat_flag),
                BossStatusFilter::Alive => !defeated.contains(&b.defeat_flag),
            })
            .filter(|b| {
                if q.is_empty() {
                    return true;
                }
                b.name.to_lowercase().contains(&q)
                    || b.region.label().to_lowercase().contains(&q)
                    || b.keywords.to_lowercase().contains(&q)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_full_catalog_and_filters() {
        let cat = BossCatalog::new();
        assert!(
            cat.all().len() >= 200,
            "expected >= 200 bosses, got {}",
            cat.all().len()
        );

        let mut defeated = HashSet::new();
        defeated.insert(15000800); // Malenia
        defeated.insert(10000800); // Godrick

        assert_eq!(
            cat.filter(None, BossStatusFilter::Defeated, "", &defeated)
                .len(),
            2
        );
        assert_eq!(
            cat.filter(None, BossStatusFilter::Alive, "", &defeated)
                .len(),
            cat.all().len() - 2
        );
        let dlc = cat.filter(
            Some(BossRegion::ShadowRealm),
            BossStatusFilter::All,
            "",
            &defeated,
        );
        assert!(
            dlc.len() >= 40,
            "expected >= 40 DLC bosses, got {}",
            dlc.len()
        );

        let search_nv = cat.filter(None, BossStatusFilter::Defeated, "女武神", &defeated);
        assert_eq!(search_nv.len(), 1);
        assert_eq!(search_nv[0].defeat_flag, 15000800);
    }

    #[test]
    fn identifies_all_night_only_bosses() {
        let cat = BossCatalog::new();
        let night_count = cat.all().iter().filter(|b| b.night_only).count();
        assert_eq!(night_count, 21, "expected 21 base-game night-only bosses");
        assert!(!is_night_hour(19));
        assert!(is_night_hour(20));
        assert!(is_night_hour(0));
        assert!(is_night_hour(4));
        assert!(!is_night_hour(5));
        assert!(!is_night_hour(12));
    }
}
