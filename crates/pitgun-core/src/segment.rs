use std::collections::HashMap;

use crate::{EventBatch, OnlineStats, Processor, SegmentAggregateRecord, SegmentTargetMetrics};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SegmentMetric {
    Count,
    Min,
    Max,
    Mean,
    Sum,
    Stddev,
}

impl SegmentMetric {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "count" => Some(Self::Count),
            "min" => Some(Self::Min),
            "max" => Some(Self::Max),
            "mean" => Some(Self::Mean),
            "sum" => Some(Self::Sum),
            "stddev" => Some(Self::Stddev),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SegmentTarget {
    pub channel: String,
    pub metrics: Vec<SegmentMetric>,
}

struct Segment {
    key: f64,
    start: u64,
    end: u64,
}

impl Segment {
    fn touch(&mut self, ts: u64) {
        self.start = self.start.min(ts);
        self.end = self.end.max(ts);
    }
}

struct Channel {
    metrics: Vec<SegmentMetric>,
    stats: OnlineStats,
    warned_invalid: bool,
}

impl Channel {
    fn report(&self, name: &str) -> SegmentTargetMetrics {
        let mut out = SegmentTargetMetrics {
            channel: name.into(),
            ..Default::default()
        };
        for metric in &self.metrics {
            match metric {
                SegmentMetric::Count => out.count = Some(self.stats.count()),
                SegmentMetric::Min => out.min = self.stats.min(),
                SegmentMetric::Max => out.max = self.stats.max(),
                SegmentMetric::Sum => out.sum = Some(self.stats.sum()),
                SegmentMetric::Mean => out.mean = self.stats.mean(),
                SegmentMetric::Stddev => out.stddev = self.stats.population_stddev(),
            }
        }
        out
    }
}

/// Group consecutive events by a finite key, across any number of batches.
///
/// The most recent key applies until the next change. Non-key events contribute
/// to the timestamp range even when their channel or value is excluded.
/// Output follows configuration order. Repeated targets retain their slots
/// and use the last metric selection for that channel.
pub struct SegmentAggregateProcessor {
    segment_key: String,
    order: Vec<String>,
    channels: HashMap<String, Channel>,
    emit_on_change: bool,
    emit_last_segment_on_eof: bool,
    current: Option<Segment>,
    warned_missing_key: bool,
    warned_invalid_key: bool,
}

impl SegmentAggregateProcessor {
    pub fn new(
        segment_key: String,
        targets: Vec<SegmentTarget>,
        emit_on_change: bool,
        emit_last_segment_on_eof: bool,
    ) -> Self {
        let mut channels = HashMap::with_capacity(targets.len());
        let mut order = Vec::with_capacity(targets.len());
        for target in targets {
            order.push(target.channel.clone());
            channels.insert(
                target.channel,
                Channel {
                    metrics: target.metrics,
                    stats: OnlineStats::default(),
                    warned_invalid: false,
                },
            );
        }
        Self {
            segment_key,
            order,
            channels,
            emit_on_change,
            emit_last_segment_on_eof,
            current: None,
            warned_missing_key: false,
            warned_invalid_key: false,
        }
    }

    fn finish_segment(&mut self, output: &mut Vec<SegmentAggregateRecord>, emit: bool) {
        let Some(segment) = self.current.take() else {
            return;
        };
        if emit {
            output.push(SegmentAggregateRecord {
                segment_key_channel: self.segment_key.clone(),
                segment_value: segment.key,
                start_ts_ns: Some(segment.start),
                end_ts_ns: Some(segment.end),
                targets: self
                    .order
                    .iter()
                    .map(|name| self.channels[name].report(name))
                    .collect(),
            });
        }
        for channel in self.channels.values_mut() {
            channel.stats = OnlineStats::default();
        }
    }

    fn handle_key(&mut self, key: f64, ts: u64, output: &mut Vec<SegmentAggregateRecord>) {
        if !key.is_finite() {
            if !self.warned_invalid_key {
                eprintln!(
                    "pitgun-core: segment_aggregate skipping non-numeric segment key '{key:.3}'"
                );
                self.warned_invalid_key = true;
            }
            return;
        }
        if let Some(segment) = &mut self.current {
            if segment.key == key {
                segment.touch(ts);
                return;
            }
            self.finish_segment(output, self.emit_on_change);
        }
        self.current = Some(Segment {
            key,
            start: ts,
            end: ts,
        });
    }

