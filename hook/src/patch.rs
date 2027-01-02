use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use eldenring::cs::WorldChrMan;
use er_protocol::BlockWarpTarget;
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualAlloc,
    VirtualProtect,
};
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::aob;
use crate::log_line;
use crate::rollback::{PendingBlockWarp, RollbackManager};

const ORIG_COORD_BYTES: [u8; 7] = [0x0F, 0x11, 0x80, 0xA0, 0x0A, 0x00, 0x00];
const ORIG_ANGLE_BYTES: [u8; 7] = [0x0F, 0x11, 0x80, 0xB0, 0x0A, 0x00, 0x00];
const ORIG_FAST_TRAVEL_BYTES: [u8; 5] = [0x84, 0xC0, 0x0F, 0x94, 0xC0];
const PATCH_FAST_TRAVEL_BYTES: [u8; 5] = [0xB0, 0x01, 0x90, 0x90, 0x90];
const PATCH_CLOSE_MAP_BYTES: [u8; 5] = [0x48, 0x31, 0xC0, 0x90, 0x90];
const ORIG_DAMAGE_BYTES: [u8; 7] = [0x41, 0x8B, 0x96, 0x28, 0x02, 0x00, 0x00];
const ORIG_PARRY_EVAL_BYTES: [u8; 9] = [0xF6, 0x87, 0x15, 0x01, 0x00, 0x00, 0x10, 0x74, 0x08];

// Shared 4 KB RWX near-trampoline layout:
// 0x00..0x80   warp coord/angle stubs + float4 payloads
// 0x100..0x1BA DamageMultiplier stub (186 bytes)
// 0x1F0..0x1F8 [out_factor: f32, in_factor: f32]
// 0x200..0x21D ExecActionButton relocated prologue + jmp_via_r11 (29 bytes)
// 0x240..0x26E ParryEval stub (46 bytes)
// 0x300..0x330 Landing damage check and two owner addresses
const DMG_STUB_OFF: usize = 0x100;
const DMG_OUT_OFF: usize = 0x1F0;
const DMG_IN_OFF: usize = 0x1F4;
const PARRY_STUB_OFF: usize = 0x240;

// Verbatim 186-byte DamageMultiplier stub from TarnishedTool.
const DAMAGE_MULT_STUB: [u8; 186] = [
    0x41, 0x83, 0xbe, 0x28, 0x02, 0x00, 0x00, 0x00, 0x0f, 0x8e, 0xa0, 0x00, 0x00, 0x00, 0x50, 0x51,
    0x9c, 0x48, 0x83, 0xec, 0x20, 0xf3, 0x0f, 0x7f, 0x04, 0x24, 0xf3, 0x0f, 0x7f, 0x4c, 0x24, 0x10,
    0x49, 0x8b, 0x8e, 0xe0, 0x01, 0x00, 0x00, 0x48, 0x85, 0xc9, 0x74, 0x46, 0x48, 0xb8, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x00, 0x48, 0x85, 0xc0, 0x74, 0x0c, 0x48, 0x8b,
    0x80, 0x00, 0x00, 0x00, 0x00, 0x48, 0x39, 0xc1, 0x74, 0x32, 0x0f, 0xb6, 0x41, 0x6c, 0x3c, 0x2f,
    0x74, 0x2a, 0x3c, 0x08, 0x74, 0x26, 0x3c, 0x1a, 0x74, 0x22, 0x3c, 0x1c, 0x74, 0x1e, 0x3c, 0x0c,
    0x74, 0x1a, 0x3c, 0x01, 0x74, 0x16, 0x3c, 0x02, 0x74, 0x12, 0x3c, 0x13, 0x74, 0x0e, 0x3c, 0x14,
    0x74, 0x0a, 0xf3, 0x0f, 0x10, 0x0d, 0x00, 0x00, 0x00, 0x00, 0xeb, 0x08, 0xf3, 0x0f, 0x10, 0x0d,
    0x00, 0x00, 0x00, 0x00, 0xf3, 0x41, 0x0f, 0x2a, 0x86, 0x28, 0x02, 0x00, 0x00, 0xf3, 0x0f, 0x59,
    0xc1, 0xf3, 0x0f, 0x2d, 0xc0, 0x41, 0x89, 0x86, 0x28, 0x02, 0x00, 0x00, 0xf3, 0x0f, 0x6f, 0x4c,
    0x24, 0x10, 0xf3, 0x0f, 0x6f, 0x04, 0x24, 0x48, 0x83, 0xc4, 0x20, 0x9d, 0x59, 0x58, 0x41, 0x8b,
    0x96, 0x28, 0x02, 0x00, 0x00, 0xe9, 0x00, 0x00, 0x00, 0x00,
];

