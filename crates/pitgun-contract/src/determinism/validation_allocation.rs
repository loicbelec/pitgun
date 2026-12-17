//! Explicit isolated allocation diagnostic, not a normal timing assertion or
//! simulation benchmark. The fixture is generated lazily and never stored.
use super::{CanonicalDigestWriter, CanonicalJsonError, Digest};
use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};
use sha2::{Digest as _, Sha256};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Tracking;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOCATOR: Tracking = Tracking;

// SAFETY: every operation is forwarded unchanged to System with the original
// pointer/layout. Counters perform no allocation and do not affect ownership.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            PEAK.fetch_max(
                LIVE.fetch_add(layout.size(), Relaxed) + layout.size(),
                Relaxed,
            );
            CALLS.fetch_add(1, Relaxed);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, size) };
        if !new_ptr.is_null() {
            let previous = LIVE.fetch_sub(layout.size(), Relaxed) - layout.size();
            LIVE.fetch_add(size, Relaxed);
            PEAK.fetch_max(previous + size, Relaxed);
            CALLS.fetch_add(1, Relaxed);
        }
        new_ptr
    }
}

const CHANNELS: [&str; 24] = [
    "speed",
    "rpm",
    "power",
    "brake",
    "fuel",
    "gear",
    "distance",
    "engine_temp",
    "tyre_surface",
    "tyre_carcass",
    "tyre_wear",
    "tyre_grip",
    "drag",
    "downforce",
    "mass",
    "acceleration",
    "battery",
    "deployed",
    "recovered",
    "cooling",
    "time",
    "lap",
    "sector",
    "quality",
];
struct Records(usize);
struct Samples(usize);
#[derive(Serialize)]
struct Envelope {
    frames: Records,
    schema_version: &'static str,
}
#[derive(Serialize)]
struct Row {
    sequence: u64,
    timestamp_us: u64,
    schema_version: &'static str,
    samples: Samples,
}
#[derive(Serialize)]
#[serde(tag = "type", content = "value")]
enum Measurement {
    F64(f64),
}
#[derive(Serialize)]
struct Sample {
    parameter_id: &'static str,
    value: Measurement,
    quality: &'static str,
}

impl Serialize for Records {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(self.0))?;
        for i in 0..self.0 {
            seq.serialize_element(&Row {
                sequence: i as u64,
                timestamp_us: i as u64 * 200_000,
                schema_version: "synthetic.scalar-frame/v1",
                samples: Samples(i),
            })?;
        }
        seq.end()
    }
}
impl Serialize for Samples {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(CHANNELS.len()))?;
        for (i, id) in CHANNELS.iter().enumerate() {
            seq.serialize_element(&Sample {
                parameter_id: id,
                value: Measurement::F64(self.0 as f64 * 0.125 + i as f64),
                quality: "good",
            })?;
        }
        seq.end()
    }
}
fn original_validate<T: Serialize>(value: &T) -> Result<(), CanonicalJsonError> {
    let tree = serde_value::to_value(value).map_err(CanonicalJsonError::ValueSerialization)?;
    super::validate_serializable_value(&tree, "$")
}
fn original_digest<T: Serialize>(value: &T) -> Result<Digest, CanonicalJsonError> {
    original_validate(value)?;
    let mut writer = CanonicalDigestWriter(Sha256::new());
    serde_json_canonicalizer::to_writer(value, &mut writer)
        .map_err(CanonicalJsonError::Serialization)?;
    Ok(Digest(writer.0.finalize().into()))
}

#[test]
#[ignore = "Run alone with --ignored --exact --nocapture --test-threads=1; emits allocation data"]
fn measure() {
    let mode =
        std::env::var("PITGUN_CANONICAL_PROBE_MODE").expect("Explicit allocation mode required");
    let count = std::env::var("PITGUN_CANONICAL_PROBE_ROWS")
        .unwrap_or_else(|_| "37278".into())
        .parse::<usize>()
        .unwrap();
    assert!((1..=100_000).contains(&count));
    assert!(
        [
            "original-validation",
            "stream-validation",
            "original-digest",
            "stream-digest",
            "struct-digest"
        ]
        .contains(&mode.as_str())
    );
    // An array inside an object also exercises the canonicalizer's remaining
    // object-member buffering, unlike a root array which streams directly.
    let input = Envelope {
        frames: Records(count),
        schema_version: "synthetic.result/v1",
    };
    let before = LIVE.load(Relaxed);
    let calls = CALLS.load(Relaxed);
    PEAK.store(before, Relaxed);
    let start = std::time::Instant::now();
    let result = match mode.as_str() {
        "original-validation" => {
            original_validate(&input).unwrap();
            None
        }
        "stream-validation" => {
            super::validation::validate(&input).unwrap();
            None
        }
        "original-digest" => Some(original_digest(&input).unwrap()),
        "struct-digest" => Some(super::canonical_struct_digest(&input, &[]).unwrap()),
        "stream-digest" => Some(super::canonical_json_digest(&input).unwrap()),
        _ => unreachable!(),
    };
    let elapsed_us = start.elapsed().as_micros();
    let peak = PEAK.load(Relaxed).saturating_sub(before);
    let allocations = CALLS.load(Relaxed) - calls;
    println!(
        "PITGUN_CANONICAL_ALLOCATION {}",
        serde_json::json!({"mode":mode,"rows":count,"channels":24,
        "elapsed_us":elapsed_us,"peak_additional_allocated_bytes":peak,"allocation_calls":allocations,
        "digest":result.map(|d|d.to_string()),"scope":"isolated synthetic typed serialization; not a GP/RSS/WASM claim"})
    );
}
