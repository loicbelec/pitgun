use super::*;
use crate::control_prototype::{Action, PlayerObservation, ProposalSource};
use pitgun_contract::Digest;
use serde_json::{Value, json};

fn fixture() -> (String, String, String, String) {
    (
        include_str!("../../fixtures/control/monza-five-laps.json").into(),
        serde_json::to_string(
            &RacingCatalogSnapshot::embedded_model_v3_fuel_contract()
                .unwrap()
                .to_bundle()
                .unwrap(),
        )
        .unwrap(),
        json!({"schema_version":"pitgun.racing-driver-instruction-timeline/v1", "events":[]})
            .to_string(),
        json!({"execution_id":"transport-test", "runtime_digest":Digest::from_bytes(b"test"),
        "decision_laps":[1,3,4], "allowed_tire_ids":["hard","soft"]})
        .to_string(),
    )
}

fn start() -> u32 {
    let (a, b, c, d) = fixture();
    let response: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        a, b, c, d,
    ))
    .unwrap();
    assert!(response.get("error").is_none(), "{response}");
    response["handle"].as_u64().unwrap() as u32
}

#[test]
fn context_reads_are_passive_and_every_lap_facts_do_not_require_every_lap_consultation() {
    let (a, b, c, d) = fixture();
    let mut config: Value = serde_json::from_str(&d).unwrap();
    config["decision_laps"] = json!([]);
    config["service_windows"] =
        json!({"schema_version":"pitgun.racing-service-window/v1","closing_margin_us":5000000});
    config["controller_context"] =
        json!({"schema_version":"pitgun.racing-controller-context-policy/v1","history_laps":3});
    config["consultation"] = json!({"schema_version":"pitgun.racing-consultation-policy/v1","cadence":{"kind":"every_laps","interval":3}});
    let start: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        a,
        b,
        c,
        config.to_string(),
    ))
    .unwrap();
    let handle = start["handle"].as_u64().unwrap() as u32;
    let read = || {
        serde_json::from_str::<Value>(&read_experimental_controlled_racing_context_json(handle))
            .unwrap()
    };
    assert!(read()["context"].is_null());
    let execution = "019b0000-0000-7000-8000-000000000001";
    let shared = || {
        serde_json::from_str::<Value>(&read_experimental_controlled_racing_observation_json(
            handle,
            execution.into(),
        ))
        .unwrap()
    };
    assert!(shared()["observation"].is_null());
    assert!(
        read_experimental_controlled_racing_observation_json(handle, "not-an-execution".into())
            .contains("error")
    );
    let mut laps = std::collections::BTreeSet::new();
    let mut decisions = vec![];
    loop {
        let r: Value =
            serde_json::from_str(&pull_experimental_controlled_racing_replay_json(handle)).unwrap();
        assert!(r.get("error").is_none(), "{r}");
        let first = read();
        assert_eq!(read(), first);
        if first["context"].is_object() {
            let common = shared();
            assert_eq!(common, shared());
            assert_eq!(common["observation"]["payload"], first["context"]);
            assert!(
                first["context_digest"]
                    .as_str()
                    .unwrap()
                    .starts_with("sha256:")
            );
            laps.insert(first["context"]["measurement"]["lap"].as_u64().unwrap());
        }
        if r["kind"] == "decision" {
            let projected: Value = serde_json::from_str(
                &read_experimental_controlled_racing_consultation_json(handle, execution.into()),
            )
            .unwrap();
            assert_eq!(
                projected["observation"]["metadata"]["source_records"][0],
                r["observation_digest"]
            );
            assert_eq!(
                projected["observation"]["payload"],
                r["observation"]["context"]
            );
            decisions.push(r["observation"]["completed_laps"].as_u64().unwrap());
            assert_eq!(
                first["context"]["measurement"],
                r["observation"]["context"]["measurement"]
            );
            assert_eq!(
                serde_json::from_str::<Value>(&pull_experimental_controlled_racing_replay_json(
                    handle
                ))
                .unwrap(),
                r
            );
            assert_eq!(read(), first);
            let mut keep = proposal(&r, Action::KeepPlan, "context-keep");
            keep.decision_at_us = r["observation"]["window"]["opened_at_us"].as_u64();
            let receipt = submit(handle, &keep);
            assert!(receipt.get("error").is_none(), "{receipt}");
        } else if r["complete"] == true {
            break;
        }
    }
    assert_eq!(laps.into_iter().collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert_eq!(decisions, vec![3]);
    let done: Value =
        serde_json::from_str(&complete_experimental_controlled_racing_replay_json(handle)).unwrap();
    assert!(done.get("error").is_none());
    assert!(
        read_experimental_controlled_racing_context_json(handle).contains("unknown control handle")
    );
}

