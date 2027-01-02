//! One challenge at a time. All game access stays on FrameEnd.
use crate::{
    encounters::{Encounter, FORTISSAX, can_retry_dream},
    modifiers::current_session_id,
    ops::{main_player_mut, to_overworld_absolute},
    patch,
    rollback::RollbackManager,
};
use eldenring::cs::{CSEventFlagMan, GameMan, MultiplayRole, WorldAreaTime};
use er_protocol::{BlockWarpTarget, HookResponse};
use fromsoftware_shared::FromStatic;

type Outcome = Result<(), &'static str>;
const UNAVAILABLE: &str = "无法确认战斗状态，已取消";
const CHANGED: &str = "角色或战斗状态已变化，请刷新后重试";

pub fn read(manager: &CSEventFlagMan, id: u32) -> Option<bool> {
    let memory = &manager.virtual_memory_flag;
    let descriptor = memory.flag_block_descriptors.find(&(id / 1000))?;
    match descriptor.location_mode {
        1 if !memory.flag_blocks.is_null() => (),
        2 => (),
        _ => return None,
    }
    Some(memory.get_flag(id))
}

trait Flags {
    fn get(&self, id: u32) -> Option<bool>;
    fn set(&mut self, id: u32, value: bool);
}
impl Flags for CSEventFlagMan {
    fn get(&self, id: u32) -> Option<bool> {
        read(self, id)
    }
    fn set(&mut self, id: u32, value: bool) {
        self.virtual_memory_flag.set_flag(id, value)
    }
}

fn snapshot(flags: &impl Flags, plan: &Encounter) -> Result<Vec<bool>, &'static str> {
    if let Some(guard) = plan.guard
        && !guard.allows(|id| flags.get(id))
    {
        return Err(guard.hint);
    }
    if plan.writes.last() != Some(&(plan.boss, false)) {
        return Err(UNAVAILABLE);
    }
    let values: Vec<bool> = plan
        .writes
        .iter()
        .map(|&(id, _)| flags.get(id).ok_or(UNAVAILABLE))
        .collect::<Result<_, _>>()?;
    if values.last() != Some(&true) && !can_retry_dream(plan.boss, |id| flags.get(id)) {
        return Err(CHANGED);
    }
    Ok(values)
}

fn commit(flags: &mut impl Flags, plan: &Encounter) -> Outcome {
    let original = snapshot(flags, plan)?;
    for (i, &(id, value)) in plan.writes.iter().enumerate() {
        if original[i] == value {
            continue;
        }
        flags.set(id, value);
        if flags.get(id) != Some(value) {
            let mut restored = true;
            for j in (0..=i).rev() {
                let (key, written) = plan.writes[j];
                if original[j] != written {
                    flags.set(key, original[j]);
                    restored &= flags.get(key) == Some(original[j]);
                }
            }
            return Err(if restored {
                "重战失败，已还原战斗状态"
            } else {
                "战斗状态未完全还原，请重新加载游戏"
            });
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Challenge {
    pending: Option<Pending>,
    result: Option<Outcome>,
}
struct Pending {
    session: u64,
    plan: Encounter,
    rematch: bool,
    phase: Phase,
}
enum Phase {
    Clock(u16),
    Travel,
    Verify(u16),
    Dream(u16),
}

impl Challenge {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn progress(&mut self) -> HookResponse {
        if self.busy() {
            return HookResponse::BossPending;
        }
        match self.result.take() {
            Some(Ok(())) => HookResponse::Ack,
            Some(Err(reason)) => HookResponse::Error(reason.into()),
            None => HookResponse::Error("未找到本次挑战，请刷新".into()),
        }
    }
    pub fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.result = Some(Err("挑战中断，请刷新战斗状态"));
        }
    }
    pub fn warp_ended(&mut self, landed: bool) {
        if let Some(p) = self.pending.as_mut()
            && matches!(p.phase, Phase::Travel)
        {
            if landed {
                p.phase = Phase::Verify(0);
            } else {
                self.result = Some(Err(if p.rematch && p.plan.practice_hint.is_some() {
                    "重战已修改进度，未确认落点。请检查入口或重新加载存档"
                } else if p.rematch {
                    "战斗状态已重置，传送超时，请重新加载"
                } else {
                    "传送超时，请重新加载"
                }));
                self.pending = None;
            }
        }
    }
}

fn clock_ready(
    frames: u16,
    same_character: bool,
    actual: Result<bool, &'static str>,
) -> Result<bool, &'static str> {
    if !same_character {
        return Err(CHANGED);
    }
    if frames >= 300 {
        return Err("调时超时，未修改战斗状态");
    }
    actual
}

