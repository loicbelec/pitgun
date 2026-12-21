//! Observable behaviour of the original event processor and the V1 metric reader.
use pitgun_contract::{Sample, SampleValue, SignalQuality, TelemetryFrame};
use pitgun_core::{
    Event, EventBatch, Processor, SegmentAggregateProcessor, SegmentMetric, SegmentTarget,
    TelemetryAggregateConfig, TelemetryAggregateError, TelemetryAggregateKind,
    aggregate_telemetry_parameter,
};
use serde_json::{Value, json};

fn event(channel: &str, ts_ns: u64, value: f64) -> Event {
    Event {
        channel: channel.into(),
        ts_ns,
        value,
    }
}

fn target(name: &str) -> SegmentTarget {
    SegmentTarget {
        channel: name.into(),
        metrics: vec![
            SegmentMetric::Count,
            SegmentMetric::Min,
            SegmentMetric::Max,
            SegmentMetric::Sum,
            SegmentMetric::Mean,
            SegmentMetric::Stddev,
        ],
    }
}

fn process(processor: &mut SegmentAggregateProcessor, events: &[Event], eof: bool) -> Vec<Value> {
    let mut batch = EventBatch {
        events: events.to_vec(),
        end_of_stream: eof,
        ..Default::default()
    };
    processor.process(&mut batch);
    batch
        .aggregates
        .iter()
        .map(|a| serde_json::to_value(a).unwrap())
        .collect()
}

#[test]
fn every_batch_partition_preserves_boundaries_empty_windows_and_population_statistics() {
    let events = [
        event("x", 0, 900.), // no key yet
        event("key", 4, 1.),
        event("x", 4, 2.),
        event("key", 2, 1.),       // same key, earlier timestamp
        event("key", 6, f64::NAN), // invalid key leaves the current segment open
        event("x", 5, 4.),
        event("other", 8, 0.),
        event("key", 10, 2.),
        event("x", 11, f64::INFINITY),
        event("key", 11, 1.), // non-adjacent repetition starts a new segment
    ];
    let empty =
        json!({"channel":"x","count":0,"min":null,"max":null,"sum":0.0,"mean":null,"stddev":null});
    let expected = json!([
        {"segment_key_channel":"key","segment_value":1.0,"start_ts_ns":2,"end_ts_ns":8,
         "targets":[{"channel":"x","count":2,"min":2.0,"max":4.0,"sum":6.0,"mean":3.0,"stddev":1.0}]},
        {"segment_key_channel":"key","segment_value":2.0,"start_ts_ns":10,"end_ts_ns":11,"targets":[empty]},
        {"segment_key_channel":"key","segment_value":1.0,"start_ts_ns":11,"end_ts_ns":11,"targets":[empty]},
    ]);
    for mask in 0..1 << (events.len() - 1) {
        let mut p = SegmentAggregateProcessor::new("key".into(), vec![target("x")], true, true);
        let mut seen = Vec::new();
        let mut start = 0;
        for end in 1..events.len() {
            if mask & (1 << (end - 1)) != 0 {
                seen.extend(process(&mut p, &events[start..end], false));
                assert!(process(&mut p, &[], false).is_empty());
                start = end;
            }
        }
        seen.extend(process(&mut p, &events[start..], false));
        seen.extend(process(&mut p, &[], true));
        assert_eq!(Value::Array(seen), expected, "split mask {mask}");
        assert!(process(&mut p, &[], true).is_empty());
    }
}

#[test]
fn flags_and_target_order_survive_repeated_channels_and_key_changes() {
    let mut last_x = target("x");
    last_x.metrics = vec![SegmentMetric::Sum, SegmentMetric::Sum];
    let targets = vec![target("x"), target("y"), last_x];
    for change in [false, true] {
        for eof in [false, true] {
            let mut p = SegmentAggregateProcessor::new("key".into(), targets.clone(), change, eof);
            let out = process(
                &mut p,
                &[
                    event("key", 0, 1.),
                    event("x", 1, 7.),
                    event("y", 1, 5.),
                    event("key", 2, 2.),
                    event("x", 2, -3.),
                ],
                true,
            );
            assert_eq!(out.len(), usize::from(change) + usize::from(eof));
            for record in out {
                let slots = &record["targets"];
                assert_eq!(slots[0], slots[2]);
                assert_eq!(slots[0]["count"], Value::Null); // last selection wins
                assert_eq!(slots[1]["channel"], "y");
                let first = record["segment_value"] == 1.0;
                assert_eq!(slots[0]["sum"], if first { 7. } else { -3. });
                assert_eq!(slots[1]["count"], if first { 1 } else { 0 });
            }
        }
    }
}

#[test]
fn typed_v1_preserves_conversion_quality_and_empty_input_rules() {
    use SignalQuality::*;
    let frame = TelemetryFrame::builder()
        .session_id(1)
        .source_id("test")
        .timestamp_us(0)
        .received_at_us(0)
        .samples([
            Sample::new(8, SampleValue::F64(99.), Good),
            Sample::new(7, SampleValue::F64(99.), NoSignal),
            Sample::new(7, SampleValue::F64(99.), Unknown),
            Sample::new(7, SampleValue::F64(99.), Bad),
            Sample::new(7, SampleValue::F64(f64::NEG_INFINITY), Good),
            Sample::new(7, SampleValue::String("NaN".into()), Good),
            Sample::new(7, SampleValue::Bytes(vec![99]), Good),
            Sample::new(7, SampleValue::Bool(true), Good),
            Sample::new(7, SampleValue::I32(-10), Good),
            Sample::new(7, SampleValue::String("2.5".into()), Degraded),
        ])
        .build();
    let config = TelemetryAggregateConfig {
        parameter_id: 7,
        kind: TelemetryAggregateKind::Maximum,
    };
    let result = aggregate_telemetry_parameter([&frame], config).unwrap();
    assert_eq!((result.sample_count, result.value), (3, 2.5));
    assert_eq!(
        aggregate_telemetry_parameter([], config),
        Err(TelemetryAggregateError::NoUsableSamples(7))
    );
}
