#![forbid(unsafe_code)]

use vilok::table_prototype::{Cell, Column, ColumnKind, Table, TableBudget};

/// Trusted toy callback for deriving a scalar `Cell` from a row.
/// Treated strictly as a prototype fixture callback, not proof of purity.
pub type DerivedCallback = fn(&[Cell]) -> Result<Cell, ProjectionError>;

#[derive(Debug, Clone)]
pub struct DerivedTask {
    pub output_kind: ColumnKind,
    pub work_cost_per_row: usize,
    pub run: DerivedCallback,
}

#[derive(Debug, Clone)]
pub enum ProjectionItem {
    Select {
        source: String,
        alias: Option<String>,
    },
    Derive {
        name: String,
        task: DerivedTask,
    },
}

#[derive(Debug, Clone)]
pub struct ProjectionSpec {
    pub items: Vec<ProjectionItem>,
    pub budget: TableBudget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionError {
    MissingColumn(String),
    DuplicateColumn(String),
    TypeMismatch {
        column: String,
        expected: ColumnKind,
        actual: ColumnKind,
    },
    TableLimit(String),
    InvalidNumber(String),
}

fn cell_kind(cell: &Cell) -> ColumnKind {
    match cell {
        Cell::Text(_) => ColumnKind::Text,
        Cell::Number(_) => ColumnKind::Number,
        Cell::Flag(_) => ColumnKind::Flag,
    }
}

/// Immutable projection over `vilok::table_prototype::Table`.
/// Reuses `TableBudget` validation and cumulative `work` accounting across input
/// validation, projection, and `Table::add_rows_with_work`, failing atomically
/// without mutating the input table.
pub fn project_table(table: &Table, spec: &ProjectionSpec) -> Result<Table, ProjectionError> {
    let mut work = 0usize;
    table
        .validate_for_budget(spec.budget, &mut work)
        .map_err(ProjectionError::TableLimit)?;

    if spec.items.len() > spec.budget.max_columns {
        return Err(ProjectionError::TableLimit(format!(
            "projection column count {} exceeds limit {}",
            spec.items.len(),
            spec.budget.max_columns
        )));
    }

    enum ResolvedItem<'a> {
        CopyCol {
            src_idx: usize,
        },
        DeriveCol {
            name: &'a str,
            task: &'a DerivedTask,
        },
    }

    let mut out_schema = Vec::with_capacity(spec.items.len());
    let mut resolved = Vec::with_capacity(spec.items.len());

    for item in &spec.items {
        match item {
            ProjectionItem::Select { source, alias } => {
                let src_idx = table
                    .schema()
                    .iter()
                    .position(|c| c.name == *source)
                    .ok_or_else(|| ProjectionError::MissingColumn(source.clone()))?;
                let out_name = alias.as_deref().unwrap_or(source.as_str()).to_string();
                if out_schema.iter().any(|c: &Column| c.name == out_name) {
                    return Err(ProjectionError::DuplicateColumn(out_name));
                }
                out_schema.push(Column {
                    name: out_name,
                    kind: table.schema()[src_idx].kind,
                });
                resolved.push(ResolvedItem::CopyCol { src_idx });
            }
            ProjectionItem::Derive { name, task } => {
                if out_schema.iter().any(|c: &Column| c.name == *name) {
                    return Err(ProjectionError::DuplicateColumn(name.clone()));
                }
                out_schema.push(Column {
                    name: name.clone(),
                    kind: task.output_kind,
                });
                resolved.push(ResolvedItem::DeriveCol {
                    name: name.as_str(),
                    task,
                });
            }
        }
    }

    let mut out_rows = Vec::with_capacity(table.rows().len());

    for row in table.rows() {
        let mut new_row = Vec::with_capacity(resolved.len());
        for item in &resolved {
            match item {
                ResolvedItem::CopyCol { src_idx } => {
                    work = work.checked_add(1).ok_or_else(|| {
                        ProjectionError::TableLimit("work budget overflow".to_string())
                    })?;
                    if work > spec.budget.max_work {
                        return Err(ProjectionError::TableLimit(format!(
                            "work {work} exceeds limit {}",
                            spec.budget.max_work
                        )));
                    }
                    new_row.push(row[*src_idx].clone());
                }
                ResolvedItem::DeriveCol { name, task } => {
                    work = work.checked_add(task.work_cost_per_row).ok_or_else(|| {
                        ProjectionError::TableLimit("work budget overflow".to_string())
                    })?;
                    if work > spec.budget.max_work {
                        return Err(ProjectionError::TableLimit(format!(
                            "work {work} exceeds limit {}",
                            spec.budget.max_work
                        )));
                    }
                    let val = (task.run)(row)?;
                    let actual = cell_kind(&val);
                    if actual != task.output_kind {
                        return Err(ProjectionError::TypeMismatch {
                            column: (*name).to_string(),
                            expected: task.output_kind,
                            actual,
                        });
                    }
                    new_row.push(val);
                }
            }
        }
        out_rows.push(new_row);
    }

    let mut output = Table::empty(out_schema, spec.budget).map_err(ProjectionError::TableLimit)?;
    output
        .add_rows_with_work(out_rows, spec.budget, &mut work)
        .map_err(ProjectionError::TableLimit)?;

    Ok(output)
}
