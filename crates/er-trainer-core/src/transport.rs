use std::fs::{File, OpenOptions};
use std::io;
use std::sync::Mutex;

use er_protocol::{
    ActionCommand, FeatureId, FeatureValue, HookRequest, HookResponse, PIPE_NAME,
    TelemetrySnapshot, read_frame, write_frame,
};
use thiserror::Error;

use crate::registry::FeatureRegistry;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("未连接到游戏")]
    Disconnected,
    #[error("与游戏的连接已断开")]
    Io(#[from] io::Error),
}

#[derive(Debug, Error)]
pub enum TrainerError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("{0}")]
    Hook(String),
}

pub trait TrainerTransport: Send + Sync {
    fn is_connected(&self) -> bool;
    fn send(&self, req: HookRequest) -> Result<HookResponse, TransportError>;
}

pub struct NamedPipeTransport {
    pipe: Mutex<Option<File>>,
}

impl Default for NamedPipeTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl NamedPipeTransport {
    pub fn new() -> Self {
        Self {
            pipe: Mutex::new(None),
        }
    }

    pub fn try_connect(&self) -> bool {
        let mut guard = match self.pipe.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        if guard.is_some() {
            return true;
        }
        if let Ok(file) = OpenOptions::new().read(true).write(true).open(PIPE_NAME) {
            *guard = Some(file);
            return true;
        }
        false
    }

    #[cfg(windows)]
    pub fn server_pid(&self) -> Option<u32> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
        let guard = self.pipe.lock().ok()?;
        let pipe = guard.as_ref()?;
        let mut pid = 0;
        // The lock keeps the connected file alive for the entire query.
        (unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } != 0).then_some(pid)
    }

    pub fn disconnect(&self) {
        if let Ok(mut guard) = self.pipe.lock() {
            *guard = None;
        }
    }
}

