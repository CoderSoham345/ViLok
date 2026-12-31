//! Candidate exact statistics over typed number lists (`stats.*`).
//!
//! Inputs are checked lists of numbers. Sums, products and squared sums use
//! exact arithmetic (wide intermediates, so only the final value must fit
//! the Number range); the only rounding is the single final division
//! of `stats.mean` and the variances, which follows the approved `/` policy
//! (10 decimal places, ties away from zero). Median, percentile, spread and
//! modes already have approved source wording and are not repeated here.
//! Histograms (#197) and running or moving-window totals (#271) are tracked
//! separately and are deliberately absent.
use super::*;
use crate::big_decimal_prototype::{BigDecimal as Wide, Error as WideError, Limits as WideLimits};

/// Exact intermediates for sums and the variance. ViLok numbers have at most
/// 38 digits, so a sum or square of a bounded list stays far below these caps.
const WIDE: WideLimits = WideLimits {
    digits: 256,
    places: 64,
    work: 1_000_000,
};

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::Number;
    let numbers = Kind::List(ElementKind::Decimal);
    Some(match name {
        "stats.sum"
        | "stats.product"
        | "stats.mean"
        | "stats.minimum"
        | "stats.maximum"
        | "stats.variance"
        | "stats.sample_variance" => (vec![numbers], Number),
        // Catalog 1.2.0.
        "stats.standard_deviation" | "stats.sample_standard_deviation" => {
            (vec![numbers, Number], Number)
        }
        "stats.weighted_mean" => (vec![numbers, numbers], Number),
        "stats.cumulative_sums" => (vec![numbers], numbers),
        "stats.sliding_sums" | "stats.moving_averages" => (vec![numbers, Number], numbers),
        _ => return None,
    })
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

fn arithmetic(error: DecimalError) -> Fault {
    Fault::skippable(decimal_error(error))
}

/// Copies the numbers once, charging one step per item, so later passes do
/// not hold a borrow of the caller's list.
fn numbers(value: &Value, budget: &EvalBudget) -> Result<Vec<Decimal>, Fault> {
    let Value::List(list) = value else {
        return Err("Expected a list of numbers.".into());
    };
    let list = list.borrow();
    charge(budget, list.len().saturating_add(1))?;
    let mut out = Vec::new();
    out.try_reserve_exact(list.len())
        .map_err(|_| Fault::from("Could not reserve the numbers."))?;
    for index in 0..list.len() {
        let item = list.get(index).map_err(|e| e.to_string())?;
        out.push(numeric_element(item).ok_or_else(|| Fault::from("Expected a list of numbers."))?);
    }
    Ok(out)
}

fn nonempty(values: &[Decimal]) -> Result<(), Fault> {
    if values.is_empty() {
        return Err(Fault::skippable(
            "This statistic needs at least one number; the list is empty.",
        ));
    }
    Ok(())
}

fn wide_error(error: WideError) -> Fault {
    match error {
        WideError::DivisionByZero => Fault::skippable("You cannot divide by zero."),
        // Unreachable for bounded lists; reported as a limit, never caught.
        _ => Fault::from("This statistic exceeds the host's work limit."),
    }
}

fn wide(value: Decimal) -> Result<Wide, Fault> {
    Wide::parse(&value.to_string(), WIDE).map_err(wide_error)
}

/// Converts an exact intermediate back, checking only the final range.
fn narrow(value: &Wide) -> Result<Decimal, Fault> {
    Decimal::parse(&value.to_string()).map_err(arithmetic)
}

fn wide_add(a: &Wide, b: &Wide) -> Result<Wide, Fault> {
    a.checked_add(b, WIDE).map_err(wide_error)
}

fn wide_mul(a: &Wide, b: &Wide) -> Result<Wide, Fault> {
    a.checked_mul(b, WIDE).map_err(wide_error)
}

/// The exact total. Only the final value has to fit the Number range, so a
/// list such as `9000000000000000000, 9000000000000000000` can still have a
/// mean even though its total cannot be shown.
fn total(values: &[Decimal]) -> Result<Wide, Fault> {
    let mut sum = wide(Decimal::ZERO)?;
    for &value in values {
        sum = wide_add(&sum, &wide(value)?)?;
    }
    Ok(sum)
}