fn night() -> Result<bool, &'static str> {
    let clock = unsafe { WorldAreaTime::instance() }.map_err(|_| "无法读取游戏时间")?;
    let hour = clock.clock.date.hours() as u32;
    if hour >= 24 {
        return Err("无法读取游戏时间");
    }
    Ok(!(5..20).contains(&hour))
}

fn check_destination(flags: &impl Flags, plan: &Encounter) -> Outcome {
    // Map visibility is an access guard, not proof of DLC ownership. A prior
    // kill is also evidence of access when a save has no visible DLC graces.
    if plan.dlc && flags.get(plan.boss) != Some(true) && flags.get(82002) != Some(true) {
        return Err("请先在幽影之地开启赐福");
    }
    let required = match plan.target.block_id {
        0x0b000000 => (300, false, "王城已变为灰城，无法前往原场地"),
        0x0b050000 => (300, true, "灰城尚未开放"),
        0x14010000 => (330, true, "请先解除封印树的封印"),
        0x13000000 => (11050800, true, "请先击败灰城的葛孚雷"),
        _ => return Ok(()),
    };
    if flags.get(required.0).ok_or(UNAVAILABLE)? != required.1 {
        return Err(required.2);
    }
    Ok(())
}

const ARENA_GRACE: u32 = 13002951;
const BRIDGE_GRACE: u32 = 13002960;

fn commit_dragonlord(
    flags: &mut impl Flags,
    plan: &Encounter,
    live: &mut u32,
) -> Outcome {
    if plan.boss != 13000830 || *live == 0 {
        return Err("无法读取上次赐福，请先在大桥侧边赐福休息");
    }
    if *live != ARENA_GRACE {
        return commit(flags, plan);
    }
    if flags.get(71310) != Some(true) {
        return Err("请先在大桥侧边赐福休息，再重战龙王");
    }
    // Check every flag before moving the respawn point. Revert it together
    // with the event flags on any pre-warp failure, never after a map load.
    snapshot(flags, plan)?;
    *live = BRIDGE_GRACE;
    if let Err(err) = commit(flags, plan) {
        *live = ARENA_GRACE;
        return Err(err);
    }
    Ok(())
}

fn commit_rematch(flags: &mut impl Flags, plan: &Encounter) -> Outcome {
    if plan.boss == FORTISSAX
        && flags.get(FORTISSAX) == Some(false)
        && flags.get(12032870) == Some(true)
    {
        return Err("死龙战斗中，请先退出梦境");
    }
    if plan.boss != 13000830 {
        return commit(flags, plan);
    }
    // TGA Last Grace on 2.7.2.0. Pinned fromsoftware-rs names this field
    // unkb60. Refuse incompatible layouts and only redirect the live
    // arena -> bridge pair when it is safe to do so.
    const _: () = assert!(std::mem::offset_of!(GameMan, save_requested) == 0xb72);
    let game = unsafe { GameMan::instance_mut() }.map_err(|_| UNAVAILABLE)?;
    let live = unsafe { &mut *std::ptr::from_mut(game).byte_add(0xb60).cast::<u32>() };
    commit_dragonlord(flags, plan, live)
}

