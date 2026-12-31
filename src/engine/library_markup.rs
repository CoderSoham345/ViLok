//! Candidate bounded structured markup library bridge (`candidate-markup-data`).
//!
//! Parses a strict, in-memory XML-like subset with no DTDs, entity declarations,
//! processing instructions, comments, CDATA, or external resource access.
//! All limits share the host run work budget.
use super::*;
use crate::markup_prototype::{
    MarkupError, MarkupLimits, count_elements_metered, extract_children_texts_metered,
    extract_element_attrs_metered, extract_element_texts_metered, parse_markup_metered,
};

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    use Kind::{Number, Text};
    let text_list = Kind::List(ElementKind::Text);
    Some(match name {
        "markup.root_name" => (vec![Text], Text),
        "markup.count_elements" => (vec![Text, Text], Number),
        "markup.extract_texts" => (vec![Text, Text], text_list),
        "markup.extract_attrs" => (vec![Text, Text, Text], text_list),
        "markup.extract_children_text" => (vec![Text, Text, Text], text_list),
        _ => return None,
    })
}

fn text(value: &Value) -> Result<&str, Fault> {
    match value {
        Value::Text(value) => Ok(value),
        _ => Err("Expected text in this markup library call.".into()),
    }
}

fn charge(budget: &EvalBudget, work: usize) -> Result<(), Fault> {
    budget
        .lists
        .charge_steps(work)
        .map_err(|e| e.to_string().into())
}

fn map_error(error: MarkupError) -> Fault {
    if error.is_uncatchable() {
        Fault::from(error.message)
    } else {
        Fault::skippable(error.message)
    }
}

fn remaining_steps(budget: &EvalBudget) -> usize {
    budget
        .lists
        .limits()
        .max_iterations
        .saturating_sub(budget.lists.steps())
}

fn metered<T>(
    budget: &EvalBudget,
    operation: impl FnOnce(&mut usize, usize) -> Result<T, MarkupError>,
) -> Result<T, Fault> {
    let mut steps = 0;
    let remaining = remaining_steps(budget);
    let result = operation(&mut steps, remaining);
    charge(budget, steps.min(remaining))?;
    result.map_err(map_error)
}

fn bounded_limits(value_limit: usize, budget: &EvalBudget) -> MarkupLimits {
    let defaults = MarkupLimits::default();
    let remaining = budget
        .lists
        .limits()
        .max_iterations
        .saturating_sub(budget.lists.steps());
    MarkupLimits {
        max_bytes: defaults.max_bytes.min(value_limit),
        max_depth: defaults.max_depth,
        max_nodes: defaults.max_nodes,
        max_attrs_per_node: defaults.max_attrs_per_node,
        max_name_bytes: defaults.max_name_bytes,
        max_text_bytes: defaults.max_text_bytes.min(value_limit),
        max_output_bytes: defaults.max_output_bytes.min(value_limit),
        max_steps: defaults.max_steps.min(remaining),
    }
}

fn make_text_list(items: Vec<String>, budget: &EvalBudget) -> Result<Value, Fault> {
    let limits = ListLimits::default();
    if items.len() > limits.max_elements {
        return Err("Extracted markup items exceed the list element limit.".into());
    }
    let mut total_bytes = 0usize;
    for item in &items {
        charge(budget, item.len().saturating_add(1))?;
        total_bytes = total_bytes
            .checked_add(item.len())
            .filter(|&n| n <= limits.max_text_bytes)
            .ok_or_else(|| Fault::from("Extracted markup items exceed the list text limit."))?;
        if item.chars().any(char::is_control) {
            return Err(Fault::skippable(
                "Extracted markup text contains a control character that cannot be stored in a text list.",
            ));
        }
    }
    charge(budget, items.len().saturating_add(total_bytes))?;
    let mut list = List::new_typed(ElementKind::Text, limits, &budget.lists);
    for item in items {
        list.add(ListElement::text_rc(item.into()))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::List(Rc::new(RefCell::new(list))))
}

pub(super) fn call(
    name: &str,
    args: Vec<Value>,
    value_limit: usize,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    let source = text(
        args.first()
            .ok_or_else(|| Fault::from("Expected markup text."))?,
    )?;
    charge(budget, source.len().saturating_add(1))?;
    let limits = bounded_limits(value_limit, budget);
    let doc = metered(budget, |steps, _| {
        parse_markup_metered(source, limits, steps)
    })?;

    match name {
        "markup.root_name" => {
            charge(budget, doc.root.name.len().saturating_add(1))?;
            Ok(Value::Text(doc.root.name.into()))
        }
        "markup.count_elements" => {
            let tag = text(
                args.get(1)
                    .ok_or_else(|| Fault::from("Expected an element name."))?,
            )?;
            charge(budget, tag.len().saturating_add(1))?;
            let count = metered(budget, |steps, limit| {
                count_elements_metered(&doc, tag, steps, limit)
            })?;
            let n = i64::try_from(count)
                .map_err(|_| Fault::from("The markup element count is too large."))?;
            Ok(Value::Number(Decimal::from(n)))
        }
        "markup.extract_texts" => {
            let tag = text(
                args.get(1)
                    .ok_or_else(|| Fault::from("Expected an element name."))?,
            )?;
            charge(budget, tag.len().saturating_add(1))?;
            let items = metered(budget, |steps, limit| {
                extract_element_texts_metered(&doc, tag, limits.max_output_bytes, steps, limit)
            })?;
            make_text_list(items, budget)
        }
        "markup.extract_attrs" => {
            let tag = text(
                args.get(1)
                    .ok_or_else(|| Fault::from("Expected an element name."))?,
            )?;
            let attr = text(
                args.get(2)
                    .ok_or_else(|| Fault::from("Expected an attribute name."))?,
            )?;
            charge(
                budget,
                tag.len().saturating_add(attr.len()).saturating_add(1),
            )?;
            let items = metered(budget, |steps, limit| {
                extract_element_attrs_metered(
                    &doc,
                    tag,
                    attr,
                    limits.max_output_bytes,
                    steps,
                    limit,
                )
            })?;
            make_text_list(items, budget)
        }
        "markup.extract_children_text" => {
            let parent_tag = text(
                args.get(1)
                    .ok_or_else(|| Fault::from("Expected a parent element name."))?,
            )?;
            let child_tag = text(
                args.get(2)
                    .ok_or_else(|| Fault::from("Expected a child element name."))?,
            )?;
            charge(
                budget,
                parent_tag
                    .len()
                    .saturating_add(child_tag.len())
                    .saturating_add(1),
            )?;
            let items = metered(budget, |steps, limit| {
                extract_children_texts_metered(
                    &doc,
                    parent_tag,
                    child_tag,
                    limits.max_output_bytes,
                    steps,
                    limit,
                )
            })?;
            make_text_list(items, budget)
        }
        _ => Err("Unknown candidate markup library function.".into()),
    }
}
