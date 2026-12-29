#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimalValue {
    pub scaled: i128,
    pub scale: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathErrorKind {
    FractionalOperand,
    DivisionByZero,
    Overflow,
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
            MathErrorKind::Overflow | MathErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MathLimits {
    pub max_steps: usize,
}

fn tick(steps: &mut usize, limits: MathLimits) -> Result<(), MathError> {
    *steps = steps
        .checked_add(1)
        .ok_or_else(|| MathError::new(MathErrorKind::StepLimitExceeded, "step counter overflow"))?;
    if *steps > limits.max_steps {
        return Err(MathError::new(
            MathErrorKind::StepLimitExceeded,
            format!("operation exceeded max_steps ({})", limits.max_steps),
        ));
    }
    Ok(())
}

pub fn require_whole(d: DecimalValue) -> Result<i128, MathError> {
    if d.scale == 0 {
        return Ok(d.scaled);
    }
    let factor = 10i128
        .checked_pow(d.scale)
        .ok_or_else(|| MathError::new(MathErrorKind::Overflow, "decimal scale overflow"))?;
    if d.scaled % factor != 0 {
        return Err(MathError::new(
            MathErrorKind::FractionalOperand,
            "operand must be a whole number",
        ));
    }
    Ok(d.scaled / factor)
}

fn checked_abs(n: i128) -> Result<i128, MathError> {
    n.checked_abs().ok_or_else(|| {
        MathError::new(
            MathErrorKind::Overflow,
            "integer overflow taking absolute value",
        )
    })
}

pub fn gcd(a: DecimalValue, b: DecimalValue, limits: MathLimits) -> Result<i128, MathError> {
    let mut x = checked_abs(require_whole(a)?)?;
    let mut y = checked_abs(require_whole(b)?)?;
    let mut steps = 0usize;
    while y != 0 {
        tick(&mut steps, limits)?;
        let r = x % y;
        x = y;
        y = r;
    }
    Ok(x)
}

pub fn lcm(a: DecimalValue, b: DecimalValue, limits: MathLimits) -> Result<i128, MathError> {
    let x = checked_abs(require_whole(a)?)?;
    let y = checked_abs(require_whole(b)?)?;
    if x == 0 || y == 0 {
        return Ok(0);
    }
    let g = gcd(
        DecimalValue {
            scaled: x,
            scale: 0,
        },
        DecimalValue {
            scaled: y,
            scale: 0,
        },
        limits,
    )?;
    (x / g)
        .checked_mul(y)
        .ok_or_else(|| MathError::new(MathErrorKind::Overflow, "lcm overflow"))
}

pub fn sign(n: DecimalValue) -> Result<i8, MathError> {
    let v = require_whole(n)?;
    Ok(if v < 0 {
        -1
    } else if v > 0 {
        1
    } else {
        0
    })
}

pub fn is_divisible(a: DecimalValue, b: DecimalValue) -> Result<bool, MathError> {
    let x = require_whole(a)?;
    let y = require_whole(b)?;
    if y == 0 {
        return Err(MathError::new(
            MathErrorKind::DivisionByZero,
            "cannot check divisibility by zero",
        ));
    }
    Ok(x.checked_rem(y)
        .ok_or_else(|| MathError::new(MathErrorKind::Overflow, "remainder overflow"))?
        == 0)
}

pub fn is_even(n: DecimalValue) -> Result<bool, MathError> {
    Ok(require_whole(n)? % 2 == 0)
}

pub fn is_odd(n: DecimalValue) -> Result<bool, MathError> {
    Ok(require_whole(n)? % 2 != 0)
}
