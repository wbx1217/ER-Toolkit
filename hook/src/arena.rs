use eldenring::cs::{CSEventFlagMan, FieldInsHandle, PlayerIns, WorldChrMan};
use fromsoftware_shared::FromStatic;

const ASSET_APPLY_TICKS: [u16; 5] = [1, 10, 30, 60, 120];
const ASSET_REAPPLY_INTERVAL_TICKS: u16 = 120;
const MAX_ARENA_ACTORS: usize = 4;

#[derive(Clone, Copy)]
struct ArenaRule {
    boss: u32,
    map: i32,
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
        story: 9120,
        actors: &[],
        assets: &[15001702, 15001703],
        reenable_on_defeat: false,
    },
    ArenaRule {
        boss: 14000800,
        map: 0x0E000000,
        story: 9118,
        actors: &[14000700, 14000701, 14000710, 14000711],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 16000800,
        map: 0x10000000,
        story: 9122,
        actors: &[16000760, 16000701, 16000741],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 10000800,
        map: 0x0A000000,
        story: 9101,
        actors: &[10000706],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 12050800,
        map: 0x0C050000,
        story: 9112,
        actors: &[12050750],
        assets: &[12051500],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 21010800,
        map: 0x15010000,
        story: 9146,
        actors: &[21010701],
        assets: &[],
        reenable_on_defeat: true,
    },
    ArenaRule {
        boss: 1_252_380_800,
        map: 0x3C342600,
        story: 9130,
        actors: &[1_052_380_726, 1_052_380_706],
        assets: &[],
        reenable_on_defeat: true,
    },
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlayerState {
    pub(crate) block_id: i32,
    pub(crate) handle: FieldInsHandle,
}

pub(crate) fn snapshot_player(p: &PlayerIns) -> PlayerState {
    PlayerState {
        block_id: i32::from(p.current_block_id),
        handle: p.chr_ins.field_ins_handle,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetAction {
    Disable { log: bool },
    Enable,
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
    observed: Option<(u64, i32)>,
}

impl Rematches {
    #[cfg(test)]
    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn pending(&self) -> bool {
        self.arenas
            .iter()
            .any(|a| a.active || a.was_active || a.changed.iter().any(Option::is_some))
    }

    pub fn reset_observation(&mut self) {
        self.observed = None;
    }

    pub fn clear_on_title_screen(&mut self) {
        *self = Self::default();
    }

    fn ensure_session(&mut self, session: u64) {
        if self.session != session {
            self.clear_on_title_screen();
            self.session = session;
        }
    }

    pub fn begin_rematch(&mut self, session: u64, boss: u32) {
        if session == 0 {
            return;
        }
        let Some((i, _)) = ARENAS.iter().enumerate().find(|(_, rule)| rule.boss == boss) else {
            return;
        };
        self.ensure_session(session);
        self.arenas[i].active = true;
        self.arenas[i].was_active = true;
        self.arenas[i].asset_apply_ticks = 0;
        self.arenas[i].reapply_ticks = 0;
        crate::log_line(&format!("rematch arena cleanup started boss={boss}"));
    }

    // Reconstruct active arena cleanup after restarting the game mid-rematch
    // (even without the desktop app attached).
    pub fn reconcile(&mut self, session: u64, block: i32) {
        if session == 0 {
            return;
        }
        if self.observed == Some((session, block)) {
            return;
        }
        let Ok(mgr) = (unsafe { CSEventFlagMan::instance() }) else {
            return;
        };
        for rule in ARENAS {
            if rule.map != block {
                continue;
            }
            let (Some(completed), Some(defeated)) = (
                crate::challenge::read(mgr, rule.story),
                crate::challenge::read(mgr, rule.boss),
            ) else {
                continue;
            };
            if completed && !defeated {
                self.begin_rematch(session, rule.boss);
            }
        }
        self.observed = Some((session, block));
    }

    // FrameEnd only. Maintains arena prop/NPC cleanup.
    pub fn tick_world(&mut self, session: u64, player_state: Option<PlayerState>) {
        if !self.pending() {
            return;
        }
        if session != 0 && self.session != 0 && self.session != session {
            self.clear_on_title_screen();
            return;
        }
        let flags = unsafe { CSEventFlagMan::instance() }.ok();
        let cur_block = player_state.map(|p| p.block_id);
        let cur_handle = player_state.map(|p| p.handle);

        let mut world = unsafe { WorldChrMan::instance_mut() }.ok();
        for (arena, rule) in self.arenas.iter_mut().zip(ARENAS) {
            if arena.active
                && let Some(mgr) = flags
                && let Some(defeated) = crate::challenge::read(mgr, rule.boss)
            {
                arena.active = !defeated;
            }
            let in_map = cur_block == Some(rule.map);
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
            assert!((9100..9200).contains(&rule.story));
        }
    }

    #[test]
    fn rematch_hides_only_post_fight_entities_and_restores_them() {
        for (i, rule) in ARENAS.iter().enumerate() {
            if rule.actors.is_empty() {
                continue;
            }
            let mut state = Rematches::default();
            state.begin_rematch(42, rule.boss);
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
        // Bosses without post-fight arena cleanup do not activate continuous work.
        rb.rematches.begin_rematch(42, 1042360800);
        assert!(!rb.rematches.pending());
        assert!(!rb.has_continuous_work());

        rb.rematches.begin_rematch(42, 15000800);
        assert!(rb.has_continuous_work());
        assert!(rb.rematches.pending());

        // Switching characters clears previous rematch state cleanly.
        rb.rematches.begin_rematch(43, 16000800);
        assert_eq!(rb.rematches.session(), 43);
        assert!(!rb.rematches.arenas[0].active);
        assert!(rb.rematches.arenas[2].active);

        rb.rematches.clear_on_title_screen();
        assert!(!rb.rematches.pending());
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
