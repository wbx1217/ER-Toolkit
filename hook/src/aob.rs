use std::sync::OnceLock;

use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::log_line;

// Verified fallback RVAs for eldenring.exe 2.7.2.0.
const RVA_WARP_TO_BLOCK: usize = 0x5F8DD0;
const RVA_WARP_COORD_WRITE: usize = 0x67BCCA;
const RVA_WARP_ANGLE_WRITE: usize = 0x67BCAA;
const RVA_MAP_DEBUG_FLAGS: usize = 0x3D74050;
pub(crate) const RVA_MAP_ITEM_MAN: usize = 0x3D6EAE0;
const RVA_ITEM_SPAWN: usize = 0x5618B0;
const RVA_MSG_REPOSITORY: usize = 0x3D84588;
const RVA_NO_RUNE_LOSS: usize = 0x5FD435;
const RVA_NO_RUNE_ARC_LOSS: usize = 0x25E1C7;
const RVA_CAN_FAST_TRAVEL: usize = 0x7C60A0;
const RVA_DAMAGE_APPLY: usize = 0x448B34;

pub(crate) struct ResolvedAddresses {
    pub module_base: usize,
    pub world_chr_man_static: usize,
    pub warp_to_block: usize,
    pub warp_coord_write: usize,
    pub warp_angle_write: usize,
    pub map_debug_flags: usize,
    pub map_item_man: usize,
    pub item_spawn: usize,
    pub msg_repository: usize,
    pub no_rune_loss: usize,
    pub no_rune_arc_loss: usize,
    pub can_fast_travel: usize,
    pub damage_apply: usize,
}

static RESOLVED: OnceLock<Option<ResolvedAddresses>> = OnceLock::new();

enum AddrMode {
    Absolute,
    Relative {
        disp_offset: usize,
        instr_len: usize,
    },
}

struct PatternSpec {
    name: &'static str,
    bytes: &'static [u8],
    mask: &'static str,
    instr_offset: isize,
    mode: AddrMode,
    fallback_rva: usize,
}

