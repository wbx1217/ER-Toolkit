use std::fs::{File, OpenOptions};
use std::io;
use std::sync::Mutex;

use er_protocol::{
    ActionCommand, HookRequest, HookResponse, FeatureId, FeatureValue, PIPE_NAME,
    TelemetrySnapshot, read_frame, write_frame,
};
use thiserror::Error;

use crate::registry::FeatureRegistry;
use crate::save_guard::{GuardError, SaveGuard};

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
    #[error(transparent)]
    Guard(#[from] GuardError),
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

pub struct TrainerService<T: TrainerTransport, S: SaveGuard> {
    transport: T,
    save_guard: S,
    registry: FeatureRegistry,
}

impl<T: TrainerTransport, S: SaveGuard> TrainerService<T, S> {
    pub fn new(transport: T, save_guard: S) -> Self {
        Self {
            transport,
            save_guard,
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
        if er_protocol::ids::is_persistent_feature(id)
            || self.registry.get(id).is_some_and(|f| f.persistent)
        {
            let reason = format!("feature_{}", id.0);
            self.save_guard.backup_before_mutation(&reason)?;
        }
        match self.transport.send(HookRequest::SetFeature { id, value })? {
            HookResponse::Ack => Ok(()),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Ok(()),
        }
    }

    pub fn run_action(&self, cmd: ActionCommand) -> Result<(), TrainerError> {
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
        if cmd.is_persistent() {
            self.save_guard.backup_before_mutation("action")?;
        }
        match self.transport.send(HookRequest::RunAction(cmd))? {
            HookResponse::Ack => Ok(()),
            HookResponse::Error(msg) => Err(TrainerError::Hook(msg)),
            _ => Ok(()),
        }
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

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
                _ => HookResponse::Ack,
            })
        }
    }

    struct CountingGuard(Arc<AtomicUsize>);

    impl SaveGuard for CountingGuard {
        fn backup_before_mutation(&self, _reason: &str) -> Result<String, GuardError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok("ok".into())
        }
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
        assert!(reg.search("自动拾取").iter().any(|f| f.id == ids::AUTO_PICKUP));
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
        assert!(reg.search("parry").iter().any(|f| f.id == ids::PARRY_ASSIST));
        assert!(
            reg.search("全帧弹反")
                .iter()
                .any(|f| f.id == ids::FULL_FRAME_PARRY)
        );
        assert_eq!(reg.search("").len(), reg.all().len());
    }

    #[test]
    fn save_guard_runs_only_for_persistent_mutations() {
        let backups = Arc::new(AtomicUsize::new(0));
        let svc = TrainerService::new(MockTransport::new(), CountingGuard(Arc::clone(&backups)));

        svc.set_feature(ids::GOD_MODE, FeatureValue::Bool(true))
            .unwrap();
        assert_eq!(backups.load(Ordering::SeqCst), 0);

        svc.set_feature(ids::RUNES, FeatureValue::Int(100_000))
            .unwrap();
        assert_eq!(backups.load(Ordering::SeqCst), 1);

        svc.set_feature(ids::SCADUTREE_BLESSING, FeatureValue::Int(10))
            .unwrap();
        assert_eq!(backups.load(Ordering::SeqCst), 2);

        svc.run_action(ActionCommand::RollbackAll).unwrap();
        assert_eq!(backups.load(Ordering::SeqCst), 2);

        // Unregistered persistent IDs like LEVEL must still trigger SaveGuard.
        svc.set_feature(ids::LEVEL, FeatureValue::Int(100)).unwrap();
        assert_eq!(backups.load(Ordering::SeqCst), 3);

        // Invalid ItemGib must fail before invoking SaveGuard.
        let err = svc.run_action(ActionCommand::ItemGib {
            item_id: 0x101DD050,
            count: 1,
            upgrade: 0,
            ash_of_war: None,
            infusion: 0,
        });
        assert!(matches!(err, Err(TrainerError::InvalidInput(_))));
        assert_eq!(backups.load(Ordering::SeqCst), 3);
    }
}
