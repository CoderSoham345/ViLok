//! Isolated, bounded atomic patch-application prototype (#468) over
//! immutable `JsonVal` values (`vilok::json_prototype::JsonVal`), aligned with
//! the RFC 6901-style JSON Pointer traversal contract from #432
//! (`src/json_pointer_prototype.rs`).
//!
//! # Model & Path Alignment (#432)
//! - Operates on `vilok::json_prototype::JsonVal` (`Decimal`, `Text`, `Flag`,
//!   `List`, `Record`), avoiding duplicate value enums.
//! - Path validation and unescaping mirror `src/json_pointer_prototype.rs`:
//!   - Empty pointer `""` targets the root value.
//!   - Non-empty pointers must start with `'/'`; segments are separated by `'/'`.
//!   - `~1` unescapes to `'/'` and `~0` unescapes to `'~'` in a single
//!     left-to-right pass (`~01` -> `"~1"`). Any other `'~'` sequence or
//!     trailing `'~'` is rejected with `PatchErrorKind::MalformedEscape`.
//!   - For `JsonVal::List`, RFC 6901 0-based non-negative integer tokens (`"0"`
//!     or `[1-9][0-9]*`, no leading zeros or signs) are used for indexing,
//!     while diagnostics report ViLok's 1-based position (`index + 1`).
//!   - For `PatchOp::Insert` at a leaf `JsonVal::List`, both numeric indices in
//!     `0..=len` and the RFC 6902 append token `"-"` are accepted; `Replace`,
//!     `Remove`, and intermediate `List` segments reject `"-"` as
//!     `InvalidArrayIndex`, matching #432.
//! - Note on duplication: because `src/json_pointer_prototype.rs` is an
//!   isolated proposal not exported from `src/lib.rs`, pointer unescaping and
//!   RFC 6901 index parsing are kept local here with identical semantics so
//!   this file remains self-contained and does not require modifying `lib.rs`.
//!
//! # Deterministic & Atomic Behavior
//! - `apply_patch` takes `&JsonVal` (immutable borrow) and a slice of
//!   `PatchOp` (`Replace`, `Insert`, `Remove`).
//! - Operations are applied sequentially to a staged working copy. Later
//!   operations observe the effects of earlier operations (supporting
//!   overlapping paths and index shifts deterministically).
//! - If any operation fails validation, path lookup, or resource budgeting
//!   (including the final operation), the staged copy is dropped and
//!   `Err(PatchError)` is returned. The original `root` is never modified and
//!   partial results are never published.
//!
//! # Complexity & Explicit Resource Limits
//! - Staging clones `root` once (`O(|root|)` nodes and text bytes).
//! - Each operation parses its pointer (`O(|pointer|)`), traverses `O(depth)`
//!   segments, and for `List` `Insert`/`Remove` shifts `O(len - idx)` elements.
//! - Every step charges work *before* executing the corresponding work.
//! - `PatchLimits` bounds:
//!   - `max_ops` (hard cap `256`)
//!   - `max_pointer_bytes` (hard cap `4_096`, aligned with #432)
//!   - `max_depth` (hard cap `64`, aligned with #432)
//!   - `max_node_copies` (hard cap `16_384`)
//!   - `max_text_bytes` (hard cap `1_048_576`)
//!   - `max_work` (hard cap `65_536`)
//!
//! # Remaining Limitations
//! - Proposal-only: no ViLok grammar changes, no parser, no host I/O, and no
//!   changes to `src/lib.rs` or `Cargo.toml`.
//! - Staging clones `root` eagerly rather than using persistent structural
//!   sharing (`Rc`/`Arc`), so `max_node_copies` and `max_text_bytes` must
//!   accommodate the initial working copy as well as inserted/modified nodes.
#![forbid(unsafe_code)]

use std::fmt;
use vilok::json_prototype::JsonVal;

