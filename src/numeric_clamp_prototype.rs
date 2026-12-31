//! Proposal-only prototype for checked exact numeric clamping and interval validation.
//!
//! No grammar, parser, runtime, or approved language behavior is modified by this module.
//! Candidate plain-English surface wording (awaiting maintainer decision):
//! - `clamp value between lower and upper`
//! - Reversed-bounds diagnostic:
//!   `Invalid interval: lower bound (X) is greater than upper bound (Y). Give a lower bound less than or equal to the upper bound.`
//!
//! Reuses [`crate::decimal::Decimal`] so all comparisons are exact base-ten operations
//! with no floating point, no `unsafe`, and no external dependencies.
#![forbid(unsafe_code)]

use std::fmt;

use crate::decimal::Decimal;

/// Validation error returned when an interval's bounds are reversed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalError {
    /// `lower` was strictly greater than `upper`.
    ReversedBounds { lower: Decimal, upper: Decimal },
}

impl fmt::Display for IntervalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReversedBounds { lower, upper } => write!(
                f,
                "Invalid interval: lower bound ({lower}) is greater than upper bound ({upper}). \
                 Give a lower bound less than or equal to the upper bound."
            ),
        }
    }
}

impl std::error::Error for IntervalError {}

/// Outcome of clamping an exact [`Decimal`] against a validated [`NumericInterval`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClampOutcome {
    /// The input was already inside `[lower, upper]`.
    InRange(Decimal),
    /// The input was strictly below `lower` and was raised to `lower`.
    ClampedToLower(Decimal),
    /// The input was strictly above `upper` and was lowered to `upper`.
    ClampedToUpper(Decimal),
}

impl ClampOutcome {
    /// The resulting exact value after clamping.
    pub const fn value(self) -> Decimal {
        match self {
            Self::InRange(v) | Self::ClampedToLower(v) | Self::ClampedToUpper(v) => v,
        }
    }
}

/// Validated inclusive interval `[lower, upper]` over exact [`Decimal`] values.
///
/// Fields stay private so every instance upholds `lower <= upper`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumericInterval {
    lower: Decimal,
    upper: Decimal,
}

impl NumericInterval {
    /// Validates `lower <= upper`, refusing reversed bounds without swapping them.
    pub fn new(lower: Decimal, upper: Decimal) -> Result<Self, IntervalError> {
        if lower > upper {
            return Err(IntervalError::ReversedBounds { lower, upper });
        }
        Ok(Self { lower, upper })
    }

    /// Inclusive lower bound.
    pub const fn lower(self) -> Decimal {
        self.lower
    }

    /// Inclusive upper bound.
    pub const fn upper(self) -> Decimal {
        self.upper
    }

    /// Whether `value` falls inside `[lower, upper]` inclusive.
    pub fn contains(self, value: Decimal) -> bool {
        value >= self.lower && value <= self.upper
    }

    /// Returns `value` limited to `[lower, upper]`.
    pub fn clamp(self, value: Decimal) -> Decimal {
        self.clamp_outcome(value).value()
    }

    /// Returns whether `value` stayed in range or was clamped to a bound.
    pub fn clamp_outcome(self, value: Decimal) -> ClampOutcome {
        if value < self.lower {
            ClampOutcome::ClampedToLower(self.lower)
        } else if value > self.upper {
            ClampOutcome::ClampedToUpper(self.upper)
        } else {
            ClampOutcome::InRange(value)
        }
    }
}

/// Validates `[lower, upper]` and clamps `value` in one call.
///
/// Reversed bounds always return [`IntervalError::ReversedBounds`], even when
/// `value` lies numerically between `upper` and `lower`.
pub fn clamp_checked(
    value: Decimal,
    lower: Decimal,
    upper: Decimal,
) -> Result<ClampOutcome, IntervalError> {
    Ok(NumericInterval::new(lower, upper)?.clamp_outcome(value))
}
