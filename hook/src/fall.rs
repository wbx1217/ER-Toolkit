//! 2.7.2.0 CSChrFallModule landing path. Riding supplies mount height to the
//! rider before this check. Keep the real height for motion and timeout logic.
use crate::{aob, ops, patch, rollback::RollbackManager};
use eldenring::cs::{CSChrFallModule, PlayerIns};
use std::sync::atomic::{AtomicUsize, Ordering};

const _: () = assert!(std::mem::offset_of!(CSChrFallModule, owner) == 8);
pub(crate) const PATTERN: &[u8; 32] = &[
    0x48, 0x8b, 0xcb, 0xe8, 0x50, 0x07, 0, 0, 0x84, 0xc0, 0x0f, 0x84, 0x33, 0x01, 0, 0, 0x0f, 0x28,
    0xc6, 0xe8, 0x30, 0x0a, 0x24, 0, 0x84, 0xc0, 0x0f, 0x85, 0x23, 0x01, 0, 0,
];
const ORIGINAL: [u8; 4] = [0x30, 0x0a, 0x24, 0];
const UNSUPPORTED: &str = "当前游戏版本暂不支持此功能";
const FAILED: &str = "无法开启免疫坠落伤害";

pub(crate) struct LandingHook {
    call: usize,
    stub: usize,
    displacement: [u8; 4],
}

fn build(call: usize, stub: usize) -> Option<(LandingHook, [u8; 30])> {
    let next = call.checked_add(5)?;
    let target = next.checked_add(i32::from_le_bytes(ORIGINAL) as usize)?;
    let displacement = i32::try_from(stub as i64 - next as i64).ok()?.to_le_bytes();
    let mut code = [
        0x48, 0x8b, 0x43, 0x08, // rax = fall.owner (rbx is the current fall module)
        0x48, 0x3b, 0x05, 21, 0, 0, 0, // cmp rax,[stub+32]
        0x74, 14, // player -> below threshold
        0x48, 0x3b, 0x05, 20, 0, 0, 0, // cmp rax,[stub+40]
        0x74, 5, // current mount -> below threshold
        0xe9, 0, 0, 0, 0, // tail call original height comparison with xmm0 unchanged
        0xb0, 1, 0xc3, // return true
    ];
    let rel = i32::try_from(target as i64 - (stub + 27) as i64).ok()?;
    code[23..27].copy_from_slice(&rel.to_le_bytes());
    Some((
        LandingHook {
            call,
            stub,
            displacement,
        },
        code,
    ))
}

impl LandingHook {
    pub(crate) fn track(&self, player: Option<&PlayerIns>) {
        let mut owners = [0, 0];
        if let Some(player) = player {
            owners[0] = std::ptr::addr_of!(player.chr_ins) as usize;
            let ride = &player.chr_ins.modules.ride;
            if ride.is_mounted
                && let Some(mount) = ride.last_mounted
            {
                owners[1] = mount.as_ptr() as usize;
            }
        }
        // Aligned slots in the process-lifetime trampoline. Never dereference
        // cached character addresses, including during a loading transition.
        for (i, owner) in owners.into_iter().enumerate() {
            let slot = (self.stub + 32 + i * 8) as *mut usize;
            unsafe { AtomicUsize::from_ptr(slot) }.store(owner, Ordering::Release);
        }
    }
}

fn matches_call(call: usize, expected: [u8; 4]) -> bool {
    call != 0
        && unsafe {
            *(call as *const u8) == 0xe8 && ((call + 1) as *const [u8; 4]).read() == expected
        }
}

pub(crate) fn available(rb: &RollbackManager) -> bool {
    if let Some(hook) = &rb.fall_hook {
        return matches_call(hook.call, hook.displacement);
    }
    aob::addresses().is_some_and(|a| matches_call(a.fall_check, ORIGINAL))
}

pub(crate) fn enable(rb: &mut RollbackManager) -> Result<(), &'static str> {
    if !available(rb) {
        return Err(UNSUPPORTED);
    }
    if rb.fall_hook.is_some() {
        return Ok(());
    }
    let a = aob::addresses().ok_or(UNSUPPORTED)?;
    let stub = patch::get_or_alloc_trampoline(a.module_base, a.fall_check).ok_or(FAILED)? + 0x300;
    let (hook, code) = build(a.fall_check, stub).ok_or(FAILED)?;
    hook.track(ops::main_player_mut().as_deref());
    if !unsafe {
        patch::patch_code_bytes(stub, &code)
            && patch::patch_code_bytes(hook.call + 1, &hook.displacement)
    } {
        return Err(FAILED);
    }
    rb.fall_hook = Some(hook);
    Ok(())
}

pub(crate) fn disable(rb: &mut RollbackManager) -> Result<(), &'static str> {
    let Some(hook) = &rb.fall_hook else {
        return Ok(());
    };
    hook.track(None);
    if !matches_call(hook.call, ORIGINAL)
        && !(matches_call(hook.call, hook.displacement)
            && unsafe { patch::patch_code_bytes(hook.call + 1, &ORIGINAL) })
    {
        return Err("无法还原坠落伤害");
    }
    rb.fall_hook = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_clears_owners_and_retries_without_overwriting_foreign_changes() {
        let mut call = [0xe8u8, 1, 2, 3, 4];
        let mut stub = [usize::MAX; 6];
        let mut rb = RollbackManager {
            fall_hook: Some(LandingHook {
                call: call.as_mut_ptr() as usize,
                stub: stub.as_mut_ptr() as usize,
                displacement: [5, 6, 7, 8],
            }),
            ..Default::default()
        };
        assert!(disable(&mut rb).is_err());
        assert_eq!(call[1..], [1, 2, 3, 4]);
        assert_eq!(stub[4..], [0, 0]);
        assert!(rb.has_unrestored_patches());
        call[1..].copy_from_slice(&ORIGINAL);
        assert!(disable(&mut rb).is_ok());
        assert!(!rb.has_unrestored_patches());
        assert!(disable(&mut rb).is_ok());
    }

    #[test]
    fn preserves_original_threshold_for_other_characters() {
        let call = 0x14044e62b;
        for stub in [0x13fff0300, 0x146000300] {
            let (hook, code) = build(call, stub).unwrap();
            assert_eq!(PATTERN[20..24], ORIGINAL);
            assert_eq!(
                (call + 5).wrapping_add_signed(i32::from_le_bytes(hook.displacement) as isize),
                stub
            );
            let rel = i32::from_le_bytes(code[23..27].try_into().unwrap());
            assert_eq!((stub + 27).wrapping_add_signed(rel as isize), 0x14068f060);
            assert_eq!(11 + code[7], 32);
            assert_eq!(20 + code[16], 40);
            assert_eq!(13 + code[12], 27);
            assert_eq!(22 + code[21], 27);
        }
        assert!(build(call, 0x300).is_none());
    }
}