static SHARED_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn get_or_alloc_trampoline(module_base: usize, hook_ref: usize) -> Option<usize> {
    let cached = SHARED_TRAMPOLINE.load(Ordering::Acquire);
    if cached != 0 {
        return Some(cached);
    }
    let try_alloc = |addr: usize| -> Option<usize> {
        if addr.abs_diff(hook_ref) >= 0x7FFF_0000 {
            return None;
        }
        let ptr = unsafe {
            VirtualAlloc(
                Some(addr as *const c_void),
                0x1000,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        };
        if ptr.is_null() {
            None
        } else {
            Some(ptr as usize)
        }
    };

    let start_down = (module_base & !0xFFFF).saturating_sub(0x10000);
    for i in 0..4096usize {
        let cand = match start_down.checked_sub(i * 0x10000) {
            Some(c) if c >= 0x10000 => c,
            _ => break,
        };
        if let Some(p) = try_alloc(cand) {
            SHARED_TRAMPOLINE.store(p, Ordering::Release);
            return Some(p);
        }
    }
    let start_up = (module_base + 0x1000_0000) & !0xFFFF;
    for i in 0..4096usize {
        if let Some(p) = try_alloc(start_up + i * 0x10000) {
            SHARED_TRAMPOLINE.store(p, Ordering::Release);
            return Some(p);
        }
    }
    None
}

pub(crate) unsafe fn patch_code_bytes(addr: usize, bytes: &[u8]) -> bool {
    let mut old_prot = PAGE_PROTECTION_FLAGS(0);
    let ok = unsafe {
        VirtualProtect(
            addr as *const c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old_prot,
        )
    };
    if ok.is_err() {
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len());
        let _ = FlushInstructionCache(
            GetCurrentProcess(),
            Some(addr as *const c_void),
            bytes.len(),
        );
        let mut dummy = PAGE_PROTECTION_FLAGS(0);
        let _ = VirtualProtect(addr as *const c_void, bytes.len(), old_prot, &mut dummy);
    }
    true
}

fn write_warp_stub(
    tramp: usize,
    stub_off: usize,
    data_off: usize,
    orig_bytes: &[u8; 7],
    ret_addr: usize,
) -> bool {
    let stub_addr = tramp + stub_off;
    let Ok(disp_data) = i32::try_from((tramp + data_off) as isize - (stub_addr + 7) as isize)
    else {
        return false;
    };
    let Ok(disp_ret) = i32::try_from(ret_addr as isize - (stub_addr + 19) as isize) else {
        return false;
    };
    let mut buf = [0u8; 19];
    buf[0..3].copy_from_slice(&[0x0F, 0x10, 0x05]);
    buf[3..7].copy_from_slice(&disp_data.to_le_bytes());
    buf[7..14].copy_from_slice(orig_bytes);
    buf[14] = 0xE9;
    buf[15..19].copy_from_slice(&disp_ret.to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), stub_addr as *mut u8, 19);
        let _ = FlushInstructionCache(GetCurrentProcess(), Some(stub_addr as *const c_void), 19);
    }
    true
}

fn make_jmp_patch(hook_addr: usize, target_addr: usize) -> Option<[u8; 7]> {
    let rel = target_addr as isize - (hook_addr + 5) as isize;
    let rel32 = i32::try_from(rel).ok()?;
    let mut patch = [0u8; 7];
    patch[0] = 0xE9;
    patch[1..5].copy_from_slice(&rel32.to_le_bytes());
    patch[5] = 0x90;
    patch[6] = 0x90;
    Some(patch)
}

