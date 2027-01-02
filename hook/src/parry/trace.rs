//! Analysis only. No formatting, waiting for queue capacity or disk I/O on the game thread.
use super::HitboxKind;
use std::io::{BufWriter, Write};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
    mpsc::{RecvTimeoutError, SyncSender, sync_channel},
};
use std::time::{Duration, Instant};

static SENDER: OnceLock<SyncSender<(Frame, Option<Node>)>> = OnceLock::new();
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
pub(super) struct Frame {
    id: u64,
    at: Instant,
    anim: i32,
    pos: [f32; 3],
    forced: bool,
    full: bool,
    enemy: Option<i32>,
    window: bool,
    dropped: u64,
}
pub(super) struct Node {
    pub owner: &'static str,
    pub target_idx: Option<usize>,
    pub atk_id: u32,
    pub hit_type: u32,
    pub is_disable_parry: Option<bool>,
    pub owner_parryable: Option<bool>,
    pub kind: Option<HitboxKind>,
    pub geometry: Option<([f32; 3], Option<[f32; 3]>, f32)>,
    pub drawn: bool,
    pub param_radius: Option<f32>,
}
impl Frame {
    pub(super) fn begin(
        anim: i32,
        pos: [f32; 3],
        forced: bool,
        full: bool,
        enemy: Option<i32>,
        window: bool,
    ) -> Self {
        let f = Self {
            id: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            at: Instant::now(),
            anim,
            pos,
            forced,
            full,
            enemy,
            window,
            dropped: DROPPED.load(Ordering::Relaxed),
        };
        f.send(None);
        f
    }
    pub(super) fn record(self, node: Node) {
        self.send(Some(node));
    }
    fn send(self, node: Option<Node>) {
        if let Some(tx) = SENDER.get()
            && tx.try_send((self, node)).is_err()
        {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}
const HEADER: &str = "frame,ms,anim,px,py,pz,forced,full,locked_anim,locked_window,dropped,owner,target_slot,attack,hit_type,disable,window,kind,drawn,closest_param_radius,shape,ax,ay,az,bx,by,bz,radius";
fn row(start: Instant, f: Frame, node: Option<Node>) -> String {
    let [x, y, z] = f.pos;
    let mut line = format!(
        "{},{},{},{x},{y},{z},{},{},{:?},{},{}",
        f.id,
        f.at.duration_since(start).as_millis(),
        f.anim,
        f.forced,
        f.full,
        f.enemy,
        f.window,
        f.dropped
    );
    if let Some(n) = node {
        line.push_str(&format!(
            ",{},{:?},{},{},{:?},{:?},{:?},{}",
            n.owner,
            n.target_idx,
            n.atk_id,
            n.hit_type,
            n.is_disable_parry,
            n.owner_parryable,
            n.kind,
            n.drawn
        ));
        line.push(',');
        if let Some(radius) = n.param_radius {
            line.push_str(&radius.to_string());
        }
        if let Some(([x, y, z], end, r)) = n.geometry {
            let shape = if end.is_some() { "capsule" } else { "sphere" };
            let [a, b, c] = end.unwrap_or([x, y, z]);
            line.push_str(&format!(",{shape},{x},{y},{z},{a},{b},{c},{r}"));
        } else {
            line.push_str(",unknown,,,,,,,");
        }
    } else {
        line.push_str(",frame,,,,,,,,,,,,,,,,");
    }
    line
}

pub(crate) fn start_writer() {
    let (tx, rx) = sync_channel(2048);
    let start = Instant::now();
    if std::thread::Builder::new()
        .name("parry-csv".into())
        .spawn(move || {
            let path = std::env::temp_dir().join("er_parry.csv");
            let mut file: Option<BufWriter<std::fs::File>> = None;
            let mut bytes = 0;
            let mut last = Instant::now();
            loop {
                let pair = if file.is_some() {
                    rx.recv_timeout(Duration::from_millis(300))
                } else {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                let (frame, node) = match pair {
                    Ok(pair) => pair,
                    Err(RecvTimeoutError::Timeout) => {
                        file = None;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if file.is_none() {
                    let mut options = std::fs::OpenOptions::new();
                    options.create(true).write(true);
                    if bytes == 0 {
                        options.truncate(true);
                    } else {
                        options.append(true);
                    }
                    let Ok(out) = options.open(&path) else {
                        crate::log_line("parry trace open failed");
                        break;
                    };
                    let mut out = BufWriter::new(out);
                    if bytes == 0 && writeln!(out, "{HEADER}").is_err() {
                        break;
                    }
                    file = Some(out);
                }
                let Some(out) = file.as_mut() else { continue };
                let line = row(start, frame, node);
                if writeln!(out, "{line}").is_err() {
                    break;
                }
                bytes += line.len() + 1;
                if last.elapsed() >= Duration::from_millis(250) {
                    if out.flush().is_err() {
                        break;
                    }
                    last = Instant::now();
                }
                if bytes >= 8 * 1024 * 1024 {
                    file = None;
                    if std::fs::rename(&path, path.with_extension("previous.csv")).is_err() {
                        break;
                    }
                    bytes = 0;
                }
            }
        })
        .is_ok()
    {
        let _ = SENDER.set(tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_keeps_frame_and_shape_columns_aligned() {
        let f = Frame::begin(41000, [1., 2., 3.], false, false, None, false);
        let fields = HEADER.split(',').count();
        assert_eq!(row(f.at, f, None).split(',').count(), fields);
        let n = Node {
            owner: "player",
            target_idx: None,
            atk_id: 3100591,
            hit_type: 0,
            is_disable_parry: None,
            owner_parryable: None,
            kind: Some(HitboxKind::PlayerParry),
            geometry: Some(([4., 5., 6.], None, 1.25)),
            drawn: true,
            param_radius: Some(1.25),
        };
        let s = row(f.at, f, Some(n));
        assert_eq!(s.split(',').count(), fields);
        assert!(s.ends_with("sphere,4,5,6,4,5,6,1.25"));
    }
}
