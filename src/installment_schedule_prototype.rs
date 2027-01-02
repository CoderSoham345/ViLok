//! Proposal only: bounded exact-decimal fixed-rate installment schedule prototype.
#![forbid(unsafe_code)]

use vilok::decimal::{Decimal, DecimalError, MAX_SCALE};

/// Resource limits enforced while generating an installment schedule.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_periods: usize,
    pub work: usize,
}

/// One row of an amortization schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallmentRow {
    pub period: usize,
    pub payment: Decimal,
    pub interest: Decimal,
    pub principal: Decimal,
    pub remaining_balance: Decimal,
    pub adjustment: Decimal,
}

/// Full schedule plus reconciled totals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub scheduled_payment: Decimal,
    pub rows: Vec<InstallmentRow>,
    pub total_paid: Decimal,
    pub total_interest: Decimal,
    pub total_principal: Decimal,
    pub final_adjustment: Decimal,
}

/// Validation, arithmetic, and bound errors produced by [`build_schedule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidPrincipal,
    InvalidRate,
    InvalidPeriods,
    InvalidRoundPlaces,
    Limit,
    Arithmetic(DecimalError),
}

impl From<DecimalError> for Error {
    fn from(err: DecimalError) -> Self {
        Self::Arithmetic(err)
    }
}

type Result<T> = std::result::Result<T, Error>;

fn tick(left: &mut usize) -> Result<()> {
    *left = left.checked_sub(1).ok_or(Error::Limit)?;
    Ok(())
}

fn decimal_pow(base: Decimal, exp: usize, left: &mut usize) -> Result<Decimal> {
    let mut result = Decimal::from(1);
    for _ in 0..exp {
        tick(left)?;
        result = result.checked_mul(base)?;
    }
    Ok(result)
}

/// Build a bounded fixed-rate amortization schedule using exact [`Decimal`] math.
///
/// - `principal` must be strictly positive.
/// - `period_rate` is the fractional rate per period (e.g. `0.01` for 1%) and must be `>= 0`.
/// - `periods` must be in `1..=limits.max_periods`.
/// - `round_places` must be in `0..=MAX_SCALE` (typically `2` for currency units).
/// - On the final installment, principal clears the remaining balance to exact zero and
///   `adjustment` records `final_payment - scheduled_payment`.
pub fn build_schedule(
    principal: Decimal,
    period_rate: Decimal,
    periods: usize,
    round_places: u32,
    limits: Limits,
) -> Result<Schedule> {
    if principal <= Decimal::ZERO {
        return Err(Error::InvalidPrincipal);
    }
    if period_rate.is_negative() {
        return Err(Error::InvalidRate);
    }
    if periods == 0 {
        return Err(Error::InvalidPeriods);
    }
    if periods > limits.max_periods {
        return Err(Error::Limit);
    }
    if round_places > u32::from(MAX_SCALE) {
        return Err(Error::InvalidRoundPlaces);
    }

    let mut left = limits.work;
    tick(&mut left)?;

    let periods_dec = Decimal::from(i64::try_from(periods).map_err(|_| Error::Limit)?);
    let scheduled_payment = if period_rate.is_zero() {
        principal.checked_div(periods_dec)?.round_to(round_places)?
    } else {
        let one = Decimal::from(1);
        let one_plus_r = one.checked_add(period_rate)?;
        let growth = decimal_pow(one_plus_r, periods, &mut left)?;
        let discount = one.checked_div(growth)?;
        let denom = one.checked_sub(discount)?;
        if denom <= Decimal::ZERO {
            return Err(Error::Arithmetic(DecimalError::DivisionByZero));
        }
        principal
            .checked_mul(period_rate)?
            .checked_div(denom)?
            .round_to(round_places)?
    };

    let mut rows = Vec::new();
    rows.try_reserve_exact(periods).map_err(|_| Error::Limit)?;

    let mut balance = principal;
    let mut total_paid = Decimal::ZERO;
    let mut total_interest = Decimal::ZERO;
    let mut total_principal = Decimal::ZERO;
    let mut final_adjustment = Decimal::ZERO;

    for period in 1..=periods {
        tick(&mut left)?;
        let interest = balance.checked_mul(period_rate)?.round_to(round_places)?;
        let (principal_paid, payment, remaining_balance, adjustment) = if period == periods {
            let p_paid = balance;
            let pay = p_paid.checked_add(interest)?;
            let adj = pay.checked_sub(scheduled_payment)?;
            (p_paid, pay, Decimal::ZERO, adj)
        } else {
            let raw_p = scheduled_payment.checked_sub(interest)?;
            let p_paid = if raw_p > balance { balance } else { raw_p };
            let pay = p_paid.checked_add(interest)?;
            let rem = balance.checked_sub(p_paid)?;
            let adj = pay.checked_sub(scheduled_payment)?;
            (p_paid, pay, rem, adj)
        };

        balance = remaining_balance;
        total_paid = total_paid.checked_add(payment)?;
        total_interest = total_interest.checked_add(interest)?;
        total_principal = total_principal.checked_add(principal_paid)?;
        if period == periods {
            final_adjustment = adjustment;
        }

        rows.push(InstallmentRow {
            period,
            payment,
            interest,
            principal: principal_paid,
            remaining_balance,
            adjustment,
        });
    }

    Ok(Schedule {
        scheduled_payment,
        rows,
        total_paid,
        total_interest,
        total_principal,
        final_adjustment,
    })
}