    fn handle_value(&mut self, name: &str, value: f64, ts: u64) {
        let Some(segment) = &mut self.current else {
            if !self.warned_missing_key {
                eprintln!(
                    "pitgun-core: segment_aggregate received data for '{name}' before any segment key; dropping until first key"
                );
                self.warned_missing_key = true;
            }
            return;
        };
        segment.touch(ts);
        let Some(channel) = self.channels.get_mut(name) else {
            return;
        };
        if !channel.stats.push(value) && !channel.warned_invalid {
            eprintln!("pitgun-core: segment_aggregate skipping unusable value on '{name}'");
            channel.warned_invalid = true;
        }
    }
}

impl Processor for SegmentAggregateProcessor {
    fn process(&mut self, batch: &mut EventBatch) {
        for event in &batch.events {
            if event.channel == self.segment_key {
                self.handle_key(event.value, event.ts_ns, &mut batch.aggregates);
            } else {
                self.handle_value(&event.channel, event.value, event.ts_ns);
            }
        }
        if batch.end_of_stream && self.emit_last_segment_on_eof {
            self.finish_segment(&mut batch.aggregates, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;

    fn make_batch(events: Vec<Event>, end_of_stream: bool) -> EventBatch {
        EventBatch {
            events,
            aggregates: Vec::new(),
            end_of_stream,
        }
    }

    #[test]
    fn aggregates_per_segment() {
        let mut processor = SegmentAggregateProcessor::new(
            "segment_id".into(),
            vec![SegmentTarget {
                channel: "value".into(),
                metrics: vec![
                    SegmentMetric::Count,
                    SegmentMetric::Min,
                    SegmentMetric::Max,
                    SegmentMetric::Mean,
                    SegmentMetric::Sum,
                    SegmentMetric::Stddev,
                ],
            }],
            true,
            true,
        );

        let events = vec![
            Event {
                channel: "segment_id".into(),
                ts_ns: 0,
                value: 1.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 1,
                value: 1000.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 2,
                value: 2000.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 3,
                value: 3000.0,
            },
            Event {
                channel: "segment_id".into(),
                ts_ns: 4,
                value: 2.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 5,
                value: 4000.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 6,
                value: 5000.0,
            },
            Event {
                channel: "segment_id".into(),
                ts_ns: 7,
                value: 3.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 8,
                value: 6000.0,
            },
        ];

        let mut batch = make_batch(events, true);
        processor.process(&mut batch);

        assert_eq!(batch.aggregates.len(), 3);

        let seg1 = &batch.aggregates[0];
        assert_eq!(seg1.segment_value, 1.0);
        assert_eq!(seg1.start_ts_ns, Some(0));
        assert_eq!(seg1.end_ts_ns, Some(3));
        let m1 = &seg1.targets[0];
        assert_eq!(m1.count, Some(3));
        assert_eq!(m1.min, Some(1000.0));
        assert_eq!(m1.max, Some(3000.0));
        assert_eq!(m1.sum, Some(6000.0));
        assert!((m1.mean.unwrap() - 2000.0).abs() < 1e-9);
        assert!((m1.stddev.unwrap() - 816.496580927726).abs() < 1e-6);

        let seg2 = &batch.aggregates[1];
        assert_eq!(seg2.segment_value, 2.0);
        let m2 = &seg2.targets[0];
        assert_eq!(m2.count, Some(2));
        assert_eq!(m2.min, Some(4000.0));
        assert_eq!(m2.max, Some(5000.0));

        let seg3 = &batch.aggregates[2];
        assert_eq!(seg3.segment_value, 3.0);
        let m3 = &seg3.targets[0];
        assert_eq!(m3.count, Some(1));
        assert_eq!(m3.min, Some(6000.0));
        assert_eq!(m3.max, Some(6000.0));
        assert_eq!(m3.stddev, Some(0.0));
    }

    #[test]
    fn skips_non_finite_values() {
        let mut processor = SegmentAggregateProcessor::new(
            "segment_id".into(),
            vec![SegmentTarget {
                channel: "value".into(),
                metrics: vec![
                    SegmentMetric::Count,
                    SegmentMetric::Mean,
                    SegmentMetric::Min,
                ],
            }],
            true,
            true,
        );

        let events = vec![
            Event {
                channel: "segment_id".into(),
                ts_ns: 10,
                value: 1.0,
            },
            Event {
                channel: "value".into(),
                ts_ns: 11,
                value: f64::NAN,
            },
            Event {
                channel: "value".into(),
                ts_ns: 12,
                value: 10.0,
            },
        ];

        let mut batch = make_batch(events, true);
        processor.process(&mut batch);
        assert_eq!(batch.aggregates.len(), 1);
        let metrics = &batch.aggregates[0].targets[0];
        assert_eq!(metrics.count, Some(1));
        assert_eq!(metrics.min, Some(10.0));
        assert_eq!(metrics.mean, Some(10.0));
    }
}
