use pitgun_core::{Selection, SelectionError::*, Support, select_adjacent};
use std::num::NonZeroU64;
fn support(row: &(u64, u64, i64)) -> Support {
    Support {
        first: row.0,
        through: row.0,
        count: row.1,
    }
}
#[test]
fn short_rows_do_not_bridge_and_ties_choose_earliest() {
    let rows = [
        (3, 1, 0),
        (4, 1, 7),
        (5, 0, 999),
        (6, 1, 40),
        (7, 1, 47),
        (8, 1, 44),
    ];
    let run = |n| {
        select_adjacent(&rows[..n], 8, NonZeroU64::MIN, support, |a, b| {
            (b.2 > a.2).then_some(b.2.abs_diff(a.2))
        })
        .unwrap()
    };
    assert_eq!(run(0), Selection::default());
    assert_eq!(run(1), Selection::default());
    assert_eq!(run(4).current_index, Some(1));
    assert_eq!(
        run(6),
        Selection {
            current_index: Some(1),
            insufficient: 2,
            filtered: 1,
            ranked: 2
        }
    );
    assert_eq!(run(6).current_index, run(2).current_index);
}
#[test]
fn reject_invalid_prefix_before_visiting_any_pair() {
    let s = |first, through, count| Support {
        first,
        through,
        count,
    };
    for (bad, why) in [
        (s(4, 3, 1), InvalidSupport),
        (s(4, 4, 2), InvalidSupport),
        (s(3, 4, 1), Discontinuous),
        (s(5, 6, 1), Discontinuous),
        (s(4, 7, 3), BeyondHorizon),
    ] {
        assert_eq!(
            select_adjacent(
                &[s(0, 1, 2), s(2, 3, 2), bad],
                6,
                NonZeroU64::MIN,
                |s| *s,
                |_, _| -> Option<u64> { panic!("ranked invalid input") }
            ),
            Err(why)
        );
    }
}
#[test]
fn extreme_ordinals_never_wrap() {
    let rows = [
        (u64::MAX - 1, 1, i64::MIN),
        (u64::MAX, 1, i64::MAX),
        (0, 1, 0),
    ];
    let run = |n| {
        select_adjacent(&rows[..n], u64::MAX, NonZeroU64::MIN, support, |a, b| {
            Some(b.2.abs_diff(a.2))
        })
    };
    assert_eq!(run(2).unwrap().current_index, Some(1));
    assert_eq!(run(3), Err(Discontinuous));
}

#[test]
fn every_prefix_and_resume_match_an_independent_batch_scan() {
    use pitgun_core::AdjacentSelector;
    let rows: Vec<_> = (5..500u64)
        .map(|i| (i, u64::from(i % 7 != 0), (i * 11 % 17) as i64))
        .collect();
    let rank = |a: &(u64, u64, i64), b: &(u64, u64, i64)| (a.2 <= 8 && b.2 > 8).then_some(b.2);
    let mut stream = AdjacentSelector::new(NonZeroU64::MIN, rank);
    for (i, row) in rows.iter().enumerate() {
        stream.push(*row, support(row), row.0).unwrap();
        let mut expected = Selection::default();
        let mut best = None;
        for (index, pair) in rows[..=i].windows(2).enumerate() {
            if pair[0].1 == 0 || pair[1].1 == 0 {
                expected.insufficient += 1;
            } else if let Some(key) = rank(&pair[0], &pair[1]) {
                expected.ranked += 1;
                if best.is_none_or(|max| key > max) {
                    expected.current_index = Some(index + 1);
                    best = Some(key);
                }
            } else {
                expected.filtered += 1;
            }
        }
        assert_eq!(stream.selection(), expected);
        assert_eq!(
            stream.selected(),
            expected.current_index.map(|j| (&rows[j - 1], &rows[j]))
        );
        assert_eq!(
            select_adjacent(&rows[..=i], row.0, NonZeroU64::MIN, support, rank).unwrap(),
            expected
        );
        if i % 13 == 0 {
            // Simulate handing a checkpoint to a new consumer.
            stream = stream.clone();
        }
    }
}

#[test]
fn streaming_rejects_bad_boundaries_without_ranking_or_consuming_them() {
    use pitgun_core::AdjacentSelector;
    use std::cell::Cell;
    let calls = Cell::new(0);
    let mut stream = AdjacentSelector::new(NonZeroU64::MIN, |_: &i32, b: &i32| {
        calls.set(calls.get() + 1);
        Some(*b)
    });
    stream.push(10, Support::point(4), 4).unwrap();
    for (s, h, why) in [
        (Support::point(4), 5, Discontinuous),
        (Support::point(6), 6, Discontinuous),
        (Support::point(5), 4, BeyondHorizon),
        (
            Support {
                first: 5,
                through: 5,
                count: 2,
            },
            5,
            InvalidSupport,
        ),
    ] {
        assert_eq!(stream.push(40, s, h), Err(why));
        assert_eq!(stream.selection(), Selection::default());
        assert!(stream.selected().is_none());
    }
    stream.push(20, Support::point(5), 5).unwrap();
    assert_eq!(stream.selected(), Some((&10, &20)));
    assert_eq!(calls.get(), 1);
}
