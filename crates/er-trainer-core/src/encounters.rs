//! Same immutable input in the desktop and the independent hook workspace.
//! Column 6 is a policy followed by map-local battle suffixes, never arbitrary writes.
//! Event references and exclusions: docs/boss-revival-audit.md.
use er_protocol::BlockWarpTarget;

// These flags must already have their post-battle values. Never repair them.
// See docs/boss-conditional-rematches.md for the individual event branches.
#[derive(Debug, Clone, Copy)]
pub struct RematchGuard {
    pub required: &'static [(u32, bool)],
    pub hint: &'static str,
}

impl RematchGuard {
    fn for_boss(boss: u32) -> Option<Self> {
        Some(match boss {
            13000800 => Self {
                required: &[
                    (9116, true),
                    (61116, true),
                    (118, true),
                    (300, true),
                    (301, true),
                    (71300, true),
                    (13000801, true),
                    (510160, true),
                ],
                hint: "需完成灰城转换并领取黑剑奖励",
            },
            1041520800 => Self {
                required: &[(1037510800, false), (1041520820, true), (530300, true)],
                hint: "仅支持在第二处战场击杀并领取奖励后重战",
            },
            11000850 => Self {
                required: &[
                    (300, false),
                    (9105, true),
                    (61105, true),
                    (11000851, true),
                    (60520, true),
                ],
                hint: "需在王城化灰前击杀灵体并领取奖励",
            },
            1051360800 => Self {
                required: &[(9413, true), (9183, true), (61183, true), (510830, true)],
                hint: "需结束拉塔恩祭典并领取双人战奖励",
            },
            11050850 => Self {
                required: &[
                    (300, true),
                    (9106, true),
                    (61106, true),
                    (11050851, true),
                    (11050854, true),
                    (510060, true),
                ],
                hint: "需在灰城完成百智爵士的雾门战斗并领取奖励",
            },
            _ => return None,
        })
    }

    pub fn allows(self, mut read: impl FnMut(u32) -> Option<bool>) -> bool {
        self.required
            .iter()
            .all(|&(id, expected)| read(id) == Some(expected))
    }
}

// Opt-in practice can change quests. Only these exact encounters may use
// non-local flags. Source comparisons and entry instructions: docs/boss-practice.md.
fn practice(boss: u32) -> Option<(&'static str, &'static [u32], &'static [u32])> {
    Some(match boss {
        1252380800 => (
            "重开碎星祭典，可能改变杰廉支线。请从传送门入场",
            &[
                9412, 9413, 1252382100, 1252382102, 1252382106, 1252382108, 1252382109, 1252382112,
                1252382113, 1252382114, 1252382116, 1252382117, 1252382118, 1252382119, 1252382121,
                1252382123, 1252382124, 1252382125, 1252382129, 1252382135, 1252382136, 1252382138,
                1252382140, 1252382141, 1252382143, 1252382144, 1252382145, 1252382147, 1252382148,
                1252382151, 1252382152, 1252382153, 1252382154, 1252382155, 1252382157, 1252382159,
                1252382162, 1252382166, 1252382168, 1252382173, 1252382175, 1252382178, 1252382179,
                1252382180, 1252382181, 1252382182, 1252382183, 1252382184, 1252382185, 1252382186,
                1252382187, 1252382190, 1252382191, 1252382192, 1252382193, 1252382194, 1252382195,
                1252382196, 1252382197, 1252382699, 1252382815, 1252382890, 1252382895,
            ],
            &[9410, 9411, 1051369360],
        ),
        11000800 => (
            "仅限原王城。胜利会改变复活点，可能补记玛尔基特击杀",
            &[11002802, 11002805, 11002806],
            &[],
        ),
        19000800 => (
            "会重置结局入口，可能影响结局选择和复活点",
            &[
                19000804, 19001100, 19002500, 19002801, 19002802, 19002803, 19002805, 19002806,
                19002812,
            ],
            &[],
        ),
        31000800 => (
            "会重置帕奇的生死与支线阶段，可能影响商店",
            &[
                3680, 3681, 3683, 3684, 3686, 3687, 3688, 3689, 3690, 3691, 3692, 3693, 3694, 3695,
                3696, 3697, 31000811, 31002700, 31002701, 31002704, 31002707, 31002709, 31002713,
                31002714, 31002805, 31002806, 31002840, 31002841, 31002876, 31008820, 31008821,
                31009810,
            ],
            &[3682, 3685, 31008521],
        ),
        12030800 => (
            "可能推进菲雅支线，影响通往王城的传送门",
            &[12030801, 12032803, 12032805, 12032806, 12032810, 12032811],
            &[],
        ),
        12030850 => (
            "抵达后自动入梦，无需与菲雅交谈。未入梦可再次重战",
            &[
                12030852, 12032852, 12032856, 12032858, 12032859, 12032860, 12032861, 12032870,
            ],
            &[],
        ),
        13000830 => (
            "暂时关闭龙王赐福，场内复活点改至大桥侧边。抵达后躺下",
            &[71301, 13002832, 13002834, 13002835, 13002836],
            &[],
        ),
        2051450800 => (
            "会重置教堂入侵，可能改变尤弥尔与约兰支线",
            &[
                2051452300, 2051452301, 2051452302, 2051452303, 2051452304, 2051452305, 2051452306,
                2051452307, 2051452308, 2051452309, 2051452312, 2051452313, 2051452314, 2051452315,
                2051452316, 2051452424, 2051452706, 2051452709, 2051452805, 2051452806, 2051452811,
                2051452813, 2051452820,
            ],
            &[],
        ),
        2049440800 => (
            "会重新触发决斗，可能影响丹恩与蕾达支线",
            &[2049440801, 2049442805, 2049442810],
            &[2049442702],
        ),
        25000800 => (
            "可能影响尤弥尔支线，请在遗迹敲钟入场",
            &[
                25002801, 25002802, 25002803, 25002805, 25002806, 25002820, 25002821, 25002822,
                25002823, 25002824, 25002825, 25002826, 25002827, 25002828, 25002829, 25002830,
                25002831, 25002832, 25002833, 25002834,
            ],
            &[],
        ),
        7625 => (
            "会重开混战，可能影响同伴结局。请调查红色召唤符",
            &[4929, 20012149],
            &[20019257],
        ),
        _ => return None,
    })
}

