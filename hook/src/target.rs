use eldenring::cs::{
    ChrInsModuleContainer, ChrType, NpcParam, SoloParamRepository, WorldChrMan,
};
use er_protocol::TargetSnapshot;
use fromsoftware_shared::FromStatic;

#[cfg(feature = "hud-study")]
#[path = "hud_study.rs"]
pub(crate) mod study;

const MAX_SPEFFECT_NODES: usize = 512;

fn sanitize_mult(v: f32) -> f32 {
    if v.is_finite() && (0.0..=10.0).contains(&v) {
        v
    } else {
        1.0
    }
}

fn sanitize_nonneg(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

pub(crate) fn fold_speffect_damage_cuts(
    base: [f32; 8],
    mods: impl IntoIterator<Item = [f32; 8]>,
) -> [f32; 8] {
    let mut out = base.map(sanitize_mult);
    for m in mods {
        for i in 0..8 {
            let factor = sanitize_mult(m[i]);
            if (factor - 1.0).abs() > 1e-4 {
                out[i] *= factor;
            }
        }
    }
    out
}

pub(crate) fn compute_status_immunity(
    param_resists: [u16; 7],
    runtime_max: [i32; 7],
) -> [bool; 7] {
    let mut immune = [false; 7];
    for i in 0..7 {
        immune[i] = param_resists[i] >= 999 || runtime_max[i] <= 0;
    }
    immune
}

const _: () = {
    assert!(core::mem::offset_of!(ChrInsModuleContainer, time_act) == 0x18);
    assert!(core::mem::offset_of!(ChrInsModuleContainer, behavior) == 0x28);
};

fn read_resist_module(modules: &ChrInsModuleContainer) -> ([i32; 7], [i32; 7]) {
    let modules_base = modules as *const ChrInsModuleContainer as *const u8;
    let resist_ptr = unsafe { *(modules_base.add(0x20) as *const usize) };
    if resist_ptr <= 0x10000 {
        return ([0; 7], [0; 7]);
    }
    let mut cur = [0i32; 7];
    let mut max = [0i32; 7];
    unsafe {
        let cur_ptr = (resist_ptr + 0x10) as *const i32;
        let max_ptr = (resist_ptr + 0x2C) as *const i32;
        for i in 0..7usize {
            cur[i] = *cur_ptr.add(i);
            max[i] = *max_ptr.add(i);
        }
    }
    (cur, max)
}

/// Pure read-only snapshot of the currently locked-on enemy.
/// Zero memory writes, zero new AOB scans.
pub fn sample_locked_target() -> Option<TargetSnapshot> {
    sample_target(true)
}

pub(crate) fn locked_handle() -> Option<eldenring::cs::FieldInsHandle> {
    let world = unsafe { WorldChrMan::instance() }.ok()?;
    let handle = world.main_player.as_deref()?.locked_on_enemy;
    (!handle.is_empty()).then_some(handle)
}

pub(crate) fn sample_target(dynamic: bool) -> Option<TargetSnapshot> {
    let world = unsafe { WorldChrMan::instance() }.ok()?;
    let player = world.main_player.as_deref()?;
    if player.locked_on_enemy.is_empty() {
        return None;
    }

    let target = world.chr_ins_by_handle(&player.locked_on_enemy)?;
    let data = &target.modules.data;
    if data.max_hp <= 0 {
        return None;
    }

    let sa = &target.modules.super_armor;
    let stagger = sanitize_nonneg(sa.sa_durability);
    let max_stagger = sanitize_nonneg(sa.sa_durability_max);
    let stagger_recover_time = sanitize_nonneg(sa.recover_time);

    let (status_cur, status_max) = read_resist_module(&target.modules);

    let npc = u32::try_from(target.npc_param_id)
        .ok()
        .and_then(|param_id| {
            let repo = unsafe { SoloParamRepository::instance() }.ok()?;
            repo.get::<NpcParam>(param_id)
        });

    let (base_damage_mults, param_resists) = match npc {
        Some(npc) => (
            [
                npc.neutral_damage_cut_rate(),
                npc.slash_damage_cut_rate(),
                npc.blow_damage_cut_rate(),
                npc.thrust_damage_cut_rate(),
                npc.magic_damage_cut_rate(),
                npc.fire_damage_cut_rate(),
                npc.thunder_damage_cut_rate(),
                npc.dark_damage_cut_rate(),
            ]
            .map(sanitize_mult),
            [
                npc.resist_poison(),
                npc.resist_desease(),
                npc.resist_blood(),
                npc.resist_curse(),
                npc.resist_freeze(),
                npc.resist_sleep(),
                npc.resist_madness(),
            ],
        ),
        None => ([1.0; 8], [0; 7]),
    };

    // Fold active SpEffect damage_cut_rate modifiers over NPC_PARAM_ST base.
    #[cfg(feature = "hud-study")]
    let mut trace = study::Sample::new();
    let damage_mults = if dynamic {
        let speffect_mods = target
            .special_effect
            .entries()
            .take(MAX_SPEFFECT_NODES)
            .filter_map(|entry| {
                #[cfg(feature = "hud-study")]
                {
                    trace.visited += 1;
                }
                let ptr = entry.param_data?;
                if (ptr.as_ptr() as usize) <= 0x10000 {
                    return None;
                }
                let sp = unsafe { ptr.as_ref() };
                let rates = [
                    sp.neutral_damage_cut_rate(),
                    sp.slash_damage_cut_rate(),
                    sp.blow_damage_cut_rate(),
                    sp.thrust_damage_cut_rate(),
                    sp.magic_damage_cut_rate(),
                    sp.fire_damage_cut_rate(),
                    sp.thunder_damage_cut_rate(),
                    sp.dark_damage_cut_rate(),
                ];
                #[cfg(feature = "hud-study")]
                trace.observe(entry.param_id, sp.state_info(), rates);
                Some(rates)
            });
        fold_speffect_damage_cuts(base_damage_mults, speffect_mods)
    } else {
        base_damage_mults
    };

    let status_immune = compute_status_immunity(param_resists, status_max);
    let is_common_enemy = matches!(target.chr_type, ChrType::Npc);

    let snapshot = TargetSnapshot {
        hp: data.hp,
        max_hp: data.max_hp,
        fp: data.fp,
        max_fp: data.max_fp,
        stamina: data.stamina,
        max_stamina: data.max_stamina,
        stagger,
        max_stagger,
        stagger_recover_time,
        damage_mults,
        base_damage_mults,
        status_cur,
        status_max,
        status_immune,
        is_common_enemy,
    };
    #[cfg(feature = "hud-study")]
    if dynamic {
        trace.submit(target.npc_param_id, sa.poise_broken_state, &snapshot);
    }
    Some(snapshot)
}

#[cfg(test)]
mod tests {
    use super::{compute_status_immunity, fold_speffect_damage_cuts};

    #[test]
    fn folds_speffect_damage_cut_rates_accurately() {
        let base = [0.9, 0.9, 0.9, 0.9, 0.8, 1.0, 0.8, 0.6];
        // Neutral modifier leaves values untouched.
        assert_eq!(fold_speffect_damage_cuts(base, [[1.0; 8]]), base);

        // Crystalian-like shell resists std/slash/pierce heavily, leaves strike intact.
        let shell = [0.1, 0.1, 1.0, 0.1, 0.1, 0.1, 0.1, 0.1];
        let wet = [1.0, 1.0, 1.0, 1.0, 1.0, 0.9, 1.1, 1.0];
        let eff = fold_speffect_damage_cuts(base, [shell, wet]);
        assert!((eff[0] - 0.09).abs() < 1e-5);
        assert!((eff[2] - 0.9).abs() < 1e-5);
        assert!((eff[5] - 0.09).abs() < 1e-5);
        assert!((eff[6] - 0.088).abs() < 1e-5);

        // Invalid modifiers are sanitized to 1.0.
        let bad = [
            f32::NAN,
            f32::INFINITY,
            -1.0,
            999.0,
            1.0,
            1.0,
            1.0,
            1.0,
        ];
        assert_eq!(fold_speffect_damage_cuts(base, [bad]), base);
    }

    #[test]
    fn double_checks_status_immunity() {
        let param_resists = [300, 999, 420, 100, 0, 500, 1200];
        let runtime_max = [300, 999, 0, 250, -5, 500, 100];
        assert_eq!(
            compute_status_immunity(param_resists, runtime_max),
            [false, true, true, false, true, false, true]
        );
    }
}
