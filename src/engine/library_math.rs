//! Candidate exact-number helpers for the pure library (`math.*`).
//!
//! Every function works on ViLok's ordinary exact `Number` and never uses
//! binary floating point. Results that cannot be represented exactly fail
//! instead of being silently rounded, except `math.square_root`, which takes
//! an explicit number of decimal places. Whole-number candidates (#225) are
//! independent, default-off calls; clamp and interval checks (#194) stay separate.
use super::*;

/// Largest exponent accepted by `math.power`. Any base other than -1, 0 or 1
/// overflows the Number range long before this, so the cap only bounds work.
const MAX_EXPONENT: i64 = 4096;
/// Largest input accepted by `math.factorial`: 21! exceeds the Number range.
const MAX_FACTORIAL: i64 = 20;
/// Most decimal places `math.square_root` may produce (the division scale).
const MAX_ROOT_PLACES: i64 = crate::decimal::DIVISION_SCALE as i64;

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::Number;
    Some(match name {
        "math.absolute" | "math.floor" | "math.ceiling" | "math.truncate" | "math.factorial" => {
            (vec![Number], Number)
        }
        "math.minimum" | "math.maximum" | "math.power" | "math.square_root"
        | "math.combinations" | "math.permutations" => (vec![Number, Number], Number),
        // Catalog 1.2.0.
        "math.percent_change" => (vec![Number, Number], Number),
        #[cfg(feature = "candidate-whole-number-library")]
        "math.gcd" | "math.lcm" => (vec![Number, Number], Number),
        #[cfg(feature = "candidate-whole-number-library")]
        "math.sign" => (vec![Number], Number),
        #[cfg(feature = "candidate-whole-number-library")]
        "math.is_divisible" => (vec![Number, Number], Kind::Boolean),
        #[cfg(feature = "candidate-whole-number-library")]
        "math.is_even" | "math.is_odd" => (vec![Number], Kind::Boolean),
        _ => return None,
    })
}

fn number(value: &Value) -> Result<Decimal, Fault> {
    match value {
        Value::Number(value) => Ok(*value),
        _ => Err("Expected a number in this library call.".into()),
    }
}

fn checked(result: Result<Decimal, DecimalError>) -> Result<Value, Fault> {
    result
        .map(Value::Number)
        .map_err(|error| Fault::skippable(decimal_error(error)))
}