pub(crate) fn own_world() -> Outcome {
    let game = unsafe { GameMan::instance() }.map_err(|_| CHANGED)?;
    if game.warp_requested {
        return Err("传送中，请稍后再试");
    }
    if matches!(game.multiplay_role, MultiplayRole::Host) {
        Ok(())
    } else {
        Err("请先回到自己的世界")
    }
}

fn should_restore_on_land(boss: u32, rematch: bool) -> bool {
    !(rematch && boss == FORTISSAX)
}

fn launch(rb: &mut RollbackManager, p: &mut Pending) -> Outcome {
    let mut result = Ok(());
    let started = patch::warp_after(
        p.plan.target,
        should_restore_on_land(p.plan.boss, p.rematch),
        rb,
        || {
            result = (|| {
                own_world()?;
                if current_session_id() != p.session || main_player_mut().is_none() {
                    return Err(CHANGED);
                }
                if p.plan.night && !night()? {
                    return Err("尚未入夜，请稍后再试");
                }
                let flags = unsafe { CSEventFlagMan::instance_mut() }.map_err(|_| UNAVAILABLE)?;
                check_destination(flags, &p.plan)?;
                if p.rematch {
                    commit_rematch(flags, &p.plan)?;
                }
                Ok(())
            })();
            result.is_ok()
        },
    );
    result?;
    if !started {
        return Err("传送准备失败，未修改战斗状态");
    }
    rb.rematches.disarm_respawn();
    if p.rematch {
        rb.rematches.begin_rematch(
            p.session,
            p.plan.boss,
            p.plan.target.block_id,
            Some(p.plan.target.pos),
        );
    }
    p.phase = Phase::Travel;
    Ok(())
}

pub fn start(
    rb: &mut RollbackManager,
    session: u64,
    boss: u32,
    rematch: bool,
    allow_locked_time: bool,
) -> HookResponse {
    if rb.challenge.busy() || rb.pending_warp.is_some() || rb.rest_countdown.is_some() {
        return HookResponse::Error("传送中，请稍后再试".into());
    }
    let result = (|| {
        own_world()?;
        let plan = Encounter::lookup(boss).ok_or("找不到该 Boss")?;
        let flags = unsafe { CSEventFlagMan::instance() }.map_err(|_| UNAVAILABLE)?;
        check_destination(flags, &plan)?;
        if rematch {
            snapshot(flags, &plan)?;
        }
        let mut pending = Pending {
            session,
            plan,
            rematch,
            phase: Phase::Clock(0),
        };
        if pending.plan.night && !night()? {
            if rb.freeze_time_active && !allow_locked_time {
                return Err("已锁定时间，请确认切换到夜晚");
            }
            let time = unsafe { WorldAreaTime::instance_mut() }.map_err(|_| "无法调整游戏时间")?;
            time.request_time(22, 0, 0);
            if rb.freeze_time_active {
                rb.locked_time = Some((22, 0));
            }
        } else {
            launch(rb, &mut pending)?;
        }
        rb.challenge = Challenge {
            pending: Some(pending),
            result: None,
        };
        Ok(())
    })();
    match result {
        Ok(()) => HookResponse::Ack,
        Err(reason) => HookResponse::Error(reason.into()),
    }
}

fn near(target: BlockWarpTarget, block: u32, pos: [f32; 3]) -> bool {
    if block != target.block_id
        && (!matches!(block >> 24, 60 | 61) || block >> 24 != target.block_id >> 24)
    {
        return false;
    }
    let here = to_overworld_absolute(pos, block);
    let goal = to_overworld_absolute(target.pos, target.block_id);
    here.iter()
        .zip(goal)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f32>()
        <= 144.0
}

