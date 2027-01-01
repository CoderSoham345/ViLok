#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

pub const DEFAULT_MAX_INPUT_ROWS: usize = 4096;
pub const DEFAULT_MAX_OUTPUT_ROWS: usize = 16_384;
pub const DEFAULT_MAX_WORK_UNITS: usize = 65_536;

/// Explicit scalar kinds with no implicit coercions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    Int,
    Text,
    Bool,
}

/// Typed cell value used in the standalone full outer join prototype.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CellValue {
    Int(i64),
    Text(String),
    Bool(bool),
}

impl CellValue {
    pub fn kind(&self) -> ScalarKind {
        match self {
            Self::Int(_) => ScalarKind::Int,
            Self::Text(_) => ScalarKind::Text,
            Self::Bool(_) => ScalarKind::Bool,
        }
    }
}

/// Explicit typed representation of a possibly missing join side.
/// Avoids inventing a language-level null literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchState<T> {
    Present(T),
    Missing,
}

/// One typed column in a table schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    pub kind: ScalarKind,
}

/// Immutable typed table with explicit schema and ordered rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<ColumnDef>,
    pub rows: Vec<Vec<CellValue>>,
}

/// Output schema policy for handling non-key column name collisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionPolicy {
    /// Reject any overlapping non-key column name between left and right schemas.
    Reject,
    /// Prefix non-key columns with `left.` and `right.` in the output schema.
    PrefixSides,
}

/// Hard bounds checked before expanding or allocating the join output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinLimits {
    pub max_input_rows: usize,
    pub max_output_rows: usize,
    pub max_work_units: usize,
}

impl Default for JoinLimits {
    fn default() -> Self {
        Self {
            max_input_rows: DEFAULT_MAX_INPUT_ROWS,
            max_output_rows: DEFAULT_MAX_OUTPUT_ROWS,
            max_work_units: DEFAULT_MAX_WORK_UNITS,
        }
    }
}

/// Documented output schema for a full outer join.
///
/// Unresolved missing-value design: callers consume `MatchState<Vec<CellValue>>`
/// per side rather than a flattened row containing an implicit null literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinOutputSchema {
    pub join_key: String,
    pub key_kind: ScalarKind,
    pub left_columns: Vec<ColumnDef>,
    pub right_columns: Vec<ColumnDef>,
}

