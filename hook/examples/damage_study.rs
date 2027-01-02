//! Offline only. No connection to a game process or live pointers.
#[path = "damage_study/replay.rs"]
mod replay;
#[allow(dead_code)]
#[path = "../src/target.rs"]
mod target;
use std::{hint::black_box, time::Instant};
use target::fold_speffect_damage_cuts as fold;

type Rates = [f32; 8];
const NAMES: [&str; 8] = [
    "standard",
    "slash",
    "strike",
    "pierce",
    "magic",
    "fire",
    "lightning",
    "holy",
];

fn rates(field: &str) -> Result<Rates, String> {
    let mut out = [0.; 8];
    let mut parts = field.split(',');
    for x in &mut out {
        *x = parts
            .next()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|f| f.is_finite() && *f >= 0.)
            .ok_or("invalid rate")?;
    }
    if parts.next().is_some() {
        return Err("expected eight rates".into());
    }
    Ok(out)
}

// A row is an atomic observation. Never carry an old target or modifier across rows.
fn compare(line: &str) -> Result<usize, String> {
    let mut fields = line.split('\t');
    let label = fields
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("missing sample ID")?;
    let kind = fields.next().ok_or("missing source")?;
    let base = rates(fields.next().ok_or("missing base")?)?;
    let candidate = rates(fields.next().ok_or("missing candidate")?)?;
    let mods = fields.map(rates).collect::<Result<Vec<_>, _>>()?;
    if mods.len() > 512 {
        return Err("exceeds sampler limit".into());
    }
    let reference = fold(base, mods);
    let actual = match kind {
        "final" => candidate,
        "buff" => std::array::from_fn(|i| base[i] * candidate[i]),
        _ => return Err("expected final or buff".into()),
    };
    let mut differences = 0;
    for (i, name) in NAMES.iter().enumerate() {
        let (a, b) = (reference[i], actual[i]);
        if !a.is_finite() || !b.is_finite() {
            return Err("overflow".into());
        }
        if (a - b).abs() > 0.00001 || (a * 100.).round() != (b * 100.).round() {
            println!("{label}\t{name}\tcurrent={a}\tcandidate={b}");
            differences += 1;
        }
    }
    Ok(differences)
}

// Compare exactly-neutral filtering at both ends of the workload range.
// Identity rows are still read. No caching of pointers or prior snapshots.
fn bench_neutral_rows() {
    let base = [0.65, 0.65, 0.9, 0.65, 0.6, 0.6, 0.6, 0.6];
    for n in [8, 50, 128] {
        for active in [0, 1, 2, n] {
            let list: std::collections::LinkedList<Box<Rates>> = (0..n)
                .map(|i| {
                    let mut rates = [1.; 8];
                    if i < active {
                        rates[3] = 1.3;
                    }
                    Box::new(rates)
                })
                .collect();
            let original = || fold(black_box(base), black_box(&list).iter().map(|r| **r));
            let filtered = || {
                fold(
                    black_box(base),
                    black_box(&list)
                        .iter()
                        .map(|r| **r)
                        .filter(|r| *r != [1.; 8]),
                )
            };
            assert_eq!(original(), filtered());
            println!(
                "effects={n} nonneutral={active} original_ns={:.1} filtered_ns={:.1}",
                median_ns(10_000, original),
                median_ns(10_000, filtered)
            );
        }
    }
}

fn bench() {
    bench_neutral_rows();
    let base = [0.9, 0.85, 1.1, 0.75, 0.8, 1., 0.9, 0.6];
    for n in [0usize, 8, 50, 128, 512] {
        let mut mods = vec![[1.; 8]; n];
        for m in mods.iter_mut().step_by(16) {
            m[5] = 0.98;
            m[6] = 1.02;
        }
        // Synthetic warm linked list with separately allocated rate arrays.
        // This does not model the game's memory layout or its cache misses.
        let list: std::collections::LinkedList<Box<Rates>> =
            mods.iter().copied().map(Box::new).collect();
        let rounds = 200_000 / (n + 1);
        let dense = || fold(black_box(base), black_box(mods.as_slice()).iter().copied());
        let linked = || fold(black_box(base), black_box(&list).iter().map(|m| **m));
        assert_eq!(dense(), linked());
        println!(
            "effects={n} dense_ns={:.1} linked_ns={:.1}",
            median_ns(rounds, dense),
            median_ns(rounds, linked)
        );
    }
}

fn median_ns(rounds: usize, sample: impl Fn() -> Rates) -> f64 {
    let mut ns = [0.; 21];
    for v in &mut ns {
        let start = Instant::now();
        for _ in 0..rounds {
            black_box(sample());
        }
        *v = start.elapsed().as_secs_f64() * 1e9 / rounds as f64;
    }
    ns.sort_by(f64::total_cmp);
    ns[10]
}

fn main() -> Result<(), String> {
    let Some(path) = std::env::args().nth(1) else {
        bench();
        return Ok(());
    };
    let input = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if input.starts_with("us\tsegment\tnpc\t") {
        return replay::run(&input);
    }
    let (mut rows, mut differences) = (0, 0);
    for (i, line) in input.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        differences += compare(line).map_err(|e| format!("line {}: {e}", i + 1))?;
        rows += 1;
    }
    println!("samples={rows} differing_channels={differences}");
    if rows == 0 || differences != 0 {
        return Err("missing samples or mismatches".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "0.6,0.7,0.8,0.9,1,1,1,1";
    const WET: &str = "1,1,1,1,1,0.9,1.1,1";
    #[test]
    fn static_values_fail_during_effect_and_recover_after_expiry() {
        let row = format!("A\tfinal\t{BASE}\t{BASE}");
        assert_eq!(compare(&row), Ok(0));
        assert_eq!(compare(&format!("{row}\t{WET}")), Ok(2));
        assert_eq!(compare(&row), Ok(0));
    }
    #[test]
    fn identifies_stale_aggregate_even_with_same_number_of_effects() {
        let row = format!("B\tbuff\t{BASE}\t{WET}");
        assert_eq!(compare(&format!("{row}\t{WET}")), Ok(0));
        assert_eq!(compare(&format!("{row}\t1,1,1,1,1,1.1,0.9,1")), Ok(2));
    }
    #[test]
    fn final_includes_stacked_effects() {
        assert_eq!(
            compare(&format!(
                "C\tfinal\t{BASE}\t0.6,0.7,0.8,0.9,1,0.81,1.21,1\t{WET}\t{WET}"
            )),
            Ok(0)
        );
    }
    #[test]
    fn rejects_missing_or_invalid_rates() {
        assert!(rates("1,1").is_err());
        assert!(rates("1,1,1,1,1,1,1,NaN").is_err());
    }
}