fn run_transport(
    compact: bool,
    pit: bool,
    fallback: bool,
    metadata: bool,
) -> (Vec<Value>, Vec<Value>, Value, usize, Value) {
    let h = start();
    let pull = if compact {
        pull_experimental_controlled_racing_replay_json
    } else {
        pull_experimental_controlled_racing_session_json
    };
    let complete = if compact {
        complete_experimental_controlled_racing_replay_json
    } else if metadata {
        complete_experimental_controlled_racing_metadata_json
    } else {
        complete_experimental_controlled_racing_session_json
    };
    let other_pull = if compact {
        pull_experimental_controlled_racing_session_json
    } else {
        pull_experimental_controlled_racing_replay_json
    };
    let other_complete = if compact {
        complete_experimental_controlled_racing_session_json
    } else {
        complete_experimental_controlled_racing_replay_json
    };
    assert!(complete(h).contains("not complete"));
    let mut observations = vec![];
    let mut receipts = vec![];
    let mut bytes = 0;
    loop {
        let raw = pull(h);
        bytes += raw.len();
        let r: Value = serde_json::from_str(&raw).unwrap();
        assert!(r.get("error").is_none(), "{r}");
        assert!(other_pull(h).contains("cannot mix"));
        if r["kind"] == "decision" {
            let again: Value = serde_json::from_str(&pull(h)).unwrap();
            assert_eq!(again, r);
            observations
                .push(json!({"observation":r["observation"],"digest":r["observation_digest"]}));
            let action = if pit && receipts.is_empty() {
                Action::PitNextLap {
                    tire_id: "hard".into(),
                }
            } else {
                Action::KeepPlan
            };
            let mut p = proposal(&r, action, &format!("parity-{}", receipts.len()));
            if fallback {
                p.source = ProposalSource::Fallback {
                    reason: crate::control_prototype::FallbackReason::Timeout,
                };
            }
            let mut invalid = p.clone();
            invalid.observation_digest = Digest::from_bytes(b"wrong observation");
            assert!(submit(h, &invalid)["error"].is_string());
            assert_eq!(serde_json::from_str::<Value>(&pull(h)).unwrap(), r);
            let applied = submit(h, &p);
            assert!(applied.get("error").is_none(), "{applied}");
            assert_eq!(submit(h, &p), applied);
            receipts.push(applied["receipt"].clone());
        } else {
            assert_eq!(r["kind"], "batch");
            if compact {
                assert!(r.get("batch").is_none());
                assert!(raw.len() < 512);
            }
            if r["complete"] == true {
                break;
            }
        }
    }
    assert!(pull(h).contains("already complete"));
    assert!(other_complete(h).contains("cannot mix"));
    let raw = complete(h);
    bytes += raw.len();
    let done: Value = serde_json::from_str(&raw).unwrap();
    assert!(done.get("error").is_none(), "{done}");
    if compact {
        for field in ["result", "journal", "canonical_result_digest"] {
            assert!(done.get(field).is_none());
        }
        assert!(raw.len() < 65536);
    }
    assert!(complete(h).contains("unknown"));
    (
        observations,
        receipts,
        done["native_evidence"].clone(),
        bytes,
        done,
    )
}

#[test]
fn replay_transport_preserves_decisions_evidence_and_rejects_mixed_lifecycles() {
    for (pit, fallback) in [(false, false), (true, false), (false, true)] {
        let full = run_transport(false, pit, fallback, false);
        let compact = run_transport(true, pit, fallback, false);
        assert_eq!(compact.0, full.0, "observation or digest changed");
        assert_eq!(compact.1, full.1, "applied receipt changed");
        assert_eq!(
            compact.2, full.2,
            "canonical output or telemetry summary changed"
        );
        assert!(
            compact.3 * 10 < full.3,
            "presentation payload leaked into replay"
        );
    }
}

