//! Isolated, bounded RFC 6901-style JSON Pointer lookup prototype (#432)
//! over already-parsed `JsonVal` values (`vilok::json_prototype::JsonVal`).
//!
//! Escaping and indexing conventions:
//! - Empty pointer `""` selects the root `JsonVal` unchanged.
//! - Non-empty pointers must begin with `'/'`; segments are separated by `'/'`.
//! - Within each segment, `~1` unescapes to `'/'` and `~0` unescapes to `'~'`
//!   (in a single left-to-right pass so `~01` becomes `"~1"`, not `'/'`). Any
//!   other `'~'` sequence (including trailing `'~'`) is rejected.
//! - For `JsonVal::List`, RFC 6901 0-based non-negative integer tokens (`"0"`
//!   or `[1-9][0-9]*`, no leading zeros or signs) are converted to 0-based Rust
//!   indices while also recording ViLok's 1-based source position (`index + 1`)
//!   in diagnostics; ViLok's existing 1-based source indexing is unchanged.
//! - No patching (`-` append token is rejected), no host I/O, no new grammar.
#![forbid(unsafe_code)]

use std::fmt;
use vilok::json_prototype::JsonVal;

pub const MAX_POINTER_BYTES: usize = 4_096;
pub const MAX_POINTER_DEPTH: usize = 64;
pub const MAX_WORK: usize = 16_384;

/// Inclusive resource limits for bounded JSON Pointer traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerLimits {
    pub max_pointer_bytes: usize,
    pub max_depth: usize,
    pub max_work: usize,
}

impl Default for PointerLimits {
    fn default() -> Self {
        Self {
            max_pointer_bytes: MAX_POINTER_BYTES,
            max_depth: MAX_POINTER_DEPTH,
            max_work: MAX_WORK,
        }
    }
}

/// Checked failure modes for RFC 6901 path traversal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PointerError {
    PointerTooLong {
        len: usize,
        max: usize,
    },
    DepthLimitExceeded {
        depth: usize,
        max: usize,
    },
    WorkLimitExceeded {
        max: usize,
    },
    InvalidPointerStart,
    MalformedEscape {
        segment_index: usize,
    },
    MissingKey {
        segment_index: usize,
        key: String,
    },
    InvalidArrayIndex {
        segment_index: usize,
        token: String,
    },
    IndexOutOfRange {
        segment_index: usize,
        one_based_position: usize,
        len: usize,
    },
    KindMismatch {
        segment_index: usize,
        expected: &'static str,
        actual: &'static str,
    },
}

impl fmt::Display for PointerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PointerTooLong { len, max } => {
                write!(formatter, "pointer length {len} bytes exceeds limit {max}.")
            }
            Self::DepthLimitExceeded { depth, max } => {
                write!(formatter, "pointer depth {depth} exceeds limit {max}.")
            }
            Self::WorkLimitExceeded { max } => {
                write!(formatter, "pointer traversal exceeded work limit {max}.")
            }
            Self::InvalidPointerStart => {
                formatter.write_str("non-empty JSON Pointer must start with '/'.")
            }
            Self::MalformedEscape { segment_index } => {
                write!(
                    formatter,
                    "malformed '~' escape in pointer segment {segment_index}."
                )
            }
            Self::MissingKey { segment_index, key } => {
                write!(
                    formatter,
                    "missing key '{key}' at pointer segment {segment_index}."
                )
            }
            Self::InvalidArrayIndex {
                segment_index,
                token,
            } => write!(
                formatter,
                "invalid RFC 6901 list index '{token}' at pointer segment {segment_index}."
            ),
            Self::IndexOutOfRange {
                segment_index,
                one_based_position,
                len,
            } => write!(
                formatter,
                "list position {one_based_position} (1-based) is out of range for length {len} at pointer segment {segment_index}."
            ),
            Self::KindMismatch {
                segment_index,
                expected,
                actual,
            } => write!(
                formatter,
                "expected {expected} at pointer segment {segment_index}, found {actual}."
            ),
        }
    }
}