pub(crate) fn uninstall_warp_hooks(rollback: &mut RollbackManager) {
    let Some(pending) = rollback.pending_warp.as_mut() else {
        return;
    };
    if pending.coord_hook_addr != 0
        && unsafe { patch_code_bytes(pending.coord_hook_addr, &ORIG_COORD_BYTES) }
    {
        pending.coord_hook_addr = 0;
    }
    if pending.angle_hook_addr != 0
        && unsafe { patch_code_bytes(pending.angle_hook_addr, &ORIG_ANGLE_BYTES) }
    {
        pending.angle_hook_addr = 0;
    }
    if pending.coord_hook_addr != 0 || pending.angle_hook_addr != 0 {
        pending.restore_on_land = false;
        pending.frames_elapsed = u32::MAX;
        return;
    }
    rollback.pending_warp = None;
    log_line("warp hooks uninstalled");
}

pub(crate) fn warp_to_block(
    target: BlockWarpTarget,
    restore_on_land: bool,
    rollback: &mut RollbackManager,
) -> bool {
    warp_after(target, restore_on_land, rollback, || true)
}

// Reserve both patches before committing any event writes. The callback runs
// synchronously on FrameEnd, immediately before calling the engine.
pub(crate) fn warp_after(
    target: BlockWarpTarget,
    restore_on_land: bool,
    rollback: &mut RollbackManager,
    commit: impl FnOnce() -> bool,
) -> bool {
    if rollback.pending_warp.is_some() {
        return false;
    }
    let Some(addrs) = aob::addresses() else {
        log_line("warp_to_block: address resolution failed");
        return false;
    };
    let coord_hook = addrs.warp_coord_write;
    let angle_hook = addrs.warp_angle_write;
    if addrs.warp_to_block == 0 || coord_hook == 0 || angle_hook == 0 {
        log_line("warp_to_block: required AOB missing");
        return false;
    }

    let actual_coord = unsafe { std::slice::from_raw_parts(coord_hook as *const u8, 7) };
    let actual_angle = unsafe { std::slice::from_raw_parts(angle_hook as *const u8, 7) };
    if actual_coord != ORIG_COORD_BYTES || actual_angle != ORIG_ANGLE_BYTES {
        log_line(&format!(
            "warp_to_block: opcode mismatch coord={actual_coord:02X?} angle={actual_angle:02X?}"
        ));
        return false;
    }

    let Some(tramp) = get_or_alloc_trampoline(addrs.module_base, coord_hook) else {
        log_line("warp_to_block: failed to allocate near trampoline");
        return false;
    };

    let coord_data = [target.pos[0], target.pos[1], target.pos[2], 1.0f32];
    let angle_data = [0.0f32, target.angle, 0.0f32, 0.0f32];
    unsafe {
        std::ptr::copy_nonoverlapping(
            coord_data.as_ptr() as *const u8,
            (tramp + 0x60) as *mut u8,
            16,
        );
        std::ptr::copy_nonoverlapping(
            angle_data.as_ptr() as *const u8,
            (tramp + 0x70) as *mut u8,
            16,
        );
    }
    if !write_warp_stub(tramp, 0x00, 0x60, &ORIG_COORD_BYTES, coord_hook + 7)
        || !write_warp_stub(tramp, 0x20, 0x70, &ORIG_ANGLE_BYTES, angle_hook + 7)
    {
        log_line("warp_to_block: warp stub disp out of rel32 range");
        return false;
    }

    let Some(coord_patch) = make_jmp_patch(coord_hook, tramp) else {
        log_line("warp_to_block: coord trampoline out of rel32 range");
        return false;
    };
    let Some(angle_patch) = make_jmp_patch(angle_hook, tramp + 0x20) else {
        log_line("warp_to_block: angle trampoline out of rel32 range");
        return false;
    };

    if !unsafe { patch_code_bytes(coord_hook, &coord_patch) } {
        log_line("warp_to_block: VirtualProtect failed on coord_hook");
        return false;
    }
    if !unsafe { patch_code_bytes(angle_hook, &angle_patch) } {
        rollback.pending_warp = Some(PendingBlockWarp {
            coord_hook_addr: coord_hook,
            angle_hook_addr: 0,
            saw_loading: false,
            frames_elapsed: 0,
            restore_on_land: false,
        });
        uninstall_warp_hooks(rollback);
        log_line("warp_to_block: VirtualProtect failed on angle_hook");
        return false;
    }

    rollback.pending_warp = Some(PendingBlockWarp {
        coord_hook_addr: coord_hook,
        angle_hook_addr: angle_hook,
        saw_loading: false,
        frames_elapsed: 0,
        restore_on_land,
    });

    let b = target.block_id;
    let area = (b >> 24) & 0xFF;
    let block = (b >> 16) & 0xFF;
    let map = (b >> 8) & 0xFF;
    let alt_no = b & 0xFF;
    let warp_fn: extern "C" fn(u32, u32, u32, u32) =
        unsafe { std::mem::transmute(addrs.warp_to_block) };
    if !commit() {
        uninstall_warp_hooks(rollback);
        return false;
    }
    warp_fn(area, block, map, alt_no);
    log_line(&format!(
        "warp_to_block({b}) -> ({area},{block},{map},{alt_no}) pos={:?} angle={}",
        target.pos, target.angle
    ));
    true
}

