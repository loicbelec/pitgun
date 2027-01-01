//! Emit the native results and the identical workload for the Node harness.
use pitgun_observation_audit::{OPS, audit, row_bytes, state_bytes};
use serde_json::json;
use std::time::Instant;

fn main() {
    let mut cases = vec![];
    for (op, name) in OPS.iter().enumerate() {
        let lengths: &[u32] = match op {
            0 | 1 | 6 => &[5, 53, 78, 256],
            _ => &[4],
        };
        for &n in lengths {
            let repetitions = match op {
                0 => 1_000_000 / (n * (n + 1) / 2),
                1 | 6 => 1_000_000 / n,
                2 => 20_000,
                _ => 500,
            };
            let run = || audit(op as u32, n, repetitions);
            let result = run();
            let times: Vec<_> = (0..7)
                .map(|_| {
                    let start = Instant::now();
                    let value = run();
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(value, result);
                    elapsed as f64 / f64::from(repetitions)
                })
                .collect();
            cases.push(json!({"op":op,"name":name,"n":n,"repetitions":repetitions,
                "result":result.to_string(),"native_ns":times}));
        }
    }
    println!(
        "{}",
        json!({"cases":cases,"native_bytes":{"state":state_bytes(),"row":row_bytes()}})
    );
}
