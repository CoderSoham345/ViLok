#![forbid(unsafe_code)]

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateErrorKind {
    UnclosedPlaceholder,
    EmptyPlaceholder,
    MissingKey,
    InputLimitExceeded,
    OutputLimitExceeded,
    PlaceholderLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    pub kind: TemplateErrorKind,
    pub message: String,
}

impl TemplateError {
    fn new(kind: TemplateErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            TemplateErrorKind::InputLimitExceeded
                | TemplateErrorKind::OutputLimitExceeded
                | TemplateErrorKind::PlaceholderLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateLimits {
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_placeholders: usize,
}

fn push_checked(out: &mut String, s: &str, max_output_bytes: usize) -> Result<(), TemplateError> {
    let next = out.len().checked_add(s.len()).ok_or_else(|| {
        TemplateError::new(
            TemplateErrorKind::OutputLimitExceeded,
            "output size overflow",
        )
    })?;
    if next > max_output_bytes {
        return Err(TemplateError::new(
            TemplateErrorKind::OutputLimitExceeded,
            format!("output exceeded max_output_bytes ({max_output_bytes})"),
        ));
    }
    out.push_str(s);
    Ok(())
}

pub fn fill_template(
    template: &str,
    values: &BTreeMap<String, String>,
    limits: TemplateLimits,
) -> Result<String, TemplateError> {
    if template.len() > limits.max_input_bytes {
        return Err(TemplateError::new(
            TemplateErrorKind::InputLimitExceeded,
            format!(
                "template exceeded max_input_bytes ({})",
                limits.max_input_bytes
            ),
        ));
    }
    let mut out = String::new();
    let mut rest = template;
    let mut placeholders = 0usize;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(r"\{\{") {
            push_checked(&mut out, "{{", limits.max_output_bytes)?;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{{") {
            let end = after.find("}}").ok_or_else(|| {
                TemplateError::new(
                    TemplateErrorKind::UnclosedPlaceholder,
                    "unclosed placeholder `{{`",
                )
            })?;
            let key = after[..end].trim();
            if key.is_empty() {
                return Err(TemplateError::new(
                    TemplateErrorKind::EmptyPlaceholder,
                    "empty placeholder `{{}}`",
                ));
            }
            placeholders = placeholders.checked_add(1).ok_or_else(|| {
                TemplateError::new(
                    TemplateErrorKind::PlaceholderLimitExceeded,
                    "placeholder count overflow",
                )
            })?;
            if placeholders > limits.max_placeholders {
                return Err(TemplateError::new(
                    TemplateErrorKind::PlaceholderLimitExceeded,
                    format!(
                        "placeholder count exceeded max_placeholders ({})",
                        limits.max_placeholders
                    ),
                ));
            }
            let val = values.get(key).ok_or_else(|| {
                TemplateError::new(
                    TemplateErrorKind::MissingKey,
                    format!("missing template key `{key}`"),
                )
            })?;
            push_checked(&mut out, val, limits.max_output_bytes)?;
            rest = &after[end + 2..];
            continue;
        }
        let ch = rest.chars().next().expect("non-empty");
        let len = ch.len_utf8();
        push_checked(&mut out, &rest[..len], limits.max_output_bytes)?;
        rest = &rest[len..];
    }
    Ok(out)
}
