use std::ffi::c_void;

use eldenring::cs::{BonfireWarpParam, CSEventFlagMan, EquipParamWeapon, SoloParamRepository};
use er_protocol::{HookResponse, BonfireInfo};
use fromsoftware_shared::FromStatic;

use crate::aob;
use crate::log_line;

const BASE_MAP_FLAGS: &[u32] = &[
    62004, 62005, 62006, 62007, 62008, 62009, 62010, 62011, 62012, 62022, 62021, 62020, 62031,
    62030, 62032, 62041, 62040, 62052, 62051, 62050, 62063, 62062, 62061, 62060, 62064, 62103,
    62102, 82001,
];
const DLC_MAP_FLAGS: &[u32] = &[62080, 62081, 62082, 62083, 62084, 82002];
const FLAG_SEE_UNDERGROUND_GRACES: u32 = 82001;
const FLAG_SEE_DLC_GRACES: u32 = 82002;

pub(crate) fn can_map_debug_flags() -> bool {
    aob::addresses().is_some_and(|a| a.map_debug_flags != 0)
}

pub(crate) fn map_debug_flag_ptr(offset: usize) -> Option<*mut bool> {
    let addrs = aob::addresses()?;
    if addrs.map_debug_flags == 0 {
        return None;
    }
    Some((addrs.map_debug_flags + offset) as *mut bool)
}

pub(crate) fn unlock_all_maps() -> Result<(), String> {
    let mgr = unsafe { CSEventFlagMan::instance_mut() }.map_err(|_| "状态系统未就绪".to_string())?;
    for &flag in BASE_MAP_FLAGS.iter().chain(DLC_MAP_FLAGS.iter()) {
        mgr.virtual_memory_flag.set_flag(flag, true);
    }
    log_line(&format!(
        "UnlockMap: set {} flags",
        BASE_MAP_FLAGS.len() + DLC_MAP_FLAGS.len()
    ));
    Ok(())
}

pub(crate) fn unlock_all_graces() -> Result<(), String> {
    let flag_ids: Vec<u32> = {
        let repo =
            unsafe { SoloParamRepository::instance() }.map_err(|_| "游戏数据尚未就绪".to_string())?;
        repo.rows::<BonfireWarpParam>()
            .filter_map(|(_, row)| {
                let id = row.eventflag_id();
                if id > 0 { Some(id) } else { None }
            })
            .collect()
    };
    let mgr = unsafe { CSEventFlagMan::instance_mut() }.map_err(|_| "状态系统未就绪".to_string())?;
    for &flag in &flag_ids {
        mgr.virtual_memory_flag.set_flag(flag, true);
    }
    mgr.virtual_memory_flag
        .set_flag(FLAG_SEE_UNDERGROUND_GRACES, true);
    mgr.virtual_memory_flag.set_flag(FLAG_SEE_DLC_GRACES, true);
    log_line(&format!(
        "UnlockGrace(permanent): set {} flags",
        flag_ids.len()
    ));
    Ok(())
}

pub(crate) fn dump_bonfires() -> HookResponse {
    let Ok(repo) = (unsafe { SoloParamRepository::instance() }) else {
        return HookResponse::Error("游戏数据尚未就绪".into());
    };
    let list: Vec<BonfireInfo> = repo
        .rows::<BonfireWarpParam>()
        .map(|(param_id, row)| BonfireInfo {
            param_id,
            bonfire_entity_id: row.bonfire_entity_id(),
            eventflag_id: row.eventflag_id(),
            area_no: row.area_no(),
            grid_x_no: row.grid_x_no(),
            grid_z_no: row.grid_z_no(),
            cleared_event_flag_id: row.cleared_event_flag_id(),
        })
        .collect();
    log_line(&format!("DumpBonfires returned {} rows", list.len()));
    HookResponse::Bonfires(list)
}

