use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use eldenring::cs::{
    AtkParam_Npc, AtkParam_Pc, CSBulletManager, EzDrawFillMode, FieldInsHandle, FieldInsType,
    PlayerIns, RendMan, SoloParamRepository, WorldChrMan,
};
use eldenring::position::HavokPosition;
use fromsoftware_shared::{F32Vector4, FromStatic};

use er_protocol::parry_display as flags;
mod trace;
use crate::aob;
use crate::patch;
use crate::rollback::RollbackManager;
pub(crate) use trace::start_writer;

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
const COLOR_INTERCEPT: F32Vector4 = F32Vector4(0.72, 0.38, 1.0, 0.90);
const COLOR_PLAYER_PARRY: F32Vector4 = F32Vector4(0.10, 0.90, 0.95, 0.85);

const COLOR_UNKNOWN: F32Vector4 = F32Vector4(0.65, 0.67, 0.70, 0.55);
const COLOR_WINDOW: F32Vector4 = F32Vector4(0.2, 0.95, 0.5, 0.85);
static DISPLAY: AtomicU8 = AtomicU8::new(flags::PRACTICE);

pub(crate) fn display() -> u8 {
    DISPLAY.load(Ordering::Acquire)
}

pub(crate) fn set_display(mask: u8) {
    DISPLAY.store(mask, Ordering::Release);
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static FULL_FRAME_ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitboxKind {
    ParryableEnemy,
    UnparryableEnemy,
    PlayerParry,
    Intercept,
    Unknown,
}

pub(crate) fn can_parry_assist() -> bool {
    aob::addresses().is_some_and(|a| a.damage_manager != 0)
}

pub fn set_enabled(enabled: bool, rollback: &mut RollbackManager) {
    ENABLED.store(enabled, Ordering::Release);
    rollback.parry_assist_active = enabled;
}

pub fn set_full_frame_enabled(enabled: bool, rollback: &mut RollbackManager) -> Result<(), String> {
    patch::set_full_frame_parry_hook(enabled, rollback)?;
    FULL_FRAME_ENABLED.store(enabled, Ordering::Release);
    rollback.full_frame_parry_active = enabled;
    Ok(())
}

pub fn rollback_all(rollback: &mut RollbackManager) {
    set_enabled(false, rollback);
    set_display(flags::PRACTICE);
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
    atk_id % 1000 == 591 || matches!(atk_id, 46400..=46421 | 79984 | 300_000_680..=300_000_695)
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
        // Player-owned interception shapes: Carian Retaliation (2650) and Storm Wall (2655).
        if matches!(atk_id, 300_000_680 | 300_000_685) {
            return Some(HitboxKind::Intercept);
        }
        return (is_player_parry_atk(atk_id) || (player_parrying && matches!(hit_type, 0..=2)))
            .then_some(HitboxKind::PlayerParry);
    }
    if !is_target_enemy || !matches!(hit_type, 0 | 1) {
        return None;
    }
    // Color contact shapes by attack, not by the individual weapon segment.
    Some(match (is_disable_parry, owner_parryable) {
        (Some(false), _) | (_, Some(true)) => HitboxKind::ParryableEnemy,
        (Some(true), Some(false)) => HitboxKind::UnparryableEnemy,
        _ => HitboxKind::Unknown,
    })
}

fn player_shape_active(bullet: bool, forced: bool, parry_motion: bool) -> bool {
    !bullet && (forced || parry_motion)
}

fn color_for(kind: HitboxKind, mask: u8) -> Option<&'static F32Vector4> {
    let (bit, color) = match kind {
        HitboxKind::ParryableEnemy => (flags::ENEMY, &COLOR_PARRYABLE),
        HitboxKind::UnparryableEnemy => (flags::BLOCKED, &COLOR_UNPARRYABLE),
        HitboxKind::PlayerParry => (flags::PLAYER, &COLOR_PLAYER_PARRY),
        HitboxKind::Intercept => (flags::INTERCEPT, &COLOR_INTERCEPT),
        HitboxKind::Unknown => (flags::UNKNOWN, &COLOR_UNKNOWN),
    };
    (mask & bit != 0).then_some(color)
}

// DrawNode_A8 passes the entire transform to the sphere renderer (0x522390).
// Its first three rows encode orientation, translation lives at +0x30.
fn translation(mat: &[[f32; 4]; 4]) -> [f32; 3] {
    [mat[3][0], mat[3][1], mat[3][2]]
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
    let bottom = translation(&mat);
    let top = [
        dx * mat[0][0] + dy * mat[1][0] + dz * mat[2][0] + mat[3][0],
        dx * mat[0][1] + dy * mat[1][1] + dz * mat[2][1] + mat[3][1],
        dx * mat[0][2] + dy * mat[1][2] + dz * mat[2][2] + mat[3][2],
    ];
    (bottom, top)
}