pub(crate) fn can_no_rune_loss(rollback: &RollbackManager) -> bool {
    if rollback.orig_no_rune_loss.is_some() {
        return true;
    }
    let Some(addrs) = aob::addresses() else {
        return false;
    };
    if addrs.no_rune_loss == 0 {
        return false;
    }
    let b = unsafe { std::slice::from_raw_parts(addrs.no_rune_loss as *const u8, 2) };
    b[0] == 0x0F && (b[1] & 0xF0) == 0x80
}

pub(crate) fn can_fast_travel(rollback: &RollbackManager) -> bool {
    if rollback.orig_fast_travel.is_some() {
        return true;
    }
    let Some(addrs) = aob::addresses() else {
        return false;
    };
    if addrs.can_fast_travel == 0 || addrs.open_map_in_combat == 0 || addrs.close_map_in_combat == 0
    {
        return false;
    }
    let ft = unsafe { std::slice::from_raw_parts(addrs.can_fast_travel as *const u8, 5) };
    let open = unsafe { *(addrs.open_map_in_combat as *const u8) };
    let close = unsafe { *(addrs.close_map_in_combat as *const u8) };
    ft == ORIG_FAST_TRAVEL_BYTES && open == 0x74 && close == 0xE8
}

pub(crate) fn can_damage_mult(rollback: &RollbackManager) -> bool {
    if rollback.orig_damage_hook.is_some() {
        return true;
    }
    let Some(addrs) = aob::addresses() else {
        return false;
    };
    if addrs.damage_apply == 0 || addrs.world_chr_man_static == 0 {
        return false;
    }
    let actual = unsafe { std::slice::from_raw_parts(addrs.damage_apply as *const u8, 7) };
    actual == ORIG_DAMAGE_BYTES
}

pub(crate) fn can_full_frame_parry(rollback: &RollbackManager) -> bool {
    if rollback.orig_parry_eval_hook.is_some() {
        return true;
    }
    let Some(addrs) = aob::addresses() else {
        return false;
    };
    if addrs.parry_eval == 0 {
        return false;
    }
    let actual = unsafe { std::slice::from_raw_parts(addrs.parry_eval as *const u8, 9) };
    actual == ORIG_PARRY_EVAL_BYTES
}

