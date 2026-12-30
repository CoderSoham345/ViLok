#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    Int,
    Text,
    Bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellValue {
    Int(i64),
    Text(String),
    Bool(bool),
}

impl CellValue {
    pub fn kind(&self) -> ColumnKind {
        match self {
            CellValue::Int(_) => ColumnKind::Int,
            CellValue::Text(_) => ColumnKind::Text,
            CellValue::Bool(_) => ColumnKind::Bool,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    pub kind: ColumnKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedTable {
    pub schema: Vec<ColumnDef>,
    pub rows: Vec<Vec<CellValue>>,
}

pub type PureTaskFn = fn(&[CellValue]) -> Result<CellValue, ProjectionError>;

#[derive(Debug, Clone)]
pub struct DerivedTask {
    pub pure: bool,
    pub output_kind: ColumnKind,
    pub step_cost_per_row: usize,
    pub run: PureTaskFn,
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
    pub max_steps: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionError {
    MissingColumn(String),
    DuplicateColumn(String),
    ImpureTask(String),
    TypeMismatch {
        column: String,
        expected: ColumnKind,
        actual: ColumnKind,
    },
    StepBudgetExhausted,
    ArithmeticOverflow,
}

/// Immutable projection: borrows `table` and either returns a new `TypedTable`
/// in `spec.items` order or fails atomically without mutating the input.
pub fn project_table(
    table: &TypedTable,
    spec: &ProjectionSpec,
) -> Result<TypedTable, ProjectionError> {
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
                    .schema
                    .iter()
                    .position(|c| c.name == *source)
                    .ok_or_else(|| ProjectionError::MissingColumn(source.clone()))?;
                let out_name = alias.as_deref().unwrap_or(source.as_str()).to_string();
                if out_schema.iter().any(|c: &ColumnDef| c.name == out_name) {
                    return Err(ProjectionError::DuplicateColumn(out_name));
                }
                out_schema.push(ColumnDef {
                    name: out_name,
                    kind: table.schema[src_idx].kind,
                });
                resolved.push(ResolvedItem::CopyCol { src_idx });
            }
            ProjectionItem::Derive { name, task } => {
                if !task.pure {
                    return Err(ProjectionError::ImpureTask(name.clone()));
                }
                if out_schema.iter().any(|c: &ColumnDef| c.name == *name) {
                    return Err(ProjectionError::DuplicateColumn(name.clone()));
                }
                out_schema.push(ColumnDef {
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

    let mut remaining_steps = spec.max_steps;
    let mut out_rows = Vec::with_capacity(table.rows.len());

    for row in &table.rows {
        let mut new_row = Vec::with_capacity(resolved.len());
        for item in &resolved {
            match item {
                ResolvedItem::CopyCol { src_idx } => {
                    new_row.push(row[*src_idx].clone());
                }
                ResolvedItem::DeriveCol { name, task } => {
                    if task.step_cost_per_row > remaining_steps {
                        return Err(ProjectionError::StepBudgetExhausted);
                    }
                    remaining_steps -= task.step_cost_per_row;
                    let val = (task.run)(row)?;
                    if val.kind() != task.output_kind {
                        return Err(ProjectionError::TypeMismatch {
                            column: (*name).to_string(),
                            expected: task.output_kind,
                            actual: val.kind(),
                        });
                    }
                    new_row.push(val);
                }
            }
        }
        out_rows.push(new_row);
    }

    Ok(TypedTable {
        schema: out_schema,
        rows: out_rows,
    })
}