impl TrainerTransport for NamedPipeTransport {
    fn is_connected(&self) -> bool {
        self.pipe.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    fn send(&self, req: HookRequest) -> Result<HookResponse, TransportError> {
        let mut guard = self.pipe.lock().map_err(|_| TransportError::Disconnected)?;
        let file = guard.as_mut().ok_or(TransportError::Disconnected)?;
        if let Err(e) = write_frame(file, &req) {
            *guard = None;
            return Err(TransportError::Io(e));
        }
        match read_frame::<_, HookResponse>(file) {
            Ok(resp) => Ok(resp),
            Err(e) => {
                *guard = None;
                Err(TransportError::Io(e))
            }
        }
    }
}

pub struct TrainerService<T: TrainerTransport> {
    transport: T,
    registry: FeatureRegistry,
}

impl<T: TrainerTransport> TrainerService<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            registry: FeatureRegistry::new(),
        }
    }

    pub fn registry(&self) -> &FeatureRegistry {
        &self.registry
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn set_feature(&self, id: FeatureId, value: FeatureValue) -> Result<(), TrainerError> {
        self.set_feature_for_session(id, value, None)
    }

    pub fn set_feature_for_session(
        &self,
        id: FeatureId,
        value: FeatureValue,
        session: Option<u64>,
    ) -> Result<(), TrainerError> {
        let request = match session {
            Some(session_id) => HookRequest::SessionFeature {
                session_id,
                id,
                value,
            },
            None => HookRequest::SetFeature { id, value },
        };
        self.send_write(request)
    }

    fn send_write(&self, request: HookRequest) -> Result<(), TrainerError> {
        match self.transport.send(request)? {
            HookResponse::Ack => Ok(()),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Err(TrainerError::Hook("游戏未确认操作结果".into())),
        }
    }

    pub fn run_action(&self, cmd: ActionCommand) -> Result<(), TrainerError> {
        self.run_action_for_session(cmd, None, false)
    }

    pub fn run_action_for_session(
        &self,
        cmd: ActionCommand,
        session: Option<u64>,
        night: bool,
    ) -> Result<(), TrainerError> {
        if let ActionCommand::BossChallenge { boss, rematch } = cmd {
            let session_id = session
                .filter(|s| *s != 0)
                .ok_or(TrainerError::InvalidInput("请先进入游戏世界"))?;
            let spec = crate::encounters::Encounter::lookup(boss)
                .ok_or(TrainerError::InvalidInput("找不到该 Boss"))?;
            if night && !spec.night {
                return Err(TrainerError::InvalidInput("夜间挑战目标无效"));
            }
            if rematch {
                if spec.writes.last() != Some(&(boss, false)) {
                    return Err(TrainerError::InvalidInput("重战配置无效"));
                }
            }
            return self.send_write(HookRequest::SessionAction {
                session_id,
                cmd,
                night,
            });
        }
        if night || matches!(cmd, ActionCommand::ResetEventFlags { .. }) {
            return Err(TrainerError::InvalidInput("请更新 Boss 挑战模块"));
        }
        if let ActionCommand::ItemGib {
            item_id,
            count,
            upgrade,
            ..
        } = &cmd
        {
            crate::items::validate_item_gib(*item_id, *count, *upgrade)
                .map_err(TrainerError::InvalidInput)?;
        }
        self.send_write(match session {
            Some(session_id) => HookRequest::SessionAction {
                session_id,
                cmd,
                night,
            },
            None => HookRequest::RunAction(cmd),
        })
    }

    pub fn telemetry(&self) -> Result<TelemetrySnapshot, TrainerError> {
        match self.transport.send(HookRequest::GetTelemetry)? {
            HookResponse::Telemetry(snap) => Ok(snap),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Err(TrainerError::Hook("游戏返回了异常数据".into())),
        }
    }

    pub fn capabilities(&self) -> Result<Vec<er_protocol::FeatureCapability>, TrainerError> {
        match self.transport.send(HookRequest::GetCapabilities)? {
            HookResponse::Capabilities(caps) => Ok(caps),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Err(TrainerError::Hook("游戏返回了异常数据".into())),
        }
    }

    pub fn boss_flags(
        &self,
        session_id: u64,
        flags: &[u32],
    ) -> Result<Vec<(u32, bool)>, TrainerError> {
        match self.transport.send(HookRequest::BossFlags {
            session_id,
            flags: flags.to_vec(),
        })? {
            HookResponse::EventFlags(res) if res.iter().map(|x| x.0).eq(flags.iter().copied()) => {
                Ok(res)
            }
            _ => Err(TrainerError::Hook("无法确认 Boss 状态".into())),
        }
    }

    pub fn query_event_flags(&self, flags: Vec<u32>) -> Result<Vec<(u32, bool)>, TrainerError> {
        match self.transport.send(HookRequest::QueryEventFlags(flags))? {
            HookResponse::EventFlags(res) => Ok(res),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Err(TrainerError::Hook("游戏返回了异常数据".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use er_protocol::ids;

    struct MockTransport {
        sent: Mutex<Vec<HookRequest>>,
    }

    impl MockTransport {
        fn new() -> Self {
            Self {
                sent: Mutex::new(Vec::new()),
            }
        }
    }

    impl TrainerTransport for MockTransport {
        fn is_connected(&self) -> bool {
            true
        }

        fn send(&self, req: HookRequest) -> Result<HookResponse, TransportError> {
            self.sent.lock().unwrap().push(req.clone());
            Ok(match req {
                HookRequest::GetTelemetry => HookResponse::Telemetry(TelemetrySnapshot::default()),
                HookRequest::DumpBonfires => HookResponse::Bonfires(Vec::new()),
                _ => HookResponse::Ack,
            })
        }
    }

    #[test]
    fn unknown_challenges_and_legacy_writes_never_reach_the_pipe() {
        let svc = TrainerService::new(MockTransport::new());
        for cmd in [
            ActionCommand::BossChallenge {
                boss: 4929,
                rematch: true,
            },
            ActionCommand::BossChallenge {
                boss: 2049442702,
                rematch: true,
            },
            ActionCommand::BossChallenge {
                boss: 0,
                rematch: false,
            },
            ActionCommand::ResetEventFlags {
                flags: vec![(300, false)],
                reload_world: true,
                warp_target: None,
            },
        ] {
            assert!(svc.run_action_for_session(cmd, Some(1), false).is_err());
        }
        assert!(
            svc.run_action(ActionCommand::BossChallenge {
                boss: 14000800,
                rematch: true
            })
            .is_err()
        );
        assert!(svc.transport().sent.lock().unwrap().is_empty());
        svc.run_action_for_session(
            ActionCommand::BossChallenge {
                boss: 7625,
                rematch: false,
            },
            Some(1),
            false,
        )
        .unwrap();
        assert_eq!(svc.transport().sent.lock().unwrap().len(), 1);
    }

    #[test]
    fn every_available_travel_and_rematch_sends_one_session_action() {
        let svc = TrainerService::new(MockTransport::new());
        for line in crate::encounters::DATA.lines() {
            let spec =
                crate::encounters::Encounter::parse(&line.split('\t').collect::<Vec<_>>()).unwrap();
            for rematch in [false, true] {
                let before = svc.transport().sent.lock().unwrap().len();
                svc.run_action_for_session(
                    ActionCommand::BossChallenge {
                        boss: spec.boss,
                        rematch,
                    },
                    Some(7),
                    false,
                )
                .unwrap();
                let sent = svc.transport().sent.lock().unwrap();
                assert_eq!(sent.len(), before + 1);
                assert_eq!(
                    sent.last(),
                    Some(&HookRequest::SessionAction {
                        session_id: 7,
                        cmd: ActionCommand::BossChallenge {
                            boss: spec.boss,
                            rematch
                        },
                        night: false
                    })
                );
            }
        }
    }

    #[test]
    fn dragonlord_rematch_sends_one_session_action_without_bonfire_dump() {
        let svc = TrainerService::new(MockTransport::new());
        let cmd = ActionCommand::BossChallenge {
            boss: 13000830,
            rematch: true,
        };
        svc.run_action_for_session(cmd.clone(), Some(7), false)
            .unwrap();
        assert_eq!(
            *svc.transport().sent.lock().unwrap(),
            vec![HookRequest::SessionAction {
                session_id: 7,
                cmd,
                night: false
            }]
        );
    }

    #[test]
    fn night_boss_sends_one_bound_session_action_without_backup() {
        let svc = TrainerService::new(MockTransport::new());
        let reset = ActionCommand::BossChallenge {
            boss: 1042380800,
            rematch: true,
        };
        svc.run_action_for_session(reset.clone(), Some(7), true)
            .unwrap();
        assert_eq!(
            *svc.transport().sent.lock().unwrap(),
            vec![HookRequest::SessionAction {
                session_id: 7,
                cmd: reset,
                night: true
            }]
        );
    }

    #[test]
    fn search_matches_chinese_and_pinyin() {
        let reg = FeatureRegistry::new();
        assert!(reg.search("无敌").iter().any(|f| f.id == ids::GOD_MODE));
        assert!(reg.search("wudi").iter().any(|f| f.id == ids::GOD_MODE));
        assert!(
            reg.search("youyingshu")
                .iter()
                .any(|f| f.id == ids::SCADUTREE_BLESSING)
        );
        assert!(reg.search("跑图").iter().any(|f| f.id == ids::PLAYER_SPEED));
        assert!(
            reg.search("自动拾取")
                .iter()
                .any(|f| f.id == ids::AUTO_PICKUP)
        );
        assert!(
            reg.search("矿洞锻造石")
                .iter()
                .any(|f| f.id == ids::AUTO_PICKUP_SKIP_MINE_STONES)
        );
        assert!(
            reg.search("战利品")
                .iter()
                .any(|f| f.id == ids::AUTO_PICKUP_MASK)
        );
        assert!(
            reg.search("光点")
                .iter()
                .any(|f| f.id == ids::AUTO_PICKUP_MASK)
        );
        assert!(reg.search("弹反").iter().any(|f| f.id == ids::PARRY_ASSIST));
        assert!(
            reg.search("parry")
                .iter()
                .any(|f| f.id == ids::PARRY_ASSIST)
        );
        assert!(
            reg.search("全帧弹反")
                .iter()
                .any(|f| f.id == ids::FULL_FRAME_PARRY)
        );
        assert_eq!(reg.search("").len(), reg.all().len());
    }

    #[test]
    fn persistent_writes_and_items_send_exactly_one_request_each() {
        let svc = TrainerService::new(MockTransport::new());

        svc.set_feature(ids::GOD_MODE, FeatureValue::Bool(true))
            .unwrap();

        svc.set_feature(ids::RUNES, FeatureValue::Int(100_000))
            .unwrap();

        svc.set_feature(ids::SCADUTREE_BLESSING, FeatureValue::Int(10))
            .unwrap();
        svc.run_action(ActionCommand::AddRunes(100_000)).unwrap();
        svc.set_feature(ids::SPIRIT_ASH_BLESSING, FeatureValue::Int(5))
            .unwrap();

        for id in [
            ids::RUNES,
            ids::SCADUTREE_BLESSING,
            ids::SPIRIT_ASH_BLESSING,
        ] {
            svc.set_feature_for_session(id, FeatureValue::Int(1), Some(42))
                .unwrap();
        }
        svc.run_action_for_session(ActionCommand::AddRunes(1), Some(42), false)
            .unwrap();
        svc.run_action(ActionCommand::RollbackAll).unwrap();

        let item = ActionCommand::ItemGib {
            item_id: 0x401E9010,
            count: 10,
            upgrade: 0,
            ash_of_war: None,
            infusion: 0,
        };
        svc.run_action(item.clone()).unwrap();
        svc.run_action_for_session(item, Some(42), false).unwrap();

        // Unregistered persistent IDs like LEVEL are still forwarded.
        svc.set_feature(ids::LEVEL, FeatureValue::Int(100)).unwrap();
        assert_eq!(svc.transport().sent.lock().unwrap().len(), 13);

        let err = svc.run_action(ActionCommand::ItemGib {
            item_id: 0x101DD050,
            count: 1,
            upgrade: 0,
            ash_of_war: None,
            infusion: 0,
        });
        assert!(matches!(err, Err(TrainerError::InvalidInput(_))));
        assert_eq!(svc.transport().sent.lock().unwrap().len(), 13);
    }
}
