#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsErrorKind {
    EmptyInput,
    InsufficientSample,
    InvalidQuantile,
    InvalidBinCount,
    Overflow,
    ItemLimitExceeded,
    BinLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsError {
    pub kind: StatsErrorKind,
    pub message: String,
}

impl StatsError {
    fn new(kind: StatsErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            StatsErrorKind::Overflow
                | StatsErrorKind::ItemLimitExceeded
                | StatsErrorKind::BinLimitExceeded
                | StatsErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsLimits {
    pub max_items: usize,
    pub max_bins: usize,
    pub max_steps: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Histogram {
    pub min: i128,
    pub max: i128,
    pub bins: Vec<usize>,
}

fn check_items(data: &[i128], limits: StatsLimits) -> Result<usize, StatsError> {
    if data.len() > limits.max_items {
        return Err(StatsError::new(
            StatsErrorKind::ItemLimitExceeded,
            format!(
                "item count {} exceeded max_items ({})",
                data.len(),
                limits.max_items
            ),
        ));
    }
    Ok(data.len())
}

fn charge_steps(steps: &mut usize, add: usize, limits: StatsLimits) -> Result<(), StatsError> {
    *steps = steps.checked_add(add).ok_or_else(|| {
        StatsError::new(StatsErrorKind::StepLimitExceeded, "step counter overflow")
    })?;
    if *steps > limits.max_steps {
        return Err(StatsError::new(
            StatsErrorKind::StepLimitExceeded,
            format!("statistics exceeded max_steps ({})", limits.max_steps),
        ));
    }
    Ok(())
}

fn sort_cost(n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let log2 = (usize::BITS - (n - 1).leading_zeros()) as usize;
    n.saturating_mul(log2)
}

fn div_round_half_away_from_zero(num: i128, den: i128) -> Result<i128, StatsError> {
    if den == 0 {
        return Err(StatsError::new(
            StatsErrorKind::Overflow,
            "division by zero",
        ));
    }
    let neg = (num < 0) ^ (den < 0);
    let an = num.unsigned_abs();
    let ad = den.unsigned_abs();
    let q = an / ad;
    let r = an % ad;
    let rounded = if r.checked_mul(2).is_some_and(|d| d >= ad) {
        q.checked_add(1)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "rounding overflow"))?
    } else {
        q
    };
    let signed = i128::try_from(rounded)
        .map_err(|_| StatsError::new(StatsErrorKind::Overflow, "result overflow"))?;
    Ok(if neg && rounded != 0 { -signed } else { signed })
}

pub fn count(data: &[i128], limits: StatsLimits) -> Result<usize, StatsError> {
    check_items(data, limits)
}

pub fn sum(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    let mut acc = 0i128;
    let mut steps = 0usize;
    for &x in data {
        charge_steps(&mut steps, 1, limits)?;
        acc = acc
            .checked_add(x)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "sum overflow"))?;
    }
    Ok(acc)
}

pub fn min_max(data: &[i128], limits: StatsLimits) -> Result<(i128, i128), StatsError> {
    check_items(data, limits)?;
    let (&first, rest) = data.split_first().ok_or_else(|| {
        StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute min/max of empty data",
        )
    })?;
    let mut lo = first;
    let mut hi = first;
    let mut steps = 0usize;
    for &x in rest {
        charge_steps(&mut steps, 1, limits)?;
        if x < lo {
            lo = x;
        }
        if x > hi {
            hi = x;
        }
    }
    Ok((lo, hi))
}

pub fn mean_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute mean of empty data",
        ));
    }
    let s = sum(data, limits)?;
    let scaled = s
        .checked_mul(100)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "mean scaling overflow"))?;
    div_round_half_away_from_zero(scaled, data.len() as i128)
}

pub fn median_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute median of empty data",
        ));
    }
    let mut steps = 0usize;
    charge_steps(&mut steps, sort_cost(data.len()), limits)?;
    let mut sorted = data.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
            .checked_mul(100)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "median overflow"))
    } else {
        let pair = sorted[n / 2 - 1]
            .checked_add(sorted[n / 2])
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "median overflow"))?;
        pair.checked_mul(50)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "median scaling overflow"))
    }
}