/// A whole number within `low..=high`, or a recoverable data error that
/// names what the input should be.
fn whole(value: Decimal, low: i64, high: i64, what: &str) -> Result<i64, Fault> {
    value
        .to_i64()
        .filter(|n| (low..=high).contains(n))
        .ok_or_else(|| {
            Fault::skippable(format!(
                "{what} must be a whole number from {low} through {high}."
            ))
        })
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

pub(super) fn call(name: &str, args: Vec<Value>, budget: &EvalBudget) -> Result<Value, Fault> {
    let mut inputs = [Decimal::ZERO; 2];
    for (slot, value) in inputs.iter_mut().zip(&args) {
        *slot = number(value)?;
    }
    let [a, b] = inputs;
    charge(budget, 1)?;
    match name {
        #[cfg(feature = "candidate-whole-number-library")]
        "math.gcd" | "math.lcm" | "math.sign" | "math.is_divisible" | "math.is_even"
        | "math.is_odd" => whole_number_candidate(name, a, b, budget),
        "math.absolute" => checked(a.checked_abs()),
        "math.floor" => checked(a.round_down()),
        "math.ceiling" => checked(a.round_up()),
        "math.truncate" => checked(if a.is_negative() {
            a.round_up()
        } else {
            a.round_down()
        }),
        "math.minimum" => Ok(Value::Number(a.min(b))),
        "math.percent_change" => super::library_stats::percent_change(a, b),
        "math.maximum" => Ok(Value::Number(a.max(b))),
        "math.power" => power(a, b, budget),
        "math.square_root" => square_root(a, b, budget),
        "math.factorial" => {
            let n = whole(a, 0, MAX_FACTORIAL, "The factorial input")?;
            charge(budget, n as usize)?;
            let mut product = Decimal::from(1);
            for factor in 2..=n {
                product = product
                    .checked_mul(Decimal::from(factor))
                    .map_err(|e| Fault::skippable(decimal_error(e)))?;
            }
            Ok(Value::Number(product))
        }
        "math.combinations" | "math.permutations" => {
            let n = whole(a, 0, i64::MAX, "The item count")?;
            let k = whole(b, 0, n, "The number chosen")?;
            // Choosing k or n - k gives the same count; use the shorter loop.
            let steps = if name == "math.combinations" {
                k.min(n - k)
            } else {
                k
            };
            arrangements(name == "math.combinations", n, steps, budget).map(Value::Number)
        }
        _ => Err("Unknown pure math library function.".into()),
    }
}

fn power(base: Decimal, exponent: Decimal, budget: &EvalBudget) -> Result<Value, Fault> {
    let mut exponent = whole(exponent, 0, MAX_EXPONENT, "The exponent")?;
    let overflow = |e| Fault::skippable(decimal_error(e));
    // Square-and-multiply: at most 2 * 13 checked products for the cap.
    let mut result = Decimal::from(1);
    let mut square = base;
    while exponent > 0 {
        charge(budget, 1)?;
        if exponent & 1 == 1 {
            result = result
                .checked_mul(square)
                .map_err(|e| power_error(e, overflow))?;
        }
        exponent >>= 1;
        if exponent > 0 {
            square = square
                .checked_mul(square)
                .map_err(|e| power_error(e, overflow))?;
        }
    }
    Ok(Value::Number(result))
}

fn power_error(error: DecimalError, overflow: impl Fn(DecimalError) -> Fault) -> Fault {
    if error == DecimalError::ResultNeedsTooManyPlaces {
        Fault::skippable("The power needs more decimal places than a number can store.")
    } else {
        overflow(error)
    }
}

/// `n! / (n - k)!` for permutations, or the binomial coefficient for
/// combinations, with every intermediate checked. The binomial loop divides
/// exactly at each step because `C(n, i + 1) = C(n, i) * (n - i) / (i + 1)`.
/// Each step is charged as it runs: a result that is too large fails within
/// about 64 steps, so big inputs give the catchable error, not a budget stop.
fn arrangements(combinations: bool, n: i64, k: i64, budget: &EvalBudget) -> Result<Decimal, Fault> {
    let too_large = || Fault::skippable("The result is too large.");
    let limit = i128::from(i64::MAX);
    let mut count: i128 = 1;
    for i in 0..i128::from(k) {
        charge(budget, 1)?;
        let factor = i128::from(n) - i;
        count = count.checked_mul(factor).ok_or_else(too_large)?;
        if combinations {
            count /= i + 1;
        }
        if count > limit {
            return Err(too_large());
        }
    }
    i64::try_from(count)
        .map(Decimal::from)
        .map_err(|_| too_large())
}

/// Square root rounded to `places` decimal places, ties away from zero.
///
/// The integer square root is taken of the value scaled to `places + 1`
/// digits, which is exact (floor of the true root); rounding that one extra
/// digit then gives the correctly rounded result with no double rounding.
fn square_root(value: Decimal, places: Decimal, budget: &EvalBudget) -> Result<Value, Fault> {
    let places = whole(places, 0, MAX_ROOT_PLACES, "The number of decimal places")?;
    if value.is_negative() {
        return Err(Fault::skippable(
            "A negative number has no real square root.",
        ));
    }
    if value.is_zero() {
        return Ok(Value::Number(Decimal::ZERO));
    }
    let digits = places as u32 + 1;
    let (coefficient, scale) = parts(value);
    // radicand = value * 10^(2 * digits), floored when the scale is larger.
    let shift = 2 * digits as i32 - i32::from(scale);
    let radicand = if shift >= 0 {
        Wide::mul(coefficient, 10u128.pow(shift as u32))
    } else {
        Wide::from(coefficient / 10u128.pow((-shift) as u32))
    };
    // The root of a value below 2^63, scaled by at most 10^11, is below 2^100.
    let mut low: u128 = 0;
    let mut high: u128 = 1 << 100;
    while low < high {
        charge(budget, 1)?;
        let middle = low + (high - low).div_ceil(2);
        if Wide::mul(middle, middle) <= radicand {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let rounded = low / 10 + u128::from(low % 10 >= 5);
    let text = format_scaled(rounded, places as u32);
    Decimal::parse(&text)
        .map(Value::Number)
        .map_err(|e| Fault::skippable(decimal_error(e)))
}

/// Canonical coefficient and scale of a non-negative value, read through its
/// exact decimal text so this module does not depend on private fields.
fn parts(value: Decimal) -> (u128, u8) {
    let text = value.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let digits: String = whole.chars().chain(fraction.chars()).collect();
    let coefficient = digits.parse::<u128>().unwrap_or(0);
    (coefficient, fraction.len() as u8)
}

fn format_scaled(value: u128, places: u32) -> String {
    let digits = value.to_string();
    if places == 0 {
        return digits;
    }
    let places = places as usize;
    let padded = format!("{digits:0>width$}", width = places + 1);
    let (whole, fraction) = padded.split_at(padded.len() - places);
    format!("{whole}.{fraction}")
}

/// Minimal unsigned 256-bit value for the square-root comparison only.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wide {
    high: u128,
    low: u128,
}

impl Wide {
    fn from(low: u128) -> Self {
        Self { high: 0, low }
    }
    /// Exact product of two 128-bit values.
    fn mul(a: u128, b: u128) -> Self {
        const MASK: u128 = u64::MAX as u128;
        let (a1, a0) = (a >> 64, a & MASK);
        let (b1, b0) = (b >> 64, b & MASK);
        let low_low = a0 * b0;
        let cross_a = a1 * b0;
        let cross_b = a0 * b1;
        let high_high = a1 * b1;
        let middle = (low_low >> 64) + (cross_a & MASK) + (cross_b & MASK);
        let low = (low_low & MASK) | (middle << 64);
        let high = high_high + (cross_a >> 64) + (cross_b >> 64) + (middle >> 64);
        Self { high, low }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(text: &str) -> Value {
        Value::Number(Decimal::parse(text).unwrap())
    }
    fn run(name: &str, args: &[&str]) -> Result<Value, Fault> {
        let budget = EvalBudget::new(100_000);
        call(name, args.iter().map(|a| n(a)).collect(), &budget)
    }
    fn ok(name: &str, args: &[&str], expected: &str) {
        assert_eq!(run(name, args).unwrap(), n(expected), "{name} {args:?}");
    }
    fn data_error(name: &str, args: &[&str]) {
        let error = run(name, args).unwrap_err();
        assert!(error.skippable, "{name} {args:?}: {}", error.why);
    }

    #[test]
    fn percent_change_is_exact_and_rejects_zero_start() {
        ok("math.percent_change", &["80", "100"], "25");
        ok("math.percent_change", &["100", "80"], "-20");
        ok("math.percent_change", &["3", "4"], "33.3333333333");
        ok("math.percent_change", &["2.50", "2.50"], "0");
        ok("math.percent_change", &["-50", "-25"], "-50");
        data_error("math.percent_change", &["0", "5"]);
        // Wide intermediates: (new - old) * 100 would overflow a Number.
        ok(
            "math.percent_change",
            &["100000000000000000", "200000000000000000"],
            "100",
        );
        ok(
            "math.percent_change",
            &["-100000000000000000", "200000000000000000"],
            "-300",
        );
    }

    #[test]
    fn rounding_family_is_exact_and_directional() {
        ok("math.floor", &["-2.5"], "-3");
        ok("math.floor", &["2.999"], "2");
        ok("math.ceiling", &["-2.5"], "-2");
        ok("math.ceiling", &["2.001"], "3");
        ok("math.truncate", &["-2.9"], "-2");
        ok("math.truncate", &["2.9"], "2");
        ok("math.absolute", &["-0.25"], "0.25");
        data_error("math.absolute", &["-9223372036854775808"]);
    }

    #[test]
    fn smaller_and_larger_values() {
        ok("math.minimum", &["-1", "2"], "-1");
        ok("math.maximum", &["1.5", "1.25"], "1.5");
        ok("math.maximum", &["2", "2"], "2");
    }

    #[test]
    fn power_is_exact_bounded_and_rejects_bad_exponents() {
        ok("math.power", &["2", "10"], "1024");
        ok("math.power", &["0", "0"], "1");
        ok("math.power", &["-3", "3"], "-27");
        ok("math.power", &["1.5", "2"], "2.25");
        ok("math.power", &["1", "4096"], "1");
        ok("math.power", &["-1", "4095"], "-1");
        ok("math.power", &["2", "62"], "4611686018427387904");
        data_error("math.power", &["2", "63"]);
        data_error("math.power", &["0.1", "19"]);
        data_error("math.power", &["2", "-1"]);
        data_error("math.power", &["2", "0.5"]);
        data_error("math.power", &["1", "4097"]);
    }

    #[test]
    fn square_root_rounds_correctly_to_requested_places() {
        ok("math.square_root", &["2", "10"], "1.4142135624");
        ok("math.square_root", &["2", "0"], "1");
        ok("math.square_root", &["16", "4"], "4");
        ok("math.square_root", &["0.25", "3"], "0.5");
        ok("math.square_root", &["0", "5"], "0");
        // sqrt(2.25) = 1.5 exactly; rounding to 0 places goes away from zero.
        ok("math.square_root", &["2.25", "0"], "2");
        ok(
            "math.square_root",
            &["0.000000000000000001", "10"],
            "0.000000001",
        );
        ok(
            "math.square_root",
            &["9223372036854775807", "10"],
            "3037000499.9760496923",
        );
        data_error("math.square_root", &["-4", "2"]);
        data_error("math.square_root", &["4", "11"]);
        data_error("math.square_root", &["4", "1.5"]);
    }

    #[test]
    fn counting_helpers_check_inputs_and_range() {
        ok("math.factorial", &["0"], "1");
        ok("math.factorial", &["5"], "120");
        ok("math.factorial", &["20"], "2432902008176640000");
        data_error("math.factorial", &["21"]);
        data_error("math.factorial", &["-1"]);
        data_error("math.factorial", &["2.5"]);
        ok("math.combinations", &["5", "2"], "10");
        ok("math.combinations", &["52", "5"], "2598960");
        ok("math.combinations", &["7", "0"], "1");
        ok("math.combinations", &["7", "7"], "1");
        ok(
            "math.combinations",
            &["9223372036854775807", "1"],
            "9223372036854775807",
        );
        ok("math.permutations", &["5", "2"], "20");
        ok("math.permutations", &["5", "0"], "1");
        data_error("math.combinations", &["3", "4"]);
        data_error("math.permutations", &["100", "50"]);
        data_error("math.combinations", &["100", "50"]);
        // Huge inputs fail fast as data errors instead of using up the run.
        data_error("math.combinations", &["2000000000", "1000000000"]);
        data_error(
            "math.permutations",
            &["9223372036854775807", "9223372036854775807"],
        );
    }

    #[test]
    fn work_is_charged_against_the_shared_run_budget() {
        let budget = EvalBudget::new(100_000);
        let before = budget.lists.steps();
        call("math.power", vec![n("1"), n("4096")], &budget).unwrap();
        assert!(budget.lists.steps() > before);
    }
}

#[cfg(feature = "candidate-whole-number-library")]
fn whole_number_candidate(
    name: &str,
    a: Decimal,
    b: Decimal,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    use crate::whole_number_helpers_prototype as exact;
    // The language Number is a canonical signed-64-bit exact whole value;
    // widen before taking a magnitude or computing a remainder.
    let operand = |n: Decimal| {
        n.to_i64()
            .map(|n| exact::ExactNumber {
                unscaled: i128::from(n),
                scale: 0,
            })
            .ok_or_else(|| Fault::skippable("Integer helpers require whole Numbers."))
    };
    let to_fault = |e: exact::MathError| {
        if e.is_uncatchable() {
            Fault::from(e.message)
        } else {
            Fault::skippable(e.message)
        }
    };
    let narrow = |n: i128| {
        i64::try_from(n)
            .map(|n| Value::Number(Decimal::from(n)))
            .map_err(|_| Fault::from("The exact whole-number result exceeds the Number range."))
    };
    let tick = || {
        budget.lists.charge_steps(1).map_err(|e| exact::MathError {
            kind: exact::MathErrorKind::StepLimitExceeded,
            message: e.to_string(),
        })
    };
    let a = operand(a)?;
    match name {
        "math.gcd" => narrow(exact::gcd_metered(a, operand(b)?, tick).map_err(to_fault)?),
        "math.lcm" => narrow(exact::lcm_metered(a, operand(b)?, tick).map_err(to_fault)?),
        "math.sign" => narrow(i128::from(exact::sign(a).map_err(to_fault)?)),
        "math.is_divisible" => exact::is_divisible(a, operand(b)?)
            .map(Value::Boolean)
            .map_err(to_fault),
        "math.is_even" => exact::is_even(a).map(Value::Boolean).map_err(to_fault),
        "math.is_odd" => exact::is_odd(a).map(Value::Boolean).map_err(to_fault),
        _ => Err("Unknown whole-number candidate.".into()),
    }
}

#[cfg(all(test, feature = "candidate-whole-number-library"))]
mod whole_number_budget_tests {
    use super::*;
    #[test]
    fn gcd_charges_the_existing_run_meter_and_cannot_skip_exhaustion() {
        let budget = EvalBudget::new(100);
        let args = || {
            vec![
                Value::Number(Decimal::from(84)),
                Value::Number(Decimal::from(126)),
            ]
        };
        let before = budget.lists.steps();
        assert!(
            matches!(call("math.gcd", args(), &budget).unwrap(), Value::Number(n) if n == Decimal::from(42))
        );
        assert_eq!(budget.lists.steps() - before, 4); // base charge + three divisions
        let remaining = budget.lists.limits().max_iterations - budget.lists.steps();
        budget.lists.charge_steps(remaining - 2).unwrap();
        let fault = call("math.gcd", args(), &budget).unwrap_err();
        assert!(!fault.skippable);
        assert_eq!(budget.lists.steps(), budget.lists.limits().max_iterations);
    }
}
