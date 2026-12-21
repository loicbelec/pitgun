//! Illustrative power readings in MW. No model, clock or network required.
use pitgun_contract::{Sample, SampleValue, SignalQuality, TelemetryFrame};
use pitgun_core::{OnlineStats, usable_parameter_values};

const POWER_MW: u16 = 42;

fn reading(tick: u64, mw: f64, quality: SignalQuality) -> TelemetryFrame {
    TelemetryFrame::builder()
        .session_id(1)
        .source_id("synthetic-meter")
        .sequence(tick)
        .timestamp_us(tick as i64 * 1_000_000)
        .received_at_us(tick as i64 * 1_000_000)
        .sample(Sample::new(POWER_MW, SampleValue::F64(mw), quality))
        .build()
}

fn main() {
    use SignalQuality::{Bad, Degraded, Good, NoSignal};
    let frames = [
        reading(0, 150.0, Good),
        reading(1, 990.0, Bad),
        reading(2, 160.0, Degraded),
        reading(3, 170.0, Good),
        reading(4, 0.0, NoSignal),
    ];

    // A transport batch can end before the measurement window does.
    let mut first = OnlineStats::default();
    first.extend(usable_parameter_values(&frames[..2], POWER_MW));
    let mut resumed = first;
    resumed.extend(usable_parameter_values(&frames[2..4], POWER_MW));

    let mut whole = OnlineStats::default();
    whole.extend(usable_parameter_values(&frames[..4], POWER_MW));
    assert_eq!(resumed, whole);
    assert_eq!(resumed.count(), 3);
    assert_eq!(resumed.mean(), Some(160.0));
    assert_eq!(resumed.max(), Some(170.0));
    println!(
        "Window 1 · {} usable readings · mean {} MW · peak {} MW",
        resumed.count(),
        resumed.mean().unwrap(),
        resumed.max().unwrap()
    );

    // Start a fresh state at the domain boundary. A missing reading is not 0 MW.
    let mut next = OnlineStats::default();
    next.extend(usable_parameter_values(&frames[4..], POWER_MW));
    assert_eq!(next.mean(), None);
    println!("Window 2 · no usable readings");
}
