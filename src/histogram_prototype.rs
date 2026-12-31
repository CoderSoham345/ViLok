//! Isolated exact histogram prototype (#197).
//! No new syntax, no I/O, no dependencies. The live engine does not use it.
//!
//! The caller gives the bin boundaries. `n` boundaries make `n - 1` bins:
//!
//! - every bin includes its lower boundary;
//! - only the last bin also includes its upper boundary;
//! - values outside the boundaries are counted in `below` and `above`.
//!
//! So every value is counted exactly once. Values are only compared, never
//! added, divided or rounded, so nothing here can overflow or lose digits.

use std::fmt;
use vilok::{
    decimal::Decimal,
    list::{DEFAULT_MAX_LIST_ELEMENTS, DEFAULT_MAX_RUN_ITERATIONS},
};

/// Host limits, all inclusive. The defaults are the existing list and run limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistogramLimits {
    pub max_values: usize,
    pub max_boundaries: usize,
    /// Most steps one call may use; see [`steps_needed`].
    pub max_steps: usize,
}

impl Default for HistogramLimits {
    fn default() -> Self {
        Self {
            max_values: DEFAULT_MAX_LIST_ELEMENTS,
            max_boundaries: DEFAULT_MAX_LIST_ELEMENTS,
            max_steps: DEFAULT_MAX_RUN_ITERATIONS,
        }
    }
}

/// Why no histogram was made. Positions count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistogramError {
    /// One bin needs two boundaries.
    TooFewBoundaries {
        len: usize,
    },
    /// The boundary at `position` equals the one before it.
    DuplicateBoundary {
        position: usize,
        value: Decimal,
    },
    /// The boundary at `position` is smaller than the one before it.
    BoundaryOutOfOrder {
        position: usize,
        previous: Decimal,
        value: Decimal,
    },
    TooManyBoundaries {
        len: usize,
        max: usize,
    },
    TooManyValues {
        len: usize,
        max: usize,
    },
    TooManySteps {
        needed: usize,
        max: usize,
    },
}

impl HistogramError {
    /// Whether this is a host limit, which `try` must not hide. The other
    /// errors are mistakes in the bin definition that a program may handle.
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self,
            Self::TooManyBoundaries { .. } | Self::TooManyValues { .. } | Self::TooManySteps { .. }
        )
    }
}

impl fmt::Display for HistogramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewBoundaries { len } => {
                write!(f, "A histogram needs at least 2 boundaries, but got {len}.")
            }
            Self::DuplicateBoundary { position, value } => write!(
                f,
                "Boundary {position} repeats {value}. Each boundary must be larger than the one before it."
            ),
            Self::BoundaryOutOfOrder {
                position,
                previous,
                value,
            } => write!(
                f,
                "Boundary {position} is {value}, which is smaller than {previous} before it. List boundaries from smallest to largest."
            ),
            Self::TooManyBoundaries { len, max } => {
                write!(f, "Got {len} boundaries, but the limit is {max}.")
            }
            Self::TooManyValues { len, max } => {
                write!(f, "Got {len} values, but the limit is {max}.")
            }
            Self::TooManySteps { needed, max } => write!(
                f,
                "This histogram needs {needed} steps, but the limit is {max}."
            ),
        }
    }
}

impl std::error::Error for HistogramError {}

/// Exact counts. `below`, `counts` and `above` add up to the number of values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Histogram {
    /// Values smaller than the first boundary.
    pub below: usize,
    /// One count per bin, in boundary order. Empty bins stay as 0.
    pub counts: Vec<usize>,
    /// Values larger than the last boundary.
    pub above: usize,
}

impl Histogram {
    /// Every value counted, inside and outside the bins.
    pub fn total(&self) -> usize {
        self.below + self.counts.iter().sum::<usize>() + self.above
    }
}

/// Steps charged for one call: one per boundary to check the definition, then
/// for each value the most comparisons a binary search can need, plus one to
/// place and count it. It depends only on the two lengths, never on the data.
pub fn steps_needed(values: usize, boundaries: usize) -> usize {
    let halvings = usize::BITS - boundaries.saturating_sub(1).leading_zeros();
    values
        .saturating_mul(halvings as usize + 2)
        .saturating_add(boundaries)
}

fn check_limits(
    values: usize,
    boundaries: usize,
    limits: HistogramLimits,
) -> Result<(), HistogramError> {
    if boundaries > limits.max_boundaries {
        return Err(HistogramError::TooManyBoundaries {
            len: boundaries,
            max: limits.max_boundaries,
        });
    }
    if values > limits.max_values {
        return Err(HistogramError::TooManyValues {
            len: values,
            max: limits.max_values,
        });
    }
    let needed = steps_needed(values, boundaries);
    if needed > limits.max_steps {
        return Err(HistogramError::TooManySteps {
            needed,
            max: limits.max_steps,
        });
    }
    Ok(())
}

/// Boundaries must rise strictly. Reports the first one that does not.
fn check_boundaries(boundaries: &[Decimal]) -> Result<(), HistogramError> {
    if boundaries.len() < 2 {
        return Err(HistogramError::TooFewBoundaries {
            len: boundaries.len(),
        });
    }
    for (index, pair) in boundaries.windows(2).enumerate() {
        let (previous, value) = (pair[0], pair[1]);
        let position = index + 2;
        if value == previous {
            return Err(HistogramError::DuplicateBoundary { position, value });
        }
        if value < previous {
            return Err(HistogramError::BoundaryOutOfOrder {
                position,
                previous,
                value,
            });
        }
    }
    Ok(())
}

/// Counts `values` into the bins between `boundaries`.
///
/// Limits are checked first, then the bin definition, then the values are
/// counted. A bad definition is therefore an error even with no values, and
/// no values with a good definition gives all zeros.
pub fn histogram(
    values: &[Decimal],
    boundaries: &[Decimal],
    limits: HistogramLimits,
) -> Result<Histogram, HistogramError> {
    check_limits(values.len(), boundaries.len(), limits)?;
    check_boundaries(boundaries)?;

    let bins = boundaries.len() - 1;
    let last = boundaries[bins];
    let mut result = Histogram {
        below: 0,
        counts: vec![0; bins],
        above: 0,
    };
    for value in values {
        // How many boundaries are at or below this value. A value equal to a
        // boundary has reached it, so it belongs to the bin that starts there.
        let reached = boundaries.partition_point(|boundary| boundary <= value);
        if reached == 0 {
            result.below += 1;
        } else if reached <= bins {
            result.counts[reached - 1] += 1;
        } else if *value == last {
            // No bin starts at the last boundary, so the last bin keeps it.
            result.counts[bins - 1] += 1;
        } else {
            result.above += 1;
        }
    }
    Ok(result)
}
