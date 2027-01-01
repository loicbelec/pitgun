//! Select one adjacent comparison for one metric in a committed prefix.
//! The caller owns the stream identity, unit, support policy and ranking.
//! Keep separate selectors for different quantities.
use std::num::NonZeroU64;

/// Inclusive ordinals, in the same logical coordinates as the supplied horizon.
/// At most one observation may contribute per ordinal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    pub first: u64,
    pub through: u64,
    pub count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    InvalidSupport,
    BeyondHorizon,
    Discontinuous,
    Exhausted,
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidSupport => "inconsistent window bounds or count",
            Self::BeyondHorizon => "window exceeds the observation horizon",
            Self::Discontinuous => "windows must be contiguous and ordered",
            Self::Exhausted => "comparison index exhausted",
        })
    }
}
impl std::error::Error for SelectionError {}

/// Bounded audit record. A selected index i identifies rows i-1 and i.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub current_index: Option<usize>,
    pub insufficient: usize,
    pub filtered: usize,
    pub ranked: usize,
}

impl Support {
    /// One reported value at one ordinal, including a valid zero.
    pub fn point(index: u64) -> Self {
        Self {
            first: index,
            through: index,
            count: 1,
        }
    }

    fn validate(self, last: Option<u64>, horizon: u64) -> Result<(), SelectionError> {
        if self.first > self.through || self.count.saturating_sub(1) > self.through - self.first {
            return Err(SelectionError::InvalidSupport);
        }
        if self.through > horizon {
            return Err(SelectionError::BeyondHorizon);
        }
        if last.is_some_and(|end| end.checked_add(1) != Some(self.first)) {
            return Err(SelectionError::Discontinuous);
        }
        Ok(())
    }
}

/// Online equivalent of [`select_adjacent`]. Retains the previous row and
/// the winning pair, never the full series. Use compact summaries or references.
/// The ranking rule and minimum sample count are fixed for the stream.
/// Only accepted rows advance the zero-based index. On error, retry the
/// missing or corrected row before advancing. Clone to resume in memory.
///
/// ```
/// use pitgun_core::{AdjacentSelector, Support};
/// use std::num::NonZeroU64;
/// let mut crossings = AdjacentSelector::new(NonZeroU64::MIN, |a: &i32, b: &i32| {
///     (*a <= 160 && *b > 160).then_some(*b)
/// });
/// for (tick, mw) in [(5, 159), (6, 163), (7, 170)] {
///     crossings.push(mw, Support::point(tick), tick)?;
/// }
/// assert_eq!(crossings.selected(), Some((&159, &163)));
/// assert_eq!(crossings.selection().current_index, Some(1));
/// # Ok::<(), pitgun_core::SelectionError>(())
/// ```
#[derive(Clone)]
pub struct AdjacentSelector<T, K, R> {
    minimum: NonZeroU64,
    rank: R,
    previous: Option<(T, Support)>,
    best: Option<(K, T, T)>,
    index: usize,
    result: Selection,
}

impl<T: Clone, K: Ord, R: Fn(&T, &T) -> Option<K>> AdjacentSelector<T, K, R> {
    pub fn new(minimum: NonZeroU64, rank: R) -> Self {
        Self {
            minimum,
            rank,
            previous: None,
            best: None,
            index: 0,
            result: Selection::default(),
        }
    }

    /// Validate the new boundary before calling the domain ranker.
    pub fn push(&mut self, row: T, support: Support, horizon: u64) -> Result<(), SelectionError> {
        support.validate(self.previous.as_ref().map(|(_, s)| s.through), horizon)?;
        self.push_validated(row, support)
    }

    fn push_validated(&mut self, row: T, support: Support) -> Result<(), SelectionError> {
        if let Some((prev, prior)) = &self.previous {
            self.index = self.index.checked_add(1).ok_or(SelectionError::Exhausted)?;
            if prior.count.min(support.count) < self.minimum.get() {
                self.result.insufficient += 1;
            } else if let Some(key) = (self.rank)(prev, &row) {
                self.result.ranked += 1;
                if self.best.as_ref().is_none_or(|(best, _, _)| key > *best) {
                    self.best = Some((key, prev.clone(), row.clone()));
                    self.result.current_index = Some(self.index);
                }
            } else {
                self.result.filtered += 1;
            }
        }
        self.previous = Some((row, support));
        Ok(())
    }

    /// Row indices are relative to the start of this stream, independent of the clock.
    pub fn selection(&self) -> Selection {
        self.result
    }

    /// The earliest winning pair in chronological order.
    pub fn selected(&self) -> Option<(&T, &T)> {
        self.best.as_ref().map(|(_, a, b)| (a, b))
    }
}

/// Validate the entire slice before ranking. A short or missing window excludes
/// both adjacent pairs. It never connects its neighbours. Return the greatest
/// domain key, breaking ties in chronological order. None from the rank
/// function filters a pair. Supply pure functions and a totally ordered key
/// such as a tuple of integers. Two linear passes, constant extra space.
///
/// ```
/// use pitgun_core::{Support, select_adjacent};
/// let observations = [(0, 10_i64), (1, 13), (2, 10), (3, 13)];
/// let selected = select_adjacent(&observations, 3, 1.try_into().unwrap(),
///     |&(i, _)| Support { first:i, through:i, count:1 },
///     |a, b| (b.1 > a.1).then_some(b.1.abs_diff(a.1)))?;
/// assert_eq!(selected.current_index, Some(1));
/// assert_eq!((selected.filtered, selected.ranked), (1, 2));
/// # Ok::<(), pitgun_core::SelectionError>(())
/// ```
pub fn select_adjacent<T, K: Ord>(
    rows: &[T],
    horizon: u64,
    minimum: NonZeroU64,
    support: impl Fn(&T) -> Support,
    rank: impl Fn(&T, &T) -> Option<K>,
) -> Result<Selection, SelectionError> {
    let mut last = None;
    for row in rows {
        let s = support(row);
        s.validate(last, horizon)?;
        last = Some(s.through);
    }

    // Keep the batch guarantee that no pair is ranked before the last
    // boundary has been checked. Only references are retained here.
    let mut selector = AdjacentSelector::new(minimum, |a: &&T, b: &&T| rank(a, b));
    for row in rows {
        selector.push_validated(row, support(row))?;
    }
    Ok(selector.selection())
}
