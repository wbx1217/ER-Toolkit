use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use eldenring::cs::{ActionButtonParam, SoloParamRepository};
use er_protocol::pickup_mask;
use fromsoftware_shared::FromStatic;
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::aob;
use crate::log_line;
use crate::patch;
use crate::rollback::RollbackManager;

const PICKUP_RELOC_OFF: usize = 0x200;
const RELOCATE_LEN: usize = 16;

// First 16 bytes of CSActionButtonManImp::ExecActionButton (RVA 0xA64680 on 2.7.2.0):
// mov rax, rsp; push rbp; push r12..r15; lea rbp, [rax-0x37]
const ORIG_EXEC_AB_PROLOGUE: [u8; RELOCATE_LEN] = [
    0x48, 0x8B, 0xC4, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8D, 0x68, 0xC9,
];

// Wall-embedded mine smithing stones (AEG 99860..99879) use generic ActionButtonParam 7800/7850
// (and DLC 207800/207850); 7823/7824/7873/7874 are tunnel crystal buds.
const MINE_STONE_IDS: &[u32] = &[7800, 7823, 7824, 7850, 7873, 7874, 207800, 207850];

// Strictly ascending, pairwise disjoint ActionButtonParam categories.
// Chests (4300) and Graces (6100/6101) are intentionally excluded.
const MATERIAL_IDS: &[u32] = &[
    7800, 7810, 7811, 7812, 7813, 7814, 7815, 7816, 7817, 7818, 7819, 7820, 7821, 7822, 7823, 7824,
    7825, 7826, 7827, 7828, 7850, 7860, 7861, 7862, 7863, 7864, 7865, 7866, 7867, 7868, 7869, 7870,
    7871, 7872, 7873, 7874, 7875, 7876, 7877, 7878, 207800, 207810, 207811, 207812, 207813, 207814,
    207815, 207816, 207817, 207818, 207819, 207820, 207821, 207822, 207823, 207824, 207825, 207826,
    207827, 207828, 207829, 207830, 207831, 207832, 207833, 207834, 207835, 207836, 207837, 207838,
    207839, 207840, 207841, 207842, 207843, 207844, 207850, 207860, 207861, 207862, 207863, 207864,
    207865, 207866, 207867, 207868, 207869, 207870, 207871, 207872, 207873, 207874, 207875, 207876,
    207877, 207878, 207879, 207880, 207881, 207882, 207883, 207884, 207885, 207886, 207887, 207888,
    207889, 207890, 207891, 207892, 207893, 207894,
];
const ENEMY_DROP_IDS: &[u32] = &[4100];
const WORLD_ITEM_IDS: &[u32] = &[
    4000, 4110, 4200, 4201, 4202, 4250, 4251, 4252, 4253, 4260, 4261, 4270, 4280, 4350, 6361, 9532,
    209210, 209524,
];
const LOST_RUNE_IDS: &[u32] = &[1000];

static RELOCATED_EXEC_AB: AtomicUsize = AtomicUsize::new(0);
static AUTO_PICKUP_ACTIVE: AtomicBool = AtomicBool::new(false);
static AUTO_PICKUP_SKIP_MINE: AtomicBool = AtomicBool::new(false);
static AUTO_PICKUP_MASK: AtomicU8 = AtomicU8::new(pickup_mask::DEFAULT);

fn jmp_via_r11(target: u64) -> [u8; 13] {
    // Jump back via r11 so rax (= entry rsp set by the relocated prologue) is preserved.
    let mut bytes = [0u8; 13];
    bytes[..2].copy_from_slice(&[0x49, 0xBB]);
    bytes[2..10].copy_from_slice(&target.to_le_bytes());
    bytes[10..].copy_from_slice(&[0x41, 0xFF, 0xE3]);
    bytes
}

fn entry_jmp_via_rax(target: u64) -> [u8; RELOCATE_LEN] {
    let mut bytes = [0x90u8; RELOCATE_LEN];
    bytes[..2].copy_from_slice(&[0x48, 0xB8]);
    bytes[2..10].copy_from_slice(&target.to_le_bytes());
    bytes[10..12].copy_from_slice(&[0xFF, 0xE0]);
    bytes
}

