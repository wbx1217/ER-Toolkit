#![forbid(unsafe_code)]

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

pub const PIPE_NAME: &str = r"\\.\pipe\er_modifier_agent_v1";
pub const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;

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

    // World & movement
    pub const FREEZE_TIME: FeatureId = FeatureId(20);
    pub const PLAYER_SPEED: FeatureId = FeatureId(21);
    pub const SHOW_ALL_MAPS: FeatureId = FeatureId(22);
    pub const SHOW_ALL_GRACES: FeatureId = FeatureId(23);
    pub const FORCE_FAST_TRAVEL: FeatureId = FeatureId(24);

    // Special effects & weapon buffs (player-scoped, temporary)
    /// `Int`: 0 = off, 1 = starlight (body), 2 = lantern, 3 = sentry torch head light.
    pub const LIGHT_MODE: FeatureId = FeatureId(30);
    pub const BUFF_DURATION_MULT: FeatureId = FeatureId(31);
    /// Independent passive anti-invisibility effect (Sentry's Torch, SpEffect 416).
    pub const SENTRY_TORCH_REVEAL: FeatureId = FeatureId(32);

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
    RollbackAll,
}

impl ActionCommand {
    pub fn is_persistent(&self) -> bool {
        matches!(
            self,
            ActionCommand::ItemGib { .. }
                | ActionCommand::ResetEventFlags { .. }
                | ActionCommand::UnlockMap { .. }
                | ActionCommand::UnlockGrace {
                    permanent: true,
                    ..
                }
        )
    }
}

fn default_one() -> f32 {
    1.0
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
    pub hp: i32,
    pub max_hp: i32,
    pub fp: i32,
    pub max_fp: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub level: u32,
    pub runes: u32,
    pub vigor: u32,
    pub mind: u32,
    pub endurance: u32,
    pub strength: u32,
    pub dexterity: u32,
    pub intelligence: u32,
    pub faith: u32,
    pub arcane: u32,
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
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            in_world: false,
            hp: 0,
            max_hp: 0,
            fp: 0,
            max_fp: 0,
            stamina: 0,
            max_stamina: 0,
            level: 0,
            runes: 0,
            vigor: 0,
            mind: 0,
            endurance: 0,
            strength: 0,
            dexterity: 0,
            intelligence: 0,
            faith: 0,
            arcane: 0,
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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureCapability {
    pub id: FeatureId,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AgentRequest {
    Ping,
    GetCapabilities,
    GetTelemetry,
    QueryEventFlags(Vec<u32>),
    DumpBonfires,
    FetchLocalizedNames(Vec<u32>),
    SetFeature { id: FeatureId, value: FeatureValue },
    RunAction(ActionCommand),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AgentResponse {
    Pong,
    Capabilities(Vec<FeatureCapability>),
    Telemetry(TelemetrySnapshot),
    EventFlags(Vec<(u32, bool)>),
    Bonfires(Vec<BonfireInfo>),
    LocalizedNames(Vec<(u32, String)>),
    Ack,
    Error(String),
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
    let len = u32::try_from(payload.len()).map_err(|_| FrameError::PayloadTooLarge(payload.len()))?;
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
            AgentRequest::Ping,
            AgentRequest::GetCapabilities,
            AgentRequest::GetTelemetry,
            AgentRequest::SetFeature {
                id: ids::GOD_MODE,
                value: FeatureValue::Bool(true),
            },
            AgentRequest::SetFeature {
                id: ids::PLAYER_SPEED,
                value: FeatureValue::Float(1.5),
            },
            AgentRequest::SetFeature {
                id: ids::RUNES,
                value: FeatureValue::Int(500_000),
            },
            AgentRequest::RunAction(ActionCommand::SetTime {
                hour: 12,
                minute: 30,
            }),
            AgentRequest::RunAction(ActionCommand::WarpCoords {
                pos: [10.0, 20.0, 30.0],
            }),
            AgentRequest::RunAction(ActionCommand::RollbackAll),
        ];

        let mut buf = Vec::new();
        for req in &reqs {
            write_frame(&mut buf, req).unwrap();
        }
        let mut cursor = Cursor::new(buf);
        for req in &reqs {
            let decoded: AgentRequest = read_frame(&mut cursor).unwrap();
            assert_eq!(&decoded, req);
        }

        let snap = TelemetrySnapshot {
            in_world: true,
            hp: 1900,
            max_hp: 1900,
            level: 150,
            runes: 482_500,
            scadutree_blessing: 12,
            spirit_ash_blessing: 7,
            time_hour: 14,
            time_minute: 20,
            pos: [1.5, 2.5, 3.5],
            active_toggles: vec![ids::GOD_MODE, ids::FREEZE_TIME],
            player_speed: 1.5,
            ..Default::default()
        };
        let frame = encode_frame(&AgentResponse::Telemetry(snap.clone())).unwrap();
        let (decoded, len): (AgentResponse, usize) = decode_frame(&frame).unwrap();
        assert_eq!(len, frame.len());
        assert_eq!(decoded, AgentResponse::Telemetry(snap));
    }

    #[test]
    fn persistent_classification() {
        assert!(ActionCommand::ItemGib {
            item_id: 1,
            count: 1,
            upgrade: 0,
            ash_of_war: None,
            infusion: 0
        }
        .is_persistent());
        assert!(ActionCommand::UnlockGrace {
            grace_id: 100,
            permanent: true
        }
        .is_persistent());
        assert!(!ActionCommand::UnlockGrace {
            grace_id: 100,
            permanent: false
        }
        .is_persistent());
        assert!(!ActionCommand::RollbackAll.is_persistent());
    }

    #[test]
    fn rejects_truncated_and_oversized() {
        assert!(matches!(
            decode_frame::<AgentRequest>(&[0, 1]),
            Err(FrameError::Truncated)
        ));
        let bad_len = (MAX_FRAME_LEN as u32 + 1).to_le_bytes();
        assert!(matches!(
            decode_frame::<AgentRequest>(&bad_len),
            Err(FrameError::PayloadTooLarge(_))
        ));
    }
}
