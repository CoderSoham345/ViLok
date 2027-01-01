//! Isolated prototype for bounded exact polynomial interpolation from distinct rational
//! sample points (#462). Separate from #388 root bracketing.
//!
//! No new syntax, dependencies, I/O, floating point, or unsafe code.
#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "rational_fraction_prototype.rs"]
mod rational_fraction_prototype;

pub use rational_fraction_prototype::{Error as FractionError, Fraction, Limits as FractionLimits};

use std::fmt;

/// Fixed upper bound on sample points that callers cannot raise.
pub const MAX_POINTS: usize = 64;

/// Resource limits for polynomial interpolation and evaluation.
#[derive(Copy, Clone)]
pub struct Limits {
    /// Maximum number of sample points accepted by `interpolate`, further capped by `MAX_POINTS`.
    pub max_points: usize,
    /// Maximum exact Fraction arithmetic operations (`add`, `sub`, `mul`, `div`).
    pub max_work: usize,
    /// Magnitude and decimal-place bounds forwarded to `Fraction`.
    pub fraction: FractionLimits,
}

/// Plain-English errors returned by polynomial interpolation and evaluation.
#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    EmptyPoints,
    TooManyPoints {
        count: usize,
        limit: usize,
    },
    DuplicateX {
        x: Fraction,
    },
    WorkLimit {
        needed: usize,
        allowed: usize,
    },
    Arithmetic(FractionError),
    VerificationFailed {
        x: Fraction,
        expected: Fraction,
        actual: Fraction,
    },
}

impl From<FractionError> for Error {
    fn from(error: FractionError) -> Self {
        Self::Arithmetic(error)
    }
}

fn write_fraction(f: &mut fmt::Formatter<'_>, value: Fraction) -> fmt::Result {
    let (n, d) = value.parts();
    if d == 1 {
        write!(f, "{n}")
    } else {
        write!(f, "{n}/{d}")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPoints => write!(f, "at least one sample point is required"),
            Self::TooManyPoints { count, limit } => {
                write!(
                    f,
                    "got {count} sample points, exceeding the limit of {limit}"
                )
            }
            Self::DuplicateX { x } => {
                write!(f, "duplicate x coordinate ")?;
                write_fraction(f, *x)
            }
            Self::WorkLimit { needed, allowed } => {
                write!(
                    f,
                    "operation needs {needed} arithmetic steps, exceeding the work limit of {allowed}"
                )
            }
            Self::Arithmetic(FractionError::ZeroDenominator) => {
                write!(f, "exact arithmetic failed because a denominator was zero")
            }
            Self::Arithmetic(FractionError::Range) => {
                write!(
                    f,
                    "exact arithmetic failed because a numerator or denominator did not fit in a signed 64-bit integer"
                )
            }
            Self::Arithmetic(FractionError::Limit) => {
                write!(
                    f,
                    "exact arithmetic failed because a fraction exceeded the configured magnitude limit"
                )
            }
            Self::Arithmetic(FractionError::NumberRange) => {
                write!(
                    f,
                    "exact arithmetic failed because a value was outside the supported decimal range"
                )
            }
            Self::VerificationFailed {
                x,
                expected,
                actual,
            } => {
                write!(f, "verification failed at x = ")?;
                write_fraction(f, *x)?;
                write!(f, ": expected ")?;
                write_fraction(f, *expected)?;
                write!(f, ", got ")?;
                write_fraction(f, *actual)
            }
        }
    }
}

impl std::error::Error for Error {}

/// Exact polynomial stored from the constant term up (`c_0 + c_1*x + ... + c_d*x^d`).
/// Trailing zero coefficients are removed, except that the zero polynomial is kept as `[0]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Polynomial {
    coefficients: Vec<Fraction>,
}

impl Polynomial {
    /// Coefficients ordered from the constant term up.
    pub fn coefficients(&self) -> &[Fraction] {
        &self.coefficients
    }

    /// Polynomial degree (`0` for constants, including the zero polynomial).
    pub fn degree(&self) -> usize {
        self.coefficients.len() - 1
    }

