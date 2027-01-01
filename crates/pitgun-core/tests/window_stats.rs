use pitgun_core::{Reading::*, WindowError, WindowStats};

#[test]
fn explicit_coverage_and_earliest_ties_survive_resume() {
    let samples = [
        Excluded,
        Missing,
        Value(0.),
        Value(4.),
        Missing,
        Value(4.),
        Value(0.),
        Excluded,
    ];
    let mut window = WindowStats::new(10);
    assert_eq!(window.bounds(), None);
    for (i, sample) in samples.into_iter().enumerate() {
        window.push(10 + i as u64, sample).unwrap();
    }
    assert_eq!(window.bounds(), Some((10, 17)));
    assert_eq!(
        (window.stats().count(), window.missing(), window.excluded()),
        (4, 2, 2)
    );
    assert_eq!(window.stats().mean(), Some(2.));
    assert_eq!(window.stats().population_stddev(), Some(2.));
    assert_eq!(window.minimum().unwrap().index, 12);
    assert_eq!(window.maximum().unwrap().index, 13);
    assert_eq!(window.first().unwrap().index, 12);
    assert_eq!(window.last().unwrap().index, 16);
    let mut prefix = WindowStats::new(10);
    for split in 0..=samples.len() {
        let mut resumed = prefix;
        for (i, &sample) in samples.iter().enumerate().skip(split) {
            resumed.push(10 + i as u64, sample).unwrap();
        }
        assert_eq!(resumed, window);
        if let Some(&sample) = samples.get(split) {
            prefix.push(10 + split as u64, sample).unwrap();
        }
    }
}

#[test]
fn invalid_data_cannot_consume_an_ordinal() {
    let mut w = WindowStats::new(0);
    w.push(0, Missing).unwrap();
    let before = w;
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(w.push(1, Value(bad)), Err(WindowError::NonFinite));
    }
    for index in [0, 2] {
        assert!(matches!(
            w.push(index, Excluded),
            Err(WindowError::OutOfOrder { .. })
        ));
    }
    assert_eq!(w, before);
    assert_eq!(w.stats().mean(), None);
    assert_eq!(w.minimum(), None);
    assert_eq!(w.maximum(), None);
    w.push(1, Value(0.)).unwrap();
    assert_eq!(w.stats().mean(), Some(0.));
    let mut last = WindowStats::new(u64::MAX);
    last.push(u64::MAX, Excluded).unwrap();
    assert_eq!(last.push(0, Missing), Err(WindowError::Exhausted));
}

#[test]
fn independent_metrics_share_an_index_without_sharing_units() {
    let mut excess_kw = WindowStats::new(7);
    let mut discharge_kw = WindowStats::new(7);
    for (tick, line, dispatch) in [(7, 156883, 15000), (8, 169746, 0), (9, 165264, 1200)] {
        excess_kw
            .push(tick, Value((line - 160000).max(0) as f64))
            .unwrap();
        discharge_kw.push(tick, Value(dispatch as f64)).unwrap();
    }
    assert_eq!(excess_kw.maximum().unwrap().index, 8);
    assert_eq!(discharge_kw.maximum().unwrap().index, 7);
    assert_eq!(excess_kw.stats().sum() * 300., 4_503_000.); // kW·s for equal 300 s supports
}

#[test]
fn compare_power_windows_with_different_support_and_resume() {
    use pitgun_core::WindowDelta;
    // Synthetic equal-duration power observations in kW. A signed change
    // of means and a total energy difference have different units.
    let mut previous = WindowStats::new(3);
    previous.push(3, Value(120.)).unwrap();
    previous.push(4, Excluded).unwrap();
    previous.push(5, Value(100.)).unwrap();
    let mut current = WindowStats::new(8);
    current.push(8, Missing).unwrap();
    assert_eq!(current.mean_change_from(&previous), None);
    let mut resumed = current;
    current.push(9, Value(95.)).unwrap();
    resumed.push(9, Value(95.)).unwrap();
    let expected = WindowDelta::between((110., 2), (95., 1)).unwrap();
    assert_eq!(
        (
            expected.change,
            expected.previous_count,
            expected.current_count
        ),
        (-15., 2, 1)
    );
    assert_eq!(current.mean_change_from(&previous), Some(expected));
    assert_eq!(resumed.mean_change_from(&previous), Some(expected));
    assert_eq!(previous.mean_change_from(&current), None);
    let mut overlap = WindowStats::new(5);
    overlap.push(5, Value(15.)).unwrap();
    assert_eq!(overlap.mean_change_from(&previous), None);
}

#[test]
fn absent_or_invalid_changes_are_not_zero() {
    use pitgun_core::WindowDelta;
    let delta = WindowDelta::between;
    assert_eq!(delta((0., 1), (0., 2)).unwrap().change, 0.);
    assert_eq!(delta((-2., 1), (1., 1)).unwrap().change, 3.);
    for invalid in [(1., 0), (f64::NAN, 1), (f64::INFINITY, 1)] {
        assert_eq!(delta(invalid, (1., 1)), None);
        assert_eq!(delta((1., 1), invalid), None);
    }
    assert_eq!(delta((-f64::MAX, 1), (f64::MAX, 1)), None);
}