/// One row emitted by a full outer join.
///
/// Order invariant: all left rows appear in original left order (matched rows expanded
/// in original right order for duplicate keys), followed by unmatched right rows in
/// original right order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedRow {
    pub key: CellValue,
    pub left: MatchState<Vec<CellValue>>,
    pub right: MatchState<Vec<CellValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullOuterJoinResult {
    pub schema: JoinOutputSchema,
    pub rows: Vec<JoinedRow>,
    pub projected_rows: usize,
    pub work_units: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinError {
    DuplicateColumn {
        side: &'static str,
        column: String,
    },
    MissingJoinKey {
        side: &'static str,
        key: String,
    },
    JoinKeyKindMismatch {
        left_kind: ScalarKind,
        right_kind: ScalarKind,
    },
    SchemaCollision {
        column: String,
    },
    RowWidthMismatch {
        side: &'static str,
        row: usize,
        expected: usize,
        found: usize,
    },
    CellKindMismatch {
        side: &'static str,
        row: usize,
        column: String,
        expected: ScalarKind,
        found: ScalarKind,
    },
    InputRowLimitExceeded {
        side: &'static str,
        found: usize,
        max_input_rows: usize,
    },
    OutputRowOverflow,
    OutputRowLimitExceeded {
        projected_rows: usize,
        max_output_rows: usize,
    },
    WorkLimitExceeded {
        max_work_units: usize,
    },
}

fn validate_table(
    table: &Table,
    side: &'static str,
    join_key: &str,
    limits: &JoinLimits,
) -> Result<(usize, ScalarKind), JoinError> {
    if table.rows.len() > limits.max_input_rows {
        return Err(JoinError::InputRowLimitExceeded {
            side,
            found: table.rows.len(),
            max_input_rows: limits.max_input_rows,
        });
    }

    let mut seen_cols = BTreeSet::new();
    let mut key_idx = None;
    let mut key_kind = None;
    for (idx, col) in table.columns.iter().enumerate() {
        if !seen_cols.insert(col.name.as_str()) {
            return Err(JoinError::DuplicateColumn {
                side,
                column: col.name.clone(),
            });
        }
        if col.name == join_key {
            key_idx = Some(idx);
            key_kind = Some(col.kind);
        }
    }

    let (key_idx, key_kind) = key_idx
        .zip(key_kind)
        .ok_or_else(|| JoinError::MissingJoinKey {
            side,
            key: join_key.to_string(),
        })?;

    for (r_idx, row) in table.rows.iter().enumerate() {
        if row.len() != table.columns.len() {
            return Err(JoinError::RowWidthMismatch {
                side,
                row: r_idx,
                expected: table.columns.len(),
                found: row.len(),
            });
        }
        for (c_idx, cell) in row.iter().enumerate() {
            let expected = table.columns[c_idx].kind;
            let found = cell.kind();
            if found != expected {
                return Err(JoinError::CellKindMismatch {
                    side,
                    row: r_idx,
                    column: table.columns[c_idx].name.clone(),
                    expected,
                    found,
                });
            }
        }
    }

    Ok((key_idx, key_kind))
}

fn tick_work(work: &mut usize, max_work: usize) -> Result<(), JoinError> {
    *work = work.checked_add(1).ok_or(JoinError::WorkLimitExceeded {
        max_work_units: max_work,
    })?;
    if *work > max_work {
        return Err(JoinError::WorkLimitExceeded {
            max_work_units: max_work,
        });
    }
    Ok(())
}

/// Executes a standalone full outer join over two immutable typed tables.
///
/// Precomputes exact projected output size with checked arithmetic before allocating
/// the result vector. Preserves left order for matched and left-only rows, then emits
/// unmatched right rows in their original right order.
pub fn full_outer_join(
    left: &Table,
    right: &Table,
    join_key: &str,
    collision_policy: CollisionPolicy,
    limits: &JoinLimits,
) -> Result<FullOuterJoinResult, JoinError> {
    let (left_key_idx, left_key_kind) = validate_table(left, "left", join_key, limits)?;
    let (right_key_idx, right_key_kind) = validate_table(right, "right", join_key, limits)?;

    if left_key_kind != right_key_kind {
        return Err(JoinError::JoinKeyKindMismatch {
            left_kind: left_key_kind,
            right_kind: right_key_kind,
        });
    }

    let left_names: BTreeSet<&str> = left
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .filter(|&n| n != join_key)
        .collect();
    for col in &right.columns {
        if col.name != join_key
            && left_names.contains(col.name.as_str())
            && collision_policy == CollisionPolicy::Reject
        {
            return Err(JoinError::SchemaCollision {
                column: col.name.clone(),
            });
        }
    }

    let mut work: usize = 0;

    // Index right row positions by exact join key, preserving original right order.
    let mut right_groups: BTreeMap<&CellValue, Vec<usize>> = BTreeMap::new();
    for (r_idx, row) in right.rows.iter().enumerate() {
        tick_work(&mut work, limits.max_work_units)?;
        right_groups
            .entry(&row[right_key_idx])
            .or_default()
            .push(r_idx);
    }

    // Precompute exact projected output row count before allocating output rows.
    let mut projected_rows: usize = 0;
    let mut matched_right_keys: BTreeSet<&CellValue> = BTreeSet::new();
    for row in &left.rows {
        tick_work(&mut work, limits.max_work_units)?;
        let key = &row[left_key_idx];
        let add = match right_groups.get(key) {
            Some(group) => {
                matched_right_keys.insert(key);
                group.len()
            }
            None => 1,
        };
        projected_rows = projected_rows
            .checked_add(add)
            .ok_or(JoinError::OutputRowOverflow)?;
        if projected_rows > limits.max_output_rows {
            return Err(JoinError::OutputRowLimitExceeded {
                projected_rows,
                max_output_rows: limits.max_output_rows,
            });
        }
    }

    for (r_idx, row) in right.rows.iter().enumerate() {
        tick_work(&mut work, limits.max_work_units)?;
        let _ = r_idx;
        if !matched_right_keys.contains(&row[right_key_idx]) {
            projected_rows = projected_rows
                .checked_add(1)
                .ok_or(JoinError::OutputRowOverflow)?;
            if projected_rows > limits.max_output_rows {
                return Err(JoinError::OutputRowLimitExceeded {
                    projected_rows,
                    max_output_rows: limits.max_output_rows,
                });
            }
        }
    }

    let left_columns = left
        .columns
        .iter()
        .map(|c| {
            let name = if collision_policy == CollisionPolicy::PrefixSides && c.name != join_key {
                format!("left.{}", c.name)
            } else {
                c.name.clone()
            };
            ColumnDef { name, kind: c.kind }
        })
        .collect();
    let right_columns = right
        .columns
        .iter()
        .map(|c| {
            let name = if collision_policy == CollisionPolicy::PrefixSides && c.name != join_key {
                format!("right.{}", c.name)
            } else {
                c.name.clone()
            };
            ColumnDef { name, kind: c.kind }
        })
        .collect();

    let mut out = Vec::with_capacity(projected_rows);

    // Emit matched and left-only rows in original left order (duplicate keys in right order).
    for lrow in &left.rows {
        let key = &lrow[left_key_idx];
        if let Some(group) = right_groups.get(key) {
            for &r_idx in group {
                tick_work(&mut work, limits.max_work_units)?;
                out.push(JoinedRow {
                    key: key.clone(),
                    left: MatchState::Present(lrow.clone()),
                    right: MatchState::Present(right.rows[r_idx].clone()),
                });
            }
        } else {
            tick_work(&mut work, limits.max_work_units)?;
            out.push(JoinedRow {
                key: key.clone(),
                left: MatchState::Present(lrow.clone()),
                right: MatchState::Missing,
            });
        }
    }

    // Emit unmatched right rows in original right order.
    for rrow in &right.rows {
        let key = &rrow[right_key_idx];
        if !matched_right_keys.contains(key) {
            tick_work(&mut work, limits.max_work_units)?;
            out.push(JoinedRow {
                key: key.clone(),
                left: MatchState::Missing,
                right: MatchState::Present(rrow.clone()),
            });
        }
    }

    Ok(FullOuterJoinResult {
        schema: JoinOutputSchema {
            join_key: join_key.to_string(),
            key_kind: left_key_kind,
            left_columns,
            right_columns,
        },
        rows: out,
        projected_rows,
        work_units: work,
    })
}