fn count(values: &[Decimal]) -> Result<Wide, Fault> {
    let n = i64::try_from(values.len()).map_err(|_| Fault::from("The list is too long."))?;
    wide(Decimal::from(n))
}

/// One division at the end, rounded like `/`: 10 places, ties away from zero.
fn divide(numerator: &Wide, denominator: &Wide) -> Result<Decimal, Fault> {
    let places = usize::from(crate::decimal::DIVISION_SCALE);
    narrow(
        &numerator
            .checked_div(denominator, places, WIDE)
            .map_err(wide_error)?,
    )
}

pub(super) fn call(name: &str, args: Vec<Value>, budget: &EvalBudget) -> Result<Value, Fault> {
    let first = args
        .first()
        .ok_or_else(|| Fault::from("Expected a list of numbers."))?;
    let values = numbers(first, budget)?;
    match name {
        "stats.sum" => {
            charge(budget, values.len())?;
            narrow(&total(&values)?).map(Value::Number)
        }
        "stats.product" => values
            .iter()
            .try_fold(Decimal::from(1), |product, &x| product.checked_mul(x))
            .map(Value::Number)
            .map_err(|e| {
                if e == DecimalError::ResultNeedsTooManyPlaces {
                    Fault::skippable(
                        "The product needs more decimal places than a number can store.",
                    )
                } else {
                    arithmetic(e)
                }
            }),
        "stats.mean" => {
            nonempty(&values)?;
            charge(budget, values.len())?;
            divide(&total(&values)?, &count(&values)?).map(Value::Number)
        }
        "stats.minimum" | "stats.maximum" => {
            nonempty(&values)?;
            let pick = if name == "stats.minimum" {
                values.iter().min()
            } else {
                values.iter().max()
            };
            Ok(Value::Number(*pick.expect("checked nonempty list")))
        }
        "stats.variance" | "stats.sample_variance" => {
            let sample = name == "stats.sample_variance";
            nonempty(&values)?;
            if sample && values.len() < 2 {
                return Err(Fault::skippable(
                    "A sample variance needs at least two numbers.",
                ));
            }
            charge(budget, values.len().saturating_mul(2))?;
            variance(&values, sample).map(Value::Number)
        }
        "stats.standard_deviation" | "stats.sample_standard_deviation" => {
            let sample = name == "stats.sample_standard_deviation";
            nonempty(&values)?;
            if sample && values.len() < 2 {
                return Err(Fault::skippable(
                    "A sample standard deviation needs at least two numbers.",
                ));
            }
            let Some(Value::Number(places)) = args.get(1) else {
                return Err("Expected a number of decimal places.".into());
            };
            let places = places
                .to_i64()
                .filter(|n| (0..=MAX_DEVIATION_PLACES).contains(n))
                .ok_or_else(|| {
                    Fault::skippable(format!(
                        "The number of decimal places must be a whole number from 0 through {MAX_DEVIATION_PLACES}."
                    ))
                })? as usize;
            charge(budget, values.len().saturating_mul(2))?;
            let (numerator, denominator) = variance_ratio(&values, sample)?;
            root_of_ratio(&numerator, &denominator, places, budget).map(Value::Number)
        }
        "stats.weighted_mean" => {
            let weights = numbers(&args[1], budget)?;
            weighted_mean(&values, &weights, budget)
        }
        "stats.cumulative_sums" => {
            nonempty(&values)?;
            charge(budget, values.len())?;
            let mut running = wide(Decimal::ZERO)?;
            let mut out = Vec::new();
            out.try_reserve_exact(values.len())
                .map_err(|_| Fault::from("Could not reserve the totals."))?;
            for &value in &values {
                running = wide_add(&running, &wide(value)?)?;
                out.push(narrow(&running)?);
            }
            number_list(out, budget)
        }
        "stats.sliding_sums" | "stats.moving_averages" => {
            let window = window(&values, args.get(1))?;
            charge(budget, values.len().saturating_mul(2))?;
            let size = count(&values[..window])?;
            let mut sum = total(&values[..window])?;
            let mut out = Vec::new();
            out.try_reserve_exact(values.len() - window + 1)
                .map_err(|_| Fault::from("Could not reserve the window results."))?;
            for start in 0..=values.len() - window {
                if start > 0 {
                    sum = wide_add(&sum, &wide(values[start + window - 1])?)?
                        .checked_sub(&wide(values[start - 1])?, WIDE)
                        .map_err(wide_error)?;
                }
                out.push(if name == "stats.sliding_sums" {
                    narrow(&sum)?
                } else {
                    divide(&sum, &size)?
                });
            }
            number_list(out, budget)
        }
        _ => Err("Unknown pure statistics library function.".into()),
    }
}

