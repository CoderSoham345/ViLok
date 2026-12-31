//! Candidate additions to the pure text library (catalog 1.1.0 candidate).
//!
//! Same rules as the approved `text.*` entries: positions and counts use
//! Unicode scalar values, there is no normalization or case folding, every
//! scan is charged to the shared run, and every result is size-checked
//! before it is allocated. Lists cannot store control characters, so list
//! results that would need one fail as recoverable data errors. Word and
//! character-class tokenizing is tracked in #272 and is deliberately absent.
use super::*;

/// Most items a splitting call may produce; the same cap as ordinary lists.
fn list_limits() -> ListLimits {
    ListLimits::default()
}

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::{Number, Text};
    let texts = Kind::List(ElementKind::Text);
    Some(match name {
        "text.reverse" => (vec![Text], Text),
        "text.repeat" => (vec![Text, Number], Text),
        "text.count" => (vec![Text, Text], Number),
        "text.replace" => (vec![Text, Text, Text], Text),
        "text.split" => (vec![Text, Text], texts),
        "text.join" => (vec![texts, Text], Text),
        // Catalog 1.2.0: new meaning, no matching core wording.
        "text.trim_start" | "text.trim_end" => (vec![Text], Text),
        "text.remove_prefix" | "text.remove_suffix" => (vec![Text, Text], Text),
        "text.find_last" => (vec![Text, Text], Number),
        "text.is_number" => (vec![Text], Kind::Boolean),
        _ => return None,
    })
}

fn text(value: &Value) -> Result<&str, Fault> {
    match value {
        Value::Text(value) => Ok(value),
        _ => Err("Expected text in this library call.".into()),
    }
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

fn too_large() -> Fault {
    Fault::from("The pure text result exceeds the host's value size limit.")
}

/// Refuses a result before allocating it when it would pass the host limit.
fn reserve(bytes: usize, limit: usize, budget: &EvalBudget) -> Result<String, Fault> {
    if bytes > limit {
        return Err(too_large());
    }
    charge(budget, bytes)?;
    let mut out = String::new();
    out.try_reserve_exact(bytes)
        .map_err(|_| Fault::from("Could not reserve the text result."))?;
    Ok(out)
}

/// A size-checked copy of part of the input.
fn copy(part: &str, limit: usize, budget: &EvalBudget) -> Result<Value, Fault> {
    let mut out = reserve(part.len(), limit, budget)?;
    out.push_str(part);
    Ok(Value::Text(out.into()))
}

fn needle<'v>(value: &'v Value, what: &str) -> Result<&'v str, Fault> {
    let found = text(value)?;
    if found.is_empty() {
        return Err(Fault::skippable(format!("Choose nonempty text to {what}.")));
    }
    Ok(found)
}

fn text_list<'s>(
    parts: impl Iterator<Item = &'s str> + Clone,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    let limits = list_limits();
    let mut count = 0usize;
    let mut bytes = 0usize;
    for part in parts.clone() {
        count += 1;
        bytes = bytes.saturating_add(part.len());
        if count > limits.max_elements || bytes > limits.max_text_bytes {
            return Err("Splitting this text exceeds the list size limit.".into());
        }
        if part.chars().any(char::is_control) {
            return Err(Fault::skippable(
                "A piece contains a control character that cannot be stored in a text list.",
            ));
        }
    }
    charge(budget, count.saturating_add(bytes))?;
    let mut list = List::new_typed(ElementKind::Text, limits, &budget.lists);
    for part in parts {
        list.add(ListElement::text_rc(part.into()))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::List(Rc::new(RefCell::new(list))))
}

