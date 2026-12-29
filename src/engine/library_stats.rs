//! Candidate exact statistics over typed number lists (`stats.*`).
//!
//! Inputs are checked lists of numbers. Sums, products and squared sums use
//! checked exact arithmetic; the only rounding is the single final division
//! of `stats.mean` and the variances, which follows the approved `/` policy
//! (10 decimal places, ties away from zero). Median, percentile, spread and
//! modes already have approved source wording and are not repeated here.
//! Histograms (#197) and running or moving-window totals (#271) are tracked
//! separately and are deliberately absent.
use super::*;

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

fn total(values: &[Decimal]) -> Result<Decimal, Fault> {
    values
        .iter()
        .try_fold(Decimal::ZERO, |sum, &x| sum.checked_add(x))
        .map_err(arithmetic)
}

fn count(values: &[Decimal]) -> Result<Decimal, Fault> {
    i64::try_from(values.len())
        .map(Decimal::from)
        .map_err(|_| Fault::from("The list is too long."))
}

pub(super) fn call(name: &str, args: Vec<Value>, budget: &EvalBudget) -> Result<Value, Fault> {
    let first = args
        .first()
        .ok_or_else(|| Fault::from("Expected a list of numbers."))?;
    let values = numbers(first, budget)?;
    match name {
        "stats.sum" => total(&values).map(Value::Number),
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
            total(&values)?
                .checked_div(count(&values)?)
                .map(Value::Number)
                .map_err(arithmetic)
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
            variance(&values, sample).map(Value::Number)
        }
        _ => Err("Unknown pure statistics library function.".into()),
    }
}

/// Exact population or sample variance from one rounding:
/// `(n * sum(x^2) - sum(x)^2) / (n * n)` or `/ (n * (n - 1))`.
/// The deviations are measured from the first value, which leaves the
/// variance unchanged but keeps the squared sums small for typical data.
fn variance(values: &[Decimal], sample: bool) -> Result<Decimal, Fault> {
    let origin = values[0];
    let n = count(values)?;
    let mut sum = Decimal::ZERO;
    let mut squares = Decimal::ZERO;
    for &value in values {
        let shifted = value.checked_sub(origin).map_err(arithmetic)?;
        sum = sum.checked_add(shifted).map_err(arithmetic)?;
        squares = shifted
            .checked_mul(shifted)
            .and_then(|square| squares.checked_add(square))
            .map_err(arithmetic)?;
    }
    let numerator = n
        .checked_mul(squares)
        .and_then(|left| {
            sum.checked_mul(sum)
                .and_then(|right| left.checked_sub(right))
        })
        .map_err(arithmetic)?;
    let others = if sample {
        n.checked_sub(Decimal::from(1)).map_err(arithmetic)?
    } else {
        n
    };
    let denominator = n.checked_mul(others).map_err(arithmetic)?;
    numerator.checked_div(denominator).map_err(arithmetic)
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
}