pub const HARD_MAX_OPS: usize = 256;
pub const HARD_MAX_POINTER_BYTES: usize = 4_096;
pub const HARD_MAX_DEPTH: usize = 64;
pub const HARD_MAX_NODE_COPIES: usize = 16_384;
pub const HARD_MAX_TEXT_BYTES: usize = 1_048_576;
pub const HARD_MAX_WORK: usize = 65_536;

/// Inclusive resource limits for bounded atomic patch application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchLimits {
    pub max_ops: usize,
    pub max_pointer_bytes: usize,
    pub max_depth: usize,
    pub max_node_copies: usize,
    pub max_text_bytes: usize,
    pub max_work: usize,
}

impl Default for PatchLimits {
    fn default() -> Self {
        Self {
            max_ops: HARD_MAX_OPS,
            max_pointer_bytes: HARD_MAX_POINTER_BYTES,
            max_depth: HARD_MAX_DEPTH,
            max_node_copies: HARD_MAX_NODE_COPIES,
            max_text_bytes: HARD_MAX_TEXT_BYTES,
            max_work: HARD_MAX_WORK,
        }
    }
}

/// An explicit local patch operation over an immutable `JsonVal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchOp {
    /// Replace an existing target at `pointer` (including `""` for root).
    Replace { pointer: String, value: JsonVal },
    /// Insert a new entry at `pointer` (new record key or list index `0..=len` / `"-"`).
    Insert { pointer: String, value: JsonVal },
    /// Remove an existing entry at `pointer` (cannot target root `""`).
    Remove { pointer: String },
}

/// Typed failure modes for bounded atomic patch application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchErrorKind {
    TooManyOperations {
        count: usize,
        max: usize,
    },
    PointerTooLong {
        len: usize,
        max: usize,
    },
    DepthLimitExceeded {
        depth: usize,
        max: usize,
    },
    NodeCopyLimitExceeded {
        copies: usize,
        max: usize,
    },
    TextByteLimitExceeded {
        bytes: usize,
        max: usize,
    },
    WorkLimitExceeded {
        max: usize,
    },
    InvalidPointerStart,
    MalformedEscape {
        segment_index: usize,
    },
    InvalidRootOperation {
        op: &'static str,
    },
    MissingKey {
        segment_index: usize,
        key: String,
    },
    KeyAlreadyExists {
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

/// Failure returned when a patch batch is rejected; `op_index` identifies the
/// 0-based operation that failed (or `0` for batch-level rejections).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchError {
    pub op_index: usize,
    pub kind: PatchErrorKind,
}

impl PatchError {
    fn new(op_index: usize, kind: PatchErrorKind) -> Self {
        Self { op_index, kind }
    }

