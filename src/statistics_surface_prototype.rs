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

fn tick(steps: &mut usize, limits: StatsLimits) -> Result<(), StatsError> {
    *steps = steps.checked_add(1).ok_or_else(|| {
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

pub fn count(data: &[i128], limits: StatsLimits) -> Result<usize, StatsError> {
    check_items(data, limits)
}

pub fn sum(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    let mut acc = 0i128;
    let mut steps = 0usize;
    for &x in data {
        tick(&mut steps, limits)?;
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
        tick(&mut steps, limits)?;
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
    Ok(scaled / (data.len() as i128))
}

pub fn median_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute median of empty data",
        ));
    }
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

pub fn variance_population_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute population variance of empty data",
        ));
    }
    let m100 = mean_x100(data, limits)?;
    let mut acc = 0i128;
    let mut steps = 0usize;
    for &x in data {
        tick(&mut steps, limits)?;
        let diff = x
            .checked_mul(100)
            .and_then(|v| v.checked_sub(m100))
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance diff overflow"))?;
        let sq = diff
            .checked_mul(diff)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance square overflow"))?;
        acc = acc
            .checked_add(sq)
            .ok_or_else(|| StatsError::new(StatsErrorKind::Overflow, "variance sum overflow"))?;
    }
    Ok(acc / (data.len() as i128 * 100))
}

pub fn variance_sample_x100(data: &[i128], limits: StatsLimits) -> Result<i128, StatsError> {
    check_items(data, limits)?;
    if data.len() < 2 {
        return Err(StatsError::new(
            StatsErrorKind::InsufficientSample,
            "sample variance requires at least 2 elements",
        ));
    }
    let pop_num = variance_population_x100(data, limits)?
        .checked_mul(data.len() as i128)
        .ok_or_else(|| {
            StatsError::new(StatsErrorKind::Overflow, "sample variance scaling overflow")
        })?;
    Ok(pop_num / ((data.len() - 1) as i128))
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
        tick(&mut steps, limits)?;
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
