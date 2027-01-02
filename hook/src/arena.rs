use eldenring::cs::{CSEventFlagMan, FieldInsHandle, PlayerIns, WorldChrMan};
use er_protocol::BlockWarpTarget;
use fromsoftware_shared::FromStatic;

use crate::ops::to_overworld_absolute;

const POST_DEFEAT_REWARD_TAIL_FRAMES: u16 = 480;
const ASSET_APPLY_TICKS: [u16; 5] = [1, 10, 30, 60, 120];
const ASSET_REAPPLY_INTERVAL_TICKS: u16 = 120;
const MAX_ARENA_ACTORS: usize = 4;
const RESPAWN_SETTLE_FRAMES: u8 = 15;
const OVERWORLD_BOSS_RADIUS_SQ: f32 = 600.0 * 600.0;

#[derive(Clone, Copy)]
struct ArenaRule {
    boss: u32,
    map: i32,
    #[cfg(test)]
    story: u32,
    actors: &'static [u32],
    assets: &'static [u32],
    reenable_on_defeat: bool,
}

// Keep global story/quest/reward/grace flags intact and hide post-fight
// actors/assets in-process until the boss is defeated again.
// m15 Event_15000702 enables Scarlet Aeonia (15001702) and Needle prompt (15001703) via 9120.
// m14 Event_14000702 selects seated Rennala via 9118/3468; Event_14000710 spawns Sellen (14000710) and GravenSchool (14000711) on col h009100 via 3468/3469.
// m16 Event_16003701 enables remains and arena Tanith via 3109..=3111 (never manor Tanith 16000700); Event_16003705 spawns CrucibleKnight1 (16000741) on col h016000.
// m10 Event_10003702 enables GatekeeperGostoc5 (10000706) in Godrick's arena (col h014000).
// m12_05 Event_12050700/12052500 enable Leda (12050750) and DLC warp prompt (12051500) via 9112.
// m21_01 Event_21010705 enables Hornsent (21010701) in Messmer's Dark Chamber via 4368.
// m60_52_38 Event_1252380700/1252380705 enable Blaidd1 (1052380726) and LivingPot1 Alexander (1052380706) in Wailing Dunes via 3613/3668.
const ARENAS: [ArenaRule; 7] = [
    ArenaRule {
        boss: 15000800,
        map: 0x0F000000,
        #[cfg(test)]
        story: 9120,
        actors: &[],
        assets: &[15001702, 15001703],
        reenable_on_defeat: false,
    },
    ArenaRule {
        boss: 14000800,
        map: 0x0E000000,
        #[cfg(test)]
        story: 9118,
        actors: &[14000700, 14000701, 14000710, 14000711],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 16000800,
        map: 0x10000000,
        #[cfg(test)]
        story: 9122,
        actors: &[16000760, 16000701, 16000741],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 10000800,
        map: 0x0A000000,
        #[cfg(test)]
        story: 9101,
        actors: &[10000706],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 12050800,
        map: 0x0C050000,
        #[cfg(test)]
        story: 9112,
        actors: &[12050750],
        assets: &[12051500],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 21010800,
        map: 0x15010000,
        #[cfg(test)]
        story: 9146,
        actors: &[21010701],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 1_252_380_800,
        map: 0x3C342600,
        #[cfg(test)]
        story: 9130,
        actors: &[1_052_380_726, 1_052_380_706],
        assets: &[],
        reenable_on_defeat: true,
    },
];

