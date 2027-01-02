//! Built only with hud-study. Copy values once during the normal walk, never engine pointers.
use er_protocol::TargetSnapshot;
use std::io::{BufWriter, Write};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
    mpsc::{SyncSender, sync_channel},
};
use std::time::Instant;

static WRITER: OnceLock<SyncSender<Row>> = OnceLock::new();
static SEGMENT: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
const LIMIT: usize = 16;

#[derive(Default, Copy, Clone)]
struct Effect {
    id: i32,
    state: u16,
    rates: [f32; 8],
}

pub(super) struct Sample {
    start: Instant,
    pub(super) visited: usize,
    readable: usize,
    relevant: usize,
    effects: [Effect; LIMIT],
}

struct Row {
    sample: Sample,
    segment: u64,
    npc: i32,
    poise_flag: bool,
    elapsed_ns: u128,
    snapshot: TargetSnapshot,
    dropped: u64,
}

pub(crate) fn new_segment() {
    SEGMENT.fetch_add(1, Relaxed);
}

impl Sample {
    pub(super) fn new() -> Self {
        Self {
            start: Instant::now(),
            visited: 0,
            readable: 0,
            relevant: 0,
            effects: [Effect::default(); LIMIT],
        }
    }

    pub(super) fn observe(&mut self, id: i32, state: u16, rates: [f32; 8]) {
        self.readable += 1;
        if rates == [1.; 8] {
            return;
        }
        if let Some(e) = self.effects.get_mut(self.relevant) {
            *e = Effect { id, state, rates };
        }
        self.relevant += 1;
    }

    pub(super) fn submit(self, npc: i32, poise_flag: bool, snapshot: &TargetSnapshot) {
        let Some(tx) = WRITER.get() else { return };
        let row = Row {
            segment: SEGMENT.load(Relaxed),
            npc,
            poise_flag,
            elapsed_ns: self.start.elapsed().as_nanos(),
            sample: self,
            snapshot: snapshot.clone(),
            dropped: DROPPED.load(Relaxed),
        };
        if tx.try_send(row).is_err() {
            DROPPED.fetch_add(1, Relaxed);
        }
    }
}

fn write_row(out: &mut impl Write, start: Instant, row: Row) -> std::io::Result<()> {
    let sample = row.sample;
    let snap = row.snapshot;
    write!(
        out,
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}\t",
        sample.start.saturating_duration_since(start).as_micros(),
        row.segment,
        row.npc,
        snap.hp,
        snap.stagger,
        snap.max_stagger,
        snap.status_cur[4],
        sample.visited,
        sample.readable,
        sample.relevant,
        sample.visited >= super::MAX_SPEFFECT_NODES || sample.relevant > LIMIT,
        row.dropped,
        row.elapsed_ns,
        row.poise_flag,
        snap.base_damage_mults,
        snap.damage_mults
    )?;
    for effect in sample.effects.iter().take(sample.relevant) {
        write!(out, "{}:{}:{:?}|", effect.id, effect.state, effect.rates)?;
    }
    writeln!(out)
}

const HEADER: &str = concat!(
    "us\tsegment\tnpc\thp\tstance\tmax_stance\tfrost_remaining\tvisited\treadable",
    "\tnonneutral\tlimit\tdropped\tinstrumented_ns\tpoise_flag\tbase\tcomputed\tid:state:rates"
);

fn save_rows(start: Instant, rx: std::sync::mpsc::Receiver<Row>) -> std::io::Result<()> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let name = format!("er-hud-study-{}-{stamp}.tsv", std::process::id());
    let file = std::fs::File::create_new(std::env::temp_dir().join(name))?;
    let mut out = BufWriter::new(file);
    writeln!(out, "{HEADER}")?;
    for row in rx.iter().take(18_000) {
        write_row(&mut out, start, row)?;
        out.flush()?;
    }
    Ok(())
}

pub(crate) fn start_writer() {
    let (tx, rx) = sync_channel(128);
    let start = Instant::now();
    if std::thread::Builder::new()
        .name("hud-study".into())
        .spawn(move || {
            let _ = save_rows(start, rx);
        })
        .is_ok()
    {
        let _ = WRITER.set(tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_keeps_overlapping_states_and_bounds_storage() {
        let mut s = Sample::new();
        s.observe(1, 0, [1.; 8]);
        let mut thrust = [1.; 8];
        thrust[3] = 1.3;
        s.observe(31, 110, thrust);
        s.observe(50, 434, [1.2; 8]);
        assert_eq!((s.readable, s.relevant), (3, 2));
        assert_eq!((s.effects[0].state, s.effects[1].state), (110, 434));
        for _ in 0..LIMIT {
            s.observe(31, 110, thrust);
        }
        assert_eq!(s.relevant, LIMIT + 2);
        assert_eq!(s.effects[1].id, 50);
    }
}
