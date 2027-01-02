//! Replay real rate vectors with reconstructed neutral positions, not engine memory.
use super::{Rates, fold, rates};
use std::{hint::black_box, time::Instant};

struct Frame {
    base: Rates,
    expected: Rates,
    rows: Vec<Rates>,
}

fn array(s: &str) -> Result<Rates, String> {
    let inner = s
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or("missing vector")?;
    rates(&inner.replace(' ', ""))
}

fn parse(line: &str) -> Result<Option<Frame>, String> {
    let c: [&str; 17] = line
        .split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "bad column count")?;
    let number = |i: usize| c[i].parse::<usize>().map_err(|_| "invalid count");
    if c[3].parse::<i32>().map_err(|_| "invalid hp")? <= 0
        || c[10] != "false"
        || number(7)? != number(8)?
    {
        return Ok(None);
    }
    let n = number(7)?;
    let k = number(9)?;
    if n > 512 || k > n || k > 16 {
        return Err("inconsistent effect counts".into());
    }
    let mut rows = Vec::with_capacity(n);
    for entry in c[16].split_terminator('|') {
        let raw = entry.splitn(3, ':').nth(2).ok_or("invalid effect")?;
        rows.push(array(raw)?);
    }
    if rows.len() != k {
        return Err("missing rates".into());
    }
    // The logger omits identity rows. Pad and shift while preserving factor order.
    rows.resize(n, [1.; 8]);
    Ok(Some(Frame {
        base: array(c[14])?,
        expected: array(c[15])?,
        rows,
    }))
}

fn measure(frames: &[Frame], eval: fn(&Frame) -> Rates) -> f64 {
    let start = Instant::now();
    for frame in frames {
        black_box(eval(black_box(frame)));
    }
    start.elapsed().as_secs_f64() * 1e9 / frames.len() as f64
}

pub(super) fn run(input: &str) -> Result<(), String> {
    let mut frames = Vec::new();
    for (i, line) in input.lines().enumerate().skip(1) {
        if let Some(f) = parse(line).map_err(|e| format!("row {}: {e}", i + 1))? {
            frames.push(f)
        }
    }
    if frames.is_empty() {
        return Err("no usable samples".into());
    }
    let original = |f: &Frame| fold(f.base, f.rows.iter().copied());
    let skip = |f: &Frame| fold(f.base, f.rows.iter().copied().filter(|r| *r != [1.; 8]));
    let bits = |f: &Frame| {
        fold(
            f.base,
            f.rows
                .iter()
                .copied()
                .filter(|r| r.map(f32::to_bits) != [1f32.to_bits(); 8]),
        )
    };
    for position in ["first", "spread", "last"] {
        for (i, f) in frames.iter_mut().enumerate() {
            let k = f.rows.iter().filter(|r| **r != [1.; 8]).count();
            let n = f.rows.len();
            f.rows.retain(|r| *r != [1.; 8]);
            f.rows.resize(n, [1.; 8]);
            let shift = match position {
                "first" => 0,
                "last" => n - k,
                _ => i % (n - k + 1),
            };
            f.rows.rotate_right(shift);
            let baseline = original(f);
            if baseline.map(f32::to_bits) != skip(f).map(f32::to_bits)
                || baseline.map(f32::to_bits) != bits(f).map(f32::to_bits)
                || baseline
                    .iter()
                    .zip(&f.expected)
                    .any(|(a, b)| (a - b).abs() > 1e-5)
            {
                return Err(format!("mismatch at sample {i}"));
            }
        }
        let mut timing = [const { Vec::new() }; 3];
        let methods: [fn(&Frame) -> Rates; 3] = [original, skip, bits];
        for i in 0..51 {
            for j in 0..3 {
                let idx = (i + j) % 3;
                timing[idx].push(measure(&frames, methods[idx]));
            }
        }
        let [a, b, c] = timing.map(|mut t| {
            t.sort_by(f64::total_cmp);
            t[25]
        });
        println!(
            "placement={position} samples={} original_ns={a:.1} skip_ns={b:.1} bits_ns={c:.1}",
            frames.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reconstructs_identity_rows_and_checks_recorded_product() {
        let identity = "[1,1,1,1,1,1,1,1]";
        let rate = "[1,1,1,1.3,1,1,1,1]";
        let line = format!(
            "1\t1\t1\t100\t2\t2\t3\t20\t20\t1\tfalse\t0\t10\tfalse\t{identity}\t{rate}\t31:110:{rate}|"
        );
        let frame = parse(&line).unwrap().unwrap();
        assert_eq!(frame.rows.len(), 20);
        assert_eq!(fold(frame.base, frame.rows), frame.expected);
        assert!(parse(line.split("31:110").next().unwrap()).is_err());
    }
}
