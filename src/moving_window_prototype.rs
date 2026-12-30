use vilok::decimal::{Decimal, DecimalError};

/// Maximum number of elements accepted by moving-window aggregate helpers.
pub const MAX_WINDOW_VALUES: usize = 10_000;

/// Explicit rounding rule for moving averages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovingAverageRounding {
    /// Round half away from zero to `places` decimal places using `Decimal::round_to`.
    HalfUp(u32),
    /// Return the quotient from `Decimal::checked_div` (rounded half away from zero at
    /// up to `DIVISION_SCALE` = 10 decimal places).
    DivisionScale,
}

/// Errors returned by bounded moving-window aggregate helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    EmptyInput,
    InvalidWindowLength(usize),
    WindowExceedsInput { window: usize, len: usize },
    TooManyValues { len: usize, max: usize },
    Arithmetic(DecimalError),
}

impl From<DecimalError> for WindowError {
    fn from(err: DecimalError) -> Self {
        Self::Arithmetic(err)
    }
}

fn validate_series(values: &[Decimal]) -> Result<(), WindowError> {
    if values.is_empty() {
        return Err(WindowError::EmptyInput);
    }
    if values.len() > MAX_WINDOW_VALUES {
        return Err(WindowError::TooManyValues {
            len: values.len(),
            max: MAX_WINDOW_VALUES,
        });
    }
    Ok(())
}

fn validate_window(values: &[Decimal], window: usize) -> Result<(), WindowError> {
    validate_series(values)?;
    if window == 0 {
        return Err(WindowError::InvalidWindowLength(window));
    }
    if window > values.len() {
        return Err(WindowError::WindowExceedsInput {
            window,
            len: values.len(),
        });
    }
    Ok(())
}

/// Compute exact sliding sums of length `window` over `values`.
pub fn sliding_sums(values: &[Decimal], window: usize) -> Result<Vec<Decimal>, WindowError> {
    validate_window(values, window)?;
    let mut out = Vec::with_capacity(values.len() - window + 1);
    let mut acc = Decimal::parse("0")?;
    for v in &values[..window] {
        acc = acc.checked_add(*v)?;
    }
    out.push(acc);
    for i in window..values.len() {
        acc = acc
            .checked_sub(values[i - window])?
            .checked_add(values[i])?;
        out.push(acc);
    }
    Ok(out)
}

/// Compute exact moving averages of length `window` over `values` with explicit rounding.
pub fn moving_averages(
    values: &[Decimal],
    window: usize,
    rounding: MovingAverageRounding,
) -> Result<Vec<Decimal>, WindowError> {
    let sums = sliding_sums(values, window)?;
    let divisor = Decimal::parse(&window.to_string())?;
    let mut out = Vec::with_capacity(sums.len());
    for sum in sums {
        let avg = sum.checked_div(divisor)?;
        let rounded = match rounding {
            MovingAverageRounding::HalfUp(places) => avg.round_to(places)?,
            MovingAverageRounding::DivisionScale => avg,
        };
        out.push(rounded);
    }
    Ok(out)
}

/// Compute exact cumulative (prefix) sums over `values`.
pub fn cumulative_sums(values: &[Decimal]) -> Result<Vec<Decimal>, WindowError> {
    validate_series(values)?;
    let mut out = Vec::with_capacity(values.len());
    let mut acc = Decimal::parse("0")?;
    for v in values {
        acc = acc.checked_add(*v)?;
        out.push(acc);
    }
    Ok(out)
}