/// A whole window length from 1 through the number of values.
fn window(values: &[Decimal], length: Option<&Value>) -> Result<usize, Fault> {
    let Some(Value::Number(length)) = length else {
        return Err("Expected a window length.".into());
    };
    nonempty(values)?;
    length
        .to_i64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (1..=values.len()).contains(n))
        .ok_or_else(|| {
            Fault::skippable(format!(
                "The window length must be a whole number from 1 through {}, the number of values.",
                values.len()
            ))
        })
}

/// `sum(value * weight) / sum(weight)` from exact intermediates and one
/// final division rounded like `/`. Weights may not be negative, and at
/// least one must be above zero.
fn weighted_mean(
    values: &[Decimal],
    weights: &[Decimal],
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    nonempty(values)?;
    if values.len() != weights.len() {
        return Err(Fault::skippable(format!(
            "A weighted mean needs one weight per value: {} values but {} weights.",
            values.len(),
            weights.len()
        )));
    }
    if weights.iter().any(|w| w.is_negative()) {
        return Err(Fault::skippable("Weights cannot be negative."));
    }
    charge(budget, values.len().saturating_mul(2))?;
    let mut weighted = wide(Decimal::ZERO)?;
    for (&value, &weight) in values.iter().zip(weights) {
        weighted = wide_add(&weighted, &wide_mul(&wide(value)?, &wide(weight)?)?)?;
    }
    let weight_total = total(weights)?;
    if weights.iter().all(|w| w.is_zero()) {
        return Err(Fault::skippable(
            "A weighted mean needs at least one weight above 0.",
        ));
    }
    divide(&weighted, &weight_total).map(Value::Number)
}

/// A fresh list of numbers inside the shared list limits and budget.
fn number_list(values: Vec<Decimal>, budget: &EvalBudget) -> Result<Value, Fault> {
    let mut list = List::new_typed(ElementKind::Decimal, ListLimits::default(), &budget.lists);
    for value in values {
        list.add(ListElement::decimal(value))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::List(Rc::new(RefCell::new(list))))
}

/// Exact population or sample variance from one rounding:
/// `(n * sum(d^2) - sum(d)^2) / (n * n)` or `/ (n * (n - 1))`, where each
/// `d` is measured from the first value. The shift leaves the variance
/// unchanged and keeps typical intermediates short. All intermediates are
/// exact and unbounded by the Number range; only the final result must fit.
fn variance(values: &[Decimal], sample: bool) -> Result<Decimal, Fault> {
    let (numerator, denominator) = variance_ratio(values, sample)?;
    divide(&numerator, &denominator)
}

/// The exact variance as a ratio of two wide values, before any rounding.
fn variance_ratio(values: &[Decimal], sample: bool) -> Result<(Wide, Wide), Fault> {
    let origin = wide(values[0])?;
    let n = count(values)?;
    let mut sum = wide(Decimal::ZERO)?;
    let mut squares = wide(Decimal::ZERO)?;
    for &value in values {
        let shifted = wide(value)?
            .checked_sub(&origin, WIDE)
            .map_err(wide_error)?;
        sum = wide_add(&sum, &shifted)?;
        squares = wide_add(&squares, &wide_mul(&shifted, &shifted)?)?;
    }
    let numerator = wide_mul(&n, &squares)?
        .checked_sub(&wide_mul(&sum, &sum)?, WIDE)
        .map_err(wide_error)?;
    let others = if sample {
        n.checked_sub(&wide(Decimal::from(1))?, WIDE)
            .map_err(wide_error)?
    } else {
        n.clone()
    };
    Ok((numerator, wide_mul(&n, &others)?))
}

