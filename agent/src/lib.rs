mod aob;
mod ops;
mod patch;
mod pipe;
mod rollback;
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
use er_protocol::{AgentRequest, AgentResponse, PIPE_NAME};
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

fn log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("er_agent.log")
}

fn log_init() {
    let _ = LOG_START.set(SystemTime::now());
    let _guard = LOG_LOCK.lock();
    let _ = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path());
    log_raw("er_agent attached (Phase 1)");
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
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(file, "[+{elapsed_ms}ms] {msg}");
    }
}

struct MainThreadDispatcher {
    // Lock-free idle fast path: checked in FrameEnd before touching any mutex or game memory.
    has_work: AtomicBool,
    queue: Mutex<VecDeque<(AgentRequest, mpsc::Sender<AgentResponse>)>>,
}

impl MainThreadDispatcher {
    fn new() -> Self {
        Self {
            has_work: AtomicBool::new(false),
            queue: Mutex::new(VecDeque::new()),
        }
    }

    fn dispatch(&self, req: AgentRequest, timeout: Duration) -> AgentResponse {
        let (tx, rx) = mpsc::channel();
        {
            let mut q = match self.queue.lock() {
                Ok(g) => g,
                Err(_) => return AgentResponse::Error("主线程调度异常".into()),
            };
            q.push_back((req, tx));
            self.has_work.store(true, Ordering::Release);
        }
        match rx.recv_timeout(timeout) {
            Ok(resp) => resp,
            Err(_) => AgentResponse::Error("游戏响应超时，请稍后重试".into()),
        }
    }

    fn run_frame(&self, rollback: &mut RollbackManager) {
        if !self.has_work.load(Ordering::Acquire) {
            return;
        }

        let pending: Vec<_> = match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return,
        };

        for (req, tx) in pending {
            let resp = ops::handle_request(req, rollback);
            let _ = tx.send(resp);
        }

        ops::apply_continuous_modifiers(rollback);

        // Hold queue lock while updating has_work so concurrent pushes cannot be lost.
        let has_cont = rollback.has_continuous_work();
        if let Ok(q) = self.queue.lock() {
            self.has_work
                .store(has_cont || !q.is_empty(), Ordering::Release);
        }
    }
}

fn run_pipe_server(dispatcher: Arc<MainThreadDispatcher>) {
    log_line(&format!("starting named pipe server at {PIPE_NAME}"));
    loop {
        let mut pipe = match pipe::PipeServer::create_and_wait(PIPE_NAME) {
            Ok(p) => {
                log_line("client connected");
                p
            }
            Err(e) => {
                log_line(&format!("pipe accept error: {e}"));
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        loop {
            let req: AgentRequest = match er_protocol::read_frame(&mut pipe) {
                Ok(r) => r,
                Err(e) => {
                    log_line(&format!("client disconnected: {e}"));
                    break;
                }
            };
            let resp = dispatcher.dispatch(req, Duration::from_secs(2));
            if let Err(e) = er_protocol::write_frame(&mut pipe, &resp) {
                log_line(&format!("pipe write error: {e}"));
                break;
            }
        }

        let _ = dispatcher.dispatch(
            AgentRequest::RunAction(er_protocol::ActionCommand::RollbackAll),
            Duration::from_secs(2),
        );
        log_line("rollback complete; awaiting next client");
    }
}

fn bootstrap() {
    log_init();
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

    let handle = cs_task.run_recurring(
        move |_data: &FD4TaskData| {
            task_dispatcher.run_frame(&mut rollback);
        },
        CSTaskGroupIndex::FrameEnd,
    );
    let _ = TASK_GUARD.set(SendHandle(handle));

    log_line("FrameEnd task registered (idle fast path active)");
    run_pipe_server(dispatcher);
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
            .name("er-agent-bootstrap".into())
            .spawn(bootstrap);
    }
    1
}