fn variance_numerator(data: &[i128], limits: StatsLimits) -> Result<(i128, i128), StatsError> {
    let n = data.len() as i128;
    let mut s = 0i128;
    let mut s2 = 0i128;
    let mut steps = 0usize;
    for &x in data {
        charge_steps(&mut steps, 1, limits)?;
        s = s
            .checked_add(x)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "sum overflow"))?;
        let sq = x
            .checked_mul(x)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "square overflow"))?;
        s2 = s2
            .checked_add(sq)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "sum of squares overflow"))?;
    }
    let ns2 = n
        .checked_mul(s2)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance numerator overflow"))?;
    let ss = s
        .checked_mul(s)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance numerator overflow"))?;
    let num = ns2
        .checked_sub(ss)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance numerator overflow"))?;
    Ok((num, n))
}

pub fn variance_population_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute population variance of empty data",
        ));
    }
    let (num, n) = variance_numerator(data, limits)?;
    let scaled = num
        .checked_mul(100)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance scaling overflow"))?;
    let den = n.checked_mul(n).ok_or_else(|| {
        StatsError::new(StatsErrorKind::Overflow, "variance denominator overflow")
    })?;
    div_round_half_away_from_zero(scaled, den)
}

pub fn variance_sample_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.len() < 2 {
        return Err(StatsError::new(
            StatsErrorKind::InsufficientSample,
            "sample variance requires at least 2 elements",
        ));
    }
    let (num, n) = variance_numerator(data, limits)?;
    let scaled = num.checked_mul(100).ok_or_else(|| {
        StatsError::new(StatsErrorKind::Overflow, "sample variance scaling overflow")
    })?;
    let den = n.checked_mul(n - 1).ok_or_else(|| {
        StatsError::new(
            StatsErrorKind::Overflow,
            "sample variance denominator overflow",
        )
    })?;
    div_round_half_away_from_zero(scaled, den)
}

pub fn quantile_nearest_rank(
    data: &[i128],
    percent: u8,
    limits: StatsLimits,
) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute quantile of empty data",
        ));
    }
    if percent == 0 || percent > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidQuantile,
            "quantile percent must be in 1..=100",
        ));
    }
    let mut steps = 0usize;
    charge_steps(&mut steps, sort_cost(data.len()), limits)?;
    let mut sorted = data.to_vec();
    sorted.sort_unstable();
    let rank = ((percent as usize) * sorted.len()).div_ceil(100);
    Ok(sorted[rank.saturating_sub(1)])
}

pub fn histogram(
    data: &[i128],
    bin_count: usize,
    limits: StatsLimits,
) -> Result<Histogram, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot build histogram of empty data",
        ));
    }
    if bin_count == 0 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidBinCount,
            "bin_count must be greater than zero",
        ));
    }
    if bin_count > limits.max_bins {
        return Err(StatsError::new(
            StatsErrorKind::BinLimitExceeded,
            format!(
                "bin_count {bin_count} exceeded max_bins ({})",
                limits.max_bins
            ),
        ));
    }
    let (lo, hi) = min_max(data, limits)?;
    let mut bins = vec![0usize; bin_count];
    let span = hi
        .checked_sub(lo)
        .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "histogram span overflow"))?;
    let mut steps = 0usize;
    for &x in data {
        charge_steps(&mut steps, 1, limits)?;
        let idx = if span == 0 {
            0
        } else {
            let pos = x.checked_sub(lo).ok_or_else(|| {
                StatsError::new(StatsErrorKind::Overflow, "histogram offset overflow")
            })?;
            let num = pos.checked_mul(bin_count as i128).ok_or_else(|| {
                StatsError::new(StatsErrorKind::Overflow, "histogram bucket overflow")
            })?;
            let raw = (num / span) as usize;
            raw.min(bin_count - 1)
        };
        bins[idx] += 1;
    }
    Ok(Histogram {
        min: lo,
        max: hi,
        bins,
    })
}