pub(super) fn call(
    name: &str,
    args: Vec<Value>,
    limit: usize,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    if name == "text.join" {
        return join(&args, limit, budget);
    }
    let source = text(&args[0])?;
    // Charge the scan of the main input first, including calls that fail.
    charge(budget, source.len().saturating_add(1))?;
    match name {
        "text.reverse" => {
            let mut out = reserve(source.len(), limit, budget)?;
            out.extend(source.chars().rev());
            Ok(Value::Text(out.into()))
        }
        "text.repeat" => {
            let Value::Number(times) = &args[1] else {
                return Err("Expected a repeat count.".into());
            };
            // Any whole count of 0 or more is valid on every host; a count
            // too big for this machine saturates, so the size check decides
            // the same way natively and in the 32-bit browser build.
            let times = times
                .to_i64()
                .filter(|n| *n >= 0)
                .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
                .ok_or_else(|| {
                    Fault::skippable("The repeat count must be a whole number of 0 or more.")
                })?;
            if source.is_empty() {
                return Ok(Value::Text("".into()));
            }
            let bytes = source.len().checked_mul(times).ok_or_else(too_large)?;
            let mut out = reserve(bytes, limit, budget)?;
            for _ in 0..times {
                out.push_str(source);
            }
            Ok(Value::Text(out.into()))
        }
        "text.count" => {
            let find = needle(&args[1], "count")?;
            charge(budget, source.len().saturating_add(find.len()))?;
            let found = source.matches(find).count();
            Ok(Value::Number(Decimal::from(i64::try_from(found).map_err(
                |_| Fault::from("The text size is too large."),
            )?)))
        }
        "text.replace" => {
            let find = needle(&args[1], "replace")?;
            let with = text(&args[2])?;
            charge(budget, source.len().saturating_add(find.len()))?;
            let found = source.matches(find).count();
            // Exact output size, computed before anything is allocated.
            let bytes = source
                .len()
                .checked_sub(found.saturating_mul(find.len()))
                .and_then(|kept| kept.checked_add(found.checked_mul(with.len())?))
                .ok_or_else(too_large)?;
            let mut out = reserve(bytes, limit, budget)?;
            let mut rest = source;
            while let Some(offset) = rest.find(find) {
                out.push_str(&rest[..offset]);
                out.push_str(with);
                rest = &rest[offset + find.len()..];
            }
            out.push_str(rest);
            Ok(Value::Text(out.into()))
        }
        "text.trim_start" => copy(source.trim_start(), limit, budget),
        "text.trim_end" => copy(source.trim_end(), limit, budget),
        "text.remove_prefix" => {
            let prefix = text(&args[1])?;
            copy(source.strip_prefix(prefix).unwrap_or(source), limit, budget)
        }
        "text.remove_suffix" => {
            let suffix = text(&args[1])?;
            copy(source.strip_suffix(suffix).unwrap_or(source), limit, budget)
        }
        "text.find_last" => {
            let find = needle(&args[1], "find")?;
            charge(budget, source.len().saturating_add(find.len()))?;
            let position = source
                .rfind(find)
                .map_or(0, |offset| source[..offset].chars().count() + 1);
            Ok(Value::Number(Decimal::from(
                i64::try_from(position).map_err(|_| Fault::from("The text size is too large."))?,
            )))
        }
        // The same rule `number from` and `ask for a number` use: surrounding
        // spaces are ignored, and the rest must be one exact ViLok number.
        "text.is_number" => Ok(Value::Boolean(Decimal::parse(source.trim()).is_ok())),
        "text.split" => {
            let separator = needle(&args[1], "split at")?;
            charge(budget, source.len().saturating_add(separator.len()))?;
            text_list(source.split(separator), budget)
        }
        _ => Err("Unknown pure text library function.".into()),
    }
}

