//! An isolated fraction model. No implicit conversion or parser changes.
#![forbid(unsafe_code)]
use std::cmp::Ordering;
use vilok::decimal::{Decimal, MAX_SCALE};
#[derive(Copy, Clone)]
pub struct Limits {
    pub magnitude: u64,
    pub places: u8,
}
#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    ZeroDenominator,
    Range,
    Limit,
    NumberRange,
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct Fraction {
    n: i64,
    d: i64,
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a
}
impl Fraction {
    fn checked(n: i128, d: i128, l: Limits) -> Result<Self> {
        if d == 0 {
            return Err(Error::ZeroDenominator);
        }
        let g = gcd(n, d);
        let sign = if d < 0 { -1 } else { 1 };
        let n = n / g * sign;
        let d = d / g * sign;
        let n = i64::try_from(n).map_err(|_| Error::Range)?;
        let d = i64::try_from(d).map_err(|_| Error::Range)?;
        let value = Self { n, d };
        value.within(l)?;
        Ok(value)
    }
    fn within(self, l: Limits) -> Result<()> {
        if self.n.unsigned_abs() > l.magnitude || self.d.unsigned_abs() > l.magnitude {
            Err(Error::Limit)
        } else {
            Ok(())
        }
    }
    pub fn new(n: i64, d: i64, l: Limits) -> Result<Self> {
        Self::checked(n.into(), d.into(), l)
    }
    pub fn parts(self) -> (i64, i64) {
        (self.n, self.d)
    }
    fn sum(self, b: Self, l: Limits, subtract: bool) -> Result<Self> {
        self.within(l)?;
        b.within(l)?;
        let (n, d) = (i128::from(self.n), i128::from(self.d));
        let (m, e) = (i128::from(b.n), i128::from(b.d));
        let g = gcd(d, e);
        let left = n * (e / g);
        let right = m * (d / g);
        Self::checked(
            if subtract { left - right } else { left + right },
            (d / g) * e,
            l,
        )
    }
    pub fn add(self, b: Self, l: Limits) -> Result<Self> {
        self.sum(b, l, false)
    }
    pub fn sub(self, b: Self, l: Limits) -> Result<Self> {
        self.sum(b, l, true)
    }
    fn product(self, b: Self, l: Limits, divide: bool) -> Result<Self> {
        self.within(l)?;
        b.within(l)?;
        let (n, d) = (i128::from(self.n), i128::from(self.d));
        let (mut m, mut e) = (i128::from(b.n), i128::from(b.d));
        if divide {
            if m == 0 {
                return Err(Error::ZeroDenominator);
            }
            std::mem::swap(&mut m, &mut e)
        }
        let x = gcd(n, e);
        let y = gcd(m, d);
        Self::checked((n / x) * (m / y), (d / y) * (e / x), l)
    }
    pub fn mul(self, b: Self, l: Limits) -> Result<Self> {
        self.product(b, l, false)
    }
    pub fn div(self, b: Self, l: Limits) -> Result<Self> {
        self.product(b, l, true)
    }
    pub fn number(self, places: u8, l: Limits) -> Result<Decimal> {
        self.within(l)?;
        if places > l.places || places > MAX_SCALE {
            return Err(Error::Limit);
        }
        let pow = 10u128.pow(u32::from(places));
        let scaled = u128::from(self.n.unsigned_abs()) * pow;
        let den = self.d as u128;
        let q = scaled / den;
        let r = scaled % den;
        let rounded = q + u128::from(r >= den - r);
        let sign = if self.n < 0 && rounded != 0 { "-" } else { "" };
        let whole = rounded / pow;
        let text = if places == 0 {
            format!("{sign}{whole}")
        } else {
            format!(
                "{sign}{whole}.{:0width$}",
                rounded % pow,
                width = usize::from(places)
            )
        };
        Decimal::parse(&text).map_err(|_| Error::NumberRange)
    }
}
impl Ord for Fraction {
    fn cmp(&self, b: &Self) -> Ordering {
        (i128::from(self.n) * i128::from(b.d)).cmp(&(i128::from(b.n) * i128::from(self.d)))
    }
}
impl PartialOrd for Fraction {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
