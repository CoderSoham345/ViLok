#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub unscaled: i128,
    pub scale: u32,
}

impl Decimal {
    pub fn normalize(mut self) -> Self {
        if self.unscaled == 0 {
            // Short-circuit first: zero is divisible by ten at every
            // scale, so the loop below would otherwise spin once per
            // unit of an extreme scale such as `u32::MAX`.
            self.scale = 0;
            return self;
        }
        while self.scale > 0 && self.unscaled % 10 == 0 {
            self.unscaled /= 10;
            self.scale -= 1;
        }
        self
    }
    pub fn cmp_exact(self, other: Self) -> Result<std::cmp::Ordering, StatsError> {
        let (a, b) = align(self, other)?;
        Ok(a.cmp(&b))
    }
}

/// Most decimal places an ordinary ViLok Number can store
/// (`vilok::decimal::MAX_SCALE`). Quantile inputs must normalize to at
/// most this scale, and quantile/IQR outputs are rounded once, at the
/// end, to at most this scale; see `quantile_sorted`.
pub const MAX_SCALE: u32 = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsErrorKind {
    EmptyInput,
    InvalidPercentile,
    UnsupportedScale,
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

fn enforce_item_limit(values: &[Decimal], limits: StatsLimits) -> Result<(), StatsError> {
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
    Ok(())
}

fn sorted_copy(values: &[Decimal], limits: StatsLimits) -> Result<Vec<Decimal>, StatsError> {
    if values.is_empty() {
        return Err(StatsError::new(
            StatsErrorKind::EmptyInput,
            "cannot compute statistic on an empty list",
        ));
    }
    enforce_item_limit(values, limits)?;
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

/// Rejects sample values an ordinary Number could not store. The check
/// is on the normalized scale, so trailing zeros do not count against
/// the limit (`10` at scale 19 is `1` at scale 18), while a value that
/// still needs more than [`MAX_SCALE`] places after normalization is a
/// catchable data error, like a literal with too many decimal places.
/// Comparing before any `scale + 2` arithmetic also means an extreme
/// scale such as `u32::MAX` is rejected, never wrapped or panicked on.
fn check_supported_scales(values: &[Decimal]) -> Result<(), StatsError> {
    for value in values {
        let scale = value.normalize().scale;
        if scale > MAX_SCALE {
            return Err(StatsError::new(
                StatsErrorKind::UnsupportedScale,
                format!(
                    "quantile input scale {scale} exceeds the supported maximum scale {MAX_SCALE}"
                ),
            ));
        }
    }
    Ok(())
}

/// `10^exp` as a checked `i128`. Callers only pass exponents derived
/// from supported scales (`exp <= 20`), so this cannot overflow in
/// practice; it is checked anyway rather than assumed.
fn pow10(exp: u32) -> Result<i128, StatsError> {
    let mut result: i128 = 1;
    for _ in 0..exp {
        result = result
            .checked_mul(10)
            .ok_or_else(|| overflow("quantile scale overflow"))?;
    }
    Ok(result)
}

/// Rounds `base + numerator / denominator` to an integer, ties away
/// from zero, with checked arithmetic. `denominator` must be positive.
/// Keeping the fraction separate from `base` is what lets the final
/// rounding happen exactly once, on the exact value, without first
/// forming a wider scaled coefficient that might overflow `i128`.
fn round_add_fraction(base: i128, numerator: i128, denominator: i128) -> Result<i128, StatsError> {
    debug_assert!(denominator > 0);
    // Euclidean division keeps the remainder in `0..denominator`, so
    // `floor` below is the true floor of the exact value even when
    // `numerator` is negative (the IQR difference can be).
    let quotient = numerator.div_euclid(denominator);
    let remainder = numerator.rem_euclid(denominator);
    let floor = base
        .checked_add(quotient)
        .ok_or_else(|| overflow("quantile rounding overflow"))?;
    // Compare `2 * remainder` with `denominator` without overflow:
    // both are below 100 in every call, but stay checked regardless.
    let twice = remainder
        .checked_mul(2)
        .ok_or_else(|| overflow("quantile rounding overflow"))?;
    if twice < denominator {
        Ok(floor)
    } else if twice > denominator {
        floor
            .checked_add(1)
            .ok_or_else(|| overflow("quantile rounding overflow"))
    } else if floor >= 0 {
        // Exact tie at `floor + 0.5` with a non-negative value: away
        // from zero is one step up.
        floor
            .checked_add(1)
            .ok_or_else(|| overflow("quantile rounding overflow"))
    } else {
        // Exact tie below zero (for example -0.5, whose floor is -1):
        // away from zero is the floor itself.
        Ok(floor)
    }
}

/// An exact interpolated quantile before the single final rounding:
/// the value is `(whole + fraction_num / 100) / 10^scale`, with
/// `scale <= MAX_SCALE` and `0 <= fraction_num < 100 * 99`. Keeping the
/// unrounded form lets [`quartiles`] subtract the exact quartiles and
/// round the IQR once, instead of subtracting already-rounded values.
#[derive(Debug, Clone, Copy)]
struct ExactQuantile {
    whole: i128,
    scale: u32,
    fraction_num: i128,
}

impl ExactQuantile {
    fn exact(value: Decimal) -> Self {
        Self {
            whole: value.unscaled,
            scale: value.scale,
            fraction_num: 0,
        }
    }

    /// Applies the one final rounding: the exact value needs scale
    /// `scale + 2`, so the output scale is `min(scale + 2, MAX_SCALE)`
    /// (checked), and only when that cap actually drops places
    /// (`scale` is 17 or 18) is anything rounded, ties away from zero
    /// like ordinary explicit rounding. At `scale <= 16` the result is
    /// exact and no rounding occurs.
    fn finish(self) -> Result<Decimal, StatsError> {
        if self.fraction_num == 0 {
            // An exact sample element (endpoint, whole rank, equal
            // neighbours, singleton): return it as-is, never scaled
            // up to `scale + 2` and never rounded.
            return Ok(Decimal {
                unscaled: self.whole,
                scale: self.scale,
            }
            .normalize());
        }
        let exact_scale = self
            .scale
            .checked_add(2)
            .ok_or_else(|| overflow("quantile output scale overflow"))?;
        let output_scale = exact_scale.min(MAX_SCALE);
        // `output_scale >= scale` always: it is `scale + 2` capped at
        // 18, and `scale <= 18` for supported inputs.
        let factor = pow10(output_scale - self.scale)?;
        let base = self
            .whole
            .checked_mul(factor)
            .ok_or_else(|| overflow("quantile scaling overflow"))?;
        let numerator = self
            .fraction_num
            .checked_mul(factor)
            .ok_or_else(|| overflow("quantile scaling overflow"))?;
        let unscaled = round_add_fraction(base, numerator, 100)?;
        Ok(Decimal {
            unscaled,
            scale: output_scale,
        }
        .normalize())
    }
}

/// Exact interpolated quantile of an already sorted, non-empty sample
/// whose values have passed [`check_supported_scales`].
///
/// Rule (proposal for #386, not approved syntax): linear interpolation
/// between closest ranks, the "type 7" convention. For percentile `p`
/// (an integer in `0..=100`, matching [`percentile`]) and `n` sorted
/// values, the zero-based rank is `h = (n - 1) * p / 100`. With
/// `lo = floor(h)` and `r = (n - 1) * p mod 100`, the result is
/// `x[lo] + (r / 100) * (x[lo + 1] - x[lo])`, or `x[n - 1]` when
/// `p == 100`.
///
/// Precision, reconciled with ordinary Number: inputs must normalize
/// to scale at most [`MAX_SCALE`] (18), the most an ordinary Number
/// stores. Aligning the two neighbours to a common scale `s` makes the
/// exact interpolated value an integer count of `10^-(s + 2)`, because
/// the interpolation denominator 100 is a power of ten. So the result
/// is returned exactly whenever `s + 2 <= 18`, and only when `s` is 17
/// or 18 does the single final rounding apply, rounding once to 18
/// places with ties away from zero. The output scale is computed with
/// checked arithmetic and never exceeds 18, so every result is a value
/// an ordinary Number can store. Endpoints and whole-rank results are
/// exact sample elements and are never rounded. All intermediates are
/// checked `i128` operations; overflow fails atomically as
/// uncatchable. No binary floating point is used anywhere.
///
/// This differs from [`percentile`], which keeps the approved
/// nearest-rank rule and always returns an element of the sample. At
/// `p == 50` it agrees with the exact midpoint, and therefore with
/// [`median`] in this prototype, whenever that midpoint fits in 18
/// places; at neighbour scale 17 or 18 the final rounding above is the
/// only difference.
fn quantile_sorted(s: &[Decimal], p: u32) -> Result<ExactQuantile, StatsError> {
    if p > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidPercentile,
            format!("percentile {p} out of bounds: expected 0..=100"),
        ));
    }
    let n = s.len();
    if p == 0 || n == 1 {
        return Ok(ExactQuantile::exact(s[0]));
    }
    if p == 100 {
        return Ok(ExactQuantile::exact(s[n - 1]));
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
        return Ok(ExactQuantile::exact(s[lo]));
    }
    let (a, b) = align(s[lo], s[lo + 1])?;
    if a == b {
        return Ok(ExactQuantile::exact(s[lo]));
    }
    let scale = s[lo].scale.max(s[lo + 1].scale);
    let diff = b
        .checked_sub(a)
        .ok_or_else(|| overflow("quantile difference overflow"))?;
    // Split the difference before multiplying by r: with
    // diff = 100 * q + rem, the exact result at scale `scale` is
    // a + r * q + (r * rem) / 100. Here r * q stays within the
    // neighbour gap and r * rem < 100 * 100, so no intermediate is
    // wider than the values themselves; the only scaling left is the
    // checked final-rounding step in `finish`.
    let q = diff / 100;
    let rem = diff % 100;
    let step = r
        .checked_mul(q)
        .ok_or_else(|| overflow("quantile interpolation overflow"))?;
    let whole = a
        .checked_add(step)
        .ok_or_else(|| overflow("quantile interpolation overflow"))?;
    let fraction_num = r
        .checked_mul(rem)
        .ok_or_else(|| overflow("quantile interpolation overflow"))?;
    Ok(ExactQuantile {
        whole,
        scale,
        fraction_num,
    })
}