/// Most decimal places a standard deviation may produce (the division scale).
const MAX_DEVIATION_PLACES: i64 = crate::decimal::DIVISION_SCALE as i64;

fn wide_cmp(a: &Wide, b: &Wide) -> Result<std::cmp::Ordering, Fault> {
    a.checked_cmp(b, WIDE).map_err(wide_error)
}

/// `floor(a / b)` for `a >= 0` and `b > 0`. The wide division rounds to the
/// nearest whole number, so it is at most one above the floor.
fn floor_div(a: &Wide, b: &Wide) -> Result<Wide, Fault> {
    let q = a.checked_div(b, 0, WIDE).map_err(wide_error)?;
    if wide_cmp(&wide_mul(&q, b)?, a)? == std::cmp::Ordering::Greater {
        q.checked_sub(&wide(Decimal::from(1))?, WIDE)
            .map_err(wide_error)
    } else {
        Ok(q)
    }
}

/// `10^exponent` as a wide value.
fn power_of_ten(exponent: usize) -> Result<Wide, Fault> {
    Wide::parse(&format!("1{}", "0".repeat(exponent)), WIDE).map_err(wide_error)
}

/// `floor(sqrt(r))` for a whole `r >= 0`, by Newton's method from above.
/// Each round is charged; the count is about the number of digits.
fn integer_square_root(r: &Wide, budget: &EvalBudget) -> Result<Wide, Fault> {
    let zero = wide(Decimal::ZERO)?;
    if wide_cmp(r, &zero)? == std::cmp::Ordering::Equal {
        return Ok(zero);
    }
    let two = wide(Decimal::from(2))?;
    let digits = r.to_string().len();
    // 10^ceil(digits / 2) is above sqrt(r), so the sequence only falls.
    let mut x = power_of_ten(digits.div_ceil(2))?;
    loop {
        charge(budget, 1)?;
        let y = floor_div(&wide_add(&x, &floor_div(r, &x)?)?, &two)?;
        if wide_cmp(&y, &x)? != std::cmp::Ordering::Less {
            return Ok(x);
        }
        x = y;
    }
}

/// `sqrt(numerator / denominator)` rounded once to `places`, ties away
/// from zero. The ratio is never rounded first: the root is taken of the
/// exact ratio scaled by one extra digit, then that digit is rounded.
fn root_of_ratio(
    numerator: &Wide,
    denominator: &Wide,
    places: usize,
    budget: &EvalBudget,
) -> Result<Decimal, Fault> {
    let extra = places + 1;
    let scaled = wide_mul(numerator, &power_of_ten(2 * extra)?)?;
    let root = integer_square_root(&floor_div(&scaled, denominator)?, budget)?;
    let ten = wide(Decimal::from(10))?;
    let kept = floor_div(&root, &ten)?;
    let last = root
        .checked_sub(&wide_mul(&kept, &ten)?, WIDE)
        .map_err(wide_error)?;
    let rounded = if wide_cmp(&last, &wide(Decimal::from(5))?)? == std::cmp::Ordering::Less {
        kept
    } else {
        wide_add(&kept, &wide(Decimal::from(1))?)?
    };
    // An exact shift back by `places` digits; nothing is rounded here.
    narrow(
        &rounded
            .checked_div(&power_of_ten(places)?, places, WIDE)
            .map_err(wide_error)?,
    )
}