fn verify_rematch(flags: &impl Flags, plan: &Encounter) -> Option<Outcome> {
    if flags.get(plan.boss) != Some(false) {
        Some(Err("已到达，但未能确认 Boss 已复活"))
    } else if plan.boss == FORTISSAX
        && (flags.get(12032858) != Some(true) || flags.get(12032870) != Some(true))
    {
        None
    } else {
        Some(Ok(()))
    }
}

// Map-local 2xxx events are reinitialized by travel. Arm 12032859 only on
// the loaded destination, after the coordinate hooks have been removed.
fn enter_dream(flags: &mut impl Flags, plan: &Encounter) -> Outcome {
    if plan.boss != FORTISSAX || flags.get(FORTISSAX) != Some(false) {
        return Err(CHANGED);
    }
    if flags.get(12032858).ok_or(UNAVAILABLE)? || flags.get(12032859).ok_or(UNAVAILABLE)? {
        return Ok(());
    }
    flags.set(12032859, true);
    if flags.get(12032859) != Some(true) {
        return Err("入梦失败，请再次重战死龙");
    }
    Ok(())
}

fn dream_progress(flags: &impl Flags, plan: &Encounter, frames: u16) -> Option<Outcome> {
    verify_rematch(flags, plan).or_else(|| {
        (frames >= 3600).then_some(Err("未确认进入死龙战斗，请再次重战，无需与菲雅交谈"))
    })
}

