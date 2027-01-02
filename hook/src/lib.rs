mod aob;
mod arena;
mod challenge;
#[path = "../../crates/er-trainer-core/src/encounters.rs"]
mod encounters;
mod fall;
mod hud_stream;
mod modifiers;
mod ops;
mod parry;
mod patch;
mod pickup;
mod pipe;
mod rollback;
mod target;
mod world;

use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eldenring::cs::{CSTaskGroupIndex, CSTaskImp};
use eldenring::fd4::FD4TaskData;
use er_protocol::{HookRequest, HookResponse, PIPE_NAME};
use fromsoftware_shared::{RecurringTaskHandle, SharedTaskImpExt};
use rollback::RollbackManager;
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;

const DLL_PROCESS_ATTACH: u32 = 1;

static LOG_START: OnceLock<SystemTime> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

struct SendHandle(#[allow(dead_code)] RecurringTaskHandle<FD4TaskData>);
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}
static TASK_GUARD: OnceLock<SendHandle> = OnceLock::new();
static DRAW_TASK_GUARD: OnceLock<SendHandle> = OnceLock::new();

fn log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("er_hook.log")
}

fn log_init() {
    let _ = LOG_START.set(SystemTime::now());
    let _guard = LOG_LOCK.lock();
    let _ = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path());
    log_raw("er_hook attached (Phase 1)");
}

pub(crate) fn log_line(msg: &str) {
    let _guard = LOG_LOCK.lock();
    log_raw(msg);
}

fn log_raw(msg: &str) {
    let elapsed_ms = LOG_START
        .get()
        .and_then(|s| s.elapsed().ok())
        .map(|d| d.as_millis())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        });
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(file, "[+{elapsed_ms}ms] {msg}");
    }
}

type QueuedRequest = (
    HookRequest,
    mpsc::Sender<HookResponse>,
    Option<Arc<AtomicBool>>,
);

struct MainThreadDispatcher {
    // Lock-free idle fast path: checked in FrameEnd before touching any mutex or game memory.
    has_work: AtomicBool,
    idle_reconcile_ticks: std::sync::atomic::AtomicU8,
    queue: Mutex<VecDeque<QueuedRequest>>,
}

impl MainThreadDispatcher {
    fn new() -> Self {
        Self {
            has_work: AtomicBool::new(false),
            idle_reconcile_ticks: std::sync::atomic::AtomicU8::new(0),
            queue: Mutex::new(VecDeque::new()),
        }
    }

    fn dispatch(
        &self,
        req: HookRequest,
        timeout: Option<Duration>,
        cancel_on_timeout: bool,
    ) -> HookResponse {
        let (tx, rx) = mpsc::channel();
        let cancel = cancel_on_timeout.then(|| Arc::new(AtomicBool::new(false)));
        {
            let mut q = match self.queue.lock() {
                Ok(g) => g,
                Err(_) => return HookResponse::Error("游戏暂未响应，请稍后重试".into()),
            };
            q.push_back((req, tx, cancel.clone()));
            self.has_work.store(true, Ordering::Release);
        }
        let recv = match timeout {
            Some(dur) => rx.recv_timeout(dur).map_err(|_| ()),
            None => rx.recv().map_err(|_| ()),
        };
        match recv {
            Ok(resp) => resp,
            Err(()) => {
                if let Some(flag) = cancel {
                    flag.store(true, Ordering::Release);
                }
                HookResponse::Error("游戏响应超时，请稍后重试".into())
            }
        }
    }

    fn drain_and_process(
        &self,
        rollback: &mut RollbackManager,
        mut handler: impl FnMut(HookRequest, &mut RollbackManager) -> HookResponse,
        tick_continuous: impl FnOnce(&mut RollbackManager),
    ) {
        if !self.has_work.load(Ordering::Acquire) {
            return;
        }

        let pending: Vec<_> = match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return,
        };

        for (req, tx, cancel) in pending {
            if cancel.as_ref().is_some_and(|c| c.load(Ordering::Acquire)) {
                continue;
            }
            let resp = handler(req, rollback);
            let _ = tx.send(resp);
        }

        tick_continuous(rollback);

        // Hold queue lock while updating has_work so concurrent pushes cannot be lost.
        let has_cont = rollback.has_continuous_work();
        if let Ok(q) = self.queue.lock() {
            self.has_work
                .store(has_cont || !q.is_empty(), Ordering::Release);
        }
    }

    fn run_frame(&self, rollback: &mut RollbackManager) {
        if !self.has_work.load(Ordering::Acquire) {
            let tick = self.idle_reconcile_ticks.load(Ordering::Relaxed).wrapping_add(1);
            if tick >= 60 {
                self.idle_reconcile_ticks.store(0, Ordering::Relaxed);
                if let Some(player) = ops::main_player_mut() {
                    let session = modifiers::current_session_id();
                    if session != 0 {
                        let block = i32::from(player.current_block_id);
                        modifiers::sync_character(rollback);
                        rollback.rematches.reconcile(session, block);
                        if rollback.has_continuous_work() {
                            self.has_work.store(true, Ordering::Release);
                        }
                    } else {
                        rollback.rematches.reset_observation();
                    }
                } else {
                    rollback.rematches.reset_observation();
                }
            } else {
                self.idle_reconcile_ticks.store(tick, Ordering::Relaxed);
            }
            return;
        }
        self.idle_reconcile_ticks.store(0, Ordering::Relaxed);
        self.drain_and_process(
            rollback,
            ops::handle_request,
            modifiers::apply_continuous_modifiers,
        );
    }
}