/// `(new - old) * 100 / old` from exact intermediates and one final division
/// rounded like `/`. Used by `math.percent_change`.
pub(super) fn percent_change(old: Decimal, new: Decimal) -> Result<Value, Fault> {
    if old.is_zero() {
        return Err(Fault::skippable(
            "A percent change needs a starting value other than 0.",
        ));
    }
    let change = wide(new)?
        .checked_sub(&wide(old)?, WIDE)
        .map_err(wide_error)?;
    let scaled = wide_mul(&change, &wide(Decimal::from(100))?)?;
    divide(&scaled, &wide(old)?).map(Value::Number)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list_of(values: Vec<Decimal>, budget: &EvalBudget) -> Result<Value, Fault> {
        let mut list = List::new_typed(ElementKind::Decimal, ListLimits::default(), &budget.lists);
        for value in values {
            list.add(ListElement::decimal(value))
                .map_err(|e| e.to_string())?;
        }
        Ok(Value::List(Rc::new(RefCell::new(list))))
    }
    fn list(items: &[&str], budget: &EvalBudget) -> Value {
        list_of(
            items.iter().map(|x| Decimal::parse(x).unwrap()).collect(),
            budget,
        )
        .unwrap()
    }
    fn n(text: &str) -> Value {
        Value::Number(Decimal::parse(text).unwrap())
    }
    fn one(name: &str, data: &[&str]) -> Result<Value, Fault> {
        let budget = EvalBudget::new(100_000);
        let input = list(data, &budget);
        call(name, vec![input], &budget)
    }

    #[test]
    fn totals_and_extremes_are_exact() {
        assert_eq!(one("stats.sum", &["0.1", "0.2", "-0.3"]).unwrap(), n("0"));
        assert_eq!(one("stats.sum", &[]).unwrap(), n("0"));
        assert_eq!(one("stats.product", &[]).unwrap(), n("1"));
        assert_eq!(one("stats.product", &["1.5", "-2", "4"]).unwrap(), n("-12"));
        assert_eq!(
            one("stats.minimum", &["3", "-1.5", "2"]).unwrap(),
            n("-1.5")
        );
        assert_eq!(one("stats.maximum", &["3", "-1.5", "2"]).unwrap(), n("3"));
        assert!(one("stats.minimum", &[]).unwrap_err().skippable);
        assert!(
            one("stats.sum", &["9223372036854775807", "1"])
                .unwrap_err()
                .skippable
        );
        // Only the final total has to fit, not every running total.
        assert_eq!(
            one(
                "stats.sum",
                &["9223372036854775807", "1", "-9223372036854775808"]
            )
            .unwrap(),
            n("0")
        );
    }

    #[test]
    fn mean_and_variance_use_one_final_division() {
        assert_eq!(
            one("stats.mean", &["1", "2", "4"]).unwrap(),
            n("2.3333333333")
        );
        assert_eq!(one("stats.mean", &["2.5"]).unwrap(), n("2.5"));
        assert!(one("stats.mean", &[]).unwrap_err().skippable);
        let data = ["2", "4", "4", "4", "5", "5", "7", "9"];
        assert_eq!(one("stats.variance", &data).unwrap(), n("4"));
        assert_eq!(
            one("stats.sample_variance", &data).unwrap(),
            n("4.5714285714")
        );
        assert_eq!(one("stats.variance", &["7"]).unwrap(), n("0"));
        assert!(one("stats.sample_variance", &["7"]).unwrap_err().skippable);
        // Values with 10 places (results of `/`) square to 20 places exactly.
        assert_eq!(
            one("stats.variance", &["0.3333333333", "1"]).unwrap(),
            n("0.1111111111")
        );
        // A variance that fits even though one squared deviation does not.
        assert_eq!(
            one("stats.variance", &["0", "4000000000"]).unwrap(),
            n("4000000000000000000")
        );
        assert!(
            one(
                "stats.variance",
                &["-9223372036854775808", "9223372036854775807"]
            )
            .unwrap_err()
            .skippable
        );
        // The mean fits although the total does not.
        assert_eq!(
            one(
                "stats.mean",
                &["9000000000000000000", "9000000000000000000"]
            )
            .unwrap(),
            n("9000000000000000000")
        );
        assert_eq!(one("stats.mean", &["-1", "-2"]).unwrap(), n("-1.5"));
        assert_eq!(
            one("stats.mean", &["1", "1", "-1"]).unwrap(),
            n("0.3333333333")
        );
        assert_eq!(
            one("stats.mean", &["-2", "1", "-1"]).unwrap(),
            n("-0.6666666667")
        );
        // Large equal values stay exact because deviations are shifted.
        assert_eq!(
            one(
                "stats.variance",
                &["9000000000000000000", "9000000000000000002"]
            )
            .unwrap(),
            n("1")
        );
    }

    #[test]
    fn exhausted_run_budget_cannot_be_caught() {
        let budget = EvalBudget::new(100_000);
        let data = list(&["1"; 64], &budget);
        let mut error = None;
        for _ in 0..1_000_000 {
            if let Err(e) = call("stats.sum", vec![data.clone()], &budget) {
                error = Some(e);
                break;
            }
        }
        assert!(!error.expect("the shared step budget runs out").skippable);
    }

    fn two(name: &str, data: &[&str], places: &str) -> Result<Value, Fault> {
        let budget = EvalBudget::new(100_000);
        let input = list(data, &budget);
        call(name, vec![input, n(places)], &budget)
    }

    #[test]
    fn standard_deviation_roots_the_exact_variance_once() {
        let sd = "stats.standard_deviation";
        let sample = "stats.sample_standard_deviation";
        // The rounded variance would be 0 here; the exact ratio is 1e-12.
        assert_eq!(two(sd, &["0", "0.000002"], "10").unwrap(), n("0.000001"));
        // The variance (1.6e19) is outside the Number range; the root is not.
        assert_eq!(two(sd, &["0", "8000000000"], "0").unwrap(), n("4000000000"));
        assert_eq!(
            two(sample, &["0", "8000000000"], "2").unwrap(),
            n("5656854249.49")
        );
        let scores = ["2", "4", "4", "4", "5", "5", "7", "9"];
        assert_eq!(two(sd, &scores, "2").unwrap(), n("2"));
        assert_eq!(two(sample, &scores, "4").unwrap(), n("2.1381"));
        assert_eq!(two(sd, &["7"], "3").unwrap(), n("0"));
        // sqrt(1/3) = 0.57735...: one rounding at each requested place count.
        assert_eq!(two(sd, &["0", "1", "1"], "0").unwrap(), n("0"));
        assert_eq!(two(sd, &["0", "1", "1"], "3").unwrap(), n("0.471"));
        assert!(two(sample, &["7"], "2").unwrap_err().skippable);
        assert!(two(sd, &["1", "2"], "11").unwrap_err().skippable);
        assert!(two(sd, &["1", "2"], "1.5").unwrap_err().skippable);
        assert!(two(sd, &[], "2").unwrap_err().skippable);
    }

    fn shown(value: Value) -> Vec<String> {
        let Value::List(list) = value else {
            panic!("expected a list")
        };
        let list = list.borrow();
        (0..list.len())
            .map(|i| numeric_element(list.get(i).unwrap()).unwrap().to_string())
            .collect()
    }

    #[test]
    fn window_and_weighted_results_keep_wide_intermediates() {
        let budget = EvalBudget::new(100_000);
        let values = list(&["2", "4"], &budget);
        let weights = list(&["4000000000000000000", "4000000000000000000"], &budget);
        assert_eq!(
            call("stats.weighted_mean", vec![values, weights], &budget).unwrap(),
            n("3")
        );
        let big = list(
            &[
                "5000000000000000000",
                "5000000000000000000",
                "4000000000000000000",
            ],
            &budget,
        );
        let averages = call("stats.moving_averages", vec![big.clone(), n("2")], &budget).unwrap();
        assert_eq!(
            shown(averages),
            ["5000000000000000000", "4500000000000000000"]
        );
        // The sum itself cannot be shown, so sliding sums report a data error.
        assert!(
            call("stats.sliding_sums", vec![big, n("2")], &budget)
                .unwrap_err()
                .skippable
        );
        let mixed = list(&["5", "-8", "3", "-1.5"], &budget);
        assert_eq!(
            shown(call("stats.cumulative_sums", vec![mixed.clone()], &budget).unwrap()),
            ["5", "-3", "0", "-1.5"]
        );
        assert_eq!(
            shown(call("stats.sliding_sums", vec![mixed, n("2")], &budget).unwrap()),
            ["-3", "-5", "1.5"]
        );
    }
}
