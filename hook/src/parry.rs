use std::sync::atomic::{AtomicBool, Ordering};

use eldenring::cs::{
    AtkParam_Npc, CSBulletManager, EzDrawFillMode, FieldInsHandle, FieldInsType, PlayerIns,
    RendMan, SoloParamRepository, WorldChrMan,
};
use eldenring::position::HavokPosition;
use fromsoftware_shared::{F32Vector4, FromStatic};

use crate::aob;
use crate::patch;
use crate::rollback::RollbackManager;

// Verified AttackHitboxNode layout (eldenring.exe 2.7.2.0, 0x527280 / 0x521930).
const OFF_SHAPE_CUR: usize = 0x08;
const OFF_SHAPE_SPHERE: usize = 0x10;
const OFF_SHAPE_CAPSULE: usize = 0x18;
const OFF_OWNER_HANDLE: usize = 0x30;
const OFF_ATK_PARAM_ID: usize = 0x78;
const OFF_SPHERE_RADIUS: usize = 0x88;
const OFF_HIT_TYPE: usize = 0x8C;
const OFF_ACTIVE_STATE: usize = 0x19C;
const OFF_TRANSFORM: usize = 0x1A0;
const OFF_NEXT_NODE: usize = 0x2F0;

// Verified hkpCapsuleShape offsets (0x521A60..0x521B5A).
const OFF_CAP_RADIUS: usize = 0x20;
const OFF_CAP_VERTEX_A: usize = 0x60;
const OFF_CAP_VERTEX_B: usize = 0x70;

const MAX_HITBOX_NODES: usize = 512;
const MIN_PTR: usize = 0x10000;

const COLOR_PARRYABLE: F32Vector4 = F32Vector4(1.0, 0.85, 0.10, 0.90);
const COLOR_UNPARRYABLE: F32Vector4 = F32Vector4(0.95, 0.25, 0.25, 0.50);
const COLOR_PLAYER_PARRY: F32Vector4 = F32Vector4(0.10, 0.90, 0.95, 0.85);

static ENABLED: AtomicBool = AtomicBool::new(false);
static FULL_FRAME_ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitboxKind {
    ParryableEnemy,
    UnparryableEnemy,
    PlayerParry,
}

pub(crate) fn can_parry_assist() -> bool {
    aob::addresses().is_some_and(|a| a.damage_manager != 0)
}

pub fn set_enabled(enabled: bool, rollback: &mut RollbackManager) {
    ENABLED.store(enabled, Ordering::Release);
    rollback.parry_assist_active = enabled;
}

pub fn set_full_frame_enabled(
    enabled: bool,
    rollback: &mut RollbackManager,
) -> Result<(), String> {
    patch::set_full_frame_parry_hook(enabled, rollback)?;
    FULL_FRAME_ENABLED.store(enabled, Ordering::Release);
    rollback.full_frame_parry_active = enabled;
    Ok(())
}

pub fn rollback_all(rollback: &mut RollbackManager) {
    set_enabled(false, rollback);
    FULL_FRAME_ENABLED.store(false, Ordering::Release);
    rollback.full_frame_parry_active = false;
    let _ = patch::set_full_frame_parry_hook(false, rollback);
}

/// Matches shield & weapon parry animations (a692..a699 AoW TAEs and local 41000..=41999).
pub(crate) fn is_parry_anim_id(anim_id: i32) -> bool {
    if anim_id <= 0 {
        return false;
    }
    let cat = anim_id / 1_000_000;
    let local = anim_id % 1_000_000;
    matches!(cat, 692 | 693 | 695 | 696 | 697 | 698 | 699) || (41000..=41999).contains(&local)
}

fn is_player_parry_atk(atk_id: u32) -> bool {
    atk_id % 1000 == 591
        || matches!(atk_id, 46400..=46421 | 79984 | 300_000_680..=300_000_695)
}

