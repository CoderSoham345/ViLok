//! Offline isolated compatibility prototype for Issue #204:
//! integrating `BigDecimal` with approved `Number` operations, canonical
//! display, division/rounding, and host-selected precision budgets.
//!
//! Proposal-only: does NOT replace `crate::decimal::Decimal`, does NOT add
//! dependencies or `unsafe` code, and does NOT approve new source syntax.

use std::{cmp::Ordering, fmt};

use crate::{
    big_decimal_prototype::{BigDecimal, Error as BigError, Limits},
    decimal::{DIVISION_SCALE, Decimal, DecimalError, MAX_SCALE},
};

/// Minimum digit capacity required to widen every representable `Decimal`
/// (`[-2^63, 2^63)` with up to 18 fractional places -> at most 37 digits).
pub const MIN_COMPAT_DIGITS: usize = 37;

/// Minimum fractional-place capacity required to widen every representable `Decimal`.
pub const MIN_COMPAT_PLACES: usize = MAX_SCALE as usize;

/// Host-selected precision and cumulative work budget.
///
/// Programs cannot raise or override these limits; the embedding host selects
/// a budget before running a compatibility session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrecisionBudget {
    /// Underlying per-value/per-operation digit, place, and work limits.
    pub limits: Limits,
    /// Host-selected default decimal places for `/` (10 matches approved `Number`).
    pub default_division_places: usize,
    /// Cumulative arithmetic/display work budget across a full session.
    pub run_work_budget: usize,
}

impl PrecisionBudget {
    /// Matches approved `Number` semantics (`DIVISION_SCALE = 10`, `MAX_SCALE = 18`)
    /// while using the `BigDecimal` engine underneath.
    pub const fn compat_number_baseline() -> Self {
        Self {
            limits: Limits {
                digits: MIN_COMPAT_DIGITS,
                places: MIN_COMPAT_PLACES,
                work: 1_000_000,
            },
            default_division_places: DIVISION_SCALE as usize,
            run_work_budget: 4_000_000,
        }
    }

    /// Host default for high-precision mode: 1,024 digits/places, 32M cumulative work,
    /// and 10 default division places (matching `Number`'s `/` rule unless explicit
    /// places are requested).
    pub const fn high_precision_default() -> Self {
        Self {
            limits: Limits {
                digits: 1024,
                places: 1024,
                work: 32_000_000,
            },
            default_division_places: DIVISION_SCALE as usize,
            run_work_budget: 32_000_000,
        }
    }

    /// Constructs a custom host budget, enforcing that `default_division_places`
    /// never exceeds `limits.places` or `limits.digits`.
    pub fn custom(
        limits: Limits,
        default_division_places: usize,
        run_work_budget: usize,
    ) -> Result<Self, CompatError> {
        if default_division_places > limits.places {
            return Err(CompatError::Big(BigError::PrecisionLimit));
        }
        if default_division_places > limits.digits {
            return Err(CompatError::Big(BigError::DigitLimit));
        }
        Ok(Self {
            limits,
            default_division_places,
            run_work_budget,
        })
    }
}

/// Errors produced by the high-precision `Number` compatibility prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatError {
    /// Error from the underlying bounded `BigDecimal` engine.
    Big(BigError),
    /// Explicit narrowing from `BigDecimal` to `Decimal` failed without truncation.
    NarrowingFailed(DecimalError),
    /// Cumulative host work budget was exhausted across operations in a session.
    RunWorkBudgetExceeded,
}

impl From<BigError> for CompatError {
    fn from(err: BigError) -> Self {
        Self::Big(err)
    }
}

impl fmt::Display for CompatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Big(err) => err.fmt(f),
            Self::NarrowingFailed(err) => write!(f, "Cannot narrow to Number: {err}"),
            Self::RunWorkBudgetExceeded => {
                f.write_str("This run exceeds the host's cumulative high-precision work budget.")
            }
        }
    }
}

impl std::error::Error for CompatError {}

/// Stateful offline session enforcing a host-selected [`PrecisionBudget`]
/// across parsing, widening, approved `Number` operations, rounding,
/// canonical display, and checked narrowing.
#[derive(Debug, Clone)]
pub struct CompatSession {
    budget: PrecisionBudget,
    work_used: usize,
    one: BigDecimal,
}

impl CompatSession {
    /// Creates a new offline session with the host's selected precision budget.
    pub fn new(budget: PrecisionBudget) -> Result<Self, CompatError> {
        if budget.default_division_places > budget.limits.places {
            return Err(CompatError::Big(BigError::PrecisionLimit));
        }
        if budget.default_division_places > budget.limits.digits {
            return Err(CompatError::Big(BigError::DigitLimit));
        }
        let one = BigDecimal::parse("1", budget.limits)?;
        Ok(Self {
            budget,
            work_used: 0,
            one,
        })
    }