fn decide_pickup(active: bool, mask: u8, skip_mine: bool, id: u32) -> i32 {
    if !active || mask == 0 {
        return 0;
    }
    if (mask & pickup_mask::MATERIALS) != 0 && MATERIAL_IDS.binary_search(&id).is_ok() {
        return i32::from(!(skip_mine && MINE_STONE_IDS.binary_search(&id).is_ok()));
    }
    if (mask & pickup_mask::ENEMY_DROPS) != 0 && ENEMY_DROP_IDS.binary_search(&id).is_ok() {
        return 1;
    }
    if (mask & pickup_mask::WORLD_ITEMS) != 0 && WORLD_ITEM_IDS.binary_search(&id).is_ok() {
        return 1;
    }
    if (mask & pickup_mask::LOST_RUNES) != 0 && LOST_RUNE_IDS.binary_search(&id).is_ok() {
        return 1;
    }
    0
}

/// Only scale interaction range for enabled materials (minus skipped mine stones) and enemy drops;
/// world items and lost runes always stay at vanilla 1x so nothing is pulled through walls.
fn should_scale_range(active: bool, mask: u8, skip_mine: bool, id: u32) -> bool {
    if !active {
        return false;
    }
    if (mask & pickup_mask::MATERIALS) != 0 && MATERIAL_IDS.binary_search(&id).is_ok() {
        return !(skip_mine && MINE_STONE_IDS.binary_search(&id).is_ok());
    }
    (mask & pickup_mask::ENEMY_DROPS) != 0 && ENEMY_DROP_IDS.binary_search(&id).is_ok()
}

extern "C" fn pickup_filter(this_ptr: *const u8, id: u32, _r8: usize, disable_flag: u8) -> i32 {
    if disable_flag != 0 || this_ptr.is_null() {
        return 0;
    }
    // Mirrors sub_140A656D0: skip auto-trigger while action buttons are globally suppressed.
    if unsafe { *this_ptr.add(0x85) } != 0 {
        return 0;
    }
    decide_pickup(
        AUTO_PICKUP_ACTIVE.load(Ordering::Relaxed),
        AUTO_PICKUP_MASK.load(Ordering::Relaxed),
        AUTO_PICKUP_SKIP_MINE.load(Ordering::Relaxed),
        id,
    )
}

unsafe extern "C" {
    fn pickup_trampoline();
}

std::arch::global_asm!(
    r#"
.global pickup_trampoline
pickup_trampoline:
    push    rbp
    mov     rbp, rsp
    sub     rsp, 0x80

    mov     [rsp + 0x20], rcx
    mov     [rsp + 0x28], rdx
    mov     [rsp + 0x30], r8
    mov     [rsp + 0x38], r9
    movups  [rsp + 0x40], xmm0
    movups  [rsp + 0x50], xmm1
    movups  [rsp + 0x60], xmm2
    movups  [rsp + 0x70], xmm3

    call    {filter}
    test    eax, eax
    jnz     2f

    mov     rcx, [rsp + 0x20]
    mov     rdx, [rsp + 0x28]
    mov     r8,  [rsp + 0x30]
    mov     r9,  [rsp + 0x38]
    movups  xmm0, [rsp + 0x40]
    movups  xmm1, [rsp + 0x50]
    movups  xmm2, [rsp + 0x60]
    movups  xmm3, [rsp + 0x70]
    mov     rsp, rbp
    pop     rbp

    mov     r11, [rip + {relocated}]
    jmp     r11

2:
    mov     rsp, rbp
    pop     rbp
    mov     eax, 1
    ret
"#,
    filter = sym pickup_filter,
    relocated = sym RELOCATED_EXEC_AB,
);

pub(crate) fn can_auto_pickup(rollback: &RollbackManager) -> bool {
    if rollback.orig_pickup_hook.is_some() {
        return true;
    }
    let Some(addrs) = aob::addresses() else {
        return false;
    };
    if addrs.exec_action_button == 0 {
        return false;
    }
    let actual =
        unsafe { std::slice::from_raw_parts(addrs.exec_action_button as *const u8, RELOCATE_LEN) };
    actual == ORIG_EXEC_AB_PROLOGUE
}

