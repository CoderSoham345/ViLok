//! Candidate bounded pattern-matching library bridge (`candidate-pattern-matching`).
//!
//! Reuses `crate::pattern_match_prototype` without changing existing `text.matches`
//! wildcard semantics. Adds bounded character classes (`[abc]`, `[a-z]`, `[^0-9]`),
//! one-based Unicode scalar `find`, leftmost non-overlapping `count`, `extract`,
//! and bounded literal `replace`. All bounds share the host run work budget.
use super::*;
use crate::pattern_match_prototype::{
    ExtendedMatchError, ExtendedMatchLimits, count_pattern_matches_metered,
    extract_pattern_matches_metered, find_first_match_metered, matches_extended_pattern_metered,
    replace_pattern_matches_metered,
};

const MAX_PATTERN_CHARS: usize = 4096;
const MAX_CLASS_ITEMS: usize = 64;

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::{Boolean, Number, Text};
    Some(match name {
        "pattern.matches" => (vec![Text, Text], Boolean),
        "pattern.find" => (vec![Text, Text], Number),
        "pattern.count" => (vec![Text, Text], Number),
        "pattern.extract" => (vec![Text, Text], Kind::List(ElementKind::Text)),
        "pattern.replace" => (vec![Text, Text, Text], Text),
        _ => return None,
    })
}

fn text(value: &Value) -> Result<&str, Fault> {
    match value {
        Value::Text(value) => Ok(value),
        _ => Err("Expected text in this pattern library call.".into()),
    }
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

fn number(value: usize) -> Result<Value, Fault> {
    let n = i64::try_from(value).map_err(|_| Fault::from("The pattern result is too large."))?;
    Ok(Value::Number(Decimal::from(n)))
}

fn map_error(error: ExtendedMatchError) -> Fault {
    if error.is_uncatchable() {
        Fault::from(error.message)
    } else {
        Fault::skippable(error.message)
    }
}

// Always debit performed work, even when the operation refuses malformed or excessive input.
fn metered<T>(
    budget: &EvalBudget,
    operation: impl FnOnce(&mut usize) -> Result<T, ExtendedMatchError>,
) -> Result<T, Fault> {
    let mut steps = 0;
    let result = operation(&mut steps);
    let remaining = budget
        .lists
        .limits()
        .max_iterations
        .saturating_sub(budget.lists.steps());
    charge(budget, steps.min(remaining))?;
    result.map_err(map_error)
}

fn bounded_limits(
    source: &str,
    pattern: &str,
    value_limit: usize,
    budget: &EvalBudget,
) -> Result<ExtendedMatchLimits, Fault> {
    let list_limits = ListLimits::default();
    // Charge raw scanning/compilation before processing, including malformed calls.
    charge(
        budget,
        source.len().saturating_add(pattern.len()).saturating_add(1),
    )?;
    let remaining = budget
        .lists
        .limits()
        .max_iterations
        .saturating_sub(budget.lists.steps());
    let max_steps = ExtendedMatchLimits::default().max_steps.min(remaining);
    Ok(ExtendedMatchLimits {
        max_pattern_chars: MAX_PATTERN_CHARS,
        max_text_chars: value_limit.min(65_536),
        max_class_items: MAX_CLASS_ITEMS,
        max_matches: list_limits.max_elements,
        max_output_bytes: value_limit,
        max_steps,
    })
}

pub(super) fn call(
    name: &str,
    args: Vec<Value>,
    value_limit: usize,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    let source = text(
        args.first()
            .ok_or_else(|| Fault::from("Expected source text."))?,
    )?;
    let pattern = text(
        args.get(1)
            .ok_or_else(|| Fault::from("Expected pattern text."))?,
    )?;
    let limits = bounded_limits(source, pattern, value_limit, budget)?;

    match name {
        "pattern.matches" => metered(budget, |steps| {
            matches_extended_pattern_metered(source, pattern, limits, steps)
        })
        .map(Value::Boolean),
        "pattern.find" => number(metered(budget, |steps| {
            find_first_match_metered(source, pattern, limits, steps)
        })?),
        "pattern.count" => number(metered(budget, |steps| {
            count_pattern_matches_metered(source, pattern, limits, steps)
        })?),
        "pattern.extract" => {
            let matches = metered(budget, |steps| {
                extract_pattern_matches_metered(source, pattern, limits, steps)
            })?;
            let list_limits = ListLimits::default();
            let mut total_bytes = 0usize;
            for item in &matches {
                charge(budget, item.len().saturating_add(1))?;
                total_bytes = total_bytes
                    .checked_add(item.len())
                    .filter(|&n| n <= list_limits.max_text_bytes)
                    .ok_or_else(|| Fault::from("Extracted matches exceed the list text limit."))?;
                if item.chars().any(char::is_control) {
                    return Err(Fault::skippable(
                        "A matched piece contains a control character that cannot be stored in a text list.",
                    ));
                }
            }
            charge(budget, matches.len().saturating_add(total_bytes))?;
            let mut list = List::new_typed(ElementKind::Text, list_limits, &budget.lists);
            for item in matches {
                list.add(ListElement::text_rc(item.into()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::List(Rc::new(RefCell::new(list))))
        }
        "pattern.replace" => {
            let replacement = text(
                args.get(2)
                    .ok_or_else(|| Fault::from("Expected replacement text."))?,
            )?;
            charge(budget, replacement.len().saturating_add(1))?;
            let mut limits = limits;
            limits.max_steps = limits.max_steps.min(
                budget
                    .lists
                    .limits()
                    .max_iterations
                    .saturating_sub(budget.lists.steps()),
            );
            let out = metered(budget, |steps| {
                replace_pattern_matches_metered(source, pattern, replacement, limits, steps)
            })?;
            charge(budget, out.len().saturating_add(1))?;
            Ok(Value::Text(out.into()))
        }
        _ => Err("Unknown candidate pattern library function.".into()),
    }
}
