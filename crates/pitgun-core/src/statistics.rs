//! Synchronous, constant-space statistics for one ordered stream of numbers.

/// Unweighted statistics of finite samples, independent of batch boundaries.
///
/// Copy the accumulator to resume at the next sample in the same process.
/// The caller owns stream identity, ordering, units and window boundaries.
/// Use bounded physical values whose sum and squared deviations fit in `f64`.
///
/// ```
/// use pitgun_core::OnlineStats;
/// let mut stats = OnlineStats::default();
/// stats.extend([2.0, f64::NAN, 4.0]);
/// assert_eq!(stats.count(), 2);
/// assert_eq!(stats.mean(), Some(3.0));
/// assert_eq!(stats.population_stddev(), Some(1.0));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OnlineStats {
    count: u64,
    mean: f64,
    m2: f64,
    min: Option<f64>,
    max: Option<f64>,
    sum: f64,
}

impl OnlineStats {
    /// Ignore non-finite readings. Returns whether the sample was accepted.
    /// A full counter rejects further input without changing the state.
    pub fn push(&mut self, value: f64) -> bool {
        if !value.is_finite() || self.count == u64::MAX {
            return false;
        }
        // Preserve the original Welford update order across segments and batches.
        self.count += 1;
        let delta = value - self.mean;
        self.mean += delta / self.count as f64;
        self.m2 += delta * (value - self.mean);
        self.sum += value;
        self.min = Some(self.min.map_or(value, |v| v.min(value)));
        self.max = Some(self.max.map_or(value, |v| v.max(value)));
        true
    }

    pub fn count(&self) -> u64 {
        self.count
    }
    /// The empty sum is zero. Use count to distinguish it from a measured zero.
    pub fn sum(&self) -> f64 {
        self.sum
    }
    pub fn min(&self) -> Option<f64> {
        self.min
    }
    pub fn max(&self) -> Option<f64> {
        self.max
    }
    pub fn mean(&self) -> Option<f64> {
        (self.count > 0).then_some(self.mean)
    }
    /// Population standard deviation (divisor N), undefined for an empty stream.
    pub fn population_stddev(&self) -> Option<f64> {
        (self.count > 0).then(|| (self.m2 / self.count as f64).sqrt())
    }
}

impl Extend<f64> for OnlineStats {
    fn extend<T: IntoIterator<Item = f64>>(&mut self, iter: T) {
        for value in iter {
            self.push(value);
        }
    }
}
