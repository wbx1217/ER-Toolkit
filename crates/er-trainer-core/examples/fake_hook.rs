use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use er_protocol::{
    ActionCommand, FeatureCapability, FeatureId, FeatureValue, HookRequest, HookResponse,
    PIPE_NAME, TargetSnapshot, TelemetrySnapshot, ids, pickup_mask, read_frame, write_frame,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};

struct PipeHandle(HANDLE);

impl PipeHandle {
    fn create_and_wait(name: &str) -> io::Result<Self> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        wide.push(0);
        let h = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let handle = Self(h);
        let ok = unsafe { ConnectNamedPipe(handle.0, std::ptr::null_mut()) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_CONNECTED {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
        Ok(handle)
    }
}

impl Read for PipeHandle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                self.0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "pipe read failed",
            ));
        }
        Ok(read as usize)
    }
}

impl Write for PipeHandle {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                self.0,
                buf.as_ptr(),
                buf.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "pipe write failed",
            ));
        }
        Ok(written as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        unsafe {
            FlushFileBuffers(self.0);
        }
        Ok(())
    }
}

impl Drop for PipeHandle {
    fn drop(&mut self) {
        unsafe {
            FlushFileBuffers(self.0);
            DisconnectNamedPipe(self.0);
            CloseHandle(self.0);
        }
    }
}

fn load_initial_snapshot() -> TelemetrySnapshot {
    let fixture = Path::new("docs/test-fixtures/live-snapshot.json");
    if let Ok(raw) = fs::read_to_string(fixture)
        && let Ok(mut snap) = serde_json::from_str::<TelemetrySnapshot>(&raw)
    {
        snap.active_toggles.clear();
        snap.player_speed = 1.0;
        snap.buff_duration_mult = 1.0;
        snap.light_mode = 0;
        snap.auto_pickup_mask = pickup_mask::DEFAULT;
        snap.parry_display = er_protocol::parry_display::PRACTICE;
        println!("[fake_hook] loaded fixture {}", fixture.display());
        return snap;
    }
    println!("[fake_hook] using default mock telemetry");
    TelemetrySnapshot {
        in_world: true,
        scadutree_blessing: 12,
        spirit_ash_blessing: 7,
        time_hour: 14,
        time_minute: 30,
        pos: [120.5, 18.2, -45.0],
        active_toggles: Vec::new(),
        player_speed: 1.0,
        buff_duration_mult: 1.0,
        light_mode: 0,
        block_id: 0,
        damage_out_mult: 1.0,
        damage_in_mult: 1.0,
        auto_pickup_range: 2.0,
        auto_pickup_mask: pickup_mask::DEFAULT,
        parry_display: er_protocol::parry_display::PRACTICE,
        session_id: 1,
    }
}

fn capabilities() -> Vec<FeatureCapability> {
    let all = [
        ids::GOD_MODE,
        ids::INF_HP,
        ids::NO_FALL_DAMAGE,
        ids::INF_FP,
        ids::INF_STAMINA,
        ids::INF_GOODS,
        ids::INF_ARROWS,
        ids::ONE_HIT_KILL,
        ids::HORSE_NO_DEAD,
        ids::DISABLE_ENEMY_AI,
        ids::IMMUNE_STATUS,
        ids::NO_RUNE_LOSS,
        ids::OUTGOING_DAMAGE_MULT,
        ids::INCOMING_DAMAGE_MULT,
        ids::PARRY_ASSIST,
        ids::PARRY_DISPLAY,
        ids::FULL_FRAME_PARRY,
        ids::STEALTH_MODE,
        ids::INFINITE_GREAT_RUNE,
        ids::FREEZE_TIME,
        ids::PLAYER_SPEED,
        ids::AUTO_PICKUP,
        ids::AUTO_PICKUP_RANGE,
        ids::AUTO_PICKUP_SKIP_MINE_STONES,
        ids::AUTO_PICKUP_MASK,
        ids::SHOW_ALL_MAPS,
        ids::SHOW_ALL_GRACES,
        ids::FORCE_FAST_TRAVEL,
        ids::LIGHT_MODE,
        ids::SENTRY_TORCH_REVEAL,
        ids::BUFF_DURATION_MULT,
        ids::RUNES,
        ids::SCADUTREE_BLESSING,
        ids::SPIRIT_ASH_BLESSING,
    ];
    all.into_iter()
        .map(|id| FeatureCapability {
            id,
            available: true,
            reason: None,
        })
        .collect()
}