pub(crate) fn find_pattern(haystack: &[u8], pattern: &[u8], mask: &str) -> Option<usize> {
    let mask_bytes = mask.as_bytes();
    if pattern.is_empty() || pattern.len() != mask_bytes.len() || haystack.len() < pattern.len() {
        return None;
    }
    let first = pattern[0];
    let first_wildcard = mask_bytes[0] != b'x';
    let last = haystack.len() - pattern.len();
    let mut i = 0usize;
    while i <= last {
        if first_wildcard || haystack[i] == first {
            let mut matched = true;
            let mut j = 1usize;
            while j < pattern.len() {
                if mask_bytes[j] == b'x' && haystack[i + j] != pattern[j] {
                    matched = false;
                    break;
                }
                j += 1;
            }
            if matched {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Returns `(rva, size)` of the `.text` section from a loaded PE64 module base.
unsafe fn find_text_section(module_base: usize) -> Option<(usize, usize)> {
    unsafe {
        if *(module_base as *const u16) != 0x5A4D {
            return None;
        }
        let e_lfanew = *((module_base + 0x3C) as *const u32) as usize;
        if !(0x40..0x1000).contains(&e_lfanew) {
            return None;
        }
        let nt = module_base + e_lfanew;
        if *(nt as *const u32) != 0x0000_4550 {
            return None;
        }
        let num_sections = *((nt + 6) as *const u16) as usize;
        let opt_hdr_size = *((nt + 20) as *const u16) as usize;
        let sec_table = nt + 24 + opt_hdr_size;
        for idx in 0..num_sections {
            let sec = sec_table + idx * 40;
            let name = std::slice::from_raw_parts(sec as *const u8, 8);
            if name.starts_with(b".text\0") {
                let vsize = *((sec + 8) as *const u32) as usize;
                let va = *((sec + 12) as *const u32) as usize;
                return Some((va, vsize));
            }
        }
        None
    }
}

fn resolve_pattern(module_base: usize, text_va: usize, text: &[u8], spec: &PatternSpec) -> usize {
    let resolved = find_pattern(text, spec.bytes, spec.mask).and_then(|match_off| {
        let instr_rva = (text_va + match_off).checked_add_signed(spec.instr_offset)?;
        let instr_addr = module_base.checked_add(instr_rva)?;
        match spec.mode {
            AddrMode::Absolute => Some(instr_addr),
            AddrMode::Relative {
                disp_offset,
                instr_len,
            } => {
                let disp_ptr = (instr_addr + disp_offset) as *const i32;
                let disp = unsafe { disp_ptr.read_unaligned() } as isize;
                let next_ip = instr_addr.checked_add(instr_len)?;
                next_ip.checked_add_signed(disp)
            }
        }
    });

    if let Some(addr) = resolved {
        let rva = addr.wrapping_sub(module_base);
        if spec.fallback_rva != 0 && rva != spec.fallback_rva {
            log_line(&format!(
                "aob {}: RVA=0x{rva:X} (fallback was 0x{:X})",
                spec.name, spec.fallback_rva
            ));
        } else {
            log_line(&format!("aob {}: RVA=0x{rva:X}", spec.name));
        }
        addr
    } else if spec.fallback_rva != 0 {
        log_line(&format!(
            "aob {}: pattern miss, using fallback RVA=0x{:X}",
            spec.name, spec.fallback_rva
        ));
        module_base + spec.fallback_rva
    } else {
        log_line(&format!("aob {}: pattern miss, no fallback", spec.name));
        0
    }
}

pub(crate) fn addresses() -> Option<&'static ResolvedAddresses> {
    RESOLVED
        .get_or_init(|| {
            let hmod = unsafe { GetModuleHandleW(None) }.ok()?;
            let module_base = hmod.0 as usize;
            let (text_va, text_size) = unsafe { find_text_section(module_base) }?;
            let text = unsafe {
                std::slice::from_raw_parts((module_base + text_va) as *const u8, text_size)
            };

            let r = |spec: PatternSpec| resolve_pattern(module_base, text_va, text, &spec);

            let world_chr_man_static = r(PatternSpec {
                name: "WorldChrMan",
                bytes: &[
                    0x41, 0x8B, 0xF0, 0x48, 0x8B, 0xDA, 0x48, 0x8B, 0xF9, 0x4C, 0x8B, 0xB5, 0xE8,
                    0x00, 0x00, 0x00, 0x4C, 0x8B, 0xBD, 0xF0, 0x00, 0x00, 0x00, 0x45, 0x33, 0xE4,
                ],
                mask: "xxxxxxxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 0x1A,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                },
                fallback_rva: 0,
            });
            let warp_to_block = r(PatternSpec {
                name: "WarpToBlock",
                bytes: &[0x0F, 0xB6, 0x93, 0xAE],
                mask: "xxxx",
                instr_offset: 0x13,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                },
                fallback_rva: RVA_WARP_TO_BLOCK,
            });
            let warp_coord_write = r(PatternSpec {
                name: "WarpCoordWrite",
                bytes: &[0x0F, 0x11, 0x80, 0xA0, 0x0A],
                mask: "xxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_WARP_COORD_WRITE,
            });
            let warp_angle_write = r(PatternSpec {
                name: "WarpAngleWrite",
                bytes: &[0x0F, 0x11, 0x80, 0xB0, 0x0A, 0x00, 0x00, 0xC3],
                mask: "xxxxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_WARP_ANGLE_WRITE,
            });
            let map_debug_flags = r(PatternSpec {
                name: "MapDebugFlags",
                bytes: &[
                    0x0F, 0xB6, 0x05, 0, 0, 0, 0, 0x88, 0x83, 0, 0, 0, 0, 0x0F, 0xB6, 0x05, 0, 0,
                    0, 0, 0x88, 0x83, 0, 0, 0, 0, 0x0F, 0xB6, 0x05, 0, 0, 0, 0, 0x88, 0x83, 0, 0,
                    0, 0, 0x0F, 0xB6, 0x05, 0, 0, 0, 0, 0x88, 0x83, 0, 0, 0, 0,
                ],
                mask: "xxx????xx????xxx????xx????xxx????xx????xxx????xx????",
                instr_offset: 0,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                },
                fallback_rva: RVA_MAP_DEBUG_FLAGS,
            });
            let item_spawn = r(PatternSpec {
                name: "ItemSpawn",
                bytes: &[0x4C, 0x8D, 0x45, 0x34],
                mask: "xxxx",
                instr_offset: 0xB,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                },
                fallback_rva: RVA_ITEM_SPAWN,
            });
            let msg_repository = r(PatternSpec {
                name: "MsgRepository",
                bytes: &[0x80, 0xF9, 0x03, 0x41],
                mask: "xxxx",
                instr_offset: 0xC,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                },
                fallback_rva: RVA_MSG_REPOSITORY,
            });
            let can_fast_travel = r(PatternSpec {
                name: "CanFastTravel",
                bytes: &[0x74, 0x14, 0xBA, 0x16],
                mask: "xxxx",
                instr_offset: 0xC,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_CAN_FAST_TRAVEL,
            });
            let no_rune_arc_loss = r(PatternSpec {
                name: "NoRuneArcLoss",
                bytes: &[0x74, 0x09, 0x66, 0xC7, 0x81, 0xFF],
                mask: "xxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_NO_RUNE_ARC_LOSS,
            });
            let no_rune_loss = r(PatternSpec {
                name: "NoRuneLossOnDeath",
                bytes: &[
                    0x48, 0x89, 0x6C, 0x24, 0x78, 0x41, 0x8B, 0xF5, 0x44, 0x89, 0x6C, 0x24, 0x28,
                    0x45, 0x0F, 0xB6, 0xE0, 0x4C, 0x89, 0x74, 0x24, 0x70, 0x48, 0x8B, 0xFA, 0x4C,
                    0x8B, 0xF9,
                ],
                mask: "xxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 0x43,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_NO_RUNE_LOSS,
            });
            let damage_apply = r(PatternSpec {
                name: "DamageApply",
                bytes: &[0x32, 0xC9, 0x41, 0x8B, 0x96, 0x28, 0x02, 0x00, 0x00],
                mask: "xxxxxxxxx",
                instr_offset: 2,
                mode: AddrMode::Absolute,
                fallback_rva: RVA_DAMAGE_APPLY,
            });

            Some(ResolvedAddresses {
                module_base,
                world_chr_man_static,
                warp_to_block,
                warp_coord_write,
                warp_angle_write,
                map_debug_flags,
                map_item_man: module_base + RVA_MAP_ITEM_MAN,
                item_spawn,
                msg_repository,
                no_rune_loss,
                no_rune_arc_loss,
                can_fast_travel,
                damage_apply,
            })
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::find_pattern;

    #[test]
    fn matches_exact_and_wildcard_patterns() {
        let hay = [0x90, 0x48, 0x8B, 0x05, 0xAA, 0xBB, 0xCC, 0xDD, 0x48, 0x85];
        assert_eq!(
            find_pattern(&hay, &[0x48, 0x8B, 0x05, 0, 0, 0, 0, 0x48], "xxx????x"),
            Some(1)
        );
        assert_eq!(find_pattern(&hay, &[0x48, 0x8B, 0xFF], "xxx"), None);
        assert_eq!(find_pattern(&hay, &[], ""), None);
        assert_eq!(find_pattern(&[0x01], &[0x01, 0x02], "xx"), None);
    }
}
