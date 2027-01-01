//! Test-only native and wasm32 probe. No dependency from a shipping crate.
pub mod grid;
pub mod pace;

use pace::{Lap, Pace};
use pitgun_contract::{Digest, SimulationObservationV1};
use pitgun_racing_simulator::control_prototype::ControllerContext;
use serde::Serialize;
use serde_json::{Value, json};
use std::{hint::black_box, sync::OnceLock};

type Observation = SimulationObservationV1<ControllerContext>;

/// Four consecutive, digest-checked Racing observations for local examples.
pub fn racing_observations() -> Vec<Observation> {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../fixtures/simulation-observation/racing.json"
    ))
    .unwrap();
    corpus["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let wire = &case["context"];
            let obs: Observation = serde_json::from_value(wire["observation"].clone()).unwrap();
            obs.payload().validate().unwrap();
            assert_eq!(
                obs.digest().unwrap().to_string(),
                wire["observation_digest"]
            );
            obs
        })
        .collect()
}

// Fixed stress inputs, not simulated laps or balance evidence.
fn scenario(n: u16) -> Vec<Lap> {
    (1..=n)
        .map(|i| Lap {
            number: i,
            end_us: u64::from(i) * 110_000_000,
            time_ms: (i % 23 != 0).then_some(90_000 + u64::from(i) * 17),
            serviced: i % 17 == 0,
        })
        .collect()
}

#[derive(Serialize)]
struct Read<'a> {
    observation: &'a Observation,
    observation_digest: Digest,
}

fn tree(read: &Read<'_>) -> String {
    json!({
        "observation": read.observation,
        "observation_digest": read.observation_digest,
    })
    .to_string()
}

// Both paths emit the same prefix summaries. Discard them immediately.
fn reduce(rows: &[Lap], rescan: bool) -> Pace {
    let mut state = Pace::default();
    for (i, lap) in rows.iter().enumerate() {
        let from = if rescan {
            state = Pace::default();
            0
        } else {
            i
        };
        for &row in &rows[from..=i] {
            black_box(state.push(row, lap.end_us).unwrap());
        }
        black_box(state.race());
        black_box(state.open_stint());
    }
    state
}

pub const OPS: [&str; 7] = [
    "prefix_rescan",
    "incremental",
    "context_clone",
    "envelope_digest",
    "tree_json",
    "typed_json",
    "end_only",
];

// The harness warms the inputs before starting each timer. Node and
// native callers time the block. No per-iteration JS/WASM crossings.
#[unsafe(no_mangle)]
pub extern "C" fn audit(op: u32, n: u32, repetitions: u32) -> u64 {
    if op < 2 || op == 6 {
        static ROWS: OnceLock<Vec<Lap>> = OnceLock::new();
        let rows = &ROWS.get_or_init(|| scenario(256))[..n as usize];
        let mut result = Pace::default();
        for _ in 0..repetitions {
            if op == 6 {
                let mut final_only = Pace::default();
                for &row in black_box(rows) {
                    black_box(final_only.push(row, row.end_us).unwrap());
                }
                result = black_box(final_only);
            } else {
                result = black_box(reduce(black_box(rows), op == 0));
            }
        }
        return result.race().unwrap().mean_ms.unwrap().to_bits();
    }
    static INPUT: OnceLock<(Observation, Digest)> = OnceLock::new();
    let (obs, digest) = INPUT.get_or_init(|| {
        let last = racing_observations().pop().unwrap();
        let digest = last.digest().unwrap();
        (last, digest)
    });
    let read = Read {
        observation: obs,
        observation_digest: *digest,
    };
    let mut size = 0;
    for _ in 0..repetitions {
        size = match op {
            2 => black_box(black_box(obs).payload().clone())
                .recent_laps
                .len(),
            3 => black_box(black_box(obs).digest().unwrap()).as_bytes().len(),
            4 => black_box(tree(black_box(&read))).len(),
            5 => black_box(serde_json::to_string(black_box(&read)).unwrap()).len(),
            _ => unreachable!(),
        };
    }
    size as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn state_bytes() -> u32 {
    size_of::<Pace>() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn row_bytes() -> u32 {
    size_of::<Lap>() as u32
}

#[cfg(test)]
mod tests;