pub(crate) fn install_hook(rollback: &mut RollbackManager) -> Result<(), String> {
    if rollback.orig_pickup_hook.is_some() {
        return Ok(());
    }
    let addrs = aob::addresses().ok_or_else(|| "功能初始化失败".to_string())?;
    let entry = addrs.exec_action_button;
    if entry == 0 {
        return Err("当前游戏版本暂不支持自动拾取".into());
    }
    let actual = unsafe { std::slice::from_raw_parts(entry as *const u8, RELOCATE_LEN) };
    if actual != ORIG_EXEC_AB_PROLOGUE {
        log_line(&format!("auto pickup prologue mismatch: {actual:02X?}"));
        return Err("自动拾取校验失败（可能与其他 Mod 冲突）".into());
    }
    let tramp = patch::get_or_alloc_trampoline(addrs.module_base, entry)
        .ok_or_else(|| "自动拾取初始化失败".to_string())?;
    let reloc_addr = tramp + PICKUP_RELOC_OFF;
    let mut reloc = [0u8; RELOCATE_LEN + 13];
    reloc[..RELOCATE_LEN].copy_from_slice(&ORIG_EXEC_AB_PROLOGUE);
    reloc[RELOCATE_LEN..].copy_from_slice(&jmp_via_r11((entry + RELOCATE_LEN) as u64));
    unsafe {
        std::ptr::copy_nonoverlapping(reloc.as_ptr(), reloc_addr as *mut u8, reloc.len());
        let _ = FlushInstructionCache(
            GetCurrentProcess(),
            Some(reloc_addr as *const c_void),
            reloc.len(),
        );
    }
    RELOCATED_EXEC_AB.store(reloc_addr, Ordering::Release);

    let entry_patch = entry_jmp_via_rax(pickup_trampoline as *const () as usize as u64);
    if !unsafe { patch::patch_code_bytes(entry, &entry_patch) } {
        return Err("写入自动拾取失败".into());
    }
    rollback.orig_pickup_hook = Some(entry);
    log_line(&format!("auto pickup hook installed at 0x{entry:X}"));
    Ok(())
}

pub(crate) fn uninstall_hook(rollback: &mut RollbackManager) {
    AUTO_PICKUP_ACTIVE.store(false, Ordering::Release);
    if rollback.orig_pickup_hook.is_some()
        && crate::rollback::restore_original(&mut rollback.orig_pickup_hook, |entry| unsafe {
            patch::patch_code_bytes(entry, &ORIG_EXEC_AB_PROLOGUE)
        })
    {
        log_line("auto pickup hook uninstalled");
    }
}

pub(crate) fn sync_ranges(rollback: &mut RollbackManager) -> bool {
    rollback.pickup_ranges_restore_pending = true;
    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else {
        return false;
    };
    if rollback.orig_pickup_ranges.is_empty() && rollback.auto_pickup_active {
        // Capture only MATERIAL_IDS + ENEMY_DROP_IDS so world items and lost runes stay untouched at 1x.
        let mut captured = Vec::with_capacity(MATERIAL_IDS.len() + ENEMY_DROP_IDS.len());
        for &id in MATERIAL_IDS.iter().chain(ENEMY_DROP_IDS.iter()) {
            if let Some(row) = repo.get::<ActionButtonParam>(id) {
                captured.push((id, row.radius(), row.height(), row.base_height_offset()));
            }
        }
        log_line(&format!(
            "auto pickup captured {} ActionButtonParam rows",
            captured.len()
        ));
        if captured.is_empty() {
            return false;
        }
        rollback.orig_pickup_ranges = captured;
    }

    let mut complete = true;
    rollback
        .orig_pickup_ranges
        .retain(|&(id, orig_r, orig_h, orig_bho)| {
            let scale = if should_scale_range(
                rollback.auto_pickup_active,
                rollback.auto_pickup_mask,
                rollback.auto_pickup_skip_mine_stones,
                id,
            ) {
                rollback.auto_pickup_range
            } else {
                1.0
            };
            if let Some(row) = repo.get_mut::<ActionButtonParam>(id) {
                row.set_radius(orig_r * scale);
                row.set_height(orig_h * scale);
                row.set_base_height_offset(orig_bho * scale);
                rollback.auto_pickup_active
            } else {
                complete = false;
                true
            }
        });
    rollback.pickup_ranges_restore_pending = !complete;
    complete
}