#[test]
fn bounded_terminal_preserves_every_canonical_frame_result_and_digest() {
    for (pit, fallback) in [(false, false), (true, false), (false, true)] {
        let full = run_transport(false, pit, fallback, false);
        let h = start();
        let mut receipts = Vec::new();
        assert!(read_experimental_controlled_racing_terminal_chunk_json(h, 0).contains("require"));
        let manifest = loop {
            let raw = pull_experimental_controlled_racing_chunked_session_json(h);
            let r: Value = serde_json::from_str(&raw).unwrap();
            assert!(r.get("error").is_none(), "{r}");
            assert!(pull_experimental_controlled_racing_session_json(h).contains("cannot mix"));
            if r["schema_version"] == "pitgun.racing-control-terminal-manifest/v1" {
                break r;
            }
            if r["kind"] == "decision" {
                let action = if pit && receipts.is_empty() {
                    Action::PitNextLap {
                        tire_id: "hard".into(),
                    }
                } else {
                    Action::KeepPlan
                };
                let mut p = proposal(&r, action, &format!("parity-{}", receipts.len()));
                if fallback {
                    p.source = ProposalSource::Fallback {
                        reason: crate::control_prototype::FallbackReason::Timeout,
                    };
                }
                let mut invalid = p.clone();
                invalid.observation_digest = Digest::from_bytes(b"wrong observation");
                assert!(submit(h, &invalid)["error"].is_string());
                let applied = submit(h, &p);
                assert_eq!(submit(h, &p), applied);
                receipts.push(applied["receipt"].clone());
            }
        };
        assert_eq!(receipts, full.1);
        assert!(complete_experimental_controlled_racing_metadata_json(h).contains("not drained"));
        assert!(
            complete_experimental_controlled_racing_session_json(h).contains("requires metadata")
        );
        let mut frames: Vec<Vec<Value>> = manifest["frame_counts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|_| Vec::new())
            .collect();
        let count = manifest["part_count"].as_u64().unwrap() as u32;
        assert!(count > 1);
        assert!(
            read_experimental_controlled_racing_terminal_chunk_json(h, 1)
                .contains("cursor mismatch")
        );
        for part in 0..count {
            let raw = read_experimental_controlled_racing_terminal_chunk_json(h, part);
            assert!(raw.len() <= terminal_transport::MAX_JSON_BYTES);
            assert_eq!(
                read_experimental_controlled_racing_terminal_chunk_json(h, part),
                raw,
                "same-cursor retry"
            );
            let r: Value = serde_json::from_str(&raw).unwrap();
            assert!(r.get("error").is_none(), "{r}");
            assert_eq!(r["part"], part);
            let batch = r["batch_index"].as_u64().unwrap() as usize;
            assert_eq!(r["frame_offset"], frames[batch].len());
            let chunk = r["frames"].as_array().unwrap();
            assert!(chunk.len() <= 64 && !chunk.is_empty());
            frames[batch].extend(chunk.iter().cloned());
        }
        assert!(
            read_experimental_controlled_racing_terminal_chunk_json(h, count)
                .contains("out of range")
        );
        let mut result = manifest["batch"]["records"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["event"]["payload"]
            .clone();
        result["player_batches"] = json!(
            frames
                .into_iter()
                .map(|frames| json!({"frames":frames}))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            result, full.4["result"],
            "all original terminal values and order"
        );
        let done: Value =
            serde_json::from_str(&complete_experimental_controlled_racing_metadata_json(h))
                .unwrap();
        for field in ["canonical_result_digest", "native_evidence", "journal"] {
            assert_eq!(done[field], full.4[field], "{field}");
        }
        assert!(read_experimental_controlled_racing_terminal_chunk_json(h, 0).contains("unknown"));
    }
}

#[test]
fn presentation_formatter_preserves_value_tree_f32_semantics() {
    let values = [
        0.3423208_f32,
        -0.0,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::NAN,
        f32::INFINITY,
    ];
    let actual: Value = serde_json::from_str(&serialize_presentation(&values).unwrap()).unwrap();
    let previous = serde_json::to_value(values).unwrap();
    let expected: Value = serde_json::from_str(&previous.to_string()).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn borrowed_presentation_preserves_all_wire_values_including_terminal_telemetry() {
    fn first_difference(a: &Value, b: &Value, path: String) -> Option<String> {
        if a == b {
            return None;
        }
        match (a, b) {
            (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
                if a.keys().ne(b.keys()) {
                    return Some(format!("{path}: object keys differ"));
                }
                a.iter()
                    .find_map(|(k, v)| first_difference(v, &b[k], format!("{path}.{k}")))
            }
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
                .iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (a, b))| first_difference(a, b, format!("{path}[{i}]"))),
            _ => Some(format!("{path}: {a} != {b}")),
        }
    }
    let h = start();
    let mut batches = 0;
    loop {
        let step = SESSIONS.with(|sessions| {
            sessions
                .borrow_mut()
                .get_mut(&h)
                .unwrap()
                .engine
                .advance()
                .unwrap()
        });
        match step {
            ControlStep::AwaitingDecision(observation) => {
                let boundary = json!({"observation_digest":observation.digest().unwrap(),"observation":observation});
                assert!(
                    submit(
                        h,
                        &proposal(&boundary, Action::KeepPlan, &format!("wire-{batches}"))
                    )["error"]
                        .is_null()
                );
            }
            ControlStep::Batch(batch) => {
                batches += 1;
                let complete = batch.records().iter().any(|r| r.event().is_complete());
                for prefix in [None, Some(true)] {
                    let direct = serialize_presentation(&PresentationBatchResponse {
                        energy_gate_v5: None,
                        schema_version: "pitgun.racing-control-pull/v1",
                        handle: h,
                        kind: "batch",
                        complete,
                        batch: &batch,
                        control_prefix: prefix,
                    })
                    .unwrap();
                    let mut previous = json!({"schema_version":"pitgun.racing-control-pull/v1","handle":h,"kind":"batch","complete":complete,"batch":batch});
                    if let Some(value) = prefix {
                        previous["control_prefix"] = json!(value);
                    }
                    let actual: Value = serde_json::from_str(&direct).unwrap();
                    let expected: Value = serde_json::from_str(&previous.to_string()).unwrap();
                    if let Some(difference) = first_difference(&actual, &expected, String::new()) {
                        panic!("wire difference: {difference}");
                    }
                }
                if complete {
                    break;
                }
            }
        }
    }
    assert!(batches > 1);
    release_experimental_controlled_racing_session_json(h);
}

#[test]
fn presentation_metadata_preserves_recovery_digest_journal_and_evidence() {
    for (pit, fallback) in [(false, false), (true, false), (false, true)] {
        let full = run_transport(false, pit, fallback, false);
        let metadata = run_transport(false, pit, fallback, true);
        assert_eq!(metadata.0, full.0, "observation/digest changed");
        assert_eq!(metadata.1, full.1, "applied receipt changed");
        assert_eq!(metadata.2, full.2, "native evidence changed");
        let mut original = full.4;
        let mut compact = metadata.4;
        assert_eq!(
            compact["schema_version"],
            "pitgun.racing-control-metadata/v1"
        );
        assert!(compact.get("result").is_none());
        assert!(original.get("result").is_some());
        for field in ["schema_version", "handle", "result"] {
            original.as_object_mut().unwrap().remove(field);
            compact.as_object_mut().unwrap().remove(field);
        }
        assert_eq!(compact, original, "completion metadata changed");
        assert!(metadata.3 < full.3, "duplicate result still transmitted");
    }
    let h = start();
    assert!(complete_experimental_controlled_racing_metadata_json(h).contains("not complete"));
    assert!(pull(h).get("error").is_none());
    assert!(!release_experimental_controlled_racing_session_json(h).contains("error"));
    assert!(complete_experimental_controlled_racing_metadata_json(h).contains("unknown"));
    let h = start();
    pull_experimental_controlled_racing_replay_json(h);
    assert!(complete_experimental_controlled_racing_metadata_json(h).contains("cannot mix"));
    release_experimental_controlled_racing_session_json(h);
}

#[test]
fn transport_accepts_full_resolution_request_budget_and_refuses_overflow() {
    let (request, catalog, timeline, config) = fixture();
    let padded = format!(
        "{request}{}",
        " ".repeat(MAX_CONTROL_REQUEST_BYTES - request.len())
    );
    let accepted: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        padded.clone(),
        catalog.clone(),
        timeline.clone(),
        config.clone(),
    ))
    .unwrap();
    let handle = accepted["handle"]
        .as_u64()
        .expect("1 MiB request should be admitted") as u32;
    assert!(!release_experimental_controlled_racing_session_json(handle).contains("error"));
    let rejected: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        padded + " ",
        catalog,
        timeline,
        config,
    ))
    .unwrap();
    assert!(
        rejected["error"]
            .as_str()
            .unwrap()
            .contains("1048576 bytes")
    );
}