    pub fn is_resource_limit(&self) -> bool {
        matches!(
            self.kind,
            PatchErrorKind::TooManyOperations { .. }
                | PatchErrorKind::PointerTooLong { .. }
                | PatchErrorKind::DepthLimitExceeded { .. }
                | PatchErrorKind::NodeCopyLimitExceeded { .. }
                | PatchErrorKind::TextByteLimitExceeded { .. }
                | PatchErrorKind::WorkLimitExceeded { .. }
        )
    }
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "patch op {}: ", self.op_index)?;
        match &self.kind {
            PatchErrorKind::TooManyOperations { count, max } => {
                write!(f, "operation count {count} exceeds limit {max}.")
            }
            PatchErrorKind::PointerTooLong { len, max } => {
                write!(f, "pointer length {len} bytes exceeds limit {max}.")
            }
            PatchErrorKind::DepthLimitExceeded { depth, max } => {
                write!(f, "depth {depth} exceeds limit {max}.")
            }
            PatchErrorKind::NodeCopyLimitExceeded { copies, max } => {
                write!(f, "node copy count {copies} exceeds limit {max}.")
            }
            PatchErrorKind::TextByteLimitExceeded { bytes, max } => {
                write!(f, "text byte count {bytes} exceeds limit {max}.")
            }
            PatchErrorKind::WorkLimitExceeded { max } => {
                write!(f, "patch application exceeded work limit {max}.")
            }
            PatchErrorKind::InvalidPointerStart => {
                f.write_str("non-empty JSON Pointer must start with '/'.")
            }
            PatchErrorKind::MalformedEscape { segment_index } => {
                write!(
                    f,
                    "malformed '~' escape in pointer segment {segment_index}."
                )
            }
            PatchErrorKind::InvalidRootOperation { op } => {
                write!(f, "cannot apply '{op}' to root pointer \"\".")
            }
            PatchErrorKind::MissingKey { segment_index, key } => {
                write!(f, "missing key '{key}' at pointer segment {segment_index}.")
            }
            PatchErrorKind::KeyAlreadyExists { segment_index, key } => {
                write!(
                    f,
                    "key '{key}' already exists at pointer segment {segment_index}."
                )
            }
            PatchErrorKind::InvalidArrayIndex {
                segment_index,
                token,
            } => write!(
                f,
                "invalid RFC 6901 list index '{token}' at pointer segment {segment_index}."
            ),
            PatchErrorKind::IndexOutOfRange {
                segment_index,
                one_based_position,
                len,
            } => write!(
                f,
                "list position {one_based_position} (1-based) is out of range for length {len} at pointer segment {segment_index}."
            ),
            PatchErrorKind::KindMismatch {
                segment_index,
                expected,
                actual,
            } => write!(
                f,
                "expected {expected} at pointer segment {segment_index}, found {actual}."
            ),
        }
    }
}

impl std::error::Error for PatchError {}

struct Budget {
    max_pointer_bytes: usize,
    max_depth: usize,
    max_node_copies: usize,
    max_text_bytes: usize,
    max_work: usize,
    node_copies: usize,
    text_bytes: usize,
    work: usize,
}

impl Budget {
    fn from_limits(limits: PatchLimits) -> Self {
        Self {
            max_pointer_bytes: limits.max_pointer_bytes.min(HARD_MAX_POINTER_BYTES),
            max_depth: limits.max_depth.min(HARD_MAX_DEPTH),
            max_node_copies: limits.max_node_copies.min(HARD_MAX_NODE_COPIES),
            max_text_bytes: limits.max_text_bytes.min(HARD_MAX_TEXT_BYTES),
            max_work: limits.max_work.min(HARD_MAX_WORK),
            node_copies: 0,
            text_bytes: 0,
            work: 0,
        }
    }

    fn charge_work(&mut self, op_index: usize, amount: usize) -> Result<(), PatchError> {
        let next = self.work.saturating_add(amount);
        if next > self.max_work {
            return Err(PatchError::new(
                op_index,
                PatchErrorKind::WorkLimitExceeded { max: self.max_work },
            ));
        }
        self.work = next;
        Ok(())
    }

    fn charge_node_copies(&mut self, op_index: usize, amount: usize) -> Result<(), PatchError> {
        let next = self.node_copies.saturating_add(amount);
        if next > self.max_node_copies {
            return Err(PatchError::new(
                op_index,
                PatchErrorKind::NodeCopyLimitExceeded {
                    copies: next,
                    max: self.max_node_copies,
                },
            ));
        }
        self.node_copies = next;
        Ok(())
    }

    fn charge_text_bytes(&mut self, op_index: usize, amount: usize) -> Result<(), PatchError> {
        let next = self.text_bytes.saturating_add(amount);
        if next > self.max_text_bytes {
            return Err(PatchError::new(
                op_index,
                PatchErrorKind::TextByteLimitExceeded {
                    bytes: next,
                    max: self.max_text_bytes,
                },
            ));
        }
        self.text_bytes = next;
        Ok(())
    }

