#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactNumber {
    pub unscaled: i128,
    pub scale: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathErrorKind {
    FractionalValue,
    DivisionByZero,
    ArithmeticOverflow,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathError {
    pub kind: MathErrorKind,
    pub message: String,
}

impl MathError {
    fn new(kind: MathErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            MathErrorKind::ArithmeticOverflow | MathErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MathLimits {
    pub max_steps: usize,
}

fn require_whole_int(n: ExactNumber) -> Result<i128, MathError> {
    if n.scale == 0 {
        return Ok(n.unscaled);
    }
    let mut v = n.unscaled;
    for _ in 0..n.scale {
        if v % 10 != 0 {
            return Err(MathError::new(
                MathErrorKind::FractionalValue,
                "fractional decimal values are not allowed in integer math",
            ));
        }
        v /= 10;
    }
    Ok(v)
}

fn checked_abs_i128(n: i128) -> Result<i128, MathError> {
    n.checked_abs().ok_or_else(|| {
        MathError::new(
            MathErrorKind::ArithmeticOverflow,
            "integer magnitude overflow (minimum signed integer)",
        )
    })
}

// Charge each Euclidean division before performing it. The existing synthetic
// API supplies a per-call meter; source-level callers supply the run-wide meter.
fn local_meter(limits: MathLimits) -> impl FnMut() -> Result<(), MathError> {
    let mut remaining = limits.max_steps;
    move || {
        remaining = remaining.checked_sub(1).ok_or_else(|| {
            MathError::new(
                MathErrorKind::StepLimitExceeded,
                format!("gcd exceeded max_steps ({})", limits.max_steps),
            )
        })?;
        Ok(())
    }
}

pub fn gcd(a: ExactNumber, b: ExactNumber, limits: MathLimits) -> Result<i128, MathError> {
    gcd_metered(a, b, local_meter(limits))
}

pub fn gcd_metered(
    a: ExactNumber,
    b: ExactNumber,
    mut tick: impl FnMut() -> Result<(), MathError>,
) -> Result<i128, MathError> {
    let mut x = checked_abs_i128(require_whole_int(a)?)?;
    let mut y = checked_abs_i128(require_whole_int(b)?)?;
    while y != 0 {
        tick()?;
        let r = x % y;
        x = y;
        y = r;
    }
    Ok(x)
}

pub fn lcm(a: ExactNumber, b: ExactNumber, limits: MathLimits) -> Result<i128, MathError> {
    lcm_metered(a, b, local_meter(limits))
}

pub fn lcm_metered(
    a: ExactNumber,
    b: ExactNumber,
    tick: impl FnMut() -> Result<(), MathError>,
) -> Result<i128, MathError> {
    let x = checked_abs_i128(require_whole_int(a)?)?;
    let y = checked_abs_i128(require_whole_int(b)?)?;
    if x == 0 || y == 0 {
        return Ok(0);
    }
    let g = gcd_metered(
        ExactNumber {
            unscaled: x,
            scale: 0,
        },
        ExactNumber {
            unscaled: y,
            scale: 0,
        },
        tick,
    )?;
    (x / g).checked_mul(y).ok_or_else(|| {
        MathError::new(
            MathErrorKind::ArithmeticOverflow,
            "lcm multiplication overflow",
        )
    })
}

pub fn is_divisible(a: ExactNumber, b: ExactNumber) -> Result<bool, MathError> {
    let x = require_whole_int(a)?;
    let y = require_whole_int(b)?;
    if y == 0 {
        return Err(MathError::new(
            MathErrorKind::DivisionByZero,
            "divisor cannot be zero",
        ));
    }
    Ok(x % y == 0)
}