unsafe fn lookup_fmg_name(msg_repo: usize, category: u32, entry_id: u32) -> Option<String> {
    unsafe {
        let version_count = *((msg_repo + 0x10) as *const u32);
        let category_count = *((msg_repo + 0x14) as *const u32);
        if category >= category_count || version_count == 0 {
            return None;
        }
        let versions_array = *((msg_repo + 0x08) as *const usize);
        if versions_array <= 0x10000 {
            return None;
        }
        for ver in (0..version_count).rev() {
            let version_ptr = *((versions_array + (ver as usize) * 8) as *const usize);
            if version_ptr <= 0x10000 {
                continue;
            }
            let fmg = *((version_ptr + (category as usize) * 8) as *const usize);
            if fmg <= 0x10000 {
                continue;
            }
            let file_size = *((fmg + 0x04) as *const u32) as usize;
            let range_count = *((fmg + 0x0C) as *const i32);
            let string_count = *((fmg + 0x10) as *const i32);
            let string_table = *((fmg + 0x18) as *const usize);
            if range_count <= 0 || string_count <= 0 || string_table <= 0x10000 {
                continue;
            }
            for r in 0..(range_count as usize) {
                if file_size > 0 && 0x28usize.saturating_add((r + 1).saturating_mul(0x10)) > file_size
                {
                    break;
                }
                let desc = fmg + 0x28 + r * 0x10;
                let base_idx = *(desc as *const u32);
                let start_id = *((desc + 4) as *const u32);
                let end_id = *((desc + 8) as *const u32);
                if entry_id >= start_id && entry_id <= end_id {
                    let idx = base_idx as usize + (entry_id - start_id) as usize;
                    if idx >= string_count as usize {
                        continue;
                    }
                    let str_off = *((string_table + idx * 8) as *const usize);
                    if str_off == 0 || (file_size > 0 && str_off + 2 > file_size) {
                        continue;
                    }
                    let max_chars = if file_size > 0 {
                        ((file_size - str_off) / 2).min(128)
                    } else {
                        128
                    };
                    let s_ptr = (fmg + str_off) as *const u16;
                    let mut len = 0usize;
                    while len < max_chars && *s_ptr.add(len) != 0 {
                        len += 1;
                    }
                    if len > 0 {
                        let slice = std::slice::from_raw_parts(s_ptr, len);
                        let s = String::from_utf16_lossy(slice);
                        if !s.is_empty() && s != "%null%" && !s.starts_with("[ERROR]") {
                            return Some(s);
                        }
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn fetch_localized_names(item_ids: Vec<u32>) -> HookResponse {
    let Some(addrs) = aob::addresses() else {
        return HookResponse::LocalizedNames(Vec::new());
    };
    if addrs.msg_repository == 0 {
        return HookResponse::LocalizedNames(Vec::new());
    }
    let msg_repo = unsafe { *(addrs.msg_repository as *const usize) };
    if msg_repo <= 0x10000 {
        return HookResponse::LocalizedNames(Vec::new());
    }
    let mut out = Vec::new();
    for item_id in item_ids {
        let cat = item_id >> 28;
        let entry_id = item_id & 0x0FFF_FFFF;
        let fmg_cats: &[u32] = match cat {
            0 => &[310, 11],
            1 => &[313, 12],
            2 => &[316, 13],
            4 => &[319, 10],
            8 => &[322, 35],
            _ => continue,
        };
        for &fc in fmg_cats {
            if let Some(name) = unsafe { lookup_fmg_name(msg_repo, fc, entry_id) } {
                out.push((item_id, name));
                break;
            }
        }
    }
    log_line(&format!("FetchLocalizedNames resolved {} items", out.len()));
    HookResponse::LocalizedNames(out)
}

#[repr(C)]
struct ItemSpawnInfo {
    count: i32,
    item_id: u32,
    quantity: i32,
    unk_neg1: i32,
    aow_id: i32,
}

pub(crate) fn spawn_item(
    item_id: u32,
    count: u32,
    upgrade: u8,
    ash_of_war: Option<u32>,
    infusion: u8,
) -> Result<(), String> {
    er_protocol::validate_item_gib(item_id, count, upgrade).map_err(str::to_string)?;
    let category = item_id >> 28;

    let (final_id, qty, aow_id) = if category == 0 {
        // Apply infusion offset only when the infused variant exists in EquipParamWeapon.
        let inf_off = if (1..=12).contains(&infusion) && count <= 1 {
            let candidate_base = item_id.saturating_add((infusion as u32) * 100);
            let valid = unsafe { SoloParamRepository::instance() }
                .ok()
                .is_some_and(|repo| repo.get::<EquipParamWeapon>(candidate_base).is_some());
            if valid { (infusion as u32) * 100 } else { 0 }
        } else {
            0
        };
        let id = item_id
            .saturating_add(inf_off)
            .saturating_add(upgrade.min(25) as u32);
        let qty = if upgrade > 0 || count <= 1 {
            1i32
        } else {
            count.clamp(1, 999) as i32
        };
        let aow = ash_of_war.map(|v| v as i32).unwrap_or(-1);
        (id, qty, aow)
    } else {
        (item_id, count.clamp(1, 999) as i32, -1i32)
    };

    let addrs = aob::addresses().ok_or_else(|| "游戏尚未就绪".to_string())?;
    if addrs.map_item_man == 0 || addrs.item_spawn == 0 {
        return Err("当前游戏版本暂不支持物品生成".into());
    }
    let map_item_man = unsafe { *(addrs.map_item_man as *const *mut c_void) };
    if map_item_man.is_null() {
        return Err("游戏数据尚未就绪".into());
    }

    let info = ItemSpawnInfo {
        count: 1,
        item_id: final_id,
        quantity: qty,
        unk_neg1: -1,
        aow_id,
    };
    let mut out_buf = [0u8; 0x20];
    let spawn_fn: extern "C" fn(*mut c_void, *const ItemSpawnInfo, *mut u8, u32) =
        unsafe { std::mem::transmute(addrs.item_spawn) };
    spawn_fn(map_item_man, &info, out_buf.as_mut_ptr(), 0);
    log_line(&format!("ItemGib id=0x{final_id:X} qty={qty} aow={aow_id}"));
    Ok(())
}