pub(crate) fn set_enabled(enabled: bool, rollback: &mut RollbackManager) -> Result<(), String> {
    if enabled {
        if rollback.pickup_ranges_restore_pending && !sync_ranges(rollback) {
            return Err("拾取范围正在恢复，请稍后重试".into());
        }
        install_hook(rollback)?;
        rollback.auto_pickup_active = true;
        AUTO_PICKUP_MASK.store(
            rollback.auto_pickup_mask & pickup_mask::ALL,
            Ordering::Release,
        );
        AUTO_PICKUP_SKIP_MINE.store(rollback.auto_pickup_skip_mine_stones, Ordering::Release);
        AUTO_PICKUP_ACTIVE.store(true, Ordering::Release);
        if !sync_ranges(rollback) {
            rollback.auto_pickup_active = false;
            uninstall_hook(rollback);
            sync_ranges(rollback);
            return Err("暂时无法设置拾取范围，请稍后重试".into());
        }
    } else {
        rollback.auto_pickup_active = false;
        uninstall_hook(rollback);
        if !rollback.orig_pickup_ranges.is_empty() && !sync_ranges(rollback) {
            rollback.pickup_ranges_restore_pending = true;
        }
        if rollback.orig_pickup_hook.is_some() || rollback.pickup_ranges_restore_pending {
            return Err("自动拾取未还原，请重试".into());
        }
    }
    Ok(())
}

fn clamp_range(range: f32) -> f32 {
    if range.is_finite() {
        range.clamp(1.0, 10.0)
    } else {
        2.0
    }
}

pub(crate) fn set_range(range: f32, rollback: &mut RollbackManager) {
    rollback.auto_pickup_range = clamp_range(range);
    if rollback.auto_pickup_active {
        sync_ranges(rollback);
    }
}

pub(crate) fn set_skip_mine_stones(skip: bool, rollback: &mut RollbackManager) {
    rollback.auto_pickup_skip_mine_stones = skip;
    AUTO_PICKUP_SKIP_MINE.store(skip, Ordering::Release);
    if rollback.auto_pickup_active {
        sync_ranges(rollback);
    }
}

pub(crate) fn set_mask(mask: u8, rollback: &mut RollbackManager) {
    let clean = mask & pickup_mask::ALL;
    rollback.auto_pickup_mask = clean;
    AUTO_PICKUP_MASK.store(clean, Ordering::Release);
    if rollback.auto_pickup_active {
        sync_ranges(rollback);
    }
}