pub(crate) fn set_no_rune_loss(
    enabled: bool,
    rollback: &mut RollbackManager,
) -> Result<(), String> {
    let addrs = aob::addresses().ok_or_else(|| "功能初始化失败".to_string())?;
    let rune_addr = addrs.no_rune_loss;
    let arc_addr = addrs.no_rune_arc_loss;
    if rune_addr == 0 {
        return Err("当前游戏版本暂不支持此功能".into());
    }

    if enabled {
        let orig_rune = if let Some(b) = rollback.orig_no_rune_loss {
            b
        } else {
            let mut b = [0u8; 6];
            unsafe {
                std::ptr::copy_nonoverlapping(rune_addr as *const u8, b.as_mut_ptr(), 6);
            }
            if b[0] != 0x0F || (b[1] & 0xF0) != 0x80 {
                return Err("游戏版本不匹配（卢恩保护校验失败）".into());
            }
            b
        };
        let mut patch = orig_rune;
        patch[0] = 0xE9;
        let raw_off = i32::from_le_bytes([orig_rune[2], orig_rune[3], orig_rune[4], orig_rune[5]]);
        let off = raw_off
            .checked_add(1)
            .ok_or_else(|| "功能初始化失败".to_string())?;
        patch[1..5].copy_from_slice(&off.to_le_bytes());
        patch[5] = 0x90;
        if !unsafe { patch_code_bytes(rune_addr, &patch) } {
            return Err("写入卢恩保护失败".into());
        }
        rollback.orig_no_rune_loss = Some(orig_rune);

        if arc_addr != 0 {
            let orig_arc = rollback
                .orig_no_rune_arc
                .unwrap_or_else(|| unsafe { *(arc_addr as *const u8) });
            if orig_arc == 0x74 && unsafe { patch_code_bytes(arc_addr, &[0xEB]) } {
                rollback.orig_no_rune_arc = Some(orig_arc);
            }
        }
    } else {
        let rune =
            crate::rollback::restore_original(&mut rollback.orig_no_rune_loss, |orig| unsafe {
                patch_code_bytes(rune_addr, &orig)
            });
        let arc = crate::rollback::restore_original(&mut rollback.orig_no_rune_arc, |orig| {
            arc_addr != 0 && unsafe { patch_code_bytes(arc_addr, &[orig]) }
        });
        if !rune || !arc {
            return Err("卢恩保护未完全还原，请重试".into());
        }
    }
    Ok(())
}

pub(crate) fn set_fast_travel(enabled: bool, rollback: &mut RollbackManager) -> Result<(), String> {
    let addrs = aob::addresses().ok_or_else(|| "功能初始化失败".to_string())?;
    let ft_addr = addrs.can_fast_travel;
    let open_addr = addrs.open_map_in_combat;
    let close_addr = addrs.close_map_in_combat;
    if ft_addr == 0 || open_addr == 0 || close_addr == 0 {
        return Err("当前游戏版本暂不支持此功能".into());
    }
    if enabled {
        // Validate all three patch sites before mutating any game code.
        let ft_orig = if let Some(b) = rollback.orig_fast_travel {
            b
        } else {
            let mut b = [0u8; 5];
            unsafe {
                std::ptr::copy_nonoverlapping(ft_addr as *const u8, b.as_mut_ptr(), 5);
            }
            if b != ORIG_FAST_TRAVEL_BYTES {
                log_line(&format!(
                    "fast_travel CanFastTravel opcode mismatch: {b:02X?}"
                ));
                return Err("游戏版本不匹配（随时传送校验失败）".into());
            }
            b
        };
        let open_orig = if let Some(b) = rollback.orig_open_map {
            b
        } else {
            let b = unsafe { *(open_addr as *const u8) };
            if b != 0x74 {
                log_line(&format!(
                    "fast_travel OpenMapInCombat opcode mismatch: 0x{b:02X}"
                ));
                return Err("游戏版本不匹配（随时传送校验失败）".into());
            }
            b
        };
        let close_orig = if let Some(b) = rollback.orig_close_map {
            b
        } else {
            let mut b = [0u8; 5];
            unsafe {
                std::ptr::copy_nonoverlapping(close_addr as *const u8, b.as_mut_ptr(), 5);
            }
            if b[0] != 0xE8 {
                log_line(&format!(
                    "fast_travel CloseMapInCombat opcode mismatch: {b:02X?}"
                ));
                return Err("游戏版本不匹配（随时传送校验失败）".into());
            }
            b
        };

        if !unsafe { patch_code_bytes(ft_addr, &PATCH_FAST_TRAVEL_BYTES) } {
            return Err("写入随时传送失败".into());
        }
        rollback.orig_fast_travel = Some(ft_orig);
        if !unsafe { patch_code_bytes(open_addr, &[0xEB]) } {
            set_fast_travel(false, rollback)?;
            return Err("写入随时传送失败".into());
        }
        rollback.orig_open_map = Some(open_orig);
        if !unsafe { patch_code_bytes(close_addr, &PATCH_CLOSE_MAP_BYTES) } {
            set_fast_travel(false, rollback)?;
            return Err("写入随时传送失败".into());
        }
        rollback.orig_close_map = Some(close_orig);
    } else {
        let travel =
            crate::rollback::restore_original(&mut rollback.orig_fast_travel, |orig| unsafe {
                patch_code_bytes(ft_addr, &orig)
            });
        let open = crate::rollback::restore_original(&mut rollback.orig_open_map, |orig| unsafe {
            patch_code_bytes(open_addr, &[orig])
        });
        let close =
            crate::rollback::restore_original(&mut rollback.orig_close_map, |orig| unsafe {
                patch_code_bytes(close_addr, &orig)
            });
        if !travel || !open || !close {
            return Err("随时传送未完全还原，请重试".into());
        }
    }
    Ok(())
}

