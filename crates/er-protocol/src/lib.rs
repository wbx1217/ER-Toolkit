#![forbid(unsafe_code)]

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

pub const PIPE_NAME: &str = r"\\.\pipe\er_toolkit_hook_v1";
pub const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;

pub fn hash_session(save_slot: i32, char_name: &[u16; 17]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in save_slot.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    for &unit in char_name {
        for b in unit.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        if unit == 0 {
            break;
        }
    }
    if hash == 0 { 1 } else { hash }
}

const ILLEGAL_ITEM_IDS: &[u32] = &[
    0x101DD050, // Deathbed Smalls (cut)
    0x101DD051, 0x101DC880, // Brave's cut armor set
    0x101DC881, 0x101DC882, 0x101DC883,
];

/// Single source of truth for ItemGib safety validation across core and hook.
pub fn validate_item_gib(item_id: u32, count: u32, upgrade: u8) -> Result<(), &'static str> {
    if item_id == 0 {
        return Err("无效的物品 ID");
    }
    if ILLEGAL_ITEM_IDS.contains(&item_id) {
        return Err("已拦截废案/异常物品");
    }
    let category = item_id >> 28;
    if !matches!(category, 0 | 1 | 2 | 4 | 8) {
        return Err("不支持的物品类别");
    }
    if !(1..=999).contains(&count) {
        return Err("物品数量必须在 1~999 之间");
    }
    if upgrade > 25 {
        return Err("强化等级不能超过 +25");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FeatureId(pub u16);

pub mod ids {
    use super::FeatureId;

    // Combat & survival
    pub const GOD_MODE: FeatureId = FeatureId(1);
    pub const INF_HP: FeatureId = FeatureId(2);
    pub const INF_FP: FeatureId = FeatureId(3);
    pub const INF_STAMINA: FeatureId = FeatureId(4);
    pub const INF_GOODS: FeatureId = FeatureId(5);
    pub const INF_ARROWS: FeatureId = FeatureId(6);
    pub const ONE_HIT_KILL: FeatureId = FeatureId(7);
    pub const HORSE_NO_DEAD: FeatureId = FeatureId(8);
    pub const DISABLE_ENEMY_AI: FeatureId = FeatureId(9);
    pub const IMMUNE_STATUS: FeatureId = FeatureId(10);
    pub const NO_RUNE_LOSS: FeatureId = FeatureId(11);
    pub const OUTGOING_DAMAGE_MULT: FeatureId = FeatureId(12);
    pub const INCOMING_DAMAGE_MULT: FeatureId = FeatureId(13);
    pub const PARRY_ASSIST: FeatureId = FeatureId(14);
    pub const FULL_FRAME_PARRY: FeatureId = FeatureId(15);
    pub const STEALTH_MODE: FeatureId = FeatureId(16);
    pub const TARGET_HUD: FeatureId = FeatureId(17);
    pub const NO_FALL_DAMAGE: FeatureId = FeatureId(18);

    // World & movement
    pub const FREEZE_TIME: FeatureId = FeatureId(20);
    pub const PLAYER_SPEED: FeatureId = FeatureId(21);
    pub const SHOW_ALL_MAPS: FeatureId = FeatureId(22);
    pub const SHOW_ALL_GRACES: FeatureId = FeatureId(23);
    pub const FORCE_FAST_TRAVEL: FeatureId = FeatureId(24);
    pub const AUTO_PICKUP: FeatureId = FeatureId(25);
    pub const AUTO_PICKUP_RANGE: FeatureId = FeatureId(26);
    pub const AUTO_PICKUP_SKIP_MINE_STONES: FeatureId = FeatureId(27);
    pub const AUTO_PICKUP_MASK: FeatureId = FeatureId(28);

    // Special effects & weapon buffs (player-scoped, temporary)
    /// `Int`: 0 = off, 1 = starlight (body), 2 = lantern, 3 = sentry torch head light.
    pub const LIGHT_MODE: FeatureId = FeatureId(30);
    pub const BUFF_DURATION_MULT: FeatureId = FeatureId(31);
    /// Independent passive anti-invisibility effect (Sentry's Torch, SpEffect 416).
    pub const SENTRY_TORCH_REVEAL: FeatureId = FeatureId(32);
    pub const INFINITE_GREAT_RUNE: FeatureId = FeatureId(33);

    pub const PARRY_DISPLAY: FeatureId = FeatureId(34);

    // Character stats & DLC blessings (persistent)
    pub const RUNES: FeatureId = FeatureId(40);
    pub const LEVEL: FeatureId = FeatureId(41);
    pub const VIGOR: FeatureId = FeatureId(42);
    pub const MIND: FeatureId = FeatureId(43);
    pub const ENDURANCE: FeatureId = FeatureId(44);
    pub const STRENGTH: FeatureId = FeatureId(45);
    pub const DEXTERITY: FeatureId = FeatureId(46);
    pub const INTELLIGENCE: FeatureId = FeatureId(47);
    pub const FAITH: FeatureId = FeatureId(48);
    pub const ARCANE: FeatureId = FeatureId(49);
    pub const SCADUTREE_BLESSING: FeatureId = FeatureId(50);
    pub const SPIRIT_ASH_BLESSING: FeatureId = FeatureId(51);

    pub fn is_persistent_feature(id: FeatureId) -> bool {
        matches!(
            id,
            RUNES
                | LEVEL
                | VIGOR
                | MIND
                | ENDURANCE
                | STRENGTH
                | DEXTERITY
                | INTELLIGENCE
                | FAITH
                | ARCANE
                | SCADUTREE_BLESSING
                | SPIRIT_ASH_BLESSING
        )
    }
}

pub mod parry_display {
    pub const ENEMY: u8 = 1;
    pub const PLAYER: u8 = 2;
    pub const BLOCKED: u8 = 4;
    pub const WINDOW: u8 = 8;
    pub const UNKNOWN: u8 = 16;
    pub const TRACE: u8 = 32;
    pub const INTERCEPT: u8 = 64;
    pub const PRACTICE: u8 = ENEMY | PLAYER | INTERCEPT;
    pub const ANALYSIS: u8 = PRACTICE | BLOCKED | WINDOW | UNKNOWN | TRACE;
}

pub mod pickup_mask {
    pub const MATERIALS: u8 = 1 << 0;
    pub const ENEMY_DROPS: u8 = 1 << 1;
    pub const WORLD_ITEMS: u8 = 1 << 2;
    pub const LOST_RUNES: u8 = 1 << 3;
    pub const DEFAULT: u8 = MATERIALS;
    pub const ALL: u8 = MATERIALS | ENEMY_DROPS | WORLD_ITEMS | LOST_RUNES;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FeatureValue {
    Bool(bool),
    Int(i64),
    Float(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BlockWarpTarget {
    pub block_id: u32,
    pub pos: [f32; 3],
    pub angle: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActionCommand {
    SetTime {
        hour: u32,
        minute: u32,
    },
    AdvanceTimeHours(u32),
    WarpCoords {
        pos: [f32; 3],
    },
    WarpBlock(BlockWarpTarget),
    ItemGib {
        item_id: u32,
        count: u32,
        upgrade: u8,
        ash_of_war: Option<u32>,
        infusion: u8,
    },
    UnlockMap {
        region_id: u32,
    },
    UnlockGrace {
        grace_id: u32,
        permanent: bool,
    },
    ApplySpEffect {
        effect_id: i32,
        permanent: bool,
    },
    RemoveSpEffect {
        effect_id: i32,
    },
    ResetEventFlags {
        flags: Vec<(u32, bool)>,
        reload_world: bool,
        warp_target: Option<BlockWarpTarget>,
    },
    AddRunes(i64),
    RollbackAll,
    BossChallenge {
        boss: u32,
        rematch: bool,
    },
}

impl ActionCommand {
    pub fn is_persistent(&self) -> bool {
        matches!(
            self,
            ActionCommand::ItemGib { .. }
                | ActionCommand::ResetEventFlags { .. }
                | ActionCommand::BossChallenge { rematch: true, .. }
                | ActionCommand::AddRunes(_)
                | ActionCommand::UnlockMap { .. }
                | ActionCommand::UnlockGrace {
                    permanent: true,
                    ..
                }
                | ActionCommand::ApplySpEffect {
                    permanent: true,
                    ..
                }
        )
    }
}

fn default_one() -> f32 {
    1.0
}

fn default_two() -> f32 {
    2.0
}

fn default_parry_display() -> u8 {
    parry_display::PRACTICE
}

fn default_pickup_mask() -> u8 {
    pickup_mask::DEFAULT
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BonfireInfo {
    pub param_id: u32,
    pub bonfire_entity_id: u32,
    pub eventflag_id: u32,
    pub area_no: u8,
    pub grid_x_no: u8,
    pub grid_z_no: u8,
    pub cleared_event_flag_id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub in_world: bool,
    pub scadutree_blessing: u8,
    pub spirit_ash_blessing: u8,
    pub time_hour: u32,
    pub time_minute: u32,
    pub pos: [f32; 3],
    pub active_toggles: Vec<FeatureId>,
    #[serde(default = "default_one")]
    pub player_speed: f32,
    #[serde(default = "default_one")]
    pub buff_duration_mult: f32,
    #[serde(default)]
    pub light_mode: u8,
    #[serde(default)]
    pub block_id: i32,
    #[serde(default = "default_one")]
    pub damage_out_mult: f32,
    #[serde(default = "default_one")]
    pub damage_in_mult: f32,
    #[serde(default = "default_two")]
    pub auto_pickup_range: f32,
    #[serde(default = "default_pickup_mask")]
    pub auto_pickup_mask: u8,
    #[serde(default)]
    pub session_id: u64,
    // Append after session_id to preserve its positional Postcard encoding.
    #[serde(default = "default_parry_display")]
    pub parry_display: u8,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            in_world: false,
            scadutree_blessing: 0,
            spirit_ash_blessing: 0,
            time_hour: 0,
            time_minute: 0,
            pos: [0.0; 3],
            active_toggles: Vec::new(),
            player_speed: 1.0,
            buff_duration_mult: 1.0,
            light_mode: 0,
            block_id: 0,
            damage_out_mult: 1.0,
            damage_in_mult: 1.0,
            auto_pickup_range: 2.0,
            auto_pickup_mask: pickup_mask::DEFAULT,
            parry_display: parry_display::PRACTICE,
            session_id: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetSnapshot {
    pub hp: i32,
    pub max_hp: i32,
    pub fp: i32,
    pub max_fp: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub stagger: f32,
    pub max_stagger: f32,
    pub stagger_recover_time: f32,
    /// Effective damage multipliers [Standard, Slash, Strike, Pierce, Magic, Fire, Lightning, Holy]
    /// (NPC_PARAM_ST base * active SpEffectParam damage_cut_rate modifiers).
    pub damage_mults: [f32; 8],
    /// Base NPC_PARAM_ST damage multipliers without SpEffect modifiers.
    pub base_damage_mults: [f32; 8],
    /// Status current remaining values [Poison, ScarletRot, Hemorrhage, DeathBlight, Frostbite, Sleep, Madness].
    /// Note: in Elden Ring `cur` counts down from `max` toward `0`, so buildup = `(max - cur).max(0)`.
    pub status_cur: [i32; 7],
    pub status_max: [i32; 7],
    /// Double-checked immunity (`param_resist >= 999 || runtime_max <= 0`).
    pub status_immune: [bool; 7],
    /// True when `chr.chr_type == ChrType::Npc (5)` (common enemy, for optional Death Blight / Madness hiding).
    pub is_common_enemy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureCapability {
    pub id: FeatureId,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HookRequest {
    Ping,
    GetCapabilities,
    GetTelemetry,
    GetTargetSnapshot,
    QueryEventFlags(Vec<u32>),
    DumpBonfires,
    FetchLocalizedNames(Vec<u32>),
    SetFeature {
        id: FeatureId,
        value: FeatureValue,
    },
    RunAction(ActionCommand),
    // Appended to keep the existing discriminants stable. Never downgrade a bound write.
    SessionFeature {
        session_id: u64,
        id: FeatureId,
        value: FeatureValue,
    },
    SessionAction {
        session_id: u64,
        cmd: ActionCommand,
        night: bool,
    },
    BossProgress,
    BossFlags {
        session_id: u64,
        flags: Vec<u32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HookResponse {
    Pong,
    Capabilities(Vec<FeatureCapability>),
    Telemetry(TelemetrySnapshot),
    Target(Option<TargetSnapshot>),
    EventFlags(Vec<(u32, bool)>),
    Bonfires(Vec<BonfireInfo>),
    LocalizedNames(Vec<(u32, String)>),
    Ack,
    Error(String),
    BossPending,
}

#[derive(Debug)]
pub enum FrameError {
    PayloadTooLarge(usize),
    Postcard(postcard::Error),
    Truncated,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::PayloadTooLarge(n) => write!(f, "payload too large: {n} bytes"),
            FrameError::Postcard(e) => write!(f, "codec error: {e}"),
            FrameError::Truncated => write!(f, "truncated frame"),
        }
    }
}

impl std::error::Error for FrameError {}

impl From<postcard::Error> for FrameError {
    fn from(err: postcard::Error) -> Self {
        Self::Postcard(err)
    }
}

pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let payload = postcard::to_allocvec(value)?;
    if payload.len() > MAX_FRAME_LEN {
        return Err(FrameError::PayloadTooLarge(payload.len()));
    }
    let len =
        u32::try_from(payload.len()).map_err(|_| FrameError::PayloadTooLarge(payload.len()))?;
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&len.to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

pub fn decode_frame<T: for<'de> Deserialize<'de>>(buf: &[u8]) -> Result<(T, usize), FrameError> {
    if buf.len() < 4 {
        return Err(FrameError::Truncated);
    }
    let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if len > MAX_FRAME_LEN {
        return Err(FrameError::PayloadTooLarge(len));
    }
    let end = 4 + len;
    if buf.len() < end {
        return Err(FrameError::Truncated);
    }
    let value = postcard::from_bytes(&buf[4..end])?;
    Ok((value, end))
}

pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, value: &T) -> io::Result<()> {
    let frame = encode_frame(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    writer.write_all(&frame)?;
    writer.flush()
}

pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(reader: &mut R) -> io::Result<T> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            FrameError::PayloadTooLarge(len).to_string(),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    postcard::from_bytes(&payload)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn roundtrip_requests_and_responses() {
        let reqs = [
            HookRequest::Ping,
            HookRequest::GetCapabilities,
            HookRequest::GetTelemetry,
            HookRequest::GetTargetSnapshot,
            HookRequest::SessionFeature {
                session_id: 4,
                id: ids::GOD_MODE,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SessionAction {
                session_id: 42,
                cmd: ActionCommand::AddRunes(1),
                night: false,
            },
            HookRequest::SetFeature {
                id: ids::GOD_MODE,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SetFeature {
                id: ids::PLAYER_SPEED,
                value: FeatureValue::Float(1.5),
            },
            HookRequest::SetFeature {
                id: ids::AUTO_PICKUP,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SetFeature {
                id: ids::AUTO_PICKUP_RANGE,
                value: FeatureValue::Float(3.0),
            },
            HookRequest::SetFeature {
                id: ids::AUTO_PICKUP_SKIP_MINE_STONES,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SetFeature {
                id: ids::AUTO_PICKUP_MASK,
                value: FeatureValue::Int(pickup_mask::ALL as i64),
            },
            HookRequest::SetFeature {
                id: ids::PARRY_ASSIST,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SetFeature {
                id: ids::FULL_FRAME_PARRY,
                value: FeatureValue::Bool(true),
            },
            HookRequest::SetFeature {
                id: ids::RUNES,
                value: FeatureValue::Int(500_000),
            },
            HookRequest::RunAction(ActionCommand::SetTime {
                hour: 12,
                minute: 30,
            }),
            HookRequest::RunAction(ActionCommand::WarpCoords {
                pos: [10.0, 20.0, 30.0],
            }),
            HookRequest::RunAction(ActionCommand::AddRunes(100_000)),
            HookRequest::RunAction(ActionCommand::RollbackAll),
        ];

        let mut buf = Vec::new();
        for req in &reqs {
            write_frame(&mut buf, req).unwrap();
        }
        let mut cursor = Cursor::new(buf);
        for req in &reqs {
            let decoded: HookRequest = read_frame(&mut cursor).unwrap();
            assert_eq!(&decoded, req);
        }

        let snap = TelemetrySnapshot {
            in_world: true,
            scadutree_blessing: 12,
            spirit_ash_blessing: 7,
            time_hour: 14,
            time_minute: 20,
            pos: [1.5, 2.5, 3.5],
            active_toggles: vec![ids::GOD_MODE, ids::FREEZE_TIME, ids::AUTO_PICKUP],
            player_speed: 1.5,
            auto_pickup_range: 3.0,
            auto_pickup_mask: pickup_mask::MATERIALS | pickup_mask::ENEMY_DROPS,
            parry_display: parry_display::ANALYSIS,
            session_id: 0x1234_5678,
            ..Default::default()
        };
        let frame = encode_frame(&HookResponse::Telemetry(snap.clone())).unwrap();
        let (decoded, len): (HookResponse, usize) = decode_frame(&frame).unwrap();
        assert_eq!(len, frame.len());
        assert_eq!(decoded, HookResponse::Telemetry(snap));

        let empty_target = HookResponse::Target(None);
        let t_frame = encode_frame(&empty_target).unwrap();
        let (t_decoded, t_len): (HookResponse, usize) = decode_frame(&t_frame).unwrap();
        assert_eq!(t_len, t_frame.len());
        assert_eq!(t_decoded, empty_target);

        let target = TargetSnapshot {
            hp: 18473,
            max_hp: 33251,
            fp: 100,
            max_fp: 200,
            stamina: 50,
            max_stamina: 120,
            stagger: 42.5,
            max_stagger: 80.0,
            stagger_recover_time: 4.8,
            damage_mults: [0.9, 0.9, 0.9, 0.9, 0.8, 1.0, 0.8, 0.6],
            base_damage_mults: [0.9, 0.9, 0.9, 0.9, 0.8, 1.0, 0.8, 0.6],
            status_cur: [420, 420, 240, 0, 306, 386, 0],
            status_max: [420, 420, 420, 0, 306, 386, 0],
            status_immune: [false, false, false, true, false, false, true],
            is_common_enemy: false,
        };
        let target_resp = HookResponse::Target(Some(target));
        let frame2 = encode_frame(&target_resp).unwrap();
        let (decoded2, len2): (HookResponse, usize) = decode_frame(&frame2).unwrap();
        assert_eq!(len2, frame2.len());
        assert_eq!(decoded2, target_resp);
    }

    #[test]
    fn persistent_classification() {
        assert!(
            ActionCommand::ItemGib {
                item_id: 1,
                count: 1,
                upgrade: 0,
                ash_of_war: None,
                infusion: 0
            }
            .is_persistent()
        );
        assert!(
            ActionCommand::UnlockGrace {
                grace_id: 100,
                permanent: true
            }
            .is_persistent()
        );
        assert!(
            !ActionCommand::UnlockGrace {
                grace_id: 100,
                permanent: false
            }
            .is_persistent()
        );
        assert!(
            ActionCommand::ApplySpEffect {
                effect_id: 1,
                permanent: true
            }
            .is_persistent()
        );
        assert!(
            !ActionCommand::ApplySpEffect {
                effect_id: 1,
                permanent: false
            }
            .is_persistent()
        );
        assert!(ActionCommand::AddRunes(100_000).is_persistent());
        assert!(!ActionCommand::RollbackAll.is_persistent());
    }

    #[test]
    fn rejects_truncated_and_oversized() {
        assert!(matches!(
            decode_frame::<HookRequest>(&[0, 1]),
            Err(FrameError::Truncated)
        ));
        let bad_len = (MAX_FRAME_LEN as u32 + 1).to_le_bytes();
        assert!(matches!(
            decode_frame::<HookRequest>(&bad_len),
            Err(FrameError::PayloadTooLarge(_))
        ));
    }

    #[test]
    fn validates_item_gib_shared_rules() {
        assert!(validate_item_gib(0, 1, 0).is_err());
        assert!(validate_item_gib(0x101DD050, 1, 0).is_err());
        assert!(validate_item_gib(0x101DC880, 1, 0).is_err());
        assert!(validate_item_gib(0x30000001, 1, 0).is_err());
        assert!(validate_item_gib(0x40000001, 0, 0).is_err());
        assert!(validate_item_gib(0x40000001, 1000, 0).is_err());
        assert!(validate_item_gib(0x008A3EA0, 1, 26).is_err());
        assert!(validate_item_gib(0x008A3EA0, 1, 25).is_ok());
    }
}