pub const FORTISSAX: u32 = 12030850;
pub const DREAM_HISTORY: [u32; 3] = [12030800, 9111, 61111];

// A failed dream warp leaves the local defeat bit off, even after a reload.
// Only permit a retry with evidence of the previous victory and Champions clear.
pub fn can_retry_dream(boss: u32, mut read: impl FnMut(u32) -> Option<bool>) -> bool {
    boss == FORTISSAX && DREAM_HISTORY.iter().all(|&id| read(id) == Some(true))
}

pub const DATA: &str = include_str!("../data/bosses.tsv");

#[derive(Debug, Clone)]
pub struct Encounter {
    pub boss: u32,
    pub night: bool,
    pub dlc: bool,
    pub guard: Option<RematchGuard>,
    pub practice_hint: Option<&'static str>,
    pub target: BlockWarpTarget,
    pub writes: Vec<(u32, bool)>,
}

impl Encounter {
    pub fn lookup(boss: u32) -> Option<Self> {
        let line = DATA
            .lines()
            .find(|l| l.split('\t').nth(4).and_then(|id| id.parse::<u32>().ok()) == Some(boss))?;
        Self::parse(&line.split('\t').collect::<Vec<_>>())
    }

    pub fn parse(cols: &[&str]) -> Option<Self> {
        if cols.len() != 11 {
            return None;
        }
        let boss: u32 = cols[4].parse().ok()?;
        let mut fields = cols[5].split('|');
        let policy = fields.next()?;
        let guard = RematchGuard::for_boss(boss);
        if guard.is_some() != (policy == "guarded") {
            return None;
        }
        let special = practice(boss);
        if special.is_some() != (policy == "practice")
            || !matches!(policy, "battle" | "guarded" | "night" | "practice")
        {
            return None;
        }
        let target = BlockWarpTarget {
            block_id: cols[6].parse().ok()?,
            pos: [
                cols[7].parse().ok()?,
                cols[8].parse().ok()?,
                cols[9].parse().ok()?,
            ],
            angle: cols[10].parse().ok()?,
        };
        if target.block_id == 0
            || !target.pos.iter().all(|v| v.is_finite())
            || !target.angle.is_finite()
        {
            return None;
        }
        let mut writes = Vec::new();
        for field in fields {
            let suffix: u32 = field.parse().ok()?;
            if special.is_some()
                || !matches!(
                    (boss, suffix),
                    (_, 2800..=2899)
                        | (14000800, 804 | 2707 | 2720 | 2722 | 3800..=3999)
                        | (15000800, 2700..=2701)
                        | (2054390800, 2700..=2707)
                        | (28000800, 2700..=2709 | 3811)
                        | (21010800, 3820)
                )
            {
                return None;
            }
            let flag = boss.checked_sub(boss % 10000)?.checked_add(suffix)?;
            if writes.iter().any(|&(id, _)| id == flag) {
                return None;
            }
            // Lamenter needs one valid clone choice, not eight cleared bits.
            writes.push((flag, flag == 41022820));
        }
        if let Some((_, clear, set)) = special {
            writes.extend(clear.iter().map(|&id| (id, false)));
            writes.extend(set.iter().map(|&id| (id, true)));
        } else {
            if boss < 10_000_000 || !(matches!(boss % 10000, 800..=899) || boss == 12030390) {
                return None;
            }
        }
        writes.push((boss, false));
        Some(Self {
            boss,
            dlc: cols[2] == "6",
            night: policy == "night",
            guard,
            practice_hint: special.map(|(hint, _, _)| hint),
            target,
            writes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audited_catalog_never_resets_another_defeat_record() {
        let plans: Vec<_> = DATA
            .lines()
            .map(|l| {
                Encounter::parse(&l.split('\t').collect::<Vec<_>>())
                    .unwrap_or_else(|| panic!("{l}"))
            })
            .collect();
        assert_eq!(plans.len(), 208);
        let mut owned = std::collections::HashSet::new();
        assert_eq!(
            plans.iter().filter(|p| p.practice_hint.is_none()).count(),
            197
        );
        for p in &plans {
            assert_eq!(plans.iter().filter(|q| q.boss == p.boss).count(), 1);
            assert_eq!(p.writes.last(), Some(&(p.boss, false)));
            let mut seen = std::collections::HashSet::new();
            for &(id, _) in &p.writes {
                assert!(seen.insert(id));
                assert!(!plans.iter().any(|q| q.boss != p.boss && q.boss == id));
            }
            if p.practice_hint.is_some() {
                continue;
            }
            for &(id, value) in &p.writes {
                assert!(owned.insert(id), "shared battle flag {id}");
                assert_eq!(id / 10000, p.boss / 10000);
                assert!(!plans.iter().any(|q| q.boss != p.boss && q.boss == id));
                assert_eq!(value, id == 41022820);
            }
        }
        assert_eq!(owned.len(), 793);
        let mut guarded = 0;
        for p in &plans {
            if let Some(g) = p.guard {
                guarded += 1;
                assert!(!g.required.is_empty());
                assert!(g.required.iter().all(|(id, _)| !owned.contains(id)));
                let line = DATA
                    .lines()
                    .find(|l| l.split('\t').nth(4) == Some(&p.boss.to_string()[..]))
                    .unwrap();
                let bypass = line.replace("guarded", "battle");
                assert!(Encounter::parse(&bypass.split('\t').collect::<Vec<_>>()).is_none());
            }
        }
        assert_eq!(guarded, 5);
        for (id, count) in [
            (1252380800, 67),
            (11000800, 4),
            (19000800, 10),
            (31000800, 36),
            (12030800, 7),
            (12030850, 9),
            (13000830, 6),
            (2051450800, 24),
            (2049440800, 5),
            (25000800, 21),
            (7625, 4),
        ] {
            let p = Encounter::lookup(id).unwrap();
            assert!(!p.practice_hint.unwrap().is_empty());
            assert_eq!(p.writes.len(), count);
            let mut cols: Vec<_> = DATA
                .lines()
                .find(|l| l.split('\t').nth(4).and_then(|v| v.parse::<u32>().ok()) == Some(id))
                .unwrap()
                .split('\t')
                .collect();
            for bad in ["battle", "practice|2805"] {
                cols[5] = bad;
                assert!(Encounter::parse(&cols).is_none());
            }
        }
        assert!(plans.iter().any(|p| p.writes.contains(&(41022820, true))));
        assert!(
            plans
                .iter()
                .all(|p| p.writes.iter().all(|&(id, _)| !matches!(
                    id,
                    300 | 301 | 330 | 20010196 | 9118 | 3109..=3111 | 9130
                )))
        );
    }
}