pub(crate) fn uninstall_damage_hook(rollback: &mut RollbackManager) {
    if rollback.orig_damage_hook.is_some()
        && crate::rollback::restore_original(&mut rollback.orig_damage_hook, |addr| unsafe {
            patch_code_bytes(addr, &ORIG_DAMAGE_BYTES)
        })
    {
        log_line("damage multiplier hook uninstalled");
    }
    rollback.damage_reset_pending=rollback.orig_damage_hook.is_some();
    if rollback.damage_reset_pending{return}
    rollback.damage_out_mult = 1.0;
    rollback.damage_in_mult = 1.0;
}

fn sanitize_damage_mult(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 100.0)
    } else {
        1.0
    }
}

pub(crate) fn set_damage_multipliers(
    outgoing: f32,
    incoming: f32,
    rollback: &mut RollbackManager,
) -> Result<(), String> {
    let out = sanitize_damage_mult(outgoing);
    let inc = sanitize_damage_mult(incoming);
    let is_vanilla = (out - 1.0).abs() <= 0.01 && (inc - 1.0).abs() <= 0.01;
    if is_vanilla {
        uninstall_damage_hook(rollback);
        if rollback.orig_damage_hook.is_some() {
            return Err("伤害倍率未还原，请重试".into());
        }
        return Ok(());
    }

    let addrs = aob::addresses().ok_or_else(|| "功能初始化失败".to_string())?;
    let hook_addr = addrs.damage_apply;
    if hook_addr == 0 || addrs.world_chr_man_static == 0 {
        return Err("伤害倍率初始化失败".into());
    }
    let tramp = get_or_alloc_trampoline(addrs.module_base, hook_addr)
        .ok_or_else(|| "伤害倍率初始化失败".to_string())?;

    let code_addr = tramp + DMG_STUB_OFF;
    let out_addr = tramp + DMG_OUT_OFF;
    let in_addr = tramp + DMG_IN_OFF;
    unsafe {
        (out_addr as *mut f32).write_unaligned(out);
        (in_addr as *mut f32).write_unaligned(inc);
    }

    if rollback.orig_damage_hook.is_none() {
        let actual = unsafe { std::slice::from_raw_parts(hook_addr as *const u8, 7) };
        if actual != ORIG_DAMAGE_BYTES {
            log_line(&format!("damage hook opcode mismatch: {actual:02X?}"));
            return Err("游戏版本不匹配（伤害倍率校验失败）".into());
        }
        let mut stub = DAMAGE_MULT_STUB;
        let player_ins_off = std::mem::offset_of!(WorldChrMan, main_player) as u32;
        stub[0x2E..0x36].copy_from_slice(&(addrs.world_chr_man_static as u64).to_le_bytes());
        stub[0x41..0x45].copy_from_slice(&player_ins_off.to_le_bytes());

        let rel_out = i32::try_from(out_addr as isize - (code_addr + 0x72 + 8) as isize)
            .map_err(|_| "功能初始化失败".to_string())?;
        let rel_in = i32::try_from(in_addr as isize - (code_addr + 0x7C + 8) as isize)
            .map_err(|_| "功能初始化失败".to_string())?;
        let rel_back = i32::try_from((hook_addr + 7) as isize - (code_addr + 0xB5 + 5) as isize)
            .map_err(|_| "功能初始化失败".to_string())?;
        stub[0x76..0x7A].copy_from_slice(&rel_out.to_le_bytes());
        stub[0x80..0x84].copy_from_slice(&rel_in.to_le_bytes());
        stub[0xB6..0xBA].copy_from_slice(&rel_back.to_le_bytes());

        unsafe {
            std::ptr::copy_nonoverlapping(stub.as_ptr(), code_addr as *mut u8, stub.len());
            let _ = FlushInstructionCache(
                GetCurrentProcess(),
                Some(code_addr as *const c_void),
                stub.len(),
            );
        }
        let jmp_patch =
            make_jmp_patch(hook_addr, code_addr).ok_or_else(|| "伤害倍率初始化失败".to_string())?;
        if !unsafe { patch_code_bytes(hook_addr, &jmp_patch) } {
            return Err("写入伤害倍率失败".into());
        }
        rollback.orig_damage_hook = Some(hook_addr);
        log_line(&format!(
            "damage multiplier hook installed at 0x{hook_addr:X} (player_off=0x{player_ins_off:X})"
        ));
    }

    rollback.damage_reset_pending=false;rollback.damage_out_mult = out;
    rollback.damage_in_mult = inc;
    log_line(&format!("damage multipliers = out:{out:.2}x in:{inc:.2}x"));
    Ok(())
}