fn closest_radius(radius: f32, entries: [f32; 16]) -> Option<f32> {
    entries
        .into_iter()
        .filter(|r| r.is_finite() && *r > 0.0)
        .min_by(|a, b| (a - radius).abs().total_cmp(&(b - radius).abs()))
}

fn vec3_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn current_anim(chr: &eldenring::cs::ChrIns) -> i32 {
    let ta = &chr.modules.time_act;
    ta.anim_queue[(ta.read_idx as usize) % ta.anim_queue.len()].anim_id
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
    let mask = display();
    let player_anim = current_anim(&player.chr_ins);
    let parry_motion = is_player_in_parry_anim(player);
    let frame = (mask & flags::TRACE != 0).then(|| {
        let p = player.chr_ins.modules.physics.position;
        let enemy = target_handles[0]
            .as_ref()
            .and_then(|h| world.chr_ins_by_handle(h));
        trace::Frame::begin(
            player_anim,
            [p.0, p.1, p.2],
            player_parrying,
            full_on,
            enemy.map(current_anim),
            enemy.is_some_and(|c| c.modules.action_flag.action_modifiers_flags.parryable()),
        )
    });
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
        let mut bullet = false;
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
                if is_owned {
                    bullet = true;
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

        // A shield can create an active body shape without the forced-parry flag.
        // Never infer a projectile's purpose from its owner's animation alone.
        let kind = classify_hitbox(
            is_player,
            is_target_enemy,
            atk_id,
            hit_type,
            is_disable_parry,
            owner_parryable,
            player_shape_active(bullet, player_parrying, parry_motion),
        );
        let color = kind.and_then(|k| color_for(k, mask));
        if color.is_none() && frame.is_none() {
            node = next;
            continue;
        }
        let shape_sphere = unsafe { *((node + OFF_SHAPE_SPHERE) as *const usize) };
        let shape_capsule = unsafe { *((node + OFF_SHAPE_CAPSULE) as *const usize) };
        let mat = unsafe { *((node + OFF_TRANSFORM) as *const [[f32; 4]; 4]) };
        let geometry = if shape_cur == shape_sphere {
            let radius = unsafe { *((node + OFF_SPHERE_RADIUS) as *const f32) };
            Some((translation(&mat), None, radius))
        } else if shape_cur == shape_capsule && shape_capsule > MIN_PTR {
            let va = unsafe { *((shape_capsule + OFF_CAP_VERTEX_A) as *const [f32; 3]) };
            let vb = unsafe { *((shape_capsule + OFF_CAP_VERTEX_B) as *const [f32; 3]) };
            let radius = unsafe { *((shape_capsule + OFF_CAP_RADIUS) as *const f32) };
            let (bot, top) = transform_capsule_endpoints(va, vb, mat);
            Some((bot, Some(top), radius))
        } else {
            None
        };
        let valid = geometry.filter(|&(a, b, r)| {
            vec3_finite(a) && b.is_none_or(vec3_finite) && (0.01..=50.0).contains(&r)
        });
        if let Some(frame) = &frame {
            // Compare runtime radius against the closest positive row entry.
            // Rows can have multiple shapes. A match is corroboration, not proof of a parry.
            let param_radius = geometry.and_then(|(_, _, radius)| {
                let repo = param_repo?;
                let row = if is_player {
                    repo.get::<AtkParam_Pc>(atk_id)?
                } else {
                    repo.get::<AtkParam_Npc>(atk_id)?
                };
                closest_radius(
                    radius,
                    [
                        row.hit0_radius(),
                        row.hit1_radius(),
                        row.hit2_radius(),
                        row.hit3_radius(),
                        row.hit4_radius(),
                        row.hit5_radius(),
                        row.hit6_radius(),
                        row.hit7_radius(),
                        row.hit8_radius(),
                        row.hit9_radius(),
                        row.hit10_radius(),
                        row.hit11_radius(),
                        row.hit12_radius(),
                        row.hit13_radius(),
                        row.hit14_radius(),
                        row.hit15_radius(),
                    ],
                )
            });
            frame.record(trace::Node {
                param_radius,
                owner: if bullet {
                    "bullet"
                } else if is_player {
                    "player"
                } else {
                    "enemy"
                },
                target_idx,
                atk_id,
                hit_type,
                is_disable_parry,
                owner_parryable,
                kind,
                geometry,
                drawn: valid.is_some() && color.is_some(),
            });
        }
        if let (Some(color), Some((a, b, r))) = (color, valid) {
            ez_draw.set_color(color);
            let start = HavokPosition(a[0], a[1], a[2], 1.);
            if let Some(b) = b {
                ez_draw.draw_capsule(&HavokPosition(b[0], b[1], b[2], 1.), &start, r);
            } else {
                ez_draw.draw_sphere(&start, r);
            }
        }
        node = next;
    }

    // A separate marker indicates timing only, never a synthetic attack volume.
    if mask & flags::WINDOW == 0 {
        return;
    }
    for h in target_handles.iter().flatten() {
        if let Some(chr) = world.chr_ins_by_handle(h)
            && chr.modules.action_flag.action_modifiers_flags.parryable()
        {
            let p = chr.modules.physics.position;
            if vec3_finite([p.0, p.1, p.2]) {
                ez_draw.set_color(&COLOR_WINDOW);
                ez_draw.draw_sphere(&HavokPosition(p.0, p.1 + 1.9, p.2, 1.), 0.12);
            }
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
            Some(HitboxKind::Unknown)
        );
        // Type 1 shares the attack classification.
        assert_eq!(
            classify_hitbox(false, true, 3_600_170, 1, Some(false), Some(true), false),
            Some(HitboxKind::ParryableEnemy)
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
    fn shield_shape_without_force_flag_and_unrelated_projectile() {
        let active = super::player_shape_active(false, false, is_parry_anim_id(41_000));
        assert_eq!(
            classify_hitbox(true, false, 100000, 0, None, None, active),
            Some(HitboxKind::PlayerParry)
        );
        assert_eq!(
            classify_hitbox(true, false, 100000, 1, None, None, active),
            Some(HitboxKind::PlayerParry)
        );
        let bullet = super::player_shape_active(true, true, true);
        assert_eq!(
            classify_hitbox(true, false, 100000, 0, None, None, bullet),
            None
        );
        assert_eq!(
            classify_hitbox(true, false, 300_000_690, 0, None, None, bullet),
            Some(HitboxKind::PlayerParry)
        );
    }

    #[test]
    fn both_intercepts_share_purple_and_leave_melee_cyan() {
        use super::{COLOR_INTERCEPT, COLOR_PLAYER_PARRY, color_for, flags};
        for mask in [flags::PRACTICE, flags::ANALYSIS] {
            for id in [300_000_680, 300_000_685] {
                let kind = classify_hitbox(true, false, id, 0, None, None, false).unwrap();
                assert_eq!(kind, HitboxKind::Intercept);
                assert_eq!(color_for(kind, mask).unwrap().0, COLOR_INTERCEPT.0);
                assert!(color_for(kind, mask & !flags::INTERCEPT).is_none());
                assert!(color_for(kind, mask & !flags::PLAYER).is_some());
            }
            for id in [3_100_591, 300_000_690] {
                let kind = classify_hitbox(true, false, id, 0, None, None, true).unwrap();
                assert_eq!(kind, HitboxKind::PlayerParry);
                assert_eq!(
                    color_for(kind, mask & !flags::INTERCEPT).unwrap().0,
                    COLOR_PLAYER_PARRY.0
                );
            }
        }
    }

    #[test]
    fn practice_hides_blocked_and_missing_parameters() {
        for kind in [HitboxKind::UnparryableEnemy, HitboxKind::Unknown] {
            assert!(super::color_for(kind, super::flags::PRACTICE).is_none());
            assert!(super::color_for(kind, super::flags::ANALYSIS).is_some());
        }
        let mut entries = [0.; 16];
        assert_eq!(super::closest_radius(1., entries), None);
        entries[2] = 1.5;
        entries[15] = 0.8;
        assert_eq!(super::closest_radius(0.81, entries), Some(0.8));
    }

    #[test]
    fn same_attack_has_consistent_guidance() {
        for t in [0, 1] {
            assert_eq!(
                classify_hitbox(false, true, 3150100, t, Some(false), Some(false), false),
                Some(HitboxKind::ParryableEnemy)
            );
        }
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
        assert_eq!(super::translation(&rot_z90), [1., 2., 3.]);
        let (bot, top) = transform_capsule_endpoints([1.0, 0.0, 0.0], [3.0, 0.0, 0.0], rot_z90);
        assert_eq!(bot, [1.0, 2.0, 3.0]);
        assert_eq!(top, [1.0, 4.0, 3.0]);
    }
}