// (boss_flag, target_block_id, target_pos, story_flag) from EMEVD 91xx audit and bosses.tsv.
// Used for autonomous recovery when restarting the game under er_hook.dll without the desktop app.
const MAJOR_STORY_BOSSES: &[(u32, u32, [f32; 3], u32)] = &[
    (10000850, 167_772_160, [21.23, -7.15, -11.37], 9100), // 恶兆妖鬼 玛尔基特
    (10000800, 167_772_160, [-202.97, 81.87, 314.08], 9101), // 接肢 葛瑞克
    (10010800, 167_837_696, [-18.43, 21.44, -35.56], 9103), // 接肢贵族后裔
    (11000800, 184_549_376, [3.53, 64.98, -372.41], 9104), // 恶兆王 蒙葛特
    (11000850, 184_549_376, [-131.37, 29.86, -419.72], 9105), // “初始之王”葛孚雷（灵体）
    (11050850, 184_877_056, [-182.57, 29.87, -386.47], 9106), // “百智爵士”基甸·奥夫尼尔
    (11050800, 184_877_056, [4.10, 64.98, -372.18], 9107), // 初始之王 葛孚雷
    (12040800, 201_588_736, [-103.14, -106.09, -245.48], 9108), // “黑暗弃子”艾丝缇
    (12010800, 201_392_128, [-87.05, -224.35, 45.98], 9109), // 龙人士兵（腐败湖）
    (12020800, 201_457_664, [1313.76, -618.72, 1870.54], 9110), // 英雄石像鬼
    (12030850, 201_523_200, [-475.30, 149.39, -329.01], 9111), // “死龙”弗尔桑克斯
    (12050800, 201_654_272, [1614.64, -505.78, 1205.17], 9112), // 鲜血君王 蒙格
    (13000850, 218_103_808, [-0.33, -38.98, 388.31], 9114), // 神皮双人组
    (13000830, 218_103_808, [53.68, -186.71, 405.86], 9115), // “龙王”普拉顿桑克斯
    (13000800, 218_103_808, [132.56, -32.80, 394.95], 9116), // 黑剑 玛利喀斯
    (14000850, 234_881_024, [116.19, 110.49, -224.92], 9117), // 拉达冈的红狼
    (14000800, 234_881_024, [92.89, 154.06, -44.76], 9118), // 满月女王 蕾娜菈
    (15000850, 251_658_240, [141.56, 431.78, 213.93], 9119), // “圣树骑士”罗蕾塔
    (15000800, 251_658_240, [45.99, 54.64, 520.38], 9120), // 米凯拉的锋刃 玛莲妮亚
    (16000850, 268_435_456, [15.61, 6.54, -189.56], 9121), // 神皮贵族（火山）
    (16000800, 268_435_456, [97.29, -439.51, -34.83], 9122), // 亵渎君王 拉卡德
    (19000800, 318_767_104, [84.41, 79.07, -478.42], 9123), // 拉达冈 / 艾尔登之兽
    (35000800, 587_202_560, [38.09, -298.70, -101.40], 9125), // “恶兆之子”蒙格
    (39200800, 655_622_144, [-42.37, 351.53, -1345.61], 9126), // “熔岩土龙”马卡尔
    (18000800, 301_989_888, [12.97, -111.58, 87.40], 9128), // 腐烂树灵（漂流墓地）
    (16000860, 268_435_456, [232.15, -132.95, -230.29], 9129), // 掳人少女人偶（双人）
    (1_252_380_800, 1_009_984_768, [65.75, 0.75, -76.10], 9130), // 碎星 拉塔恩
    (1_252_520_800, 1_010_054_400, [17.79, 1809.41, -14.41], 9131), // 火焰巨人
    (12080800, 201_850_880, [1432.25, -1735.82, 1052.02], 9132), // 祖灵
    (12090800, 201_916_416, [1217.28, -1538.17, 1814.91], 9133), // 祖灵之王
    (12020850, 201_457_664, [961.53, -617.44, 1166.31], 9134), // 仿身泪滴
    (12030800, 201_523_200, [-475.30, 149.39, -329.01], 9135), // 菲雅的英雄
    (20000800, 335_544_320, [-57.96, 118.12, 286.23], 9140), // 神兽舞狮
    (20010800, 335_609_856, [-201.73, 298.91, -186.25], 9143), // 约定之王 拉塔恩
    (21000850, 352_321_536, [62.09, 157.06, 107.72], 9144), // 黄金河马
    (21010800, 352_387_072, [97.11, 351.76, 318.32], 9146), // 穿刺者 梅瑟莫
    (22000800, 369_098_752, [-53.10, 221.70, 140.04], 9148), // 融泥骑士
    (25000800, 1_026_764_288, [-103.69, 423.23, -109.00], 9155), // 指头之母梅蒂尔
    (28000800, 469_762_048, [-7.27, 16.12, -58.36], 9156), // 癫火之王米德拉
    (2_044_450_800, 1_026_305_536, [-46.26, 625.38, -77.72], 9160), // 花蕾圣女萝蜜娜
    (2_052_430_800, 671_219_712, [196.65, -507.98, 114.71], 9161), // 拷问老者约里
    (2_050_480_800, 352_321_536, [382.80, -239.50, 420.62], 9162), // 幽影树的化身
    (2_054_390_800, 1_026_959_104, [75.72, 955.06, 84.12], 9163), // 狂龙贝勒
    (2_049_480_800, 1_026_633_728, [47.49, 583.85, -48.13], 9164), // 老将盖乌斯
    (34130800, 571_277_312, [77.47, 37.08, -59.88], 9173), // 神皮使徒（盖利德神授塔）
    (34140850, 571_342_848, [458.95, 30.34, -228.61], 9174), // 恶兆孪生子（斧）
    (1_043_300_800, 1_009_458_688, [-12.57, 0.0, 37.03], 9180), // 狮子混种
    (1_035_500_800, 1_008_939_520, [7.97, 429.77, 83.86], 9181), // 禁卫骑士罗蕾塔
    (1_039_540_800, 1_009_202_688, [-28.42, 768.31, 55.91], 9182), // “铁棘”艾隆梅尔
    (1_051_360_800, 1_009_984_512, [80.99, 91.84, -15.60], 9183), // 熔炉骑士与混种战士
    (1_051_570_800, 1_009_989_888, [89.19, 1632.02, 175.78], 9184), // 老将尼奥
    (2_048_440_800, 1_026_567_168, [-58.12, 427.01, 14.26], 9190), // 双月骑士蕾菈娜
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct ActiveRematch {
    boss: u32,
    block_id: u32,
    target_pos: Option<[f32; 3]>,
    tail_frames: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlayerState {
    pub(crate) hp: i32,
    pub(crate) block_id: u32,
    pub(crate) pos: [f32; 3],
    pub(crate) handle: FieldInsHandle,
}

pub(crate) fn snapshot_player(p: &PlayerIns) -> PlayerState {
    let bp = p.block_position;
    PlayerState {
        hp: p.chr_ins.modules.data.hp,
        block_id: i32::from(p.current_block_id) as u32,
        pos: [bp.x, bp.y, bp.z],
        handle: p.chr_ins.field_ins_handle,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetAction {
    Disable { log: bool },
    Enable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RespawnStep {
    None,
    Warp(BlockWarpTarget),
    Disarm,
}

#[derive(Debug, Clone, Copy)]
struct RespawnAnchor {
    boss: u32,
    target: BlockWarpTarget,
    in_target_area: bool,
    was_dead: bool,
    saw_loading: bool,
    respawn_delay: u8,
}

impl RespawnAnchor {
    fn new(boss: u32, target: BlockWarpTarget) -> Self {
        Self {
            boss,
            target,
            in_target_area: false,
            was_dead: false,
            saw_loading: false,
            respawn_delay: 0,
        }
    }

    fn confirm_warp(&mut self) {
        self.was_dead = false;
        self.saw_loading = false;
        self.respawn_delay = 0;
        self.in_target_area = false;
    }

    fn retry_warp(&mut self) {
        self.respawn_delay = 0;
    }

    fn step(
        &mut self,
        boss_defeated: Option<bool>,
        player: Option<PlayerState>,
        can_warp: bool,
    ) -> RespawnStep {
        if boss_defeated == Some(true) {
            return RespawnStep::Disarm;
        }
        let Some(p) = player else {
            if self.was_dead {
                self.saw_loading = true;
            }
            return RespawnStep::None;
        };
        let at_boss = in_boss_zone(
            self.boss,
            p.block_id,
            p.pos,
            self.target.block_id,
            Some(self.target.pos),
        );
        if self.was_dead {
            if !self.saw_loading || p.hp <= 0 {
                return RespawnStep::None;
            }
            if self.respawn_delay < RESPAWN_SETTLE_FRAMES {
                self.respawn_delay = self.respawn_delay.saturating_add(1);
                return RespawnStep::None;
            }
            if !can_warp {
                return RespawnStep::None;
            }
            return RespawnStep::Warp(self.target);
        }
        if at_boss {
            self.in_target_area = true;
            if p.hp <= 0 {
                self.was_dead = true;
                self.saw_loading = false;
                self.respawn_delay = 0;
            }
        } else if self.in_target_area && p.hp > 0 {
            return RespawnStep::Disarm;
        }
        RespawnStep::None
    }
}

fn extra_boss_block(boss: u32) -> Option<u32> {
    match boss {
        25000800 => Some(0x19000000),      // Metyr: bell m61_51_46 -> arena m25_00_00_00
        2_050_480_800 => Some(0x3D323000), // Scadutree Avatar: m21_00_00_00 -> arena m61_50_48_00
        2_052_430_800 => Some(0x3D342B00), // Jori: m40_02_00_00 -> arena m61_52_43_00
        1_252_380_800 => Some(0x3C342600), // Starscourge Radahn: m60_51_37 -> Wailing Dunes m60_52_38
        _ => None,
    }
}

fn in_boss_zone(
    boss: u32,
    cur_block: u32,
    cur_pos: [f32; 3],
    target_block: u32,
    target_pos: Option<[f32; 3]>,
) -> bool {
    if extra_boss_block(boss) == Some(cur_block) {
        return true;
    }
    if !matches!(target_block >> 24, 60 | 61) {
        return cur_block == target_block;
    }
    if (cur_block >> 24) != (target_block >> 24) {
        return false;
    }
    let Some(goal_pos) = target_pos else {
        return true;
    };
    let here = to_overworld_absolute(cur_pos, cur_block);
    let goal = to_overworld_absolute(goal_pos, target_block);
    here.iter()
        .zip(goal)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f32>()
        <= OVERWORLD_BOSS_RADIUS_SQ
}

fn set_asset_enabled(entity_id: u32, enable: bool, log: bool) -> bool {
    let Some(addrs) = crate::aob::addresses() else {
        return false;
    };
    if addrs.set_asset_enable_1 == 0 || addrs.set_asset_enable_2 == 0 {
        return false;
    }
    let f1: extern "C" fn(*const u32, bool) = unsafe { std::mem::transmute(addrs.set_asset_enable_1) };
    let f2: extern "C" fn(*const u32, bool) = unsafe { std::mem::transmute(addrs.set_asset_enable_2) };
    f1(&entity_id, enable);
    f2(&entity_id, enable);
    if log {
        crate::log_line(&format!("rematch asset entity={entity_id} enable={enable}"));
    }
    true
}

#[derive(Default)]
struct Arena {
    active: bool,
    was_active: bool,
    in_map: bool,
    changed: [Option<FieldInsHandle>; MAX_ARENA_ACTORS],
    last_player_handle: Option<FieldInsHandle>,
    asset_apply_ticks: u16,
    reapply_ticks: u16,
}

impl Arena {
    fn update(
        &mut self,
        actors: &[u32],
        entity: u32,
        handle: FieldInsHandle,
        disabled: bool,
    ) -> bool {
        let Some(index) = actors.iter().position(|&id| id == entity) else {
            return disabled;
        };
        if index >= self.changed.len() {
            return disabled;
        }
        let owned = &mut self.changed[index];
        if self.active {
            if !disabled {
                *owned = Some(handle);
            }
            true
        } else {
            disabled && owned.take() != Some(handle)
        }
    }

    fn update_asset_tick(
        &mut self,
        in_map: bool,
        player_handle: Option<FieldInsHandle>,
        has_assets: bool,
        reenable_on_defeat: bool,
    ) -> Option<AssetAction> {
        let was_in_map = self.in_map;
        self.in_map = in_map;
        let just_deactivated = self.was_active && !self.active;
        if !in_map || player_handle.is_none() {
            self.asset_apply_ticks = 0;
            self.reapply_ticks = 0;
            self.last_player_handle = None;
            if just_deactivated {
                self.was_active = false;
            }
            return None;
        }
        if just_deactivated {
            self.was_active = false;
            self.asset_apply_ticks = 0;
            self.reapply_ticks = 0;
            self.last_player_handle = None;
            return (has_assets && reenable_on_defeat).then_some(AssetAction::Enable);
        }
        if !self.active {
            return None;
        }
        self.was_active = true;
        if !has_assets {
            return None;
        }
        if !was_in_map || self.last_player_handle != player_handle {
            self.asset_apply_ticks = 0;
            self.reapply_ticks = 0;
            self.last_player_handle = player_handle;
        }
        if self.asset_apply_ticks < ASSET_REAPPLY_INTERVAL_TICKS {
            self.asset_apply_ticks = self.asset_apply_ticks.saturating_add(1);
            return ASSET_APPLY_TICKS
                .contains(&self.asset_apply_ticks)
                .then_some(AssetAction::Disable {
                    log: self.asset_apply_ticks == 1,
                });
        }
        self.reapply_ticks = self.reapply_ticks.saturating_add(1);
        if self.reapply_ticks >= ASSET_REAPPLY_INTERVAL_TICKS {
            self.reapply_ticks = 0;
            return Some(AssetAction::Disable { log: false });
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct Rematches {
    session: u64,
    arenas: [Arena; ARENAS.len()],
    active_rematches: Vec<ActiveRematch>,
    respawn: Option<RespawnAnchor>,
    observed: Option<(u64, i32)>,
}

impl Rematches {
    #[cfg(test)]
    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn pending(&self) -> bool {
        !self.active_rematches.is_empty()
            || self.respawn.is_some()
            || self.arenas.iter().any(|a| {
                a.active || a.was_active || a.changed.iter().any(Option::is_some)
            })
    }

    pub fn reset_observation(&mut self) {
        self.observed = None;
    }

    pub fn clear_on_title_screen(&mut self) {
        *self = Self::default();
        crate::patch::set_reward_suppression_active(false);
    }

    fn ensure_session(&mut self, session: u64) {
        if self.session != session {
            self.clear_on_title_screen();
            self.session = session;
        }
    }

    pub fn begin_rematch(&mut self, session: u64, boss: u32, block_id: u32, pos: Option<[f32; 3]>) {
        if session == 0 {
            return;
        }
        self.ensure_session(session);
        let _ = crate::patch::ensure_reward_hook_installed();
        if let Some(existing) = self.active_rematches.iter_mut().find(|r| r.boss == boss) {
            if pos.is_some() {
                existing.block_id = block_id;
                existing.target_pos = pos;
            }
        } else {
            self.active_rematches.push(ActiveRematch {
                boss,
                block_id,
                target_pos: pos,
                tail_frames: 0,
            });
            crate::log_line(&format!("rematch tracking started boss={boss} block={block_id}"));
        }
        for (i, rule) in ARENAS.iter().enumerate() {
            if rule.boss == boss {
                self.arenas[i].active = true;
                self.arenas[i].was_active = true;
                self.arenas[i].asset_apply_ticks = 0;
                self.arenas[i].reapply_ticks = 0;
            }
        }
    }

    pub fn arm_respawn(&mut self, session: u64, boss: u32, target: BlockWarpTarget) {
        if session == 0 {
            return;
        }
        self.ensure_session(session);
        self.respawn = Some(RespawnAnchor::new(boss, target));
        crate::log_line(&format!(
            "boss respawn anchor armed boss={boss} block={}",
            target.block_id
        ));
    }

    pub fn disarm_respawn(&mut self) {
        self.respawn = None;
    }

    pub fn confirm_respawn_warp(&mut self) {
        if let Some(anchor) = self.respawn.as_mut() {
            anchor.confirm_warp();
        }
    }

    pub fn retry_respawn_warp(&mut self) {
        if let Some(anchor) = self.respawn.as_mut() {
            anchor.retry_warp();
        }
    }

    // Reconstruct active rematch cleanup and reward suppression after restarting
    // the game mid-rematch (even without the desktop app attached).
    pub fn reconcile(&mut self, session: u64, block: i32, pos: [f32; 3]) {
        if session == 0 {
            return;
        }
        if self.observed == Some((session, block)) {
            return;
        }
        let Ok(mgr) = (unsafe { CSEventFlagMan::instance() }) else {
            return;
        };
        let cur_block = block as u32;
        for &(boss, boss_block, boss_pos, story) in MAJOR_STORY_BOSSES {
            if !in_boss_zone(boss, cur_block, pos, boss_block, Some(boss_pos)) {
                continue;
            }
            let (Some(completed), Some(defeated)) = (
                crate::challenge::read(mgr, story),
                crate::challenge::read(mgr, boss),
            ) else {
                continue;
            };
            if completed && !defeated {
                self.begin_rematch(session, boss, boss_block, Some(boss_pos));
            }
        }
        self.observed = Some((session, block));
    }

    fn update_active_rematches(
        &mut self,
        player_state: Option<PlayerState>,
        flags: Option<&CSEventFlagMan>,
    ) -> bool {
        let mut i = 0;
        while i < self.active_rematches.len() {
            let entry = &mut self.active_rematches[i];
            if entry.tail_frames > 0 {
                entry.tail_frames -= 1;
                if entry.tail_frames == 0 {
                    crate::log_line(&format!("rematch reward tail ended boss={}", entry.boss));
                    self.active_rematches.remove(i);
                    continue;
                }
            } else if let Some(mgr) = flags
                && crate::challenge::read(mgr, entry.boss) == Some(true)
            {
                entry.tail_frames = POST_DEFEAT_REWARD_TAIL_FRAMES;
                crate::log_line(&format!(
                    "rematch boss defeated boss={}, keeping reward suppression for {} frames",
                    entry.boss, POST_DEFEAT_REWARD_TAIL_FRAMES
                ));
            }
            i += 1;
        }
        self.active_rematches.iter().any(|r| {
            r.tail_frames > 0
                || player_state
                    .is_some_and(|p| in_boss_zone(r.boss, p.block_id, p.pos, r.block_id, r.target_pos))
        })
    }

    // FrameEnd only. Returns a fog-gate warp target if a post-death respawn should trigger.
    pub fn tick_world(
        &mut self,
        session: u64,
        player_state: Option<PlayerState>,
        can_warp: bool,
    ) -> Option<BlockWarpTarget> {
        if !self.pending() {
            crate::patch::set_reward_suppression_active(false);
            return None;
        }
        if session != 0 && self.session != 0 && self.session != session {
            self.clear_on_title_screen();
            return None;
        }
        let flags = unsafe { CSEventFlagMan::instance() }.ok();
        let cur_block = player_state.map(|p| p.block_id);
        let cur_handle = player_state.map(|p| p.handle);

        let suppress = self.update_active_rematches(player_state, flags);
        crate::patch::set_reward_suppression_active(suppress);

        let mut warp_target = None;
        if let Some(anchor) = self.respawn.as_mut() {
            let defeated = flags.and_then(|mgr| crate::challenge::read(mgr, anchor.boss));
            match anchor.step(defeated, player_state, can_warp) {
                RespawnStep::None => {}
                RespawnStep::Warp(target) => {
                    crate::log_line(&format!(
                        "boss death respawn -> warping back to fog gate boss={}",
                        anchor.boss
                    ));
                    warp_target = Some(target);
                }
                RespawnStep::Disarm => {
                    crate::log_line(&format!(
                        "boss respawn anchor disarmed boss={}",
                        anchor.boss
                    ));
                    self.respawn = None;
                }
            }
        }

        let mut world = unsafe { WorldChrMan::instance_mut() }.ok();
        for (arena, rule) in self.arenas.iter_mut().zip(ARENAS) {
            if arena.active
                && let Some(mgr) = flags
                && let Some(defeated) = crate::challenge::read(mgr, rule.boss)
            {
                arena.active = !defeated;
            }
            let in_map = cur_block.is_some_and(|b| b as i32 == rule.map);
            if let Some(action) = arena.update_asset_tick(
                in_map,
                cur_handle,
                !rule.assets.is_empty(),
                rule.reenable_on_defeat,
            ) {
                let (enable, log) = match action {
                    AssetAction::Disable { log } => (false, log),
                    AssetAction::Enable => (true, true),
                };
                for &asset_id in rule.assets {
                    set_asset_enabled(asset_id, enable, log);
                }
            }
            if rule.actors.is_empty()
                || (!arena.active && arena.changed == [None; MAX_ARENA_ACTORS])
            {
                continue;
            }
            let Some(world) = world.as_deref_mut() else {
                continue;
            };
            let Some(block) = world
                .world_block_chr
                .iter()
                .find(|b| i32::from(b.block_id) == rule.map)
            else {
                arena.changed = [None; MAX_ARENA_ACTORS];
                continue;
            };
            // Only walk a live set registered with WorldChrMan. A block slot
            // can outlast its character storage during map transitions.
            let Some(set) = world.chr_sets.iter().flatten().find(|s| {
                std::ptr::eq(&***s, &block.chr_set)
                    || std::ptr::eq(&***s, block.chr_set_ptr.as_ptr())
            }) else {
                continue;
            };
            for chr in set.characters() {
                if i32::from(chr.block_id) != rule.map {
                    continue;
                }
                let before = chr.debug_flags.character_disabled();
                let after = arena.update(
                    rule.actors,
                    chr.event_entity_id,
                    chr.field_ins_handle,
                    before,
                );
                if before != after {
                    chr.debug_flags.set_character_disabled(after);
                    crate::log_line(&format!(
                        "rematch {} entity={} disabled={after}",
                        rule.boss, chr.event_entity_id
                    ));
                }
            }
            if !arena.active {
                arena.changed = [None; MAX_ARENA_ACTORS];
            }
        }
        warp_target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eldenring::cs::{FieldInsSelector, FieldInsType};

    fn handle(index: u32) -> FieldInsHandle {
        FieldInsHandle {
            selector: FieldInsSelector::from_parts(FieldInsType::Chr, 5, index),
            block_id: 0.into(),
        }
    }

    fn dungeon_target(block_id: u32) -> BlockWarpTarget {
        BlockWarpTarget {
            block_id,
            pos: [45.99, 54.64, 520.38],
            angle: 0.92,
        }
    }

    #[test]
    fn arena_rules_cover_all_seven_post_fight_cleanups() {
        let bosses: Vec<_> = ARENAS.iter().map(|r| r.boss).collect();
        assert_eq!(
            bosses,
            vec![
                15000800,
                14000800,
                16000800,
                10000800,
                12050800,
                21010800,
                1_252_380_800,
            ]
        );
        assert_eq!(ARENAS[0].assets, &[15001702, 15001703]);
        assert!(!ARENAS[0].reenable_on_defeat);
        assert_eq!(ARENAS[1].actors, &[14000700, 14000701, 14000710, 14000711]);
        assert_eq!(ARENAS[2].actors, &[16000760, 16000701, 16000741]);
        assert_eq!(ARENAS[3].actors, &[10000706]);
        assert_eq!(ARENAS[4].actors, &[12050750]);
        assert_eq!(ARENAS[4].assets, &[12051500]);
        assert!(ARENAS[4].reenable_on_defeat);
        assert_eq!(ARENAS[5].actors, &[21010701]);
        assert_eq!(ARENAS[6].actors, &[1_052_380_726, 1_052_380_706]);
        for rule in ARENAS {
            assert!(rule.actors.len() <= MAX_ARENA_ACTORS);
            assert!(MAJOR_STORY_BOSSES.iter().any(|&(b, m, pos, s)| {
                b == rule.boss
                    && s == rule.story
                    && (m as i32 == rule.map
                        || in_boss_zone(b, rule.map as u32, pos, m, Some(pos)))
            }));
        }
    }

    #[test]
    fn rematch_hides_only_post_fight_entities_and_restores_them() {
        for (i, rule) in ARENAS.iter().enumerate() {
            if rule.actors.is_empty() {
                continue;
            }
            let mut state = Rematches::default();
            state.begin_rematch(42, rule.boss, rule.map as u32, None);
            let arena = &mut state.arenas[i];
            for &id in rule.actors {
                assert!(
                    arena.update(rule.actors, id, handle(1), false),
                    "still present: {id}"
                );
                assert!(arena.update(rule.actors, id, handle(1), true));
            }
            for id in [rule.boss, rule.boss + 1, 16000700] {
                assert!(!arena.update(rule.actors, id, handle(1), false));
            }
            arena.active = false;
            for &id in rule.actors {
                assert!(!arena.update(rule.actors, id, handle(1), true));
            }
            assert_eq!(arena.changed, [None; MAX_ARENA_ACTORS]);
        }
    }

    #[test]
    fn asset_disable_schedule_handles_grace_rest_and_reenable_policy() {
        let mut arena = Arena {
            active: true,
            was_active: true,
            ..Default::default()
        };
        let mut fired = Vec::new();
        for t in 1..=120u16 {
            if let Some(AssetAction::Disable { log }) =
                arena.update_asset_tick(true, Some(handle(1)), true, false)
            {
                assert_eq!(log, t == 1);
                fired.push(t);
            }
        }
        assert_eq!(fired, ASSET_APPLY_TICKS);

        // Staying in map (e.g. resting at a Grace) re-applies silently every 120 frames.
        for _ in 1..ASSET_REAPPLY_INTERVAL_TICKS {
            assert_eq!(
                arena.update_asset_tick(true, Some(handle(1)), true, false),
                None
            );
        }
        assert_eq!(
            arena.update_asset_tick(true, Some(handle(1)), true, false),
            Some(AssetAction::Disable { log: false })
        );

        // Reload (handle change) restarts the schedule with log=true on tick 1.
        assert_eq!(
            arena.update_asset_tick(true, Some(handle(2)), true, false),
            Some(AssetAction::Disable { log: true })
        );
        // Loading screen resets ticks.
        assert_eq!(arena.update_asset_tick(false, None, true, false), None);
        assert_eq!(
            arena.update_asset_tick(true, Some(handle(2)), true, false),
            Some(AssetAction::Disable { log: true })
        );
        // Defeat with reenable_on_defeat=false (Malenia) waits for reload/rest.
        arena.active = false;
        assert_eq!(
            arena.update_asset_tick(true, Some(handle(2)), true, false),
            None
        );
        assert!(!arena.was_active);

        // Defeat with reenable_on_defeat=true (Mohg) re-enables immediately once.
        let mut mohg = Arena {
            active: true,
            was_active: true,
            ..Default::default()
        };
        assert_eq!(
            mohg.update_asset_tick(true, Some(handle(3)), true, true),
            Some(AssetAction::Disable { log: true })
        );
        mohg.active = false;
        assert_eq!(
            mohg.update_asset_tick(true, Some(handle(3)), true, true),
            Some(AssetAction::Enable)
        );
        assert_eq!(
            mohg.update_asset_tick(true, Some(handle(3)), true, true),
            None
        );
    }

    #[test]
    fn rematches_survive_disconnect_while_title_and_switch_clear_them() {
        let mut rb = crate::rollback::RollbackManager::default();
        rb.rematches.begin_rematch(42, 15000800, 0x0F000000, None);
        rb.rematches
            .arm_respawn(42, 15000800, dungeon_target(0x0F000000));
        assert!(rb.has_continuous_work());
        assert!(rb.rematches.pending());

        // Switching characters clears previous rematch state cleanly.
        rb.rematches.begin_rematch(43, 16000800, 0x10000000, None);
        assert_eq!(rb.rematches.session(), 43);
        assert!(!rb.rematches.arenas[0].active);
        assert!(rb.rematches.arenas[2].active);
        assert!(rb.rematches.respawn.is_none());

        rb.rematches.clear_on_title_screen();
        assert!(!rb.rematches.pending());
        assert!(!crate::patch::reward_suppression_active());
    }

    #[test]
    fn reward_tail_persists_after_defeat_and_clears_after_window() {
        let mut state = Rematches::default();
        state.begin_rematch(1, 15000800, 0x0F000000, None);
        let in_malenia = Some(PlayerState {
            hp: 1000,
            block_id: 0x0F000000,
            pos: [45.99, 54.64, 520.38],
            handle: handle(1),
        });
        let elsewhere = Some(PlayerState {
            hp: 1000,
            block_id: 0x0E000000,
            pos: [0.0, 0.0, 0.0],
            handle: handle(1),
        });
        assert!(state.update_active_rematches(in_malenia, None));
        assert!(!state.update_active_rematches(elsewhere, None));

        // Simulate boss defeat triggering tail window.
        state.active_rematches[0].tail_frames = POST_DEFEAT_REWARD_TAIL_FRAMES;
        for _ in 0..POST_DEFEAT_REWARD_TAIL_FRAMES - 1 {
            assert!(state.update_active_rematches(elsewhere, None));
        }
        assert!(!state.update_active_rematches(elsewhere, None));
        assert!(state.active_rematches.is_empty());
    }

    #[test]
    fn overworld_rematch_suppression_is_radius_scoped_and_supports_cross_map_arenas() {
        let mut state = Rematches::default();
        let radahn_block = 1_009_984_768u32; // m60_51_37_00
        let radahn_pos = [65.75, 0.75, -76.10];
        state.begin_rematch(1, 1_252_380_800, radahn_block, Some(radahn_pos));

        let near_portal = Some(PlayerState {
            hp: 1000,
            block_id: radahn_block,
            pos: [70.0, 0.75, -80.0],
            handle: handle(1),
        });
        let wailing_dunes = Some(PlayerState {
            hp: 1000,
            block_id: 0x3C342600, // m60_52_38_00
            pos: [0.0, 0.0, 0.0],
            handle: handle(1),
        });
        let far_limgrave = Some(PlayerState {
            hp: 1000,
            block_id: (60u32 << 24) | (42u32 << 16) | (36u32 << 8),
            pos: [0.0, 0.0, 0.0],
            handle: handle(1),
        });
        assert!(state.update_active_rematches(near_portal, None));
        assert!(state.update_active_rematches(wailing_dunes, None));
        assert!(!state.update_active_rematches(far_limgrave, None));

        // Cross-map DLC arenas: Metyr, Scadutree Avatar, Jori.
        for (boss, bell_block, pos, arena_block) in [
            (25000800, 1_026_764_288, [-103.69, 423.23, -109.00], 0x19000000),
            (2_050_480_800, 352_321_536, [382.80, -239.50, 420.62], 0x3D323000),
            (2_052_430_800, 671_219_712, [196.65, -507.98, 114.71], 0x3D342B00),
        ] {
            let mut s = Rematches::default();
            s.begin_rematch(1, boss, bell_block, Some(pos));
            let in_arena = Some(PlayerState {
                hp: 1000,
                block_id: arena_block,
                pos: [0.0, 0.0, 0.0],
                handle: handle(1),
            });
            assert!(s.update_active_rematches(in_arena, None), "boss={boss}");
        }
    }

    #[test]
    fn respawn_anchor_retries_on_failed_warp_and_survives_cross_map_boss_arena() {
        let target = dungeon_target(0x0F000000);
        let mut anchor = RespawnAnchor::new(15000800, target);

        let alive_in_arena = Some(PlayerState {
            hp: 1000,
            block_id: 0x0F000000,
            pos: target.pos,
            handle: handle(1),
        });
        let dead_in_arena = Some(PlayerState {
            hp: 0,
            block_id: 0x0F000000,
            pos: target.pos,
            handle: handle(1),
        });
        let roundtable_respawn = Some(PlayerState {
            hp: 1000,
            block_id: 0x0B0A0000,
            pos: [0.0, 0.0, 0.0],
            handle: handle(2),
        });

        assert_eq!(anchor.step(Some(false), alive_in_arena, true), RespawnStep::None);
        assert_eq!(anchor.step(Some(false), dead_in_arena, true), RespawnStep::None);
        assert_eq!(anchor.step(Some(false), None, false), RespawnStep::None);
        for _ in 0..RESPAWN_SETTLE_FRAMES {
            assert_eq!(
                anchor.step(Some(false), roundtable_respawn, true),
                RespawnStep::None
            );
        }
        assert_eq!(
            anchor.step(Some(false), roundtable_respawn, true),
            RespawnStep::Warp(target)
        );
        // Simulate warp failure: was_dead stays armed and retries after settle delay.
        assert!(anchor.was_dead);
        anchor.retry_warp();
        for _ in 0..RESPAWN_SETTLE_FRAMES {
            assert_eq!(
                anchor.step(Some(false), roundtable_respawn, true),
                RespawnStep::None
            );
        }
        assert_eq!(
            anchor.step(Some(false), roundtable_respawn, true),
            RespawnStep::Warp(target)
        );
        // Confirm warp clears dead state.
        anchor.confirm_warp();
        assert!(!anchor.was_dead);
        assert_eq!(anchor.step(Some(false), alive_in_arena, true), RespawnStep::None);
        assert_eq!(
            anchor.step(Some(false), roundtable_respawn, true),
            RespawnStep::Disarm
        );

        // Transitioning from start map into extra_boss_block must NOT disarm anchor.
        for (boss, start_block, pos, arena_block) in [
            (25000800, 1_026_764_288, [-103.69, 423.23, -109.00], 0x19000000),
            (2_050_480_800, 352_321_536, [382.80, -239.50, 420.62], 0x3D323000),
        ] {
            let t = BlockWarpTarget {
                block_id: start_block,
                pos,
                angle: 0.0,
            };
            let mut a = RespawnAnchor::new(boss, t);
            let at_start = Some(PlayerState {
                hp: 1000,
                block_id: start_block,
                pos,
                handle: handle(1),
            });
            let in_arena = Some(PlayerState {
                hp: 1000,
                block_id: arena_block,
                pos: [0.0, 0.0, 0.0],
                handle: handle(1),
            });
            assert_eq!(a.step(Some(false), at_start, true), RespawnStep::None);
            assert_eq!(a.step(Some(false), in_arena, true), RespawnStep::None);
            assert!(a.in_target_area);
        }
    }

    #[test]
    fn leaves_pre_disabled_and_replaced_instances_alone() {
        let mut arena = Arena {
            active: true,
            ..Default::default()
        };
        let actors = ARENAS[1].actors;
        assert!(arena.update(actors, actors[0], handle(1), true));
        assert!(arena.update(actors, actors[1], handle(2), false));
        arena.active = false;
        assert!(arena.update(actors, actors[0], handle(1), true));
        assert!(arena.update(actors, actors[1], handle(3), true));
    }
}