/// Builds a 46-byte stub replacing `test [rdi+0x115], 0x10; jz +8` at `ParryEval` (`0x44B201`).
/// Allows contact parry when `is_disable_parry == 0` OR attacker `parryable` (bit 10 at `+0x41 & 4`).
fn build_parry_eval_stub(code_addr: usize, hook_addr: usize) -> Option<[u8; 46]> {
    let fail_target = hook_addr.checked_add(9)?;
    let pass_target = hook_addr.checked_add(17)?;
    let fail_rel = i32::try_from(fail_target as isize - (code_addr + 0x24 + 5) as isize).ok()?;
    let pass_rel = i32::try_from(pass_target as isize - (code_addr + 0x29 + 5) as isize).ok()?;

    let mut stub = [0u8; 46];
    stub[0x00..0x07].copy_from_slice(&[0xF6, 0x87, 0x15, 0x01, 0x00, 0x00, 0x10]); // test byte ptr [rdi+0x115], 0x10
    stub[0x07..0x09].copy_from_slice(&[0x74, 0x20]); // jz +0x20 -> 0x29 (pass)
    stub[0x09..0x10].copy_from_slice(&[0x49, 0x8B, 0x86, 0x90, 0x01, 0x00, 0x00]); // mov rax, [r14+0x190]
    stub[0x10..0x13].copy_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
    stub[0x13..0x15].copy_from_slice(&[0x74, 0x0F]); // jz +0x0F -> 0x24 (fail)
    stub[0x15..0x19].copy_from_slice(&[0x48, 0x8B, 0x40, 0x08]); // mov rax, [rax+0x08]
    stub[0x19..0x1C].copy_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
    stub[0x1C..0x1E].copy_from_slice(&[0x74, 0x06]); // jz +0x06 -> 0x24 (fail)
    stub[0x1E..0x22].copy_from_slice(&[0xF6, 0x40, 0x41, 0x04]); // test byte ptr [rax+0x41], 0x04
    stub[0x22..0x24].copy_from_slice(&[0x75, 0x05]); // jnz +0x05 -> 0x29 (pass)
    stub[0x24] = 0xE9;
    stub[0x25..0x29].copy_from_slice(&fail_rel.to_le_bytes());
    stub[0x29] = 0xE9;
    stub[0x2A..0x2E].copy_from_slice(&pass_rel.to_le_bytes());
    Some(stub)
}

fn make_parry_eval_patch9(hook_addr: usize, code_addr: usize) -> Option<[u8; 9]> {
    let jmp7 = make_jmp_patch(hook_addr, code_addr)?;
    let mut patch9 = [0x90u8; 9];
    patch9[..7].copy_from_slice(&jmp7);
    Some(patch9)
}