/// Bounded exact quantile; see `quantile_sorted` for the rule and the
/// precision policy.
///
/// The sample is copied and sorted under `limits` (item and step
/// budgets), so the caller's order is preserved and work-limit or
/// overflow failures are uncatchable, matching the other statistics
/// in this prototype. An input needing more than [`MAX_SCALE`] places
/// is a catchable [`StatsErrorKind::UnsupportedScale`] data error.
pub fn quantile(values: &[Decimal], p: u32, limits: StatsLimits) -> Result<Decimal, StatsError> {
    if p > 100 {
        return Err(StatsError::new(
            StatsErrorKind::InvalidPercentile,
            format!("percentile {p} out of bounds: expected 0..=100"),
        ));
    }
    // Enforce the item limit before scanning the sample for scale
    // validation, so an oversized input is rejected without first
    // walking all of it.
    enforce_item_limit(values, limits)?;
    check_supported_scales(values)?;
    let s = sorted_copy(values, limits)?;
    quantile_sorted(&s, p)?.finish()
}

/// The exact difference `third - first` of two unrounded quartiles,
/// rounded once to at most [`MAX_SCALE`] places, ties away from zero.
/// Subtracting the exact values (rather than the rounded quartiles) is
/// what keeps the IQR to one final rounding; near the maximum scale
/// the result can therefore differ by one unit in the last place from
/// subtracting the two rounded quartiles shown alongside it.
fn interquartile_range_exact(
    first: ExactQuantile,
    third: ExactQuantile,
) -> Result<Decimal, StatsError> {
    // Write each exact value as `high + low / 10^20`, where `high` is
    // its integer part (floored) and `0 <= low < 10^20` plus the small
    // interpolation fraction. The difference is then
    // `(high3 - high1) + (low3 - low1) / 10^20`, and rounding it to
    // scale 18 is one checked `round_add_fraction` by 100. Splitting
    // this way means two large, close quartiles cancel in `high`
    // instead of overflowing a common-scale coefficient.
    fn split(value: ExactQuantile) -> Result<(i128, i128), StatsError> {
        let unit = pow10(value.scale)?;
        let high = value.whole.div_euclid(unit);
        let rest = value.whole.rem_euclid(unit);
        // rest < 10^scale, so rest * 10^(20 - scale) < 10^20.
        let rest_scaled = rest
            .checked_mul(pow10(20 - value.scale)?)
            .ok_or_else(|| overflow("interquartile range scaling overflow"))?;
        // fraction_num / (100 * 10^scale), expressed over 10^20.
        let fraction_scaled = value
            .fraction_num
            .checked_mul(pow10(MAX_SCALE - value.scale)?)
            .ok_or_else(|| overflow("interquartile range scaling overflow"))?;
        let low = rest_scaled
            .checked_add(fraction_scaled)
            .ok_or_else(|| overflow("interquartile range scaling overflow"))?;
        Ok((high, low))
    }
    let (high_first, low_first) = split(first)?;
    let (high_third, low_third) = split(third)?;
    let high_diff = high_third
        .checked_sub(high_first)
        .ok_or_else(|| overflow("interquartile range overflow"))?;
    let base = high_diff
        .checked_mul(pow10(MAX_SCALE)?)
        .ok_or_else(|| overflow("interquartile range overflow"))?;
    let low_diff = low_third
        .checked_sub(low_first)
        .ok_or_else(|| overflow("interquartile range overflow"))?;
    let unscaled = round_add_fraction(base, low_diff, 100)?;
    Ok(Decimal {
        unscaled,
        scale: MAX_SCALE,
    }
    .normalize())
}

