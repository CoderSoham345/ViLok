//! Candidate pure URI and query-text library bridge (`candidate-uri-utils`).
//!
//! Pure offline string transformations only: no HTTP, DNS, filesystem, or
//! credentials. All bounds share the host run work budget.
use super::*;
use crate::uri_prototype::{
    UriComponents, UriError, UriLimits, build_query_pairs, build_uri, parse_query_pairs, parse_uri,
    percent_decode, percent_encode,
};

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::Text;
    let text_list = Kind::List(ElementKind::Text);
    Some(match name {
        "uri.percent_encode" | "uri.percent_decode" => (vec![Text], Text),
        "uri.scheme" | "uri.authority" | "uri.path" | "uri.query" | "uri.fragment" => {
            (vec![Text], Text)
        }
        "uri.parse_components" => (vec![Text], text_list),
        "uri.build" => (vec![Text, Text, Text, Text, Text], Text),
        "uri.parse_query_keys" | "uri.parse_query_values" => (vec![Text], text_list),
        "uri.build_query" => (vec![text_list, text_list], Text),
        _ => return None,
    })
}

fn text(value: &Value) -> Result<&str, Fault> {
    match value {
        Value::Text(value) => Ok(value),
        _ => Err("Expected text in this URI library call.".into()),
    }
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

fn map_error(error: UriError) -> Fault {
    if error.is_uncatchable() {
        Fault::from(error.message)
    } else {
        Fault::skippable(error.message)
    }
}

fn uri_limits(value_limit: usize) -> UriLimits {
    let defaults = UriLimits::default();
    UriLimits {
        max_bytes: defaults.max_bytes.min(value_limit),
        max_query_pairs: defaults.max_query_pairs,
    }
}

fn make_text_list(items: Vec<String>, budget: &EvalBudget) -> Result<Value, Fault> {
    let limits = ListLimits::default();
    let mut bytes = 0usize;
    for item in &items {
        charge(budget, item.len().saturating_add(1))?;
        bytes = bytes
            .checked_add(item.len())
            .filter(|&n| n <= limits.max_text_bytes)
            .ok_or_else(|| Fault::from("URI list result exceeds the list text limit."))?;
        if item.chars().any(char::is_control) {
            return Err(Fault::skippable(
                "A URI component contains a control character that cannot be stored in a text list.",
            ));
        }
    }
    charge(budget, items.len().saturating_add(bytes))?;
    let mut list = List::new_typed(ElementKind::Text, limits, &budget.lists);
    for item in items {
        list.add(ListElement::text_rc(item.into()))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::List(Rc::new(RefCell::new(list))))
}

fn read_text_list(value: &Value, budget: &EvalBudget) -> Result<Vec<String>, Fault> {
    let Value::List(list) = value else {
        return Err("Expected a text list.".into());
    };
    let list = list.borrow();
    let mut out = Vec::new();
    out.try_reserve_exact(list.len())
        .map_err(|_| Fault::from("Could not reserve URI query list."))?;
    for i in 0..list.len() {
        charge(budget, 1)?;
        let item = list
            .get(i)
            .map_err(|e| e.to_string())?
            .as_text()
            .ok_or_else(|| Fault::from("Expected a text list."))?;
        charge(budget, item.len())?;
        out.push(item.to_owned());
    }
    Ok(out)
}

pub(super) fn call(
    name: &str,
    args: Vec<Value>,
    value_limit: usize,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    let limits = uri_limits(value_limit);

    match name {
        "uri.build" => {
            if args.len() != 5 {
                return Err("uri.build expects scheme, authority, path, query, fragment.".into());
            }
            let components = UriComponents {
                scheme: text(&args[0])?.to_owned(),
                authority: text(&args[1])?.to_owned(),
                path: text(&args[2])?.to_owned(),
                query: text(&args[3])?.to_owned(),
                fragment: text(&args[4])?.to_owned(),
            };
            let work = components.scheme.len()
                + components.authority.len()
                + components.path.len()
                + components.query.len()
                + components.fragment.len()
                + 1;
            charge(budget, work)?;
            let built = build_uri(&components, limits).map_err(map_error)?;
            charge(budget, built.len())?;
            Ok(Value::Text(built.into()))
        }
        "uri.build_query" => {
            if args.len() != 2 {
                return Err("uri.build_query expects keys and values text lists.".into());
            }
            let keys_owned = read_text_list(&args[0], budget)?;
            let values_owned = read_text_list(&args[1], budget)?;
            let keys: Vec<&str> = keys_owned.iter().map(String::as_str).collect();
            let values: Vec<&str> = values_owned.iter().map(String::as_str).collect();
            let built = build_query_pairs(&keys, &values, limits).map_err(map_error)?;
            charge(budget, built.len().saturating_add(1))?;
            Ok(Value::Text(built.into()))
        }
        _ => {
            let input = text(
                args.first()
                    .ok_or_else(|| Fault::from("Expected a text input."))?,
            )?;
            charge(budget, input.len().saturating_add(1))?;
            match name {
                "uri.percent_encode" => {
                    let encoded = percent_encode(input, limits).map_err(map_error)?;
                    charge(budget, encoded.len())?;
                    Ok(Value::Text(encoded.into()))
                }
                "uri.percent_decode" => {
                    let decoded = percent_decode(input, limits).map_err(map_error)?;
                    charge(budget, decoded.len())?;
                    Ok(Value::Text(decoded.into()))
                }
                "uri.scheme" | "uri.authority" | "uri.path" | "uri.query" | "uri.fragment" => {
                    let c = parse_uri(input, limits).map_err(map_error)?;
                    let part = match name {
                        "uri.scheme" => c.scheme,
                        "uri.authority" => c.authority,
                        "uri.path" => c.path,
                        "uri.query" => c.query,
                        "uri.fragment" => c.fragment,
                        _ => unreachable!("closed URI component list"),
                    };
                    charge(budget, part.len())?;
                    Ok(Value::Text(part.into()))
                }
                "uri.parse_components" => {
                    let c = parse_uri(input, limits).map_err(map_error)?;
                    make_text_list(
                        vec![c.scheme, c.authority, c.path, c.query, c.fragment],
                        budget,
                    )
                }
                "uri.parse_query_keys" => {
                    let pairs = parse_query_pairs(input, limits).map_err(map_error)?;
                    let keys = pairs.into_iter().map(|(k, _)| k).collect();
                    make_text_list(keys, budget)
                }
                "uri.parse_query_values" => {
                    let pairs = parse_query_pairs(input, limits).map_err(map_error)?;
                    let values = pairs.into_iter().map(|(_, v)| v).collect();
                    make_text_list(values, budget)
                }
                _ => Err("Unknown candidate URI library function.".into()),
            }
        }
    }
}