pub(crate) fn set_full_frame_parry_hook(
    enabled: bool,
    rollback: &mut RollbackManager,
) -> Result<(), String> {
    if enabled {
        if rollback.orig_parry_eval_hook.is_some() {
            return Ok(());
        }
        let addrs = aob::addresses().ok_or_else(|| "功能初始化失败".to_string())?;
        let hook_addr = addrs.parry_eval;
        if hook_addr == 0 {
            return Err("全帧弹反初始化失败".into());
        }
        let actual = unsafe { std::slice::from_raw_parts(hook_addr as *const u8, 9) };
        if actual != ORIG_PARRY_EVAL_BYTES {
            log_line(&format!("ParryEval opcode mismatch: {actual:02X?}"));
            return Err("游戏版本不匹配（全帧弹反校验失败）".into());
        }
        let tramp = get_or_alloc_trampoline(addrs.module_base, hook_addr)
            .ok_or_else(|| "全帧弹反初始化失败".to_string())?;
        let code_addr = tramp + PARRY_STUB_OFF;
        let stub = build_parry_eval_stub(code_addr, hook_addr)
            .ok_or_else(|| "功能初始化失败".to_string())?;
        unsafe {
            std::ptr::copy_nonoverlapping(stub.as_ptr(), code_addr as *mut u8, stub.len());
            let _ = FlushInstructionCache(
                GetCurrentProcess(),
                Some(code_addr as *const c_void),
                stub.len(),
            );
        }
        let patch9 = make_parry_eval_patch9(hook_addr, code_addr)
            .ok_or_else(|| "功能初始化失败".to_string())?;
        if !unsafe { patch_code_bytes(hook_addr, &patch9) } {
            return Err("写入全帧弹反失败".into());
        }
        rollback.orig_parry_eval_hook = Some(hook_addr);
        log_line(&format!("ParryEval hook installed at 0x{hook_addr:X}"));
    } else if rollback.orig_parry_eval_hook.is_some() {
        if !crate::rollback::restore_original(&mut rollback.orig_parry_eval_hook, |addr| unsafe {
            patch_code_bytes(addr, &ORIG_PARRY_EVAL_BYTES)
        }) {
            return Err("全帧弹反未还原，请重试".into());
        }
        log_line("ParryEval hook uninstalled");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{build_parry_eval_stub, make_parry_eval_patch9, sanitize_damage_mult};

    #[test]
    fn sanitizes_non_finite_damage_multipliers() {
        assert_eq!(sanitize_damage_mult(f32::NAN), 1.0);
        assert_eq!(sanitize_damage_mult(f32::INFINITY), 1.0);
        assert_eq!(sanitize_damage_mult(f32::NEG_INFINITY), 1.0);
        assert_eq!(sanitize_damage_mult(-5.0), 0.0);
        assert_eq!(sanitize_damage_mult(250.0), 100.0);
        assert_eq!(sanitize_damage_mult(2.5), 2.5);
    }

    #[test]
    fn parry_eval_stub_branches_and_targets_match() {
        let code_addr = 0x1_3FFF_0240usize;
        let hook_addr = 0x1_4044_B201usize;
        let stub = build_parry_eval_stub(code_addr, hook_addr).expect("stub in rel32 range");

        // Internal relative jumps land on fail (0x24) and pass (0x29).
        assert_eq!(0x09 + stub[0x08] as usize, 0x29);
        assert_eq!(0x15 + stub[0x14] as usize, 0x24);
        assert_eq!(0x1E + stub[0x1D] as usize, 0x24);
        assert_eq!(0x24 + stub[0x23] as usize, 0x29);

        assert_eq!(stub[0x24], 0xE9);
        let fail_rel = i32::from_le_bytes(stub[0x25..0x29].try_into().unwrap()) as isize;
        assert_eq!(
            (code_addr + 0x24 + 5) as isize + fail_rel,
            (hook_addr + 9) as isize
        );

        assert_eq!(stub[0x29], 0xE9);
        let pass_rel = i32::from_le_bytes(stub[0x2A..0x2E].try_into().unwrap()) as isize;
        assert_eq!(
            (code_addr + 0x29 + 5) as isize + pass_rel,
            (hook_addr + 17) as isize
        );

        let patch9 = make_parry_eval_patch9(hook_addr, code_addr).expect("patch9 in rel32 range");
        assert_eq!(patch9[0], 0xE9);
        let entry_rel = i32::from_le_bytes(patch9[1..5].try_into().unwrap()) as isize;
        assert_eq!((hook_addr + 5) as isize + entry_rel, code_addr as isize);
        assert_eq!(&patch9[5..], &[0x90, 0x90, 0x90, 0x90]);
    }
}