/// First quartile, median, third quartile and interquartile range in
/// one bounded pass: the sample is sorted once under `limits`, then
/// each quartile uses the exact interpolated rule documented on
/// `quantile_sorted`. Each quartile is rounded once, at the end, to at
/// most [`MAX_SCALE`] places; the interquartile range is the exact
/// `third - first` difference of the unrounded quartiles, likewise
/// rounded once, so it never accumulates two rounding errors.
pub fn quartiles(values: &[Decimal], limits: StatsLimits) -> Result<Quartiles, StatsError> {
    // Enforce the item limit before scanning the sample for scale
    // validation, so an oversized input is rejected without first
    // walking all of it.
    enforce_item_limit(values, limits)?;
    check_supported_scales(values)?;
    let s = sorted_copy(values, limits)?;
    let first_exact = quantile_sorted(&s, 25)?;
    let median_exact = quantile_sorted(&s, 50)?;
    let third_exact = quantile_sorted(&s, 75)?;
    Ok(Quartiles {
        first: first_exact.finish()?,
        median: median_exact.finish()?,
        third: third_exact.finish()?,
        interquartile_range: interquartile_range_exact(first_exact, third_exact)?,
    })
}

/// Interquartile range only; equivalent to
/// `quartiles(values, limits)?.interquartile_range`.
pub fn interquartile_range(values: &[Decimal], limits: StatsLimits) -> Result<Decimal, StatsError> {
    Ok(quartiles(values, limits)?.interquartile_range)
}