fn pull(h: u32) -> Value {
    serde_json::from_str(&pull_experimental_controlled_racing_session_json(h)).unwrap()
}
fn submit(h: u32, p: &Proposal) -> Value {
    serde_json::from_str(&propose_experimental_controlled_racing_session_json(
        h,
        serde_json::to_string(p).unwrap(),
    ))
    .unwrap()
}
fn observe(h: u32) -> Value {
    loop {
        let r = pull(h);
        assert!(r.get("error").is_none(), "{r}");
        if r["kind"] == "decision" {
            return r;
        }
    }
}
fn proposal(r: &Value, action: Action, key: &str) -> Proposal {
    // Preserve the digest emitted by the runtime; consumers never reconstruct
    // floating-point observation hashes through JSON in another language.
    let o: PlayerObservation = serde_json::from_value(r["observation"].clone()).unwrap();
    Proposal {
        version: o.version,
        run_digest: o.run_digest,
        decision_sequence: o.decision_sequence,
        completed_laps: o.completed_laps,
        observation_digest: serde_json::from_value(r["observation_digest"].clone()).unwrap(),
        idempotency_key: key.into(),
        source: ProposalSource::ReferenceController,
        action,
        decision_at_us: None,
    }
}

#[test]
fn transport_freezes_rejects_retries_and_consumes_terminal_handle() {
    let h = start();
    let r = observe(h);
    for _ in 0..4 {
        assert_eq!(pull(h), r);
    }
    let p = proposal(
        &r,
        Action::PitNextLap {
            tire_id: "hard".into(),
        },
        "pit",
    );
    let mut bad = p.clone();
    bad.completed_laps = 0;
    assert!(submit(h, &bad)["error"].is_string());
    assert_eq!(pull(h), r);
    let receipt = submit(h, &p);
    assert_eq!(receipt["receipt"]["pit_after_lap"], 2);
    assert_eq!(submit(h, &p), receipt);
    let mut conflict = p.clone();
    conflict.action = Action::KeepPlan;
    assert!(submit(h, &conflict)["error"].is_string());
    loop {
        let r = pull(h);
        assert!(r.get("error").is_none(), "{r}");
        if r["kind"] == "decision" {
            let seq = r["observation"]["decision_sequence"].as_u64().unwrap();
            assert!(
                submit(h, &proposal(&r, Action::KeepPlan, &format!("keep-{seq}")))
                    .get("error")
                    .is_none()
            );
        } else if r["complete"] == true {
            break;
        }
    }
    assert!(pull(h)["error"].is_string());
    assert_eq!(submit(h, &p), receipt);
    let done: Value =
        serde_json::from_str(&complete_experimental_controlled_racing_session_json(h)).unwrap();
    assert_eq!(done["result"]["player_pit_laps"], json!([2]));
    let compact: crate::evidence::RacingOutputV1 =
        serde_json::from_value(done["native_evidence"]["output"].clone()).unwrap();
    assert_eq!(compact.player_pit_laps, vec![2]);
    let summary: pitgun_contract::TelemetrySummaryV1 =
        serde_json::from_value(done["native_evidence"]["telemetry_summary"].clone()).unwrap();
    assert!(summary.frame_count() > 0);
    assert!(serde_json::to_vec(&done["native_evidence"]).unwrap().len() < 65536);
    assert!(
        done["native_evidence"]["output"]
            .get("player_batches")
            .is_none()
    );
    assert_eq!(
        done["journal"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "applied")
            .count(),
        3
    );
    assert!(
        done["canonical_result_digest"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    assert!(pull(h)["error"].is_string());
}

#[test]
fn transport_limits_bad_inputs_sessions_and_submission_journal() {
    let (a, b, c, mut d) = fixture();
    let mut cfg: Value = serde_json::from_str(&d).unwrap();
    cfg["decision_laps"] = json!((1..=65).collect::<Vec<_>>());
    d = cfg.to_string();
    let bad: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        a, b, c, d,
    ))
    .unwrap();
    assert!(bad["error"].as_str().unwrap().contains("limits"));
    let handles: Vec<_> = (0..MAX_SESSIONS).map(|_| start()).collect();
    let (a, b, c, d) = fixture();
    assert!(
        start_experimental_controlled_racing_session_json(a, b, c, d).contains("session limit")
    );
    let h = handles[0];
    let r = observe(h);
    for _ in 0..MAX_SUBMISSIONS {
        assert!(
            propose_experimental_controlled_racing_session_json(h, "{".into()).contains("error")
        );
    }
    assert!(
        submit(h, &proposal(&r, Action::KeepPlan, "budget"))["error"]
            .as_str()
            .unwrap()
            .contains("budget")
    );
    assert_eq!(pull(h), r);
    for h in handles {
        assert!(!release_experimental_controlled_racing_session_json(h).contains("error"));
    }
}