pub(crate) fn rollback_all(rollback: &mut RollbackManager) {
    rollback.auto_pickup_active = false;
    rollback.auto_pickup_skip_mine_stones = false;
    rollback.auto_pickup_range = 2.0;
    rollback.auto_pickup_mask = pickup_mask::DEFAULT;
    AUTO_PICKUP_SKIP_MINE.store(false, Ordering::Release);
    AUTO_PICKUP_MASK.store(pickup_mask::DEFAULT, Ordering::Release);
    uninstall_hook(rollback);
    if !rollback.orig_pickup_ranges.is_empty() && !sync_ranges(rollback) {
        rollback.pickup_ranges_restore_pending = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_lists_are_sorted_unique_and_consistent() {
        let cats = [MATERIAL_IDS, ENEMY_DROP_IDS, WORLD_ITEM_IDS, LOST_RUNE_IDS];
        for list in cats {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
        assert!(MINE_STONE_IDS.windows(2).all(|w| w[0] < w[1]));
        for id in MINE_STONE_IDS {
            assert!(
                MATERIAL_IDS.binary_search(id).is_ok(),
                "mine stone id {id} missing from MATERIAL_IDS"
            );
        }
        for i in 0..cats.len() {
            for j in (i + 1)..cats.len() {
                for id in cats[i] {
                    assert!(
                        cats[j].binary_search(id).is_err(),
                        "duplicate id {id} across category {i} and {j}"
                    );
                }
            }
        }
    }

    #[test]
    fn decide_pickup_and_range_scaling_respect_categories() {
        let def = pickup_mask::DEFAULT;
        assert_eq!(def, pickup_mask::MATERIALS);

        // Inactive or empty mask picks nothing.
        assert_eq!(decide_pickup(false, pickup_mask::ALL, false, 7810), 0);
        assert_eq!(decide_pickup(true, 0, false, 7810), 0);

        // Default: materials only.
        assert_eq!(decide_pickup(true, def, false, 7800), 1);
        assert_eq!(decide_pickup(true, def, false, 7810), 1);
        assert_eq!(decide_pickup(true, def, false, 4100), 0);
        assert_eq!(decide_pickup(true, def, false, 4000), 0);
        assert_eq!(decide_pickup(true, def, false, 1000), 0);

        // Individual category bits.
        assert_eq!(
            decide_pickup(true, pickup_mask::ENEMY_DROPS, false, 4100),
            1
        );
        assert_eq!(
            decide_pickup(true, pickup_mask::ENEMY_DROPS, false, 4000),
            0
        );
        assert_eq!(
            decide_pickup(true, pickup_mask::WORLD_ITEMS, false, 4000),
            1
        );
        assert_eq!(
            decide_pickup(true, pickup_mask::WORLD_ITEMS, false, 4250),
            1
        );
        assert_eq!(
            decide_pickup(true, pickup_mask::WORLD_ITEMS, false, 4100),
            0
        );
        assert_eq!(decide_pickup(true, pickup_mask::LOST_RUNES, false, 1000), 1);
        assert_eq!(decide_pickup(true, pickup_mask::LOST_RUNES, false, 7810), 0);

        // skip_mine applies only to MINE_STONE_IDS inside MATERIALS.
        for &id in MINE_STONE_IDS {
            assert_eq!(decide_pickup(true, pickup_mask::ALL, false, id), 1);
            assert_eq!(decide_pickup(true, pickup_mask::ALL, true, id), 0);
            assert!(should_scale_range(true, pickup_mask::ALL, false, id));
            assert!(!should_scale_range(true, pickup_mask::ALL, true, id));
        }

        // Range scaling applies ONLY to enabled MATERIALS and ENEMY_DROPS, never WORLD_ITEMS / LOST_RUNES.
        assert!(should_scale_range(true, pickup_mask::ALL, true, 7810));
        assert!(should_scale_range(true, pickup_mask::ALL, true, 207810));
        assert!(should_scale_range(true, pickup_mask::ALL, true, 4100));
        assert!(!should_scale_range(
            true,
            pickup_mask::MATERIALS,
            false,
            4100
        ));
        assert!(!should_scale_range(true, pickup_mask::ALL, false, 4000));
        assert!(!should_scale_range(true, pickup_mask::ALL, false, 4250));
        assert!(!should_scale_range(true, pickup_mask::ALL, false, 1000));
        assert!(!should_scale_range(false, pickup_mask::ALL, false, 7810));

        // Chests and graces must never be auto-triggered even with ALL.
        assert_eq!(decide_pickup(true, pickup_mask::ALL, false, 4300), 0);
        assert_eq!(decide_pickup(true, pickup_mask::ALL, false, 6100), 0);
        assert_eq!(decide_pickup(true, pickup_mask::ALL, false, 6101), 0);
    }

    #[test]
    fn encodes_jump_stubs_correctly() {
        let target = 0x1122_3344_5566_7788u64;
        let back = jmp_via_r11(target);
        assert_eq!(&back[..2], &[0x49, 0xBB]);
        assert_eq!(&back[2..10], &target.to_le_bytes());
        assert_eq!(&back[10..], &[0x41, 0xFF, 0xE3]);

        let entry = entry_jmp_via_rax(target);
        assert_eq!(&entry[..2], &[0x48, 0xB8]);
        assert_eq!(&entry[2..10], &target.to_le_bytes());
        assert_eq!(&entry[10..12], &[0xFF, 0xE0]);
        assert_eq!(&entry[12..], &[0x90, 0x90, 0x90, 0x90]);
    }

    #[test]
    fn clamp_range_rejects_non_finite_and_bounds() {
        assert_eq!(clamp_range(f32::NAN), 2.0);
        assert_eq!(clamp_range(f32::INFINITY), 2.0);
        assert_eq!(clamp_range(0.5), 1.0);
        assert_eq!(clamp_range(20.0), 10.0);
        assert_eq!(clamp_range(3.5), 3.5);
    }
}