fn kind_name(value: &JsonVal) -> &'static str {
    match value {
        JsonVal::Decimal(_) => "number",
        JsonVal::Text(_) => "text",
        JsonVal::Flag(_) => "flag",
        JsonVal::List(_) => "list",
        JsonVal::Record(_) => "record",
    }
}

fn charge(work: &mut usize, amount: usize, max_work: usize) -> Result<(), PointerError> {
    let next = work.saturating_add(amount);
    if next > max_work {
        return Err(PointerError::WorkLimitExceeded { max: max_work });
    }
    *work = next;
    Ok(())
}

fn unescape_segment(
    raw: &str,
    segment_index: usize,
    work: &mut usize,
    max_work: usize,
) -> Result<String, PointerError> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        charge(work, 1, max_work)?;
        if ch == '~' {
            match chars.next() {
                Some('0') => {
                    charge(work, 1, max_work)?;
                    out.push('~');
                }
                Some('1') => {
                    charge(work, 1, max_work)?;
                    out.push('/');
                }
                _ => return Err(PointerError::MalformedEscape { segment_index }),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_rfc6901_index(token: &str, segment_index: usize) -> Result<usize, PointerError> {
    if token == "0" {
        return Ok(0);
    }
    let bytes = token.as_bytes();
    if bytes.is_empty()
        || !matches!(bytes[0], b'1'..=b'9')
        || !bytes[1..].iter().all(u8::is_ascii_digit)
    {
        return Err(PointerError::InvalidArrayIndex {
            segment_index,
            token: token.to_string(),
        });
    }
    token
        .parse::<usize>()
        .map_err(|_| PointerError::InvalidArrayIndex {
            segment_index,
            token: token.to_string(),
        })
}

/// Traverse `root` according to an RFC 6901 JSON Pointer `pointer`, returning a
/// borrowed reference to the target `JsonVal` without copying the subtree.
pub fn lookup_json_pointer<'a>(
    root: &'a JsonVal,
    pointer: &str,
    limits: PointerLimits,
) -> Result<&'a JsonVal, PointerError> {
    let max_bytes = limits.max_pointer_bytes.min(MAX_POINTER_BYTES);
    if pointer.len() > max_bytes {
        return Err(PointerError::PointerTooLong {
            len: pointer.len(),
            max: max_bytes,
        });
    }

    let max_work = limits.max_work.min(MAX_WORK);
    let mut work = 0usize;
    charge(&mut work, 1, max_work)?;

    if pointer.is_empty() {
        return Ok(root);
    }
    let Some(rest) = pointer.strip_prefix('/') else {
        return Err(PointerError::InvalidPointerStart);
    };

    let max_depth = limits.max_depth.min(MAX_POINTER_DEPTH);
    let mut current = root;
    for (segment_index, raw_segment) in rest.split('/').enumerate() {
        let depth = segment_index + 1;
        if depth > max_depth {
            return Err(PointerError::DepthLimitExceeded {
                depth,
                max: max_depth,
            });
        }
        charge(&mut work, 1, max_work)?;

        let key = unescape_segment(raw_segment, segment_index, &mut work, max_work)?;
        match current {
            JsonVal::Record(map) => {
                current = map
                    .get(&key)
                    .ok_or(PointerError::MissingKey { segment_index, key })?;
            }
            JsonVal::List(items) => {
                let idx = parse_rfc6901_index(&key, segment_index)?;
                let one_based = idx.saturating_add(1);
                current = items.get(idx).ok_or(PointerError::IndexOutOfRange {
                    segment_index,
                    one_based_position: one_based,
                    len: items.len(),
                })?;
            }
            other => {
                return Err(PointerError::KindMismatch {
                    segment_index,
                    expected: "record or list",
                    actual: kind_name(other),
                });
            }
        }
    }

    Ok(current)
}