#[test]
fn incomplete_completion_and_release_do_not_produce_a_result() {
    let h = start();
    assert!(complete_experimental_controlled_racing_session_json(h).contains("not complete"));
    assert!(
        propose_experimental_controlled_racing_session_json(h, "x".repeat(4097))
            .contains("exceeds")
    );
    assert!(pull(h).get("error").is_none());
    assert!(!release_experimental_controlled_racing_session_json(h).contains("error"));
    assert!(release_experimental_controlled_racing_session_json(h).contains("unknown"));
}

#[test]
fn live_window_transport_marks_one_unaffected_prefix_and_accepts_only_the_bound_clock() {
    let (a, b, c, d) = fixture();
    let mut config: Value = serde_json::from_str(&d).unwrap();
    config["service_windows"] =
        json!({"schema_version":"pitgun.racing-service-window/v1","closing_margin_us":5_000_000});
    config["decision_laps"] = json!([1]);
    let start: Value = serde_json::from_str(&start_experimental_controlled_racing_session_json(
        a,
        b,
        c,
        config.to_string(),
    ))
    .unwrap();
    let h = start["handle"].as_u64().unwrap() as u32;
    let mut prefix_count = 0;
    let boundary = loop {
        let r = pull(h);
        assert!(r.get("error").is_none(), "{r}");
        if r["control_prefix"] == true {
            prefix_count += 1;
            assert_eq!(r["kind"], "batch");
        }
        if r["kind"] == "decision" {
            break r;
        }
    };
    assert_eq!(prefix_count, 1);
    assert_eq!(pull(h), boundary);
    let window = &boundary["observation"]["window"];
    let mut late = proposal(&boundary, Action::KeepPlan, "late-clock");
    late.decision_at_us = window["deadline_at_us"].as_u64();
    assert!(submit(h, &late).get("error").is_some());
    let mut keep = proposal(&boundary, Action::KeepPlan, "expiry");
    keep.source = ProposalSource::Fallback {
        reason: crate::control_prototype::FallbackReason::Timeout,
    };
    keep.decision_at_us = window["deadline_at_us"].as_u64();
    assert!(submit(h, &keep).get("error").is_none());
    loop {
        let r = pull(h);
        assert!(r.get("error").is_none(), "{r}");
        if r["complete"] == true {
            break;
        }
    }
    let result: Value =
        serde_json::from_str(&complete_experimental_controlled_racing_session_json(h)).unwrap();
    assert_eq!(result["result"]["player_pit_laps"], json!([3]));
}

#[test]
fn only_unsigned_complete_lap_schedules_can_exceed_64_windows() {
    for laps in [67, 70, 78, 128] {
        let mut windows: Vec<_> = (1..laps - 1).collect();
        assert!(within_window_budget(laps, &windows, false));
        assert!(windows.len() * 2 <= MAX_SUBMISSIONS);
        assert!(!within_window_budget(laps, &windows, true));
        windows[0] = 2;
        assert!(!within_window_budget(laps, &windows, false));
    }
    assert!(!within_window_budget(
        70,
        &(1..66).collect::<Vec<_>>(),
        false
    ));
    assert!(!within_window_budget(
        129,
        &(1..128).collect::<Vec<_>>(),
        false
    ));
    assert!(within_window_budget(66, &(1..65).collect::<Vec<_>>(), true));
}
