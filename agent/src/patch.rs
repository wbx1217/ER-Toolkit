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
const ORIG_DAMAGE_BYTES: [u8; 7] = [0x41, 0x8B, 0x96, 0x28, 0x02, 0x00, 0x00];

// Shared 4 KB RWX near-trampoline layout:
// 0x00..0x80   warp coord/angle stubs + float4 payloads
// 0x100..0x1BA DamageMultiplier stub (186 bytes)
// 0x1F0..0x1F8 [out_factor: f32, in_factor: f32]
const DMG_STUB_OFF: usize = 0x100;
const DMG_OUT_OFF: usize = 0x1F0;
const DMG_IN_OFF: usize = 0x1F4;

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

fn get_or_alloc_trampoline(module_base: usize, hook_ref: usize) -> Option<usize> {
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

unsafe fn patch_code_bytes(addr: usize, bytes: &[u8]) -> bool {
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
        let _ = FlushInstructionCache(GetCurrentProcess(), Some(addr as *const c_void), bytes.len());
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
) {
    let stub_addr = tramp + stub_off;
    let disp_data = ((tramp + data_off) as isize - (stub_addr + 7) as isize) as i32;
    let disp_ret = (ret_addr as isize - (stub_addr + 19) as isize) as i32;
    let mut buf = [0u8; 19];
    buf[0..3].copy_from_slice(&[0x0F, 0x10, 0x05]);
    buf[3..7].copy_from_slice(&disp_data.to_le_bytes());
    buf[7..14].copy_from_slice(orig_bytes);
    buf[14] = 0xE9;
    buf[15..19].copy_from_slice(&disp_ret.to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), stub_addr as *mut u8, 19);
    }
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
    let Some(pending) = rollback.pending_warp.take() else {
        return;
    };
    unsafe {
        let _ = patch_code_bytes(pending.coord_hook_addr, &ORIG_COORD_BYTES);
        let _ = patch_code_bytes(pending.angle_hook_addr, &ORIG_ANGLE_BYTES);
    }
    log_line("warp hooks uninstalled");
}

pub(crate) fn warp_to_block(
    target: BlockWarpTarget,
    restore_on_land: bool,
    rollback: &mut RollbackManager,
) -> bool {
    if rollback.pending_warp.is_some() {
        uninstall_warp_hooks(rollback);
    }
    let Some(addrs) = aob::addresses() else {
        log_line("warp_to_block: address resolution failed");
        return false;
    };
    let coord_hook = addrs.warp_coord_write;
    let angle_hook = addrs.warp_angle_write;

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
    write_warp_stub(tramp, 0x00, 0x60, &ORIG_COORD_BYTES, coord_hook + 7);
    write_warp_stub(tramp, 0x20, 0x70, &ORIG_ANGLE_BYTES, angle_hook + 7);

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
        unsafe {
            let _ = patch_code_bytes(coord_hook, &ORIG_COORD_BYTES);
        }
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
    warp_fn(area, block, map, alt_no);
    log_line(&format!(
        "warp_to_block({b}) -> ({area},{block},{map},{alt_no}) pos={:?} angle={}",
        target.pos, target.angle
    ));
    true
}

pub(crate) fn set_no_rune_loss(enabled: bool, rollback: &mut RollbackManager) -> Result<(), String> {
    let addrs = aob::addresses().ok_or_else(|| "获取模块地址失败".to_string())?;
    let rune_addr = addrs.no_rune_loss;
    let arc_addr = addrs.no_rune_arc_loss;

    if enabled {
        let orig_rune = if let Some(b) = rollback.orig_no_rune_loss {
            b
        } else {
            let mut b = [0u8; 6];
            unsafe {
                std::ptr::copy_nonoverlapping(rune_addr as *const u8, b.as_mut_ptr(), 6);
            }
            if b[0] != 0x0F {
                return Err("游戏版本不匹配（卢恩保护校验失败）".into());
            }
            rollback.orig_no_rune_loss = Some(b);
            b
        };
        let mut patch = orig_rune;
        patch[0] = 0xE9;
        let off = i32::from_le_bytes([orig_rune[2], orig_rune[3], orig_rune[4], orig_rune[5]]) + 1;
        patch[1..5].copy_from_slice(&off.to_le_bytes());
        patch[5] = 0x90;
        if !unsafe { patch_code_bytes(rune_addr, &patch) } {
            return Err("写入卢恩保护失败".into());
        }

        let orig_arc = if let Some(b) = rollback.orig_no_rune_arc {
            b
        } else {
            let b = unsafe { *(arc_addr as *const u8) };
            if b == 0x74 {
                rollback.orig_no_rune_arc = Some(b);
            }
            b
        };
        if orig_arc == 0x74 {
            let _ = unsafe { patch_code_bytes(arc_addr, &[0xEB]) };
        }
    } else {
        if let Some(orig) = rollback.orig_no_rune_loss.take() {
            let _ = unsafe { patch_code_bytes(rune_addr, &orig) };
        }
        if let Some(orig) = rollback.orig_no_rune_arc.take() {
            let _ = unsafe { patch_code_bytes(arc_addr, &[orig]) };
        }
    }
    Ok(())
}