    /// Charge work, node copies, text bytes, and depth for a `JsonVal` subtree
    /// rooted at `base_depth` before cloning or inserting it.
    fn charge_value_subtree(
        &mut self,
        op_index: usize,
        value: &JsonVal,
        base_depth: usize,
    ) -> Result<(), PatchError> {
        let mut stack = vec![(value, base_depth)];
        while let Some((node, depth)) = stack.pop() {
            if depth > self.max_depth {
                return Err(PatchError::new(
                    op_index,
                    PatchErrorKind::DepthLimitExceeded {
                        depth,
                        max: self.max_depth,
                    },
                ));
            }
            self.charge_work(op_index, 1)?;
            self.charge_node_copies(op_index, 1)?;
            match node {
                JsonVal::Decimal(s) | JsonVal::Text(s) => {
                    self.charge_text_bytes(op_index, s.len())?;
                }
                JsonVal::Flag(_) => {}
                JsonVal::List(items) => {
                    let next_depth = depth.saturating_add(1);
                    for item in items {
                        stack.push((item, next_depth));
                    }
                }
                JsonVal::Record(map) => {
                    let next_depth = depth.saturating_add(1);
                    for (key, val) in map {
                        self.charge_text_bytes(op_index, key.len())?;
                        stack.push((val, next_depth));
                    }
                }
            }
        }
        Ok(())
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

fn unescape_segment(
    raw: &str,
    segment_index: usize,
    op_index: usize,
    budget: &mut Budget,
) -> Result<String, PatchError> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        budget.charge_work(op_index, 1)?;
        if ch == '~' {
            match chars.next() {
                Some('0') => {
                    budget.charge_work(op_index, 1)?;
                    out.push('~');
                }
                Some('1') => {
                    budget.charge_work(op_index, 1)?;
                    out.push('/');
                }
                _ => {
                    return Err(PatchError::new(
                        op_index,
                        PatchErrorKind::MalformedEscape { segment_index },
                    ));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_pointer(
    pointer: &str,
    op_index: usize,
    budget: &mut Budget,
) -> Result<Vec<String>, PatchError> {
    if pointer.len() > budget.max_pointer_bytes {
        return Err(PatchError::new(
            op_index,
            PatchErrorKind::PointerTooLong {
                len: pointer.len(),
                max: budget.max_pointer_bytes,
            },
        ));
    }

    if pointer.is_empty() {
        return Ok(Vec::new());
    }

    let Some(rest) = pointer.strip_prefix('/') else {
        return Err(PatchError::new(
            op_index,
            PatchErrorKind::InvalidPointerStart,
        ));
    };

    let mut segments = Vec::new();
    for (segment_index, raw_segment) in rest.split('/').enumerate() {
        let depth = segment_index + 1;
        if depth > budget.max_depth {
            return Err(PatchError::new(
                op_index,
                PatchErrorKind::DepthLimitExceeded {
                    depth,
                    max: budget.max_depth,
                },
            ));
        }
        budget.charge_work(op_index, 1)?;
        segments.push(unescape_segment(
            raw_segment,
            segment_index,
            op_index,
            budget,
        )?);
    }

    Ok(segments)
}

fn parse_rfc6901_index(
    token: &str,
    segment_index: usize,
    op_index: usize,
) -> Result<usize, PatchError> {
    if token == "0" {
        return Ok(0);
    }
    let bytes = token.as_bytes();
    if bytes.is_empty()
        || !matches!(bytes[0], b'1'..=b'9')
        || !bytes[1..].iter().all(u8::is_ascii_digit)
    {
        return Err(PatchError::new(
            op_index,
            PatchErrorKind::InvalidArrayIndex {
                segment_index,
                token: token.to_string(),
            },
        ));
    }
    token.parse::<usize>().map_err(|_| {
        PatchError::new(
            op_index,
            PatchErrorKind::InvalidArrayIndex {
                segment_index,
                token: token.to_string(),
            },
        )
    })
}

fn descend_mut<'a>(
    mut current: &'a mut JsonVal,
    parents: &[String],
    op_index: usize,
    budget: &mut Budget,
) -> Result<&'a mut JsonVal, PatchError> {
    for (segment_index, key) in parents.iter().enumerate() {
        budget.charge_work(op_index, 1)?;
        budget.charge_node_copies(op_index, 1)?;
        current = match current {
            JsonVal::Record(map) => map.get_mut(key).ok_or_else(|| {
                PatchError::new(
                    op_index,
                    PatchErrorKind::MissingKey {
                        segment_index,
                        key: key.clone(),
                    },
                )
            })?,
            JsonVal::List(items) => {
                let idx = parse_rfc6901_index(key, segment_index, op_index)?;
                let len = items.len();
                items.get_mut(idx).ok_or_else(|| {
                    PatchError::new(
                        op_index,
                        PatchErrorKind::IndexOutOfRange {
                            segment_index,
                            one_based_position: idx.saturating_add(1),
                            len,
                        },
                    )
                })?
            }
            other => {
                return Err(PatchError::new(
                    op_index,
                    PatchErrorKind::KindMismatch {
                        segment_index,
                        expected: "record or list",
                        actual: kind_name(other),
                    },
                ));
            }
        };
    }
    Ok(current)
}

fn apply_single_op(
    working: &mut JsonVal,
    op: &PatchOp,
    op_index: usize,
    budget: &mut Budget,
) -> Result<(), PatchError> {
    budget.charge_work(op_index, 1)?;

    match op {
        PatchOp::Replace { pointer, value } => {
            let segments = parse_pointer(pointer, op_index, budget)?;
            budget.charge_value_subtree(op_index, value, segments.len())?;

            if segments.is_empty() {
                *working = value.clone();
                return Ok(());
            }

            let leaf_index = segments.len() - 1;
            let (parents, leaf_key) = (&segments[..leaf_index], &segments[leaf_index]);
            let parent = descend_mut(working, parents, op_index, budget)?;
            budget.charge_work(op_index, 1)?;
            budget.charge_node_copies(op_index, 1)?;

            match parent {
                JsonVal::Record(map) => {
                    let slot = map.get_mut(leaf_key).ok_or_else(|| {
                        PatchError::new(
                            op_index,
                            PatchErrorKind::MissingKey {
                                segment_index: leaf_index,
                                key: leaf_key.clone(),
                            },
                        )
                    })?;
                    *slot = value.clone();
                }
                JsonVal::List(items) => {
                    let idx = parse_rfc6901_index(leaf_key, leaf_index, op_index)?;
                    let len = items.len();
                    let slot = items.get_mut(idx).ok_or_else(|| {
                        PatchError::new(
                            op_index,
                            PatchErrorKind::IndexOutOfRange {
                                segment_index: leaf_index,
                                one_based_position: idx.saturating_add(1),
                                len,
                            },
                        )
                    })?;
                    *slot = value.clone();
                }
                other => {
                    return Err(PatchError::new(
                        op_index,
                        PatchErrorKind::KindMismatch {
                            segment_index: leaf_index,
                            expected: "record or list",
                            actual: kind_name(other),
                        },
                    ));
                }
            }
        }
        PatchOp::Insert { pointer, value } => {
            let segments = parse_pointer(pointer, op_index, budget)?;
            if segments.is_empty() {
                return Err(PatchError::new(
                    op_index,
                    PatchErrorKind::InvalidRootOperation { op: "insert" },
                ));
            }
            budget.charge_value_subtree(op_index, value, segments.len())?;

            let leaf_index = segments.len() - 1;
            let (parents, leaf_key) = (&segments[..leaf_index], &segments[leaf_index]);
            let parent = descend_mut(working, parents, op_index, budget)?;
            budget.charge_work(op_index, 1)?;
            budget.charge_node_copies(op_index, 1)?;

            match parent {
                JsonVal::Record(map) => {
                    if map.contains_key(leaf_key) {
                        return Err(PatchError::new(
                            op_index,
                            PatchErrorKind::KeyAlreadyExists {
                                segment_index: leaf_index,
                                key: leaf_key.clone(),
                            },
                        ));
                    }
                    budget.charge_text_bytes(op_index, leaf_key.len())?;
                    map.insert(leaf_key.clone(), value.clone());
                }
                JsonVal::List(items) => {
                    let idx = if leaf_key == "-" {
                        items.len()
                    } else {
                        parse_rfc6901_index(leaf_key, leaf_index, op_index)?
                    };
                    if idx > items.len() {
                        return Err(PatchError::new(
                            op_index,
                            PatchErrorKind::IndexOutOfRange {
                                segment_index: leaf_index,
                                one_based_position: idx.saturating_add(1),
                                len: items.len(),
                            },
                        ));
                    }
                    let shift = items.len().saturating_sub(idx);
                    budget.charge_work(op_index, shift)?;
                    items.insert(idx, value.clone());
                }
                other => {
                    return Err(PatchError::new(
                        op_index,
                        PatchErrorKind::KindMismatch {
                            segment_index: leaf_index,
                            expected: "record or list",
                            actual: kind_name(other),
                        },
                    ));
                }
            }
        }
        PatchOp::Remove { pointer } => {
            let segments = parse_pointer(pointer, op_index, budget)?;
            if segments.is_empty() {
                return Err(PatchError::new(
                    op_index,
                    PatchErrorKind::InvalidRootOperation { op: "remove" },
                ));
            }

            let leaf_index = segments.len() - 1;
            let (parents, leaf_key) = (&segments[..leaf_index], &segments[leaf_index]);
            let parent = descend_mut(working, parents, op_index, budget)?;
            budget.charge_work(op_index, 1)?;
            budget.charge_node_copies(op_index, 1)?;

            match parent {
                JsonVal::Record(map) => {
                    if map.remove(leaf_key).is_none() {
                        return Err(PatchError::new(
                            op_index,
                            PatchErrorKind::MissingKey {
                                segment_index: leaf_index,
                                key: leaf_key.clone(),
                            },
                        ));
                    }
                }
                JsonVal::List(items) => {
                    let idx = parse_rfc6901_index(leaf_key, leaf_index, op_index)?;
                    if idx >= items.len() {
                        return Err(PatchError::new(
                            op_index,
                            PatchErrorKind::IndexOutOfRange {
                                segment_index: leaf_index,
                                one_based_position: idx.saturating_add(1),
                                len: items.len(),
                            },
                        ));
                    }
                    let shift = items.len().saturating_sub(idx + 1);
                    budget.charge_work(op_index, shift)?;
                    items.remove(idx);
                }
                other => {
                    return Err(PatchError::new(
                        op_index,
                        PatchErrorKind::KindMismatch {
                            segment_index: leaf_index,
                            expected: "record or list",
                            actual: kind_name(other),
                        },
                    ));
                }
            }
        }
    }

    Ok(())
}

/// Atomically apply `ops` to an immutable `root` `JsonVal` under `limits`.
///
/// On success, returns the complete patched `JsonVal`. On any validation,
/// lookup, or resource-limit failure, returns `Err(PatchError)` without
/// modifying `root` or publishing partial edits.
pub fn apply_patch(
    root: &JsonVal,
    ops: &[PatchOp],
    limits: PatchLimits,
) -> Result<JsonVal, PatchError> {
    let max_ops = limits.max_ops.min(HARD_MAX_OPS);
    if ops.len() > max_ops {
        return Err(PatchError::new(
            0,
            PatchErrorKind::TooManyOperations {
                count: ops.len(),
                max: max_ops,
            },
        ));
    }

    let mut budget = Budget::from_limits(limits);
    budget.charge_work(0, 1)?;
    budget.charge_value_subtree(0, root, 0)?;

    let mut working = root.clone();
    for (op_index, op) in ops.iter().enumerate() {
        apply_single_op(&mut working, op, op_index, &mut budget)?;
    }

    Ok(working)
}