pub(crate) static NEW_CLIENT: std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
fn run_pipe_server(dispatcher: Arc<MainThreadDispatcher>, on_disconnect: impl Fn()) {
    log_line(&format!("starting named pipe server at {PIPE_NAME}"));
    loop {
        let mut pipe = match pipe::PipeServer::create_and_wait(PIPE_NAME) {
            Ok(p) => {
                NEW_CLIENT.store(true,Ordering::Release);log_line("client connected");
                p
            }
            Err(e) => {
                log_line(&format!("pipe accept error: {e}"));
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        loop {
            let req: HookRequest = match er_protocol::read_frame(&mut pipe) {
                Ok(r) => r,
                Err(e) => {
                    log_line(&format!("client disconnected: {e}"));
                    break;
                }
            };
            let resp = if matches!(
                req,
                HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll)
            ) {
                dispatcher.dispatch(req, None, false)
            } else {
                dispatcher.dispatch(req, Some(Duration::from_secs(2)), true)
            };
            if let Err(e) = er_protocol::write_frame(&mut pipe, &resp) {
                log_line(&format!("pipe write error: {e}"));
                break;
            }
        }

        on_disconnect();
        let result = dispatcher.dispatch(
            HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll),
            None,
            false,
        );
        if result == HookResponse::Ack {
            log_line("rollback complete; awaiting next client");
        } else {
            log_line(&format!("rollback pending or failed: {result:?}"));
        }
    }
}

fn bootstrap() {
    log_init();
    parry::start_writer();
    #[cfg(feature = "hud-study")]
    target::study::start_writer();
    let cs_task = match CSTaskImp::wait_for_instance(Duration::from_secs(60)) {
        Ok(t) => t,
        Err(e) => {
            log_line(&format!("CSTaskImp init failed: {e}"));
            return;
        }
    };

    let dispatcher = Arc::new(MainThreadDispatcher::new());
    let task_dispatcher = Arc::clone(&dispatcher);
    let mut rollback = RollbackManager::default();

    let publisher = er_hud_link::Publisher::create();
    let disconnect = publisher.as_ref().map(|p| p.disconnect_handler());
    let mut stream = publisher.map(hud_stream::HudStream::new);
    let handle = cs_task.run_recurring(
        move |_data: &FD4TaskData| {
            task_dispatcher.run_frame(&mut rollback);
            if let Some(stream) = &mut stream {
                stream.tick();
            }
        },
        CSTaskGroupIndex::FrameEnd,
    );
    let _ = TASK_GUARD.set(SendHandle(handle));

    let draw_handle = cs_task.run_recurring(
        |_data: &FD4TaskData| {
            parry::tick_post_physics();
        },
        CSTaskGroupIndex::ChrIns_PostPhysics,
    );
    let _ = DRAW_TASK_GUARD.set(SendHandle(draw_handle));

    log_line("FrameEnd and ChrIns_PostPhysics tasks registered (idle fast path active)");
    run_pipe_server(dispatcher, move || {
        if let Some(reset) = &disconnect {
            reset();
        }
    });
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn DllMain(
    hinst_dll: *mut c_void,
    fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> i32 {
    if fdw_reason == DLL_PROCESS_ATTACH {
        unsafe {
            let _ = DisableThreadLibraryCalls(HINSTANCE(hinst_dll).into());
        }
        let _ = std::thread::Builder::new()
            .name("er-hook-bootstrap".into())
            .spawn(bootstrap);
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatcher_skips_cancelled_timeout_and_keeps_rollback() {
        let dispatcher = MainThreadDispatcher::new();
        let mut rollback = RollbackManager::default();
        let mut seen = Vec::new();

        let resp_cancelled =
            dispatcher.dispatch(HookRequest::Ping, Some(Duration::from_millis(10)), true);
        assert!(matches!(resp_cancelled, HookResponse::Error(_)));

        let resp_kept = dispatcher.dispatch(
            HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll),
            Some(Duration::from_millis(10)),
            false,
        );
        assert!(matches!(resp_kept, HookResponse::Error(_)));

        dispatcher.drain_and_process(
            &mut rollback,
            |req, _| {
                seen.push(req);
                HookResponse::Ack
            },
            |_| {},
        );

        assert_eq!(seen.len(), 1);
        assert!(matches!(
            seen[0],
            HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll)
        ));
    }

    #[test]
    fn dispatcher_waits_for_blocking_rollback_completion() {
        let dispatcher = Arc::new(MainThreadDispatcher::new());
        let bg = Arc::clone(&dispatcher);
        let handle = std::thread::spawn(move || {
            bg.dispatch(
                HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll),
                None,
                false,
            )
        });

        let mut rollback = RollbackManager::default();
        let mut ran = false;
        while !ran {
            dispatcher.drain_and_process(
                &mut rollback,
                |req, _| {
                    assert!(matches!(
                        req,
                        HookRequest::RunAction(er_protocol::ActionCommand::RollbackAll)
                    ));
                    ran = true;
                    HookResponse::Ack
                },
                |_| {},
            );
            if !ran {
                std::thread::yield_now();
            }
        }

        assert_eq!(handle.join().unwrap(), HookResponse::Ack);
    }
}