pub(crate) fn set_fast_travel(enabled: bool, rollback: &mut RollbackManager) -> Result<(), String> {
    let addrs = aob::addresses().ok_or_else(|| "获取模块地址失败".to_string())?;
    let addr = addrs.can_fast_travel;
    if enabled {
        if rollback.orig_fast_travel.is_none() {
            let mut b = [0u8; 5];
            unsafe {
                std::ptr::copy_nonoverlapping(addr as *const u8, b.as_mut_ptr(), 5);
            }
            if b != ORIG_FAST_TRAVEL_BYTES {
                return Err("游戏版本不匹配（快速传送校验失败）".into());
            }
            rollback.orig_fast_travel = Some(b);
        }
        if !unsafe { patch_code_bytes(addr, &PATCH_FAST_TRAVEL_BYTES) } {
            return Err("写入随时传送失败".into());
        }
    } else if let Some(orig) = rollback.orig_fast_travel.take() {
        let _ = unsafe { patch_code_bytes(addr, &orig) };
    }
    Ok(())
}

pub(crate) fn uninstall_damage_hook(rollback: &mut RollbackManager) {
    if let Some(hook_addr) = rollback.orig_damage_hook.take() {
        let _ = unsafe { patch_code_bytes(hook_addr, &ORIG_DAMAGE_BYTES) };
        log_line("damage multiplier hook uninstalled");
    }
    rollback.damage_out_mult = 1.0;
    rollback.damage_in_mult = 1.0;
}

pub(crate) fn set_damage_multipliers(
    outgoing: f32,
    incoming: f32,
    rollback: &mut RollbackManager,
) -> Result<(), String> {
    let out = outgoing.clamp(0.0, 100.0);
    let inc = incoming.clamp(0.0, 100.0);
    let is_vanilla = (out - 1.0).abs() <= 0.01 && (inc - 1.0).abs() <= 0.01;
    if is_vanilla {
        uninstall_damage_hook(rollback);
        return Ok(());
    }

    let addrs = aob::addresses().ok_or_else(|| "获取模块地址失败".to_string())?;
    let hook_addr = addrs.damage_apply;
    if addrs.world_chr_man_static == 0 {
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

        let rel_out = (out_addr as isize - (code_addr + 0x72 + 8) as isize) as i32;
        let rel_in = (in_addr as isize - (code_addr + 0x7C + 8) as isize) as i32;
        let rel_back = ((hook_addr + 7) as isize - (code_addr + 0xB5 + 5) as isize) as i32;
        stub[0x76..0x7A].copy_from_slice(&rel_out.to_le_bytes());
        stub[0x80..0x84].copy_from_slice(&rel_in.to_le_bytes());
        stub[0xB6..0xBA].copy_from_slice(&rel_back.to_le_bytes());

        unsafe {
            std::ptr::copy_nonoverlapping(stub.as_ptr(), code_addr as *mut u8, stub.len());
        }
        let jmp_patch = make_jmp_patch(hook_addr, code_addr)
            .ok_or_else(|| "伤害倍率初始化失败".to_string())?;
        if !unsafe { patch_code_bytes(hook_addr, &jmp_patch) } {
            return Err("写入伤害倍率失败".into());
        }
        rollback.orig_damage_hook = Some(hook_addr);
        log_line(&format!(
            "damage multiplier hook installed at 0x{hook_addr:X} (player_off=0x{player_ins_off:X})"
        ));
    }

    rollback.damage_out_mult = out;
    rollback.damage_in_mult = inc;
    log_line(&format!("damage multipliers = out:{out:.2}x in:{inc:.2}x"));
    Ok(())
}
