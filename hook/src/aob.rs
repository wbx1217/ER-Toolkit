use std::sync::OnceLock;

use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::log_line;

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
    pub open_map_in_combat: usize,
    pub close_map_in_combat: usize,
    pub exec_action_button: usize,
    pub damage_apply: usize,
    pub damage_manager: usize,
    pub parry_eval: usize,
    pub fall_check: usize,
    pub set_asset_enable_1: usize,
    pub set_asset_enable_2: usize,
    pub item_lot_roll: usize,
    pub is_item_lot_empty_ret: usize,
    pub award_item_lot_fn: usize,
    pub direct_item_lot_fn: usize,
}

static RESOLVED: OnceLock<Option<ResolvedAddresses>> = OnceLock::new();

enum AddrMode {
    Absolute,
    Relative {
        disp_offset: usize,
        instr_len: usize,
        adjust: isize,
    },
}

struct PatternSpec {
    name: &'static str,
    bytes: &'static [u8],
    mask: &'static str,
    instr_offset: isize,
    mode: AddrMode,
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
                if vsize == 0 || va.checked_add(vsize).is_none() {
                    return None;
                }
                return Some((va, vsize));
            }
        }
        None
    }
}

fn resolve_relative_addr(
    instr_addr: usize,
    disp: i32,
    instr_len: usize,
    adjust: isize,
) -> Option<usize> {
    instr_addr
        .checked_add(instr_len)?
        .checked_add_signed(disp as isize)?
        .checked_add_signed(adjust)
}

fn follow_jmp_thunk(code: &[u8], addr: usize) -> Option<usize> {
    if code.len() < 5 || code[0] != 0xE9 {
        return Some(addr);
    }
    let disp = i32::from_le_bytes([code[1], code[2], code[3], code[4]]);
    resolve_relative_addr(addr, disp, 5, 0)
}

