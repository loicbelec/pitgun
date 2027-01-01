use super::*;
use pitgun_contract::{ObservationCursorV1, canonical_json_digest};
use pitgun_racing_simulator::control_prototype::racing_context_schema_identity;

// Independent batch oracle with exact integer sums and a single division.
fn oracle(rows: &[Lap]) -> (u64, Option<f64>) {
    let times: Vec<_> = rows
        .windows(2)
        .filter(|pair| !pair[0].serviced && !pair[1].serviced)
        .filter_map(|pair| pair[1].time_ms)
        .collect();
    (
        times.len() as u64,
        (!times.is_empty()).then(|| times.iter().sum::<u64>() as f64 / times.len() as f64),
    )
}

fn matches(rows: &[Lap], snapshot: pace::Summary) {
    let (included, mean) = oracle(rows);
    assert_eq!(snapshot.included, included);
    assert_eq!(snapshot.first, rows[0].number);
    assert_eq!(snapshot.through, rows.last().unwrap().number);
    match (mean, snapshot.mean_ms) {
        (Some(a), Some(b)) => assert!((a - b).abs() < 1e-8),
        (a, b) => assert_eq!(a, b),
    }
}

#[test]
fn each_prefix_and_stint_matches_batch_including_missing_times() {
    let mut rows = scenario(256);
    rows[1].time_ms = None;
    rows[16].serviced = true;
    rows[17].serviced = true;
    let mut pace = Pace::default();
    let mut start = 0;
    for (i, &row) in rows.iter().enumerate() {
        let closed = pace.push(row, row.end_us).unwrap();
        matches(&rows[..=i], pace.race().unwrap());
        if row.serviced {
            matches(&rows[start..=i], closed.unwrap());
            assert!(pace.open_stint().is_none());
            start = i + 1;
        } else {
            assert!(closed.is_none());
            matches(&rows[start..=i], pace.open_stint().unwrap());
        }
    }
    assert_eq!(pace, reduce(&rows, true));
}

#[test]
fn gaps_duplicates_and_future_data_leave_no_partial_state() {
    let rows = scenario(4);
    let mut pace = Pace::default();
    assert_eq!(pace.race(), None);
    pace.push(rows[0], rows[0].end_us).unwrap();
    let before = pace;
    for row in [
        rows[0],
        rows[2],
        Lap {
            end_us: rows[0].end_us,
            ..rows[1]
        },
    ] {
        assert!(pace.push(row, u64::MAX).is_err());
    }
    assert!(pace.push(rows[1], rows[1].end_us - 1).is_err());
    assert_eq!(before, pace);
    assert_eq!(before.race().unwrap().mean_ms, None);
    pace.push(rows[1], rows[1].end_us).unwrap();
    assert_eq!(pace.race().unwrap().included, 1);
}

#[test]
fn restart_from_committed_prefix_is_independent_of_batch_boundaries() {
    let rows = scenario(78);
    let expected = reduce(&rows, false);
    for split in [1, 16, 17, 18, 52, 78] {
        // Rebuild from the journal. No claim of a durable accumulator format.
        let mut resumed = reduce(&rows[..split], false);
        for batch in rows[split..].chunks(7) {
            for row in batch {
                resumed.push(*row, batch.last().unwrap().end_us).unwrap();
            }
        }
        assert_eq!(resumed, expected);
    }
}

#[test]
fn overlapping_racing_contexts_count_only_the_new_measurement() {
    let mut pace = Pace::default();
    let mut cursor = ObservationCursorV1::default();
    for obs in racing_observations() {
        let m = obs.metadata();
        assert_eq!(
            m.clock,
            pitgun_contract::LogicalClockV1::new(0, 1, 1).unwrap()
        );
        assert_eq!(
            m.coverage.start_tick,
            obs.payload().recent_laps[0].end_at_us
        );
        assert_eq!(m.coverage.end_tick, obs.payload().measurement.end_at_us);
        assert_eq!(m.payload_schema, racing_context_schema_identity());
        assert_eq!(m.observed_through_tick, obs.payload().observed_at_us);
        cursor.accept(&obs).unwrap();
        assert!(cursor.accept(&obs).is_err());
        let row = Lap::from(&obs.payload().measurement);
        let closed = pace.push(row, m.observed_through_tick).unwrap();
        if row.number == 3 {
            let stint = closed.unwrap();
            assert_eq!((stint.first, stint.through, stint.included), (1, 3, 1));
        }
        let read = Read {
            observation: &obs,
            observation_digest: obs.digest().unwrap(),
        };
        let original: Value = serde_json::from_str(&tree(&read)).unwrap();
        let typed: Value = serde_json::from_slice(&serde_json::to_vec(&read).unwrap()).unwrap();
        assert_eq!(original, typed);
        let decoded: Observation = serde_json::from_value(typed["observation"].clone()).unwrap();
        assert_eq!(decoded, obs);
    }
    assert_eq!(pace.race().unwrap().through, 4);
    assert_eq!(pace.race().unwrap().mean_ms, Some(139426.));
    assert_eq!(pace.open_stint().unwrap().mean_ms, None);
}

#[test]
fn ieee14_python_journal_and_schema_match_the_rust_envelope() {
    let log: Value = serde_json::from_str(include_str!(
        "../../../experiments/grid_connect/record.json"
    ))
    .unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../experiments/grid_connect/measurement.json"
    ))
    .unwrap();
    let obs: SimulationObservationV1<Value> =
        serde_json::from_value(log["observation"].clone()).unwrap();
    let m = obs.metadata();
    assert_eq!(
        m.clock,
        pitgun_contract::LogicalClockV1::new(0, 300_000_000, 1).unwrap()
    );
    assert_eq!(m.run_digest, canonical_json_digest(&log["case"]).unwrap());
    assert_eq!(
        m.payload_schema.digest,
        canonical_json_digest(&schema).unwrap()
    );
    assert_eq!(obs.digest().unwrap().to_string(), log["request_digest"]);
    assert_eq!(m.coverage.start_tick, m.coverage.end_tick);
    assert_eq!(m.observed_through_tick + 1, log["applied"]["tick"]);
    assert_eq!(obs.payload()["line_kw"], log["baseline_kw"]);
}

#[test]
fn a_sparse_view_can_advance_but_cannot_stand_in_for_lap_history() {
    let observations = racing_observations();
    let mut cursor = ObservationCursorV1::default();
    let mut pace = Pace::default();
    for (index, expected_ok) in [(0, true), (2, false)] {
        let obs = &observations[index];
        cursor.accept(obs).unwrap();
        let lap = Lap::from(&obs.payload().measurement);
        assert_eq!(
            pace.push(lap, obs.metadata().observed_through_tick).is_ok(),
            expected_ok
        );
    }
    let before = pace;
    for _ in 0..2 {
        assert_eq!(pace.race().unwrap().through, 1);
        assert_eq!(pace.open_stint().unwrap().included, 0);
    }
    assert_eq!(pace, before);
    // The host must supply the missing committed fact before retrying.
    for obs in &observations[1..=2] {
        pace.push(
            Lap::from(&obs.payload().measurement),
            obs.metadata().observed_through_tick,
        )
        .unwrap();
    }
    assert_eq!(pace.race().unwrap().mean_ms, Some(139426.));
}
