//! Same finite values in both representations. Generate once, outside the timed loop.
use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use pitgun_contract::{Sample, SampleValue, SignalQuality, TelemetryFrame};
use pitgun_core::{
    Event, EventBatch, Processor, SegmentAggregateProcessor, SegmentMetric, SegmentTarget,
    TelemetryAggregateConfig, TelemetryAggregateKind, aggregate_telemetry_parameter,
};
use pitgun_core::{OnlineStats, usable_parameter_values};

const WINDOWS: usize = 53;
const WIDTH: usize = 704;
const CHANNELS: u16 = 8;

fn fixture() -> (EventBatch, Vec<TelemetryFrame>) {
    let mut events = Vec::new();
    let mut frames = Vec::new();
    for i in 0..WINDOWS * WIDTH {
        let mut frame = TelemetryFrame::builder()
            .session_id(1)
            .sequence(i as u64)
            .source_id("fixture")
            .timestamp_us(i as i64)
            .received_at_us(i as i64);
        if i % WIDTH == 0 {
            events.push(Event {
                channel: "window".into(),
                ts_ns: i as u64 * 1000,
                value: (i / WIDTH) as f64,
            });
        }
        for id in 0..CHANNELS {
            let value = ((i * 17 + id as usize) % 997) as f64 / 10.0;
            frame = frame.sample(Sample::new(
                id,
                SampleValue::F64(value),
                SignalQuality::Good,
            ));
            events.push(Event {
                channel: format!("signal_{id}"),
                ts_ns: i as u64 * 1000,
                value,
            });
        }
        frames.push(frame.build());
    }
    (
        EventBatch {
            events,
            aggregates: Vec::new(),
            end_of_stream: true,
        },
        frames,
    )
}

fn statistics(c: &mut Criterion) {
    let (mut batch, frames) = fixture();
    let config = TelemetryAggregateConfig {
        parameter_id: 0,
        kind: TelemetryAggregateKind::Maximum,
    };
    for count in [1, CHANNELS] {
        let targets = (0..count)
            .map(|id| SegmentTarget {
                channel: format!("signal_{id}"),
                metrics: vec![
                    SegmentMetric::Count,
                    SegmentMetric::Min,
                    SegmentMetric::Max,
                    SegmentMetric::Mean,
                    SegmentMetric::Sum,
                    SegmentMetric::Stddev,
                ],
            })
            .collect();
        let mut processor = SegmentAggregateProcessor::new("window".into(), targets, true, true);
        batch.aggregates.clear();
        processor.process(&mut batch);
        assert_eq!(batch.aggregates.len(), WINDOWS);
        for (window, record) in frames.chunks_exact(WIDTH).zip(&batch.aggregates) {
            let reference = aggregate_telemetry_parameter(window, config).unwrap();
            assert_eq!(record.targets[0].max, Some(reference.value));
            assert_eq!(record.targets[0].count, Some(reference.sample_count));
            let mut summary = OnlineStats::default();
            summary.extend(usable_parameter_values(window, config.parameter_id));
            assert_eq!(record.targets[0].mean, summary.mean());
            assert_eq!(record.targets[0].stddev, summary.population_stddev());
            assert_eq!(record.targets[0].min, summary.min());
            assert_eq!(record.targets[0].sum, Some(summary.sum()));
            assert_eq!(summary.max(), Some(reference.value));
            assert_eq!(summary.count(), reference.sample_count);
        }
        c.bench_function(&format!("events-{count}-targets"), |b| {
            b.iter(|| {
                batch.aggregates.clear();
                processor.process(black_box(&mut batch));
                black_box(&batch.aggregates);
            })
        });
    }
    c.bench_function("typed-v1-maximum", |b| {
        b.iter(|| {
            for window in black_box(&frames).chunks_exact(WIDTH) {
                black_box(aggregate_telemetry_parameter(window, config).unwrap());
            }
        })
    });
    c.bench_function("typed-online-six", |b| {
        b.iter(|| {
            for window in black_box(&frames).chunks_exact(WIDTH) {
                let mut stats = OnlineStats::default();
                stats.extend(usable_parameter_values(window, config.parameter_id));
                black_box((stats, stats.population_stddev()));
            }
        })
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(30).warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3)).without_plots();
    targets = statistics
}
criterion_main!(benches);