    pub fn budget(&self) -> PrecisionBudget {
        self.budget
    }

    pub fn work_used(&self) -> usize {
        self.work_used
    }

    pub fn work_remaining(&self) -> usize {
        self.budget.run_work_budget.saturating_sub(self.work_used)
    }

    fn charge_run(&mut self, units: Option<usize>) -> Result<(), CompatError> {
        let cost = units.ok_or(CompatError::RunWorkBudgetExceeded)?;
        let next = self
            .work_used
            .checked_add(cost)
            .ok_or(CompatError::RunWorkBudgetExceeded)?;
        if next > self.budget.run_work_budget {
            return Err(CompatError::RunWorkBudgetExceeded);
        }
        self.work_used = next;
        Ok(())
    }

    /// Parses a base-ten literal under the host precision budget.
    pub fn parse(&mut self, raw: &str) -> Result<BigDecimal, CompatError> {
        self.charge_run(Some(raw.len()))?;
        Ok(BigDecimal::parse(raw, self.budget.limits)?)
    }

    /// Losslessly widens an approved `Number` (`Decimal`) into `BigDecimal`.
    /// Fails cleanly if the host's budget is smaller than the value's digits/places.
    pub fn widen_number(&mut self, value: Decimal) -> Result<BigDecimal, CompatError> {
        let text = value.to_string();
        self.parse(&text)
    }

    /// Narrowing `BigDecimal -> Decimal` never truncates or rounds implicitly.
    /// Rejects any out-of-range or >18-place value with `CompatError::NarrowingFailed`.
    pub fn narrow_to_number(&mut self, value: &BigDecimal) -> Result<Decimal, CompatError> {
        let text = self.canonical_display(value)?;
        Decimal::parse(&text).map_err(CompatError::NarrowingFailed)
    }

    /// Shortest canonical base-ten display, charging output byte count first.
    pub fn canonical_display(&mut self, value: &BigDecimal) -> Result<String, CompatError> {
        let bytes = value.rendered_bytes();
        self.charge_run(Some(bytes))?;
        Ok(value.to_string())
    }

    /// Exact addition within the host precision and cumulative work budget.
    pub fn add(&mut self, lhs: &BigDecimal, rhs: &BigDecimal) -> Result<BigDecimal, CompatError> {
        self.charge_run(lhs.aligned_work(rhs))?;
        Ok(lhs.checked_add(rhs, self.budget.limits)?)
    }

    /// Exact subtraction within the host precision and cumulative work budget.
    pub fn sub(&mut self, lhs: &BigDecimal, rhs: &BigDecimal) -> Result<BigDecimal, CompatError> {
        self.charge_run(lhs.aligned_work(rhs))?;
        Ok(lhs.checked_sub(rhs, self.budget.limits)?)
    }

    /// Exact multiplication within the host precision and cumulative work budget.
    pub fn mul(&mut self, lhs: &BigDecimal, rhs: &BigDecimal) -> Result<BigDecimal, CompatError> {
        self.charge_run(lhs.multiplication_work(rhs))?;
        Ok(lhs.checked_mul(rhs, self.budget.limits)?)
    }

    /// Exact canonical comparison within the host cumulative work budget.
    pub fn compare(&mut self, lhs: &BigDecimal, rhs: &BigDecimal) -> Result<Ordering, CompatError> {
        self.charge_run(lhs.aligned_work(rhs))?;
        Ok(lhs.checked_cmp(rhs, self.budget.limits)?)
    }

    /// Division using the host-selected `default_division_places` (10 by default,
    /// matching approved `Number` `/` half-away-from-zero semantics).
    pub fn div_default(
        &mut self,
        lhs: &BigDecimal,
        rhs: &BigDecimal,
    ) -> Result<BigDecimal, CompatError> {
        self.div_to_places(lhs, rhs, self.budget.default_division_places)
    }

    /// Division to an explicit decimal-place count, rounded half away from zero.
    pub fn div_to_places(
        &mut self,
        lhs: &BigDecimal,
        rhs: &BigDecimal,
        places: usize,
    ) -> Result<BigDecimal, CompatError> {
        self.charge_run(lhs.division_work(rhs, places))?;
        Ok(lhs.checked_div(rhs, places, self.budget.limits)?)
    }

    /// Explicit half-away-from-zero rounding to `places` decimal places,
    /// matching approved `Number` `round x to N places` without double rounding.
    pub fn round_to_places(
        &mut self,
        value: &BigDecimal,
        places: usize,
    ) -> Result<BigDecimal, CompatError> {
        if places > self.budget.limits.places {
            return Err(CompatError::Big(BigError::PrecisionLimit));
        }
        if places > self.budget.limits.digits {
            return Err(CompatError::Big(BigError::DigitLimit));
        }
        let one = self.one.clone();
        self.div_to_places(value, &one, places)
    }
}