fn classify_hitbox(
    is_player: bool,
    is_target_enemy: bool,
    atk_id: u32,
    hit_type: u32,
    is_disable_parry: Option<bool>,
    owner_parryable: Option<bool>,
    player_parrying: bool,
) -> Option<HitboxKind> {
    if is_player {
        return (is_player_parry_atk(atk_id) || (player_parrying && (hit_type == 0 || hit_type == 2)))
            .then_some(HitboxKind::PlayerParry);
    }
    if is_target_enemy {
        return match hit_type {
            1 => Some(HitboxKind::UnparryableEnemy),
            0 => {
                if is_disable_parry == Some(false) || owner_parryable == Some(true) {
                    Some(HitboxKind::ParryableEnemy)
                } else {
                    Some(HitboxKind::UnparryableEnemy)
                }
            }
            _ => None,
        };
    }
    None
}

/// Exact engine capsule endpoint transform from `DrawNode_A8` (`0x521A60..0x521B5A`).
fn transform_capsule_endpoints(
    vertex_a: [f32; 3],
    vertex_b: [f32; 3],
    mat: [[f32; 4]; 4],
) -> ([f32; 3], [f32; 3]) {
    let dx = vertex_b[0] - vertex_a[0];
    let dy = vertex_b[1] - vertex_a[1];
    let dz = vertex_b[2] - vertex_a[2];
    let bottom = [mat[3][0], mat[3][1], mat[3][2]];
    let top = [
        dx * mat[0][0] + dy * mat[1][0] + dz * mat[2][0] + mat[3][0],
        dx * mat[0][1] + dy * mat[1][1] + dz * mat[2][1] + mat[3][1],
        dx * mat[0][2] + dy * mat[1][2] + dz * mat[2][2] + mat[3][2],
    ];
    (bottom, top)
}

fn vec3_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn is_player_in_parry_anim(player: &PlayerIns) -> bool {
    let ta = &player.chr_ins.modules.time_act;
    let cur = &ta.anim_queue[(ta.read_idx as usize) % ta.anim_queue.len()];
    is_parry_anim_id(cur.anim_id) && (cur.anim_length <= 0.0 || cur.play_time < cur.anim_length)
}