fn join(args: &[Value], limit: usize, budget: &EvalBudget) -> Result<Value, Fault> {
    let [Value::List(items), separator] = args else {
        return Err("Expected a text list and separator text.".into());
    };
    let separator = text(separator)?;
    let items = items.borrow();
    let gaps = items.len().saturating_sub(1);
    let mut bytes = separator.len().checked_mul(gaps).ok_or_else(too_large)?;
    for index in 0..items.len() {
        charge(budget, 1)?;
        let item = items
            .get(index)
            .map_err(|e| e.to_string())?
            .as_text()
            .ok_or_else(|| Fault::from("Expected a text list."))?;
        bytes = bytes
            .checked_add(item.len())
            .filter(|&n| n <= limit)
            .ok_or_else(too_large)?;
    }
    let mut out = reserve(bytes, limit, budget)?;
    for index in 0..items.len() {
        if index != 0 {
            out.push_str(separator);
        }
        let item = items
            .get(index)
            .map_err(|e| e.to_string())?
            .as_text()
            .ok_or_else(|| Fault::from("Expected a text list."))?;
        out.push_str(item);
    }
    Ok(Value::Text(out.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(value: &str) -> Value {
        Value::Text(value.into())
    }
    fn n(value: i64) -> Value {
        Value::Number(Decimal::from(value))
    }
    fn run(name: &str, args: Vec<Value>) -> Result<Value, Fault> {
        call(name, args, 1024, &EvalBudget::new(100_000))
    }
    fn texts(value: &Value) -> Vec<String> {
        let Value::List(list) = value else {
            panic!("expected a list")
        };
        let list = list.borrow();
        (0..list.len())
            .map(|i| list.get(i).unwrap().as_text().unwrap().to_string())
            .collect()
    }

    #[test]
    fn reverse_repeat_and_count_use_unicode_scalars() {
        assert_eq!(run("text.reverse", vec![s("aéচ")]).unwrap(), s("চéa"));
        assert_eq!(run("text.reverse", vec![s("")]).unwrap(), s(""));
        assert_eq!(
            run("text.repeat", vec![s("ab"), n(3)]).unwrap(),
            s("ababab")
        );
        assert_eq!(run("text.repeat", vec![s("ab"), n(0)]).unwrap(), s(""));
        assert!(
            run("text.repeat", vec![s("ab"), n(-1)])
                .unwrap_err()
                .skippable
        );
        // Output size is refused before allocation and is not catchable.
        assert!(
            !run("text.repeat", vec![s("ab"), n(4000)])
                .unwrap_err()
                .skippable
        );
        // Counts beyond a 32-bit usize behave the same on every host.
        assert!(
            !run("text.repeat", vec![s("ab"), n(5_000_000_000)])
                .unwrap_err()
                .skippable
        );
        assert_eq!(run("text.repeat", vec![s(""), n(i64::MAX)]).unwrap(), s(""));
        let half = Value::Number(Decimal::parse("1.5").unwrap());
        assert!(
            run("text.repeat", vec![s("ab"), half])
                .unwrap_err()
                .skippable
        );
        assert_eq!(run("text.count", vec![s("aaaa"), s("aa")]).unwrap(), n(2));
        assert_eq!(run("text.count", vec![s("café"), s("e")]).unwrap(), n(0));
        assert!(
            run("text.count", vec![s("a"), s("")])
                .unwrap_err()
                .skippable
        );
    }

    #[test]
    fn replace_is_literal_and_size_checked() {
        assert_eq!(
            run("text.replace", vec![s("a.b.c"), s("."), s("::")]).unwrap(),
            s("a::b::c")
        );
        assert_eq!(
            run("text.replace", vec![s("*?*"), s("*"), s("")]).unwrap(),
            s("?")
        );
        assert_eq!(
            run("text.replace", vec![s("none"), s("x"), s("y")]).unwrap(),
            s("none")
        );
        assert!(
            run("text.replace", vec![s("a"), s(""), s("b")])
                .unwrap_err()
                .skippable
        );
        let wide = "x".repeat(600);
        assert!(
            !run("text.replace", vec![s("aa"), s("a"), s(&wide)])
                .unwrap_err()
                .skippable
        );
    }

    #[test]
    fn split_and_join_round_trip() {
        let words = run("text.split", vec![s("one two চার"), s(" ")]).unwrap();
        assert_eq!(texts(&words), ["one", "two", "চার"]);
        let parts = run("text.split", vec![s("a,,b,"), s(",")]).unwrap();
        assert_eq!(texts(&parts), ["a", "", "b", ""]);
        assert_eq!(
            run("text.join", vec![parts, s(", ")]).unwrap(),
            s("a, , b, ")
        );
        assert!(
            run("text.split", vec![s("a"), s("")])
                .unwrap_err()
                .skippable
        );
        assert!(
            run("text.split", vec![s("a\tb,c"), s(",")])
                .unwrap_err()
                .skippable
        );
        let single = run("text.split", vec![s(""), s(",")]).unwrap();
        assert_eq!(texts(&single), [""]);
        assert_eq!(run("text.join", vec![single, s("-")]).unwrap(), s(""));
    }

    #[test]
    fn one_sided_trims_and_exact_affix_removal() {
        assert_eq!(
            run("text.trim_start", vec![s("  a b \t")]).unwrap(),
            s("a b \t")
        );
        assert_eq!(
            run("text.trim_end", vec![s("\u{3000}a b  ")]).unwrap(),
            s("\u{3000}a b")
        );
        assert_eq!(run("text.trim_start", vec![s("")]).unwrap(), s(""));
        assert_eq!(
            run("text.remove_prefix", vec![s("INV-0042"), s("INV-")]).unwrap(),
            s("0042")
        );
        // Removes one exact copy only, and leaves text alone when absent.
        assert_eq!(
            run("text.remove_prefix", vec![s("aaab"), s("a")]).unwrap(),
            s("aab")
        );
        assert_eq!(
            run("text.remove_prefix", vec![s("Inv-1"), s("inv-")]).unwrap(),
            s("Inv-1")
        );
        assert_eq!(
            run("text.remove_suffix", vec![s("report.csv"), s(".csv")]).unwrap(),
            s("report")
        );
        assert_eq!(
            run("text.remove_suffix", vec![s("ab"), s("")]).unwrap(),
            s("ab")
        );
        assert_eq!(
            run("text.remove_suffix", vec![s("চার"), s("র")]).unwrap(),
            s("চা")
        );
    }

    #[test]
    fn find_last_counts_unicode_positions_from_one() {
        assert_eq!(
            run("text.find_last", vec![s("a/b/c"), s("/")]).unwrap(),
            n(4)
        );
        assert_eq!(run("text.find_last", vec![s("চাচা"), s("চা")]).unwrap(), n(3));
        assert_eq!(run("text.find_last", vec![s("abc"), s("x")]).unwrap(), n(0));
        assert_eq!(
            run("text.find_last", vec![s("aaa"), s("aa")]).unwrap(),
            n(2)
        );
        assert!(
            run("text.find_last", vec![s("a"), s("")])
                .unwrap_err()
                .skippable
        );
    }

    #[test]
    fn is_number_matches_the_number_answer_rule() {
        let yes = Value::Boolean(true);
        let no = Value::Boolean(false);
        for good in ["12", " -3.50 ", "0", "0.1"] {
            assert_eq!(run("text.is_number", vec![s(good)]).unwrap(), yes, "{good}");
        }
        for bad in [
            "",
            "  ",
            "12a",
            "1,000",
            "1e3",
            "abc",
            "--1",
            "99999999999999999999999999999999999999999",
        ] {
            assert_eq!(run("text.is_number", vec![s(bad)]).unwrap(), no, "{bad}");
        }
    }
}