    /// Evaluates the polynomial at `x` using Horner's method under the given limits.
    pub fn evaluate(&self, x: Fraction, limits: Limits) -> Result<Fraction, Error> {
        let needed = evaluate_work(self.degree()).unwrap_or(usize::MAX);
        if needed > limits.max_work {
            return Err(Error::WorkLimit {
                needed,
                allowed: limits.max_work,
            });
        }

        let rat = limits.fraction;
        let x = check_fraction(x, rat)?;
        for &coeff in &self.coefficients {
            check_fraction(coeff, rat)?;
        }

        eval_horner(&self.coefficients, x, rat)
    }
}

fn check_fraction(value: Fraction, limits: FractionLimits) -> Result<Fraction, Error> {
    let (n, d) = value.parts();
    Fraction::new(n, d, limits).map_err(Error::from)
}

fn interpolate_work(n: usize) -> Option<usize> {
    let pairs = n.checked_mul(n.checked_sub(1)?)? / 2;
    pairs.checked_mul(9)
}

fn evaluate_work(degree: usize) -> Option<usize> {
    degree.checked_mul(2)
}

fn eval_horner(coeffs: &[Fraction], x: Fraction, rat: FractionLimits) -> Result<Fraction, Error> {
    let Some(&leading) = coeffs.last() else {
        return Err(Error::EmptyPoints);
    };
    let mut acc = leading;
    for &coeff in coeffs.iter().rev().skip(1) {
        acc = acc.mul(x, rat)?;
        acc = acc.add(coeff, rat)?;
    }
    Ok(acc)
}

/// Builds the unique lowest-degree polynomial passing exactly through all sample points.
///
/// Sorts a copy of `points` by `x` so results and errors do not depend on input order.
/// Uses in-place Newton divided differences, in-place Horner expansion to monomial
/// coefficients (constant term first), and exact re-evaluation at every sample point.
pub fn interpolate(points: &[(Fraction, Fraction)], limits: Limits) -> Result<Polynomial, Error> {
    if points.is_empty() {
        return Err(Error::EmptyPoints);
    }

    let n = points.len();
    let point_limit = limits.max_points.min(MAX_POINTS);
    if n > point_limit {
        return Err(Error::TooManyPoints {
            count: n,
            limit: point_limit,
        });
    }

    let needed = interpolate_work(n).unwrap_or(usize::MAX);
    if needed > limits.max_work {
        return Err(Error::WorkLimit {
            needed,
            allowed: limits.max_work,
        });
    }

    let rat = limits.fraction;
    let mut sorted = Vec::with_capacity(n);
    for &(x, y) in points {
        let x = check_fraction(x, rat)?;
        let y = check_fraction(y, rat)?;
        sorted.push((x, y));
    }

    sorted.sort_by_key(|a| a.0);
    for pair in sorted.windows(2) {
        if pair[0].0 == pair[1].0 {
            return Err(Error::DuplicateX { x: pair[0].0 });
        }
    }

    // Phase 1: Newton divided differences, updated in place.
    // 3 * n * (n - 1) / 2 Fraction ops (sub, sub, div per inner step).
    let mut coeffs: Vec<Fraction> = sorted.iter().map(|&(_, y)| y).collect();
    for j in 1..n {
        for i in (j..n).rev() {
            let num = coeffs[i].sub(coeffs[i - 1], rat)?;
            let den = sorted[i].0.sub(sorted[i - j].0, rat)?;
            coeffs[i] = num.div(den, rat)?;
        }
    }

    // Phase 2: In-place expansion from Newton form to monomial coefficients (constant term first).
    // Only existing terms are updated; no operations are skipped for zero runtime values.
    // n * (n - 1) Fraction ops (mul, sub per inner step).
    for k in (0..n - 1).rev() {
        let x_k = sorted[k].0;
        for i in k..n - 1 {
            let product = x_k.mul(coeffs[i + 1], rat)?;
            coeffs[i] = coeffs[i].sub(product, rat)?;
        }
    }

    // Phase 3: Re-evaluate at every sample point before trimming trailing zeros.
    // 2 * n * (n - 1) Fraction ops (mul, add per Horner step).
    for &(x, expected) in &sorted {
        let actual = eval_horner(&coeffs, x, rat)?;
        if actual != expected {
            return Err(Error::VerificationFailed {
                x,
                expected,
                actual,
            });
        }
    }

    while coeffs.len() > 1 {
        if coeffs.last().is_some_and(|c| c.parts().0 == 0) {
            coeffs.pop();
        } else {
            break;
        }
    }

    Ok(Polynomial {
        coefficients: coeffs,
    })
}
