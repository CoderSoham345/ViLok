#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatValue {
    Text(String),
    Decimal { scaled: i128, scale: u32 },
    Int(i128),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatErrorKind {
    UnclosedPlaceholder,
    EmptyPlaceholder,
    MissingKey,
    DuplicatePlaceholder,
    UnrecognizedKey,
    UnsupportedOption,
    InvalidWidth,
    InvalidPrecision,
    TypeMismatch,
    InputLimitExceeded,
    OutputLimitExceeded,
    PlaceholderLimitExceeded,
    PaddingLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub kind: FormatErrorKind,
    pub message: String,
}

impl FormatError {
    fn new(kind: FormatErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            FormatErrorKind::InputLimitExceeded
                | FormatErrorKind::OutputLimitExceeded
                | FormatErrorKind::PlaceholderLimitExceeded
                | FormatErrorKind::PaddingLimitExceeded
                | FormatErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatLimits {
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_placeholders: usize,
    pub max_padding_width: usize,
    pub max_steps: usize,
}

fn push_checked(out: &mut String, s: &str, max_output_bytes: usize) -> Result<(), FormatError> {
    let next = out.len().checked_add(s.len()).ok_or_else(|| {
        FormatError::new(FormatErrorKind::OutputLimitExceeded, "output size overflow")
    })?;
    if next > max_output_bytes {
        return Err(FormatError::new(
            FormatErrorKind::OutputLimitExceeded,
            format!("output exceeded max_output_bytes ({max_output_bytes})"),
        ));
    }
    out.push_str(s);
    Ok(())
}

fn format_decimal(
    scaled: i128,
    scale: u32,
    precision: Option<u32>,
    max_output_bytes: usize,
) -> Result<String, FormatError> {
    let neg = scaled < 0;
    let mut mag = scaled.unsigned_abs();
    let target = precision.unwrap_or(scale);
    if target > scale {
        let diff = target - scale;
        let factor = 10u128.checked_pow(diff).ok_or_else(|| {
            FormatError::new(
                FormatErrorKind::InvalidPrecision,
                "decimal precision overflow",
            )
        })?;
        mag = mag.checked_mul(factor).ok_or_else(|| {
            FormatError::new(
                FormatErrorKind::InvalidPrecision,
                "decimal precision overflow",
            )
        })?;
    } else if scale > target {
        let diff = scale - target;
        let divisor = 10u128.checked_pow(diff).ok_or_else(|| {
            FormatError::new(
                FormatErrorKind::InvalidPrecision,
                "decimal precision overflow",
            )
        })?;
        let q = mag / divisor;
        let r = mag % divisor;
        mag = if r.checked_mul(2).is_some_and(|d| d >= divisor) {
            q.checked_add(1).ok_or_else(|| {
                FormatError::new(
                    FormatErrorKind::InvalidPrecision,
                    "decimal rounding overflow",
                )
            })?
        } else {
            q
        };
    }
    let digits = mag.to_string();
    let t = target as usize;
    let int_len = if digits.len() > t {
        digits.len() - t
    } else {
        1
    };
    let sign_len = usize::from(neg && mag != 0);
    let dot_len = usize::from(t > 0);
    let need = sign_len
        .saturating_add(int_len)
        .saturating_add(dot_len)
        .saturating_add(t);
    if need > max_output_bytes {
        return Err(FormatError::new(
            FormatErrorKind::OutputLimitExceeded,
            format!("output exceeded max_output_bytes ({max_output_bytes})"),
        ));
    }
    let body = if t == 0 {
        digits
    } else if digits.len() <= t {
        format!("0.{}{}", "0".repeat(t - digits.len()), digits)
    } else {
        let split = digits.len() - t;
        format!("{}.{}", &digits[..split], &digits[split..])
    };
    Ok(if neg && mag != 0 {
        format!("-{body}")
    } else {
        body
    })
}

fn apply_align(
    text: String,
    align: Align,
    width: usize,
    max_output_bytes: usize,
) -> Result<String, FormatError> {
    let char_len = text.chars().count();
    if char_len >= width {
        if text.len() > max_output_bytes {
            return Err(FormatError::new(
                FormatErrorKind::OutputLimitExceeded,
                format!("output exceeded max_output_bytes ({max_output_bytes})"),
            ));
        }
        return Ok(text);
    }
    let pad = width - char_len;
    let need = text.len().checked_add(pad).ok_or_else(|| {
        FormatError::new(FormatErrorKind::OutputLimitExceeded, "output size overflow")
    })?;
    if need > max_output_bytes {
        return Err(FormatError::new(
            FormatErrorKind::OutputLimitExceeded,
            format!("output exceeded max_output_bytes ({max_output_bytes})"),
        ));
    }
    Ok(match align {
        Align::Left => format!("{text}{}", " ".repeat(pad)),
        Align::Right => format!("{}{text}", " ".repeat(pad)),
        Align::Center => {
            let left = pad / 2;
            let right = pad - left;
            format!("{}{text}{}", " ".repeat(left), " ".repeat(right))
        }
    })
}

pub fn format_unified(
    template: &str,
    values: &BTreeMap<String, FormatValue>,
    reject_unrecognized: bool,
    reject_duplicates: bool,
    limits: FormatLimits,
) -> Result<String, FormatError> {
    if template.len() > limits.max_input_bytes {
        return Err(FormatError::new(
            FormatErrorKind::InputLimitExceeded,
            format!(
                "template exceeded max_input_bytes ({})",
                limits.max_input_bytes
            ),
        ));
    }
    let mut out = String::new();
    let mut rest = template;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut placeholders = 0usize;
    let mut steps = 0usize;
    while !rest.is_empty() {
        steps = steps.checked_add(1).ok_or_else(|| {
            FormatError::new(FormatErrorKind::StepLimitExceeded, "step counter overflow")
        })?;
        if steps > limits.max_steps {
            return Err(FormatError::new(
                FormatErrorKind::StepLimitExceeded,
                format!("formatting exceeded max_steps ({})", limits.max_steps),
            ));
        }
        if let Some(after) = rest.strip_prefix(r"\{\{") {
            push_checked(&mut out, "{{", limits.max_output_bytes)?;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{{") {
            let end = after.find("}}").ok_or_else(|| {
                FormatError::new(
                    FormatErrorKind::UnclosedPlaceholder,
                    "unclosed placeholder `{{`",
                )
            })?;
            let token = after[..end].trim();
            if token.is_empty() {
                return Err(FormatError::new(
                    FormatErrorKind::EmptyPlaceholder,
                    "empty placeholder `{{}}`",
                ));
            }
            placeholders = placeholders.checked_add(1).ok_or_else(|| {
                FormatError::new(
                    FormatErrorKind::PlaceholderLimitExceeded,
                    "placeholder count overflow",
                )
            })?;
            if placeholders > limits.max_placeholders {
                return Err(FormatError::new(
                    FormatErrorKind::PlaceholderLimitExceeded,
                    format!(
                        "placeholder count exceeded max_placeholders ({})",
                        limits.max_placeholders
                    ),
                ));
            }
            let (key, spec) = match token.split_once(':') {
                Some((k, s)) => (k.trim(), Some(s.trim())),
                None => (token, None),
            };
            if key.is_empty() {
                return Err(FormatError::new(
                    FormatErrorKind::EmptyPlaceholder,
                    "empty placeholder name",
                ));
            }
            if !seen.insert(key.to_string()) && reject_duplicates {
                return Err(FormatError::new(
                    FormatErrorKind::DuplicatePlaceholder,
                    format!("duplicate placeholder `{key}`"),
                ));
            }
            let val = values.get(key).ok_or_else(|| {
                FormatError::new(
                    FormatErrorKind::MissingKey,
                    format!("missing placeholder key `{key}`"),
                )
            })?;
            let rendered = match spec {
                None => match val {
                    FormatValue::Text(t) => {
                        let next = out.len().checked_add(t.len()).ok_or_else(|| {
                            FormatError::new(
                                FormatErrorKind::OutputLimitExceeded,
                                "output size overflow",
                            )
                        })?;
                        if next > limits.max_output_bytes {
                            return Err(FormatError::new(
                                FormatErrorKind::OutputLimitExceeded,
                                format!(
                                    "output exceeded max_output_bytes ({})",
                                    limits.max_output_bytes
                                ),
                            ));
                        }
                        t.clone()
                    }
                    FormatValue::Int(n) => n.to_string(),
                    FormatValue::Bool(b) => b.to_string(),
                    FormatValue::Decimal { scaled, scale } => {
                        format_decimal(*scaled, *scale, None, limits.max_output_bytes)?
                    }
                },
                Some(s) if s.starts_with('<') || s.starts_with('>') || s.starts_with('^') => {
                    let align = match s.chars().next() {
                        Some('<') => Align::Left,
                        Some('>') => Align::Right,
                        _ => Align::Center,
                    };
                    let width: usize = s[1..].parse().map_err(|_| {
                        FormatError::new(
                            FormatErrorKind::InvalidWidth,
                            format!("invalid padding width `{s}`"),
                        )
                    })?;
                    if width > limits.max_padding_width {
                        return Err(FormatError::new(
                            FormatErrorKind::PaddingLimitExceeded,
                            format!(
                                "padding width {width} exceeded max_padding_width ({})",
                                limits.max_padding_width
                            ),
                        ));
                    }
                    let base = match val {
                        FormatValue::Text(t) => {
                            let next = out.len().checked_add(t.len()).ok_or_else(|| {
                                FormatError::new(
                                    FormatErrorKind::OutputLimitExceeded,
                                    "output size overflow",
                                )
                            })?;
                            if next > limits.max_output_bytes {
                                return Err(FormatError::new(
                                    FormatErrorKind::OutputLimitExceeded,
                                    format!(
                                        "output exceeded max_output_bytes ({})",
                                        limits.max_output_bytes
                                    ),
                                ));
                            }
                            t.clone()
                        }
                        FormatValue::Int(n) => n.to_string(),
                        FormatValue::Bool(b) => b.to_string(),
                        FormatValue::Decimal { scaled, scale } => {
                            format_decimal(*scaled, *scale, None, limits.max_output_bytes)?
                        }
                    };
                    apply_align(base, align, width, limits.max_output_bytes)?
                }
                Some(s) => {
                    if let Ok(prec) = s.parse::<u32>() {
                        match val {
                            FormatValue::Decimal { scaled, scale } => format_decimal(
                                *scaled,
                                *scale,
                                Some(prec),
                                limits.max_output_bytes,
                            )?,
                            FormatValue::Int(n) => {
                                format_decimal(*n, 0, Some(prec), limits.max_output_bytes)?
                            }
                            _ => {
                                return Err(FormatError::new(
                                    FormatErrorKind::TypeMismatch,
                                    format!(
                                        "precision format `{s}` requires a numeric value for `{key}`"
                                    ),
                                ));
                            }
                        }
                    } else {
                        return Err(FormatError::new(
                            FormatErrorKind::UnsupportedOption,
                            format!("unsupported format option `{s}`"),
                        ));
                    }
                }
            };
            push_checked(&mut out, &rendered, limits.max_output_bytes)?;
            rest = &after[end + 2..];
            continue;
        }
        let ch = rest.chars().next().expect("non-empty");
        let len = ch.len_utf8();
        push_checked(&mut out, &rest[..len], limits.max_output_bytes)?;
        rest = &rest[len..];
    }
    if reject_unrecognized {
        for k in values.keys() {
            if !seen.contains(k) {
                return Err(FormatError::new(
                    FormatErrorKind::UnrecognizedKey,
                    format!("unrecognized placeholder key `{k}`"),
                ));
            }
        }
    }
    Ok(out)
}