fn find_call_return_addr(code: &[u8], base_addr: usize, target: usize) -> Option<usize> {
    if code.len() < 5 || target == 0 {
        return None;
    }
    for off in 0..=code.len() - 5 {
        if code[off] == 0xE8 {
            let disp = i32::from_le_bytes([
                code[off + 1],
                code[off + 2],
                code[off + 3],
                code[off + 4],
            ]);
            let call_addr = base_addr.checked_add(off)?;
            if resolve_relative_addr(call_addr, disp, 5, 0) == Some(target) {
                return call_addr.checked_add(5);
            }
        }
    }
    None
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
                adjust,
            } => {
                let text_end = text_va.checked_add(text.len())?;
                if instr_rva < text_va {
                    return None;
                }
                let disp_end = instr_rva.checked_add(disp_offset)?.checked_add(4)?;
                if disp_end > text_end {
                    return None;
                }
                let disp_ptr = instr_addr.checked_add(disp_offset)? as *const i32;
                let disp = unsafe { disp_ptr.read_unaligned() };
                resolve_relative_addr(instr_addr, disp, instr_len, adjust)
            }
        }
    });

    if let Some(addr) = resolved {
        let rva = addr.wrapping_sub(module_base);
        log_line(&format!("aob {}: RVA=0x{rva:X}", spec.name));
        addr
    } else {
        log_line(&format!("aob {}: pattern miss (disabled)", spec.name));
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
                    adjust: 0,
                },
            });
            let warp_to_block = r(PatternSpec {
                name: "WarpToBlock",
                bytes: &[0x0F, 0xB6, 0x93, 0xAE],
                mask: "xxxx",
                instr_offset: 0x13,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let warp_coord_write = r(PatternSpec {
                name: "WarpCoordWrite",
                bytes: &[0x0F, 0x11, 0x80, 0xA0, 0x0A],
                mask: "xxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
            });
            let warp_angle_write = r(PatternSpec {
                name: "WarpAngleWrite",
                bytes: &[0x0F, 0x11, 0x80, 0xB0, 0x0A, 0x00, 0x00, 0xC3],
                mask: "xxxxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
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
                // The matched movzx targets ShowAllGraces (+1); shift back to ShowAllMaps (+0).
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                    adjust: -1,
                },
            });
            let map_item_man = r(PatternSpec {
                name: "MapItemMan",
                bytes: &[
                    0x48, 0x8B, 0x0D, 0, 0, 0, 0, 0x41, 0xB0, 0x01, 0x8B, 0x53, 0x54, 0xE8, 0, 0,
                    0, 0, 0x84, 0xC0,
                ],
                mask: "xxx????xxxxxxx????xx",
                instr_offset: 0,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                    adjust: 0,
                },
            });
            let item_spawn = r(PatternSpec {
                name: "ItemSpawn",
                bytes: &[0x4C, 0x8D, 0x45, 0x34],
                mask: "xxxx",
                instr_offset: 0xB,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let msg_repository = r(PatternSpec {
                name: "MsgRepository",
                bytes: &[0x80, 0xF9, 0x03, 0x41],
                mask: "xxxx",
                instr_offset: 0xC,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                    adjust: 0,
                },
            });
            let can_fast_travel = r(PatternSpec {
                name: "CanFastTravel",
                bytes: &[0x74, 0x14, 0xBA, 0x16],
                mask: "xxxx",
                instr_offset: 0xC,
                mode: AddrMode::Absolute,
            });
            let open_map_in_combat = r(PatternSpec {
                name: "OpenMapInCombat",
                bytes: &[0x84, 0xC0, 0x74, 0x2E, 0xC7],
                mask: "xxxxx",
                instr_offset: 2,
                mode: AddrMode::Absolute,
            });
            let close_map_in_combat = r(PatternSpec {
                name: "CloseMapInCombat",
                bytes: &[
                    0xE8, 0, 0, 0, 0, 0x84, 0xC0, 0x75, 0, 0x38, 0x83, 0, 0, 0, 0, 0x75, 0, 0x83,
                    0xE6, 0xFE,
                ],
                mask: "x????xxx?xx????x?xxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
            });
            let exec_action_button = r(PatternSpec {
                name: "ExecActionButton",
                bytes: &[
                    0x48, 0x8B, 0xC4, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48,
                    0x8D, 0x68, 0xC9, 0x48, 0x81, 0xEC, 0xF0, 0x00, 0x00, 0x00, 0x48, 0xC7, 0x45,
                    0xB7, 0xFE, 0xFF, 0xFF, 0xFF, 0x48, 0x89, 0x58, 0x08, 0x48, 0x89, 0x70, 0x10,
                    0x48, 0x89, 0x78, 0x18, 0x0F, 0x29, 0x70, 0xC8, 0x0F, 0x29, 0x78, 0xB8, 0x45,
                    0x0F, 0xB6, 0xF1, 0x0F, 0x28, 0xFA, 0x8B, 0xF2, 0x4C, 0x8B, 0xE9,
                ],
                mask: "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
            });
            let no_rune_arc_loss = r(PatternSpec {
                name: "NoRuneArcLoss",
                bytes: &[0x74, 0x09, 0x66, 0xC7, 0x81, 0xFF],
                mask: "xxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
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
            });
            let damage_apply = r(PatternSpec {
                name: "DamageApply",
                bytes: &[0x32, 0xC9, 0x41, 0x8B, 0x96, 0x28, 0x02, 0x00, 0x00],
                mask: "xxxxxxxxx",
                instr_offset: 2,
                mode: AddrMode::Absolute,
            });
            let damage_manager = r(PatternSpec {
                name: "DamageManager",
                bytes: &[0x48, 0x3B, 0xDF, 0x0F, 0x84, 0x87, 0x01],
                mask: "xxxxxxx",
                instr_offset: 0x27,
                mode: AddrMode::Relative {
                    disp_offset: 3,
                    instr_len: 7,
                    adjust: 0,
                },
            });
            let parry_eval = r(PatternSpec {
                name: "ParryEval",
                bytes: &[
                    0x48, 0x8B, 0x41, 0x40, 0x48, 0xC1, 0xE8, 0x25, 0xA8, 0x01, 0x74, 0x09, 0xF6,
                    0x87, 0x15, 0x01, 0x00, 0x00, 0x10, 0x74, 0x08,
                ],
                mask: "xxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 12,
                mode: AddrMode::Absolute,
            });

            let fall_check = r(PatternSpec {
                name: "LandingDamageCheck",
                bytes: crate::fall::PATTERN,
                mask: "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 19,
                mode: AddrMode::Absolute,
            });
            let set_asset_enable_pat: &[u8] = &[
                0x44, 0x38, 0x73, 0x04, 0x0F, 0x95, 0xC3, 0x8B, 0x7D, 0x77, 0x8B, 0xC7, 0x83, 0xFF,
                0xFF, 0x41, 0x0F, 0x44, 0xC6, 0x89, 0x45, 0x77, 0x0F, 0xB6, 0xD3, 0x48, 0x8D, 0x4D,
                0x77, 0xE8, 0, 0, 0, 0, 0x8B, 0xC7, 0x83, 0xFF, 0xFF, 0x41, 0x0F, 0x44, 0xC6, 0x89,
                0x45, 0x77, 0x0F, 0xB6, 0xD3, 0x48, 0x8D, 0x4D, 0x77, 0xE8, 0, 0, 0, 0,
            ];
            let set_asset_enable_mask =
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx????xxxxxxxxxxxxxxxxxxxx????";
            let set_asset_enable_1 = r(PatternSpec {
                name: "SetAssetEnable1",
                bytes: set_asset_enable_pat,
                mask: set_asset_enable_mask,
                instr_offset: 29,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let set_asset_enable_2 = r(PatternSpec {
                name: "SetAssetEnable2",
                bytes: set_asset_enable_pat,
                mask: set_asset_enable_mask,
                instr_offset: 53,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let item_lot_roll = r(PatternSpec {
                name: "ItemLotRoll",
                bytes: &[
                    0x48, 0x83, 0xEC, 0x28, 0x80, 0x3D, 0, 0, 0, 0, 0x00, 0x49, 0x8B, 0xC1, 0x74,
                    0x17, 0x45, 0x84, 0xC0, 0x74, 0x12, 0x44, 0x8B, 0x4C, 0x24, 0x50, 0x4C, 0x8B,
                    0xC0, 0xE8,
                ],
                mask: "xxxxxx????xxxxxxxxxxxxxxxxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
            });
            let is_item_lot_empty_fn = r(PatternSpec {
                name: "IsItemLotEmpty",
                bytes: &[
                    0x48, 0x8B, 0x0D, 0, 0, 0, 0, 0x41, 0xB0, 0x01, 0x8B, 0x53, 0x54, 0xE8, 0, 0,
                    0, 0, 0x84, 0xC0,
                ],
                mask: "xxx????xxxxxxx????xx",
                instr_offset: 13,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let is_item_lot_empty_ret = if is_item_lot_empty_fn != 0 && item_lot_roll != 0 {
                let code =
                    unsafe { std::slice::from_raw_parts(is_item_lot_empty_fn as *const u8, 0x120) };
                let ret =
                    find_call_return_addr(code, is_item_lot_empty_fn, item_lot_roll).unwrap_or(0);
                if ret != 0 {
                    log_line(&format!(
                        "aob IsItemLotEmptyRet: RVA=0x{:X}",
                        ret.wrapping_sub(module_base)
                    ));
                } else {
                    log_line("aob IsItemLotEmptyRet: call not found (disabled)");
                }
                ret
            } else {
                0
            };
            let award_thunk = r(PatternSpec {
                name: "AwardItemLotThunk",
                bytes: &[
                    0x48, 0x8B, 0x0D, 0, 0, 0, 0, 0x41, 0xB9, 0x02, 0x00, 0x00, 0x00, 0x45, 0x8D,
                    0x41, 0x02, 0x8B, 0xD3, 0xE8, 0, 0, 0, 0,
                ],
                mask: "xxx????xxxxxxxxxxxxx????",
                instr_offset: 19,
                mode: AddrMode::Relative {
                    disp_offset: 1,
                    instr_len: 5,
                    adjust: 0,
                },
            });
            let award_item_lot_fn = if award_thunk != 0 {
                let code = unsafe { std::slice::from_raw_parts(award_thunk as *const u8, 5) };
                let dest = follow_jmp_thunk(code, award_thunk).unwrap_or(0);
                if dest != 0 {
                    log_line(&format!(
                        "aob AwardItemLotFn: RVA=0x{:X}",
                        dest.wrapping_sub(module_base)
                    ));
                }
                dest
            } else {
                0
            };
            let direct_item_lot_fn = r(PatternSpec {
                name: "DirectItemLotFn",
                bytes: &[
                    0x48, 0x8B, 0xC4, 0x55, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41,
                    0x57, 0x48, 0x8D, 0xA8, 0x18, 0xFF, 0xFF, 0xFF, 0x48, 0x81, 0xEC, 0xB0, 0x01,
                    0x00, 0x00, 0x48, 0xC7, 0x44, 0x24, 0x58, 0xFE, 0xFF, 0xFF, 0xFF, 0x48, 0x89,
                    0x58, 0x20, 0x0F, 0x29, 0x70, 0xB8, 0x48, 0x8B, 0x05, 0, 0, 0, 0, 0x48, 0x33,
                    0xC4, 0x48, 0x89, 0x85, 0x90, 0x00, 0x00, 0x00, 0x4D, 0x8B, 0xF8, 0x44, 0x8B,
                    0xF2, 0x48, 0x8B, 0xF1, 0x4C, 0x8B, 0xA5, 0x18, 0x01, 0x00, 0x00, 0x45, 0x33,
                ],
                mask: "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx????xxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                instr_offset: 0,
                mode: AddrMode::Absolute,
            });
            Some(ResolvedAddresses {
                fall_check,
                set_asset_enable_1,
                set_asset_enable_2,
                item_lot_roll,
                is_item_lot_empty_ret,
                award_item_lot_fn,
                direct_item_lot_fn,
                module_base,
                world_chr_man_static,
                warp_to_block,
                warp_coord_write,
                warp_angle_write,
                map_debug_flags,
                map_item_man,
                item_spawn,
                msg_repository,
                no_rune_loss,
                no_rune_arc_loss,
                can_fast_travel,
                open_map_in_combat,
                close_map_in_combat,
                exec_action_button,
                damage_apply,
                damage_manager,
                parry_eval,
            })
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::{find_pattern, resolve_relative_addr};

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

    #[test]
    fn matches_map_item_man_pattern() {
        let sample = [
            0x48, 0x8B, 0x0D, 0xFC, 0x6B, 0xBB, 0x03, 0x41, 0xB0, 0x01, 0x8B, 0x53, 0x54, 0xE8,
            0x61, 0x3E, 0x3A, 0x00, 0x84, 0xC0,
        ];
        assert_eq!(
            find_pattern(
                &sample,
                &[
                    0x48, 0x8B, 0x0D, 0, 0, 0, 0, 0x41, 0xB0, 0x01, 0x8B, 0x53, 0x54, 0xE8, 0, 0,
                    0, 0, 0x84, 0xC0,
                ],
                "xxx????xxxxxxx????xx",
            ),
            Some(0)
        );
    }

    #[test]
    fn adjusts_relative_target_for_map_debug_flags() {
        let instr_addr = 0x1_409C_4E0Fusize;
        let disp = (0x1_43D7_4051usize - (instr_addr + 7)) as i32;
        assert_eq!(
            resolve_relative_addr(instr_addr, disp, 7, 0),
            Some(0x1_43D7_4051)
        );
        assert_eq!(
            resolve_relative_addr(instr_addr, disp, 7, -1),
            Some(0x1_43D7_4050)
        );
    }

    #[test]
    fn follows_jmp_thunk_and_finds_call_return_addr() {
        let thunk_addr = 0x1_4055_DC70usize;
        let dest = 0x1_4056_4170usize;
        let disp = (dest as isize - (thunk_addr + 5) as isize) as i32;
        let mut thunk = [0xE9u8, 0, 0, 0, 0];
        thunk[1..5].copy_from_slice(&disp.to_le_bytes());
        assert_eq!(super::follow_jmp_thunk(&thunk, thunk_addr), Some(dest));
        assert_eq!(
            super::follow_jmp_thunk(&[0x48, 0x83, 0xEC, 0x28, 0x90], thunk_addr),
            Some(thunk_addr)
        );

        let fn_addr = 0x1_4055_BD50usize;
        let target = 0x1_4055_8580usize;
        let mut body = [0x90u8; 16];
        let call_addr = fn_addr + 6;
        let call_disp = (target as isize - (call_addr + 5) as isize) as i32;
        body[6] = 0xE8;
        body[7..11].copy_from_slice(&call_disp.to_le_bytes());
        assert_eq!(
            super::find_call_return_addr(&body, fn_addr, target),
            Some(call_addr + 5)
        );
        assert_eq!(
            super::find_call_return_addr(&body, fn_addr, target + 0x10),
            None
        );
    }
}