pub fn tick(rb: &mut RollbackManager) {
    let Some(mut p) = rb.challenge.pending.take() else {
        return;
    };
    let result = match &mut p.phase {
        Phase::Clock(frames) => {
            *frames += 1;
            if main_player_mut().is_none() {
                Some(Err(CHANGED))
            } else {
                match clock_ready(*frames, current_session_id() == p.session, night()) {
                    Ok(true) => launch(rb, &mut p).err().map(Err),
                    Ok(false) => None,
                    Err(reason) => Some(Err(reason)),
                }
            }
        }
        Phase::Travel => {
            if main_player_mut().is_some()
                && current_session_id() != 0
                && current_session_id() != p.session
            {
                patch::uninstall_warp_hooks(rb);
                Some(Err(CHANGED))
            } else {
                None
            }
        }
        Phase::Dream(frames) => {
            *frames = frames.saturating_add(1);
            // The original cutscene warps again, away from the initial landing.
            if main_player_mut().is_none() {
                (*frames >= 3600).then_some(Err("入梦超时，请重新进入游戏后重战"))
            } else if current_session_id() != p.session {
                Some(Err(CHANGED))
            } else {
                match unsafe { CSEventFlagMan::instance() } {
                    Ok(f) => dream_progress(f, &p.plan, *frames),
                    Err(_) => Some(Err(UNAVAILABLE)),
                }
            }
        }
        Phase::Verify(frames) => {
            *frames += 1;
            if *frames > 180 {
                Some(Err(if p.rematch {
                    "战斗状态已重置，未能确认到达，请检查落点和 Boss 状态"
                } else {
                    "未能确认传送落点，请检查所在位置"
                }))
            } else if rb.pending_warp.is_some() || rb.rest_countdown.is_some() || *frames < 15 {
                None
            } else if let Some(player) = main_player_mut() {
                let bp = player.block_position;
                if current_session_id() != p.session {
                    Some(Err(CHANGED))
                } else if !near(
                    p.plan.target,
                    i32::from(player.current_block_id) as u32,
                    [bp.x, bp.y, bp.z],
                ) {
                    None
                } else if p.plan.night && night() != Ok(true) {
                    Some(Err("已到达，但当前不是夜晚"))
                } else if p.rematch && p.plan.boss == FORTISSAX {
                    let result = own_world().and_then(|()| {
                        let flags =
                            unsafe { CSEventFlagMan::instance_mut() }.map_err(|_| UNAVAILABLE)?;
                        enter_dream(flags, &p.plan)
                    });
                    match result {
                        Ok(()) => {
                            p.phase = Phase::Dream(0);
                            None
                        }
                        Err(e) => Some(Err(e)),
                    }
                } else if p.rematch {
                    match unsafe { CSEventFlagMan::instance() } {
                        Ok(f) => verify_rematch(f, &p.plan),
                        Err(_) => Some(Err(UNAVAILABLE)),
                    }
                } else {
                    Some(Ok(()))
                }
            } else {
                None
            }
        }
    };
    if let Some(out) = result {
        if out.is_ok() {
            rb.rematches
                .arm_respawn(p.session, p.plan.boss, p.plan.target);
        }
        rb.challenge.result = Some(out);
    } else {
        rb.challenge.pending = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounters::DATA;
    use std::collections::HashMap;

    struct TestFlags {
        bits: HashMap<u32, bool>,
        fail: Option<u32>,
        log: Vec<u32>,
    }
    impl Flags for TestFlags {
        fn get(&self, id: u32) -> Option<bool> {
            self.bits.get(&id).copied()
        }
        fn set(&mut self, id: u32, value: bool) {
            self.log.push(id);
            if self.fail != Some(id) {
                self.bits.insert(id, value);
            }
        }
    }
    fn plan(id: u32) -> Encounter {
        DATA.lines()
            .map(|l| Encounter::parse(&l.split('\t').collect::<Vec<_>>()).unwrap())
            .find(|x| x.boss == id)
            .unwrap()
    }
    fn flags(plan: &Encounter) -> TestFlags {
        let mut bits: HashMap<_, _> = plan
            .writes
            .iter()
            .map(|&(id, value)| (id, !value))
            .collect();
        bits.extend([
            (300, true),
            (330, true),
            (7625, true),
            (9118, true),
            (3109, true),
            (530315, true),
        ]);
        if let Some(guard) = plan.guard {
            bits.extend(guard.required.iter().copied());
        }
        TestFlags {
            bits,
            fail: None,
            log: Vec::new(),
        }
    }

    #[test]
    fn fortissax_corpse_only_arrival_is_not_success() {
        let p = plan(12030850);
        let mut f = flags(&p);
        f.bits.insert(12030800, true);
        f.bits.insert(9111, true);
        f.bits.insert(61111, true);
        commit(&mut f, &p).unwrap();
        for id in [12032859, 12032858, 12032860, 12032870] {
            f.bits.insert(id, false);
        }
        assert_ne!(
            verify_rematch(&f, &p),
            Some(Ok(())),
            "only Fia's corpse, no dream"
        );
        assert!(
            commit(&mut f, &p).is_ok(),
            "must allow retry without killing the unavailable boss"
        );
        assert_eq!(f.get(12032859), Some(false));
        f.log.clear();
        enter_dream(&mut f, &p).unwrap();
        enter_dream(&mut f, &p).unwrap();
        assert_eq!(f.log, [12032859]);
        assert_eq!(dream_progress(&f, &p, 1), None);
        assert!(matches!(dream_progress(&f, &p, 3600), Some(Err(_))));
        f.bits.insert(12032858, true);
        assert_eq!(dream_progress(&f, &p, 120), None);
        f.bits.insert(12032870, true);
        assert_eq!(dream_progress(&f, &p, 121), Some(Ok(())));
        assert!(commit_rematch(&mut f, &p).is_err());
    }
    #[test]
    fn every_plan_rejects_missing_groups_and_restores_each_failed_write() {
        for line in DATA.lines() {
            let p = Encounter::parse(&line.split('\t').collect::<Vec<_>>()).unwrap();
            let mut f = flags(&p);
            let original = f.bits.clone();
            if let Some(guard) = p.guard {
                for &(id, expected) in guard.required {
                    snapshot(&f, &p).unwrap();
                    f.bits.remove(&id);
                    assert!(commit(&mut f, &p).is_err());
                    f.bits.insert(id, !expected);
                    assert!(commit(&mut f, &p).is_err());
                    assert!(f.log.is_empty());
                    f.bits = original.clone();
                }
            }
            for &(id, _) in &p.writes {
                f.bits.remove(&id);
                assert!(commit(&mut f, &p).is_err());
                assert!(f.log.is_empty());
                f.bits = original.clone();
                f.fail = Some(id);
                assert!(commit(&mut f, &p).is_err());
                assert_eq!(f.bits, original);
                f.log.clear();
            }
            f.fail = None;
            commit(&mut f, &p).unwrap();
            if let Some(guard) = p.guard {
                assert!(guard.allows(|id| f.get(id)));
            }
            for &(id, value) in &p.writes {
                assert_eq!(f.get(id), Some(value));
            }
            assert_eq!(f.log.last(), Some(&p.boss));
            for id in [300, 330, 7625, 9118, 3109, 530315] {
                if id != p.boss {
                    assert_eq!(f.get(id), original.get(&id).copied());
                }
            }
            f.log.clear();
            assert!(commit(&mut f, &p).is_err());
            assert!(f.log.is_empty());
        }
    }
    #[test]
    fn practice_only_changes_the_selected_encounter_and_its_dependencies() {
        for (boss, required, preserved) in [
            (
                1252380800,
                &[
                    (9410, true),
                    (9411, true),
                    (9412, false),
                    (9413, false),
                    (1051369360, true),
                ][..],
                &[9130, 510300, 1252380801][..],
            ),
            (
                13000830,
                &[(71301, false), (13002834, false)],
                &[71300, 13000001, 9115, 61115, 71310],
            ),
            (
                11000800,
                &[(11002805, false)],
                &[11000801, 11000501, 10000850, 9104, 510040],
            ),
            (
                19000800,
                &[(19000804, false), (19001100, false)],
                &[19000801, 19000802, 9123, 61123],
            ),
            (
                12030800,
                &[(12032803, false)],
                &[12032501, 12032502, 12032503, 12032504, 4127, 4128, 12030850],
            ),
            (
                2051450800,
                &[(2051452709, false)],
                &[2051450839, 25000800, 400664],
            ),
            (
                2049440800,
                &[(2049442702, true), (2049440801, false)],
                &[4909, 2049449211, 7625],
            ),
            (
                25000800,
                &[(25002803, false)],
                &[25000801, 2051452602, 2051450800, 9155, 72500],
            ),
            (
                31000800,
                &[(3682, true), (3683, false), (3685, true)],
                &[3698, 31000845, 31000850],
            ),
            (
                12030850,
                &[(12032859, false), (12032870, false)],
                &[
                    12030800, 4130, 12032500, 12032501, 12032502, 12032503, 12032504,
                ],
            ),
            (
                7625,
                &[(20019257, true), (20012149, false), (4929, false)],
                &[4890, 4891, 4892, 4895, 4908, 20010800, 20012140],
            ),
        ] {
            let p = plan(boss);
            let mut f = flags(&p);
            for &id in preserved {
                f.bits.insert(id, true);
            }
            commit(&mut f, &p).unwrap();
            for &(id, value) in required {
                assert_eq!(f.get(id), Some(value));
            }
            for &id in preserved {
                assert!(!f.log.contains(&id));
            }
        }
    }

    #[test]
    fn dragonlord_redirects_only_live_arena_and_reverts_on_every_failed_write() {
        let p = plan(13000830);
        let mut f = flags(&p);
        let mut live = 0;
        assert!(commit_dragonlord(&mut f, &p, &mut live).is_err());
        assert!(f.log.is_empty());
        live = ARENA_GRACE;
        assert!(commit_dragonlord(&mut f, &p, &mut live).is_err());
        assert_eq!(live, ARENA_GRACE);
        assert!(f.log.is_empty());
        f.bits.insert(71310, false);
        assert!(commit_dragonlord(&mut f, &p, &mut live).is_err());
        assert!(f.log.is_empty());
        f.bits.insert(71310, true);
        let before = f.bits.clone();
        for &(id, _) in &p.writes {
            f.fail = Some(id);
            assert!(commit_dragonlord(&mut f, &p, &mut live).is_err());
            assert_eq!(live, ARENA_GRACE);
            assert_eq!(f.bits, before);
        }
        f.fail = None;
        commit_dragonlord(&mut f, &p, &mut live).unwrap();
        assert_eq!(live, BRIDGE_GRACE);
        assert_eq!(f.get(71310), Some(true));
        assert_eq!(f.get(71301), Some(false));
        let mut other = 13002959;
        commit_dragonlord(&mut flags(&p), &p, &mut other).unwrap();
        assert_eq!(other, 13002959);
        let mut bridge = BRIDGE_GRACE;
        commit_dragonlord(&mut flags(&p), &p, &mut bridge).unwrap();
        assert_eq!(bridge, BRIDGE_GRACE);
    }

    #[test]
    fn world_phase_is_a_read_only_precondition() {
        let capital = plan(11000800);
        let ash = plan(11050800);
        let mut f = flags(&capital);
        assert!(check_destination(&f, &capital).is_err());
        assert!(check_destination(&f, &ash).is_ok());
        f.bits.insert(300, false);
        assert!(check_destination(&f, &capital).is_ok());
        assert!(check_destination(&f, &ash).is_err());
        f.bits.remove(&300);
        assert!(check_destination(&f, &capital).is_err());
        let dlc = plan(2044450800);
        assert!(check_destination(&f, &dlc).is_err());
        f.bits.insert(82002, true);
        assert!(check_destination(&f, &dlc).is_ok());
        assert!(f.log.is_empty());
    }
    #[test]
    fn clock_cannot_commit_early_or_on_missing_time_or_after_a_switch() {
        assert_eq!(clock_ready(1, true, Ok(false)), Ok(false));
        assert_eq!(clock_ready(2, true, Ok(true)), Ok(true));
        assert!(clock_ready(1, false, Ok(true)).is_err());
        assert!(clock_ready(300, true, Ok(false)).is_err());
        assert!(clock_ready(2, true, Err(UNAVAILABLE)).is_err());
    }
    #[test]
    fn arrival_needs_correct_map_and_position() {
        let target = plan(14000800).target;
        assert!(near(target, target.block_id, target.pos));
        assert!(!near(target, target.block_id + 1, target.pos));
        assert!(!near(target, target.block_id, [0.; 3]));
        assert!(!near(target, target.block_id, [f32::NAN; 3]));
    }
    #[test]
    fn timeout_and_cancel_never_acknowledge_arrival() {
        let mut rb = RollbackManager::default();
        for landed in [true, false] {
            rb.challenge.pending = Some(Pending {
                session: 1,
                plan: plan(16000800),
                rematch: true,
                phase: Phase::Travel,
            });
            assert!(rb.has_continuous_work());
            assert_eq!(rb.challenge.progress(), HookResponse::BossPending);
            assert!(matches!(
                start(&mut rb, 1, 14000800, true, false),
                HookResponse::Error(_)
            ));
            rb.challenge.warp_ended(landed);
            if landed {
                assert_eq!(rb.challenge.progress(), HookResponse::BossPending);
                rb.challenge.cancel();
            }
            assert!(matches!(rb.challenge.progress(), HookResponse::Error(_)));
            assert!(!rb.has_continuous_work());
        }
    }

    #[test]
    fn landing_restore_enabled_for_travel_and_rematch_except_fortissax_dream() {
        assert!(should_restore_on_land(15000800, true));
        assert!(should_restore_on_land(15000800, false));
        assert!(should_restore_on_land(FORTISSAX, false));
        assert!(!should_restore_on_land(FORTISSAX, true));
    }
}
