#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub unscaled: i128,
    pub scale: u32,
}

impl Decimal {
    pub fn normalize(mut self) -> Self {
        while self.scale > 0 && self.unscaled % 10 == 0 {
            self.unscaled /= 10;
            self.scale -= 1;
        }
        if self.unscaled == 0 {
            self.scale = 0;
        }
        self
    }
    pub fn cmp_exact(self, other: Self) -> Result<std::cmp::Ordering, StatsError> {
        let (a, b) = align(self, other)?;
        Ok(a.cmp(&b))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsErrorKind {
    EmptyInput,
    InvalidPercentile,
    ArithmeticOverflow,
    ItemLimitExceeded,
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
            StatsErrorKind::ArithmeticOverflow
                | StatsErrorKind::ItemLimitExceeded
                | StatsErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsLimits {
    pub max_items: usize,
    pub max_steps: usize,
}

fn align(a: Decimal, b: Decimal) -> Result<(i128, i128), StatsError> {
    let (mut x, mut sx) = (a.unscaled, a.scale);
    let (mut y, mut sy) = (b.unscaled, b.scale);
    while sx < sy {
        x = x.checked_mul(10).ok_or_else(|| {
            StatsError::new(
                StatsErrorKind::ArithmeticOverflow,
                "decimal alignment overflow",
            )
        })?;
        sx += 1;
    }
    while sy < sx {
        y = y.checked_mul(10).ok_or_else(|| {
            StatsError::new(
                StatsErrorKind::ArithmeticOverflow,
                "decimal alignment overflow",
            )
        })?;
        sy += 1;
    }
    Ok((x, y))
}

fn sorted_copy(values: &[Decimal], limits: StatsLimits) -> Result<Vec<Decimal>, StatsError> {
    if values.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute statistic on an empty list",
        ));
    }
    if values.len() > limits.max_items {
        return Err(StatsError::new(
            StatsErrorKind::ItemLimitExceeded,
            format!(
                "list length {} exceeds max_items ({})",
                values.len(),
                limits.max_items
            ),
        ));
    }
    let mut out: Vec<Decimal> = values.iter().map(|d| d.normalize()).collect();
    let mut steps = 0usize;
    for i in 1..out.len() {
        let mut j = i;
        while j > 0 {
            steps = steps.checked_add(1).ok_or_else(|| {
                StatsError::new(
                    StatsErrorKind::StepLimitExceeded,
                    "sort step counter overflow",
                )
            })?;
            if steps > limits.max_steps {
                return Err(StatsError::new(
                    StatsErrorKind::StepLimitExceeded,
                    format!("sort exceeded max_steps ({})", limits.max_steps),
                ));
            }
            if out[j - 1].cmp_exact(out[j])? == std::cmp::Ordering::Greater {
                out.swap(j - 1, j);
                j -= 1;
            } else {
                break;
            }
        }
    }
    Ok(out)
}

pub fn median(values: &[Decimal], limits: StatsLimits) -> Result<Decimal, StatsError> {
    let s = sorted_copy(values, limits)?;
    let n = s.len();
    if n % 2 == 1 {
        return Ok(s[n / 2]);
    }
    let (a, b) = align(s[n / 2 - 1], s[n / 2])?;
    let scale = s[n / 2 - 1].scale.max(s[n / 2].scale);
    let sum = a.checked_add(b).ok_or_else(|| {
        StatsError::new(
            StatsErrorKind::ArithmeticOverflow,
            "median addition overflow",
        )
    })?;
    if sum % 2 == 0 {
        Ok(Decimal {
            unscaled: sum / 2,
            scale,
        }
        .normalize())
    } else {
        let scaled = sum.checked_mul(5).ok_or_else(|| {
            StatsError::new(
                StatsErrorKind::ArithmeticOverflow,
                "median scaling overflow",
            )
        })?;
        Ok(Decimal {
            unscaled: scaled,
            scale: scale + 1,
        }
        .normalize())
    }
}

pub fn mode(values: &[Decimal], limits: StatsLimits) -> Result<Vec<Decimal>, StatsError> {
    let s = sorted_copy(values, limits)?;
    let mut best_count = 0usize;
    let mut cur_count = 1usize;
    let mut modes = Vec::new();
    for i in 1..=s.len() {
        if i < s.len() && s[i] == s[i - 1] {
            cur_count += 1;
        } else {
            if cur_count > best_count {
                best_count = cur_count;
                modes.clear();
                modes.push(s[i - 1]);
            } else if cur_count == best_count {
                modes.push(s[i - 1]);
            }
            cur_count = 1;
        }
    }
    Ok(modes)
}

pub fn range(values: &[Decimal], limits: StatsLimits) -> Result<Decimal, StatsError> {
    let s = sorted_copy(values, limits)?;
    let (min_v, max_v) = align(s[0], s[s.len() - 1])?;
    let scale = s[0].scale.max(s[s.len() - 1].scale);
    let diff = max_v.checked_sub(min_v).ok_or_else(|| {
        StatsError::new(
            StatsErrorKind::ArithmeticOverflow,
            "range subtraction overflow",
        )
    })?;
    Ok(Decimal {
        unscaled: diff,
        scale,
    }
    .normalize())
}

pub fn percentile(values: &[Decimal], p: u32, limits: StatsLimits) -> Result<Decimal, StatsError> {
    if p > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidPercentile,
            format!("percentile {p} out of bounds: expected 0..=100"),
        ));
    }
    let s = sorted_copy(values, limits)?;
    if p == 0 {
        return Ok(s[0]);
    }
    let num = (p as u128).checked_mul(s.len() as u128).ok_or_else(|| {
        StatsError::new(
            StatsErrorKind::ArithmeticOverflow,
            "percentile rank overflow",
        )
    })?;
    let rank = num.div_ceil(100) as usize;
    Ok(s[rank.saturating_sub(1).min(s.len() - 1)])
}