fn rollback(toggles: &mut HashSet<FeatureId>, snap: &mut TelemetrySnapshot) {
    toggles.clear();
    snap.active_toggles.clear();
    snap.player_speed = 1.0;
    snap.buff_duration_mult = 1.0;
    snap.light_mode = 0;
    snap.damage_out_mult = 1.0;
    snap.damage_in_mult = 1.0;
    snap.auto_pickup_range = 2.0;
    snap.auto_pickup_mask = pickup_mask::DEFAULT;
    snap.parry_display = er_protocol::parry_display::PRACTICE;
}

fn mock_malenia_target() -> TargetSnapshot {
    TargetSnapshot {
        hp: 18473,
        max_hp: 33251,
        fp: 0,
        max_fp: 0,
        stamina: 0,
        max_stamina: 0,
        stagger: 42.5,
        max_stagger: 80.0,
        stagger_recover_time: 4.8,
        damage_mults: [0.9, 0.9, 0.9, 0.9, 0.8, 1.0, 0.8, 0.6],
        base_damage_mults: [0.9, 0.9, 0.9, 0.9, 0.8, 1.0, 0.8, 0.6],
        status_cur: [420, 420, 240, 0, 306, 386, 0],
        status_max: [420, 420, 420, 0, 306, 386, 0],
        status_immune: [false, false, false, true, false, false, true],
        is_common_enemy: false,
    }
}

