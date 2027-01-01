//! Coverage for a contiguous series of committed observations.
//!
//! The adapter supplies ordinals, units and eligibility. A missing reading at
//! a known boundary is different from a missing boundary (which needs replay).
use crate::OnlineStats;

/// How one observation contributes to a metric.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    Value(f64),
    Missing,
    Excluded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    OutOfOrder { expected: u64, received: u64 },
    NonFinite,
    Exhausted,
}

impl std::fmt::Display for WindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutOfOrder { expected, received } => {
                write!(f, "expected observation {expected}, received {received}")
            }
            Self::NonFinite => f.write_str("non-finite measurement"),
            Self::Exhausted => f.write_str("observation index or counter exhausted"),
        }
    }
}

impl std::error::Error for WindowError {}

/// One observation that contributed to the metric.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocatedValue {
    pub index: u64,
    pub value: f64,
}

/// One contiguous window, scoped by the caller to a single stream and metric.
/// Memory use is constant. Cloning preserves the Welford state for continuation.
///
/// ```
/// use pitgun_core::{WindowStats, Reading};
/// let mut w = WindowStats::new(0);
/// w.push(0, Reading::Value(0.0))?;
/// w.push(1, Reading::Missing)?;
/// w.push(2, Reading::Value(4.0))?;
/// assert_eq!(w.stats().mean(), Some(2.0));
/// assert_eq!(w.maximum().unwrap().index, 2);
/// assert_eq!(w.missing(), 1);
/// # Ok::<(), pitgun_core::WindowError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowStats {
    start: u64,
    through: Option<u64>,
    excluded: u64,
    missing: u64,
    stats: OnlineStats,
    first: Option<LocatedValue>,
    last: Option<LocatedValue>,
    min_index: u64,
    max_index: u64,
}

impl WindowStats {
    pub fn new(first_index: u64) -> Self {
        Self {
            start: first_index,
            through: None,
            excluded: 0,
            missing: 0,
            stats: OnlineStats::default(),
            first: None,
            last: None,
            min_index: first_index,
            max_index: first_index,
        }
    }

    /// Reject invalid input without advancing. Ties retain the first extremum.
    pub fn push(&mut self, index: u64, reading: Reading) -> Result<(), WindowError> {
        let expected = match self.through {
            Some(last) => last.checked_add(1).ok_or(WindowError::Exhausted)?,
            None => self.start,
        };
        if index != expected {
            return Err(WindowError::OutOfOrder {
                expected,
                received: index,
            });
        }
        // A window starting at zero can contain one more ordinal than fits in u64.
        if index - self.start == u64::MAX {
            return Err(WindowError::Exhausted);
        }
        match reading {
            Reading::Missing => self.missing += 1,
            Reading::Excluded => self.excluded += 1,
            Reading::Value(value) => {
                if !value.is_finite() {
                    return Err(WindowError::NonFinite);
                }
                let sample = LocatedValue { index, value };
                if self.stats.min().is_none_or(|m| value < m) {
                    self.min_index = index;
                }
                if self.stats.max().is_none_or(|m| value > m) {
                    self.max_index = index;
                }
                self.first.get_or_insert(sample);
                self.last = Some(sample);
                self.stats.push(value);
            }
        }
        self.through = Some(index);
        Ok(())
    }

    /// Inclusive support, including missing and excluded observations.
    pub fn bounds(&self) -> Option<(u64, u64)> {
        self.through.map(|end| (self.start, end))
    }
    pub fn stats(&self) -> &OnlineStats {
        &self.stats
    }
    pub fn missing(&self) -> u64 {
        self.missing
    }
    pub fn excluded(&self) -> u64 {
        self.excluded
    }
    pub fn first(&self) -> Option<LocatedValue> {
        self.first
    }
    pub fn last(&self) -> Option<LocatedValue> {
        self.last
    }
    pub fn minimum(&self) -> Option<LocatedValue> {
        self.stats.min().map(|value| LocatedValue {
            index: self.min_index,
            value,
        })
    }
    pub fn maximum(&self) -> Option<LocatedValue> {
        self.stats.max().map(|value| LocatedValue {
            index: self.max_index,
            value,
        })
    }
}

/// Signed change of the same metric, in its original unit. Positive means
/// the value increased. The domain decides whether this is desirable.
/// Counts describe the two estimates separately, never a paired sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowDelta {
    pub change: f64,
    pub previous_count: u64,
    pub current_count: u64,
}

impl WindowDelta {
    /// Compare two already reduced (value, contributing count) pairs.
    /// The caller owns ordering, stream identity, consistent units and rounding.
    /// For snapshots use a count of one per observed endpoint. Missing data,
    /// non-finite inputs and differences outside f64 range return None.
    pub fn between(previous: (f64, u64), current: (f64, u64)) -> Option<Self> {
        let change = current.0 - previous.0;
        if previous.1 == 0 || current.1 == 0 || !change.is_finite() {
            return None;
        }
        Some(Self {
            change,
            previous_count: previous.1,
            current_count: current.1,
        })
    }
}

impl WindowStats {
    /// Unweighted mean change between ordered, disjoint windows of one stream.
    /// Missing and excluded readings do not contribute. Gaps between windows
    /// are allowed. No samples are retained or interpolated.
    ///
    /// ```
    /// use pitgun_core::{WindowStats, Reading::*};
    /// let mut before = WindowStats::new(0);
    /// before.push(0, Value(20.0))?;
    /// before.push(1, Missing)?;
    /// let mut after = WindowStats::new(2);
    /// after.push(2, Value(17.0))?;
    /// after.push(3, Value(19.0))?;
    /// let delta = after.mean_change_from(&before).unwrap();
    /// assert_eq!((delta.change, delta.previous_count, delta.current_count), (-2.0, 1, 2));
    /// # Ok::<(), pitgun_core::WindowError>(())
    /// ```
    pub fn mean_change_from(&self, previous: &Self) -> Option<WindowDelta> {
        if previous.through? >= self.start {
            return None;
        }
        WindowDelta::between(
            (previous.stats.mean()?, previous.stats.count()),
            (self.stats.mean()?, self.stats.count()),
        )
    }
}