/// Quartiles and interquartile range from [`quartiles`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quartiles {
    pub first: Decimal,
    pub median: Decimal,
    pub third: Decimal,
    pub interquartile_range: Decimal,
}

fn overflow(message: &str) -> StatsError {
    StatsError::new(StatsErrorKind::ArithmeticOverflow, message)
}

/// Exact interpolated quantile of an already sorted, non-empty sample.
///
/// Rule (proposal for #386, not approved syntax): linear interpolation
/// between closest ranks, the "type 7" convention. For percentile `p`
/// (an integer in `0..=100`, matching [`percentile`]) and `n` sorted
/// values, the zero-based rank is `h = (n - 1) * p / 100`. With
/// `lo = floor(h)` and `r = (n - 1) * p mod 100`, the result is
/// `x[lo] + (r / 100) * (x[lo + 1] - x[lo])`, or `x[n - 1]` when
/// `p == 100`.
///
/// Precision: the percentile input is a whole percent. The result is
/// exact, with no rounding at all: aligning the two neighbouring values
/// to a common scale `s` makes the result an integer count of
/// `10^-(s + 2)`, so it is returned as a normalized [`Decimal`] whose
/// scale is at most `s + 2`. All intermediates are checked `i128`
/// operations; overflow fails atomically as uncatchable. No binary
/// floating point is used anywhere.
///
/// This differs from [`percentile`], which keeps the approved
/// nearest-rank rule and always returns an element of the sample. At
/// `p == 50` this quantile agrees with [`median`].
fn quantile_sorted(s: &[Decimal], p: u32) -> Result<Decimal, StatsError> {
    if p > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidPercentile,
            format!("percentile {p} out of bounds: expected 0..=100"),
        ));
    }
    let n = s.len();
    if p == 0 || n == 1 {
        return Ok(s[0]);
    }
    if p == 100 {
        return Ok(s[n - 1]);
    }
    // h = (n - 1) * p / 100, kept as lo + r / 100 with 0 <= r < 100.
    // n is bounded by StatsLimits::max_items before sorting, and p <= 99
    // here, so this product cannot overflow usize on any target where
    // the sample itself fits in memory; check anyway.
    let rank_num = (n - 1)
        .checked_mul(p as usize)
        .ok_or_else(|| overflow("quantile rank overflow"))?;
    let lo = rank_num / 100;
    let r = (rank_num % 100) as i128;
    if r == 0 {
        return Ok(s[lo]);
    }
    let (a, b) = align(s[lo], s[lo + 1])?;
    if a == b {
        return Ok(s[lo]);
    }
    let scale = s[lo].scale.max(s[lo + 1].scale);
    let diff = b
        .checked_sub(a)
        .ok_or_else(|| overflow("quantile difference overflow"))?;
    // Result = a + (r / 100) * diff at scale s
    //        = (100 * a + r * diff) at scale s + 2, exactly.
    let base = a
        .checked_mul(100)
        .ok_or_else(|| overflow("quantile scaling overflow"))?;
    let step = r
        .checked_mul(diff)
        .ok_or_else(|| overflow("quantile interpolation overflow"))?;
    let unscaled = base
        .checked_add(step)
        .ok_or_else(|| overflow("quantile interpolation overflow"))?;
    Ok(Decimal {
        unscaled,
        scale: scale + 2,
    }
    .normalize())
}

/// Bounded exact quantile; see `quantile_sorted` for the rule.
///
/// The sample is copied and sorted under `limits` (item and step
/// budgets), so the caller's order is preserved and work-limit or
/// overflow failures are uncatchable, matching the other statistics
/// in this prototype.
pub fn quantile(values: &[Decimal], p: u32, limits: StatsLimits) -> Result<Decimal, StatsError> {
    if p > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidPercentile,
            format!("percentile {p} out of bounds: expected 0..=100"),
        ));
    }
    let s = sorted_copy(values, limits)?;
    quantile_sorted(&s, p)
}

fn subtract_exact(a: Decimal, b: Decimal) -> Result<Decimal, StatsError> {
    let (x, y) = align(a, b)?;
    let scale = a.scale.max(b.scale);
    let diff = x
        .checked_sub(y)
        .ok_or_else(|| overflow("subtraction overflow"))?;
    Ok(Decimal {
        unscaled: diff,
        scale,
    }
    .normalize())
}

/// First quartile, median, third quartile and interquartile range
/// (`third - first`) in one bounded pass: the sample is sorted once
/// under `limits`, then each quartile uses the exact interpolated
/// rule documented on `quantile_sorted`.
pub fn quartiles(values: &[Decimal], limits: StatsLimits) -> Result<Quartiles, StatsError> {
    let s = sorted_copy(values, limits)?;
    let first = quantile_sorted(&s, 25)?;
    let median = quantile_sorted(&s, 50)?;
    let third = quantile_sorted(&s, 75)?;
    let interquartile_range = subtract_exact(third, first)?;
    Ok(Quartiles {
        first,
        median,
        third,
        interquartile_range,
    })
}

/// Interquartile range only; equivalent to
/// `quartiles(values, limits)?.interquartile_range`.
pub fn interquartile_range(values: &[Decimal], limits: StatsLimits) -> Result<Decimal, StatsError> {
    Ok(quartiles(values, limits)?.interquartile_range)
}