fn handle(
    req: HookRequest,
    toggles: &mut HashSet<FeatureId>,
    snap: &mut TelemetrySnapshot,
    defeated: &mut HashSet<u32>,
) -> HookResponse {
    match req {
        HookRequest::SessionAction {
            session_id,
            cmd,
            night,
        } => {
            if session_id != snap.session_id {
                return HookResponse::Error("会话失效".into());
            }
            if night {
                handle(
                    HookRequest::RunAction(ActionCommand::SetTime {
                        hour: 22,
                        minute: 0,
                    }),
                    toggles,
                    snap,
                    defeated,
                );
            }
            handle(HookRequest::RunAction(cmd), toggles, snap, defeated)
        }
        HookRequest::SessionFeature {
            session_id,
            id,
            value,
        } => {
            if session_id != snap.session_id {
                return HookResponse::Error("会话失效".into());
            }
            handle(
                HookRequest::SetFeature { id, value },
                toggles,
                snap,
                defeated,
            )
        }
        HookRequest::Ping => HookResponse::Pong,
        HookRequest::GetCapabilities => HookResponse::Capabilities(capabilities()),
        HookRequest::GetTelemetry => {
            snap.active_toggles = toggles.iter().copied().collect();
            HookResponse::Telemetry(snap.clone())
        }
        HookRequest::GetTargetSnapshot => HookResponse::Target(Some(mock_malenia_target())),
        HookRequest::BossProgress => HookResponse::Ack,
        HookRequest::BossFlags { flags, .. } | HookRequest::QueryEventFlags(flags) => {
            let res = flags
                .into_iter()
                .map(|f| (f, defeated.contains(&f)))
                .collect();
            HookResponse::EventFlags(res)
        }
        HookRequest::DumpBonfires => HookResponse::Bonfires(Vec::new()),
        HookRequest::FetchLocalizedNames(req_ids) => {
            let pairs = req_ids
                .into_iter()
                .filter_map(|id| match id {
                    9_060_000 => Some((id, "名刀月隐".to_string())),
                    0x40002774 => Some((id, "锻造石[1]".to_string())),
                    _ => None,
                })
                .collect();
            HookResponse::LocalizedNames(pairs)
        }
        HookRequest::SetFeature { id, value } => match (id, value) {
            (ids::PLAYER_SPEED, FeatureValue::Float(s)) => {
                snap.player_speed = s.clamp(0.5, 4.0);
                HookResponse::Ack
            }
            (ids::AUTO_PICKUP_RANGE, FeatureValue::Float(r)) => {
                snap.auto_pickup_range = if r.is_finite() {
                    r.clamp(1.0, 10.0)
                } else {
                    2.0
                };
                HookResponse::Ack
            }
            (ids::AUTO_PICKUP_MASK, FeatureValue::Int(m)) => {
                snap.auto_pickup_mask = (m as u8) & pickup_mask::ALL;
                HookResponse::Ack
            }
            (ids::PARRY_DISPLAY, FeatureValue::Int(m)) => {
                snap.parry_display = (m as u8) & er_protocol::parry_display::ANALYSIS;
                HookResponse::Ack
            }
            (ids::LIGHT_MODE, FeatureValue::Int(m)) => {
                snap.light_mode = m.clamp(0, 3) as u8;
                HookResponse::Ack
            }
            (ids::BUFF_DURATION_MULT, FeatureValue::Float(m)) => {
                snap.buff_duration_mult = if m <= 0.01 { 0.0 } else { m.clamp(1.0, 10.0) };
                HookResponse::Ack
            }
            (ids::OUTGOING_DAMAGE_MULT, FeatureValue::Float(m)) => {
                snap.damage_out_mult = m.clamp(0.0, 100.0);
                HookResponse::Ack
            }
            (ids::INCOMING_DAMAGE_MULT, FeatureValue::Float(m)) => {
                snap.damage_in_mult = m.clamp(0.0, 100.0);
                HookResponse::Ack
            }
            (ids::RUNES, FeatureValue::Int(_)) => HookResponse::Ack,
            (ids::SCADUTREE_BLESSING, FeatureValue::Int(v)) => {
                snap.scadutree_blessing = v.clamp(0, 20) as u8;
                HookResponse::Ack
            }
            (ids::SPIRIT_ASH_BLESSING, FeatureValue::Int(v)) => {
                snap.spirit_ash_blessing = v.clamp(0, 10) as u8;
                HookResponse::Ack
            }
            (fid, FeatureValue::Bool(on)) => {
                if on {
                    toggles.insert(fid);
                } else {
                    toggles.remove(&fid);
                }
                HookResponse::Ack
            }
            _ => HookResponse::Ack,
        },
        HookRequest::RunAction(cmd) => match cmd {
            ActionCommand::SetTime { hour, minute } => {
                snap.time_hour = hour % 24;
                snap.time_minute = minute % 60;
                HookResponse::Ack
            }
            ActionCommand::AdvanceTimeHours(h) => {
                snap.time_hour = (snap.time_hour + h) % 24;
                HookResponse::Ack
            }
            ActionCommand::WarpCoords { pos } => {
                snap.pos = pos;
                HookResponse::Ack
            }
            ActionCommand::WarpBlock(target) => {
                snap.block_id = target.block_id as i32;
                snap.pos = target.pos;
                HookResponse::Ack
            }
            ActionCommand::ApplySpEffect { .. } | ActionCommand::RemoveSpEffect { .. } => {
                HookResponse::Ack
            }
            ActionCommand::ResetEventFlags { .. } => HookResponse::Error("旧版请求".into()),
            ActionCommand::BossChallenge { boss, rematch } => {
                if rematch {
                    defeated.remove(&boss);
                }
                HookResponse::Ack
            }
            ActionCommand::RollbackAll => {
                rollback(toggles, snap);
                HookResponse::Ack
            }
            ActionCommand::AddRunes(_)
            | ActionCommand::UnlockMap { .. }
            | ActionCommand::UnlockGrace { .. }
            | ActionCommand::ItemGib { .. } => HookResponse::Ack,
        },
    }
}

fn main() {
    let once = std::env::args().any(|a| a == "--once");
    let mut snap = load_initial_snapshot();
    let mut toggles = HashSet::new();
    let mut defeated = HashSet::from([10000800u32, 15000800u32]); // Godrick & Malenia mock defeated

    println!("[fake_hook] listening on {PIPE_NAME} (once={once})");
    loop {
        let mut pipe = match PipeHandle::create_and_wait(PIPE_NAME) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[fake_hook] pipe error: {e}");
                break;
            }
        };
        while let Ok(req) = read_frame::<_, HookRequest>(&mut pipe) {
            let resp = handle(req, &mut toggles, &mut snap, &mut defeated);
            if write_frame(&mut pipe, &resp).is_err() {
                break;
            }
        }
        rollback(&mut toggles, &mut snap);
        println!("[fake_hook] client disconnected; temporary state rolled back");
        if once {
            break;
        }
    }
}