pub fn tick_post_physics() {
    let draw_on = ENABLED.load(Ordering::Acquire);
    let full_on = FULL_FRAME_ENABLED.load(Ordering::Acquire);
    if !draw_on && !full_on {
        return;
    }

    if full_on {
        let Ok(world_mut) = (unsafe { WorldChrMan::instance_mut() }) else {
            return;
        };
        let Some(player) = world_mut.main_player.as_deref_mut() else {
            return;
        };
        if is_player_in_parry_anim(player) {
            player
                .chr_ins
                .modules
                .action_flag
                .action_modifiers_flags
                .set_force_parry_mode(true);
        }
    }

    if !draw_on {
        return;
    }

    let Ok(world) = (unsafe { WorldChrMan::instance() }) else {
        return;
    };
    let Some(player) = world.main_player.as_deref() else {
        return;
    };
    let Ok(rend_man) = (unsafe { RendMan::instance_mut() }) else {
        return;
    };
    let Some(addrs) = aob::addresses() else {
        return;
    };
    if addrs.damage_manager == 0 {
        return;
    }
    let dm = unsafe { *(addrs.damage_manager as *const usize) };
    if dm <= MIN_PTR {
        return;
    }

    let player_handle = player.chr_ins.field_ins_handle;
    let locked = player.locked_on_enemy;
    let mut target_handles: [Option<FieldInsHandle>; 3] = [None, None, None];
    if !locked.is_empty() {
        target_handles[0] = Some(locked);
        if let Some(chr) = world.chr_ins_by_handle(&locked) {
            if let Some(mount_ptr) = chr.modules.ride.last_mounted {
                let mount_handle = unsafe { mount_ptr.as_ref().field_ins_handle };
                if !mount_handle.is_empty() && mount_handle != locked {
                    target_handles[1] = Some(mount_handle);
                }
            }
            let counter = chr.modules.ride.ride_node.pair_anim_node.counter_party;
            if !counter.is_empty() && counter != locked && target_handles[1] != Some(counter) {
                target_handles[2] = Some(counter);
            }
        }
    }

    let param_repo = unsafe { SoloParamRepository::instance() }.ok();
    let mut bullet_man = unsafe { CSBulletManager::instance_mut() }.ok();
    let ez_draw = rend_man.debug_ez_draw.as_mut();
    ez_draw.set_depth_mode(0);
    ez_draw.set_fill_mode(EzDrawFillMode::Wireframe);

    let player_parrying = player
        .chr_ins
        .modules
        .action_flag
        .action_modifiers_flags
        .force_parry_mode();
    let mut drew_player_parry = false;
    let mut drew_target_hitboxes = [false; 3];
    let mut node = unsafe { *(dm as *const usize) };
    for _ in 0..MAX_HITBOX_NODES {
        if node <= MIN_PTR {
            break;
        }
        let next = unsafe { *((node + OFF_NEXT_NODE) as *const usize) };
        let shape_cur = unsafe { *((node + OFF_SHAPE_CUR) as *const usize) };
        let handle = unsafe { *((node + OFF_OWNER_HANDLE) as *const FieldInsHandle) };
        let active_state = unsafe { *((node + OFF_ACTIVE_STATE) as *const i32) };

        if shape_cur <= MIN_PTR || handle.is_empty() || active_state >= 0 {
            node = next;
            continue;
        }

        let atk_id = unsafe { *((node + OFF_ATK_PARAM_ID) as *const u32) };
        let hit_type = unsafe { *((node + OFF_HIT_TYPE) as *const u32) };
        let mut is_player = false;
        let mut target_idx: Option<usize> = None;

        match handle.selector.field_ins_type() {
            Some(FieldInsType::Chr) => {
                if handle == player_handle {
                    is_player = true;
                } else {
                    target_idx = target_handles.iter().position(|h| *h == Some(handle));
                }
            }
            Some(FieldInsType::Bullet) => {
                // Include player-owned Golden Parry / Carian Retaliation / Storm Wall waves.
                let is_owned = bullet_man
                    .as_deref_mut()
                    .and_then(|bm| bm.bullet_ins_by_handle(&handle))
                    .is_some_and(|b| b.targeting_owner.owner_chr_handle == player_handle);
                if is_owned && (player_parrying || is_player_parry_atk(atk_id)) {
                    is_player = true;
                }
            }
            _ => {}
        }

        let is_target_enemy = target_idx.is_some();
        if !is_player && !is_target_enemy {
            node = next;
            continue;
        }

        let is_disable_parry = if is_target_enemy {
            param_repo
                .and_then(|r| r.get::<AtkParam_Npc>(atk_id))
                .map(|a| a.is_disable_parry())
        } else {
            None
        };
        let owner_parryable = if is_target_enemy {
            world
                .chr_ins_by_handle(&handle)
                .map(|c| c.modules.action_flag.action_modifiers_flags.parryable())
        } else {
            None
        };

        let Some(kind) = classify_hitbox(
            is_player,
            is_target_enemy,
            atk_id,
            hit_type,
            is_disable_parry,
            owner_parryable,
            player_parrying,
        ) else {
            node = next;
            continue;
        };

        let color = match kind {
            HitboxKind::ParryableEnemy => &COLOR_PARRYABLE,
            HitboxKind::UnparryableEnemy => &COLOR_UNPARRYABLE,
            HitboxKind::PlayerParry => &COLOR_PLAYER_PARRY,
        };
        ez_draw.set_color(color);

        let shape_sphere = unsafe { *((node + OFF_SHAPE_SPHERE) as *const usize) };
        let shape_capsule = unsafe { *((node + OFF_SHAPE_CAPSULE) as *const usize) };
        let mut drew = false;
        if shape_cur == shape_sphere {
            let center = unsafe { *((node + OFF_TRANSFORM) as *const [f32; 3]) };
            let radius = unsafe { *((node + OFF_SPHERE_RADIUS) as *const f32) };
            if vec3_finite(center) && radius.is_finite() && (0.01..=50.0).contains(&radius) {
                ez_draw.draw_sphere(&HavokPosition(center[0], center[1], center[2], 1.0), radius);
                drew = true;
            }
        } else if shape_cur == shape_capsule && shape_capsule > MIN_PTR {
            let va = unsafe { *((shape_capsule + OFF_CAP_VERTEX_A) as *const [f32; 3]) };
            let vb = unsafe { *((shape_capsule + OFF_CAP_VERTEX_B) as *const [f32; 3]) };
            let radius = unsafe { *((shape_capsule + OFF_CAP_RADIUS) as *const f32) };
            let mat = unsafe { *((node + OFF_TRANSFORM) as *const [[f32; 4]; 4]) };
            if radius.is_finite() && (0.01..=50.0).contains(&radius) {
                let (bot, top) = transform_capsule_endpoints(va, vb, mat);
                if vec3_finite(bot) && vec3_finite(top) {
                    ez_draw.draw_capsule(
                        &HavokPosition(top[0], top[1], top[2], 1.0),
                        &HavokPosition(bot[0], bot[1], bot[2], 1.0),
                        radius,
                    );
                    drew = true;
                }
            }
        }

        if drew {
            if kind == HitboxKind::PlayerParry {
                drew_player_parry = true;
            } else if let Some(ti) = target_idx {
                drew_target_hitboxes[ti] = true;
            }
        }

        node = next;
    }

    // Highlight pre-impact SET_PARRYABLE_WINDOW frames on locked-on enemies (e.g. Godrick Sword Soldiers).
    for (idx, maybe_h) in target_handles.iter().enumerate() {
        if drew_target_hitboxes[idx] {
            continue;
        }
        if let Some(h) = maybe_h
            && let Some(chr) = world.chr_ins_by_handle(h)
            && chr.modules.action_flag.action_modifiers_flags.parryable()
        {
            let p = chr.modules.physics.position;
            if vec3_finite([p.0, p.1, p.2]) {
                ez_draw.set_color(&COLOR_PARRYABLE);
                ez_draw.draw_capsule(
                    &HavokPosition(p.0, p.1 + 1.6, p.2, 1.0),
                    &HavokPosition(p.0, p.1 + 0.3, p.2, 1.0),
                    0.55,
                );
            }
        }
    }

    if !drew_player_parry && player_parrying {
        let p = player.chr_ins.modules.physics.position;
        if vec3_finite([p.0, p.1, p.2]) {
            ez_draw.set_color(&COLOR_PLAYER_PARRY);
            ez_draw.draw_sphere(&HavokPosition(p.0, p.1 + 1.0, p.2, 1.0), 0.9);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HitboxKind, classify_hitbox, is_parry_anim_id, is_player_parry_atk,
        transform_capsule_endpoints,
    };

    #[test]
    fn recognizes_parry_anims_and_player_parry_atks() {
        assert!(is_parry_anim_id(692_040_000));
        assert!(is_parry_anim_id(693_040_010));
        assert!(is_parry_anim_id(695_040_000));
        assert!(is_parry_anim_id(697_040_000));
        assert!(is_parry_anim_id(699_040_000));
        assert!(is_parry_anim_id(41_000));
        assert!(is_parry_anim_id(41_099));
        assert!(is_parry_anim_id(41_100));
        assert!(is_parry_anim_id(41_200));
        assert!(is_parry_anim_id(41_999));
        assert!(!is_parry_anim_id(0));
        assert!(!is_parry_anim_id(30_000));
        assert!(!is_parry_anim_id(20_000));

        assert!(is_player_parry_atk(3_100_591));
        assert!(is_player_parry_atk(200_591));
        assert!(is_player_parry_atk(300_000_690));
        assert!(is_player_parry_atk(46_400));
        assert!(is_player_parry_atk(79_984));
        assert!(!is_player_parry_atk(100_000));
        assert!(!is_player_parry_atk(200_000));
    }

    #[test]
    fn classifies_enemy_and_player_hitboxes() {
        // Night's Cavalry contact-parry: is_disable_parry=false even when owner_parryable=false.
        assert_eq!(
            classify_hitbox(false, true, 3_150_100, 0, Some(false), Some(false), false),
            Some(HitboxKind::ParryableEnemy)
        );
        // Standard humanoid/knight TAE parry window: owner_parryable=true with default is_disable_parry=true.
        assert_eq!(
            classify_hitbox(false, true, 4_382_100, 0, Some(true), Some(true), false),
            Some(HitboxKind::ParryableEnemy)
        );
        // Horse/unparryable slam.
        assert_eq!(
            classify_hitbox(false, true, 3_160_120, 0, Some(true), Some(false), false),
            Some(HitboxKind::UnparryableEnemy)
        );
        assert_eq!(
            classify_hitbox(false, true, 3_160_120, 0, None, Some(false), false),
            Some(HitboxKind::UnparryableEnemy)
        );
        // Grabs/throws stay unparryable even if owner_parryable is set.
        assert_eq!(
            classify_hitbox(false, true, 3_600_170, 1, Some(false), Some(true), false),
            Some(HitboxKind::UnparryableEnemy)
        );
        assert_eq!(
            classify_hitbox(false, true, 3_600_170, 2, Some(false), Some(true), false),
            None
        );
        // Classic Medium Shield parry (3100591) lights up cyan even without force_parry_mode.
        assert_eq!(
            classify_hitbox(true, false, 3_100_591, 0, None, Some(false), false),
            Some(HitboxKind::PlayerParry)
        );
        assert_eq!(
            classify_hitbox(true, false, 300_000_690, 0, None, Some(false), false),
            Some(HitboxKind::PlayerParry)
        );
        // Normal player swings must not flash cyan when not parrying.
        assert_eq!(
            classify_hitbox(true, false, 100_000, 2, None, Some(false), false),
            None
        );
        assert_eq!(
            classify_hitbox(true, false, 100_000, 0, Some(false), Some(false), false),
            None
        );
        // Player parry active frames light up cyan on hit_type 0 and 2.
        assert_eq!(
            classify_hitbox(true, false, 100_000, 2, None, Some(true), true),
            Some(HitboxKind::PlayerParry)
        );
        assert_eq!(
            classify_hitbox(true, false, 100_000, 0, None, Some(true), true),
            Some(HitboxKind::PlayerParry)
        );
        assert_eq!(
            classify_hitbox(false, false, 3_150_100, 0, Some(false), Some(true), true),
            None
        );
    }

    #[test]
    fn transforms_capsule_endpoints_accurately() {
        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [10.0, 20.0, 30.0, 1.0],
        ];
        let (bot, top) = transform_capsule_endpoints([0.0, 1.0, 0.0], [0.0, 3.0, 0.5], identity);
        assert_eq!(bot, [10.0, 20.0, 30.0]);
        assert_eq!(top, [10.0, 22.0, 30.5]);

        // 90 deg rotation around Z: local +X -> world +Y.
        let rot_z90 = [
            [0.0, 1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [1.0, 2.0, 3.0, 1.0],
        ];
        let (bot, top) = transform_capsule_endpoints([1.0, 0.0, 0.0], [3.0, 0.0, 0.0], rot_z90);
        assert_eq!(bot, [1.0, 2.0, 3.0]);
        assert_eq!(top, [1.0, 4.0, 3.0]);
    }
}
