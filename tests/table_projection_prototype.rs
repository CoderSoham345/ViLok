#![forbid(unsafe_code)]

#[path = "../src/table_projection_prototype.rs"]
mod table_projection_prototype;

use table_projection_prototype::{
    CellValue, ColumnDef, ColumnKind, DerivedTask, ProjectionError, ProjectionItem, ProjectionSpec,
    TypedTable, project_table,
};

fn sample_table() -> TypedTable {
    TypedTable {
        schema: vec![
            ColumnDef {
                name: "item".to_string(),
                kind: ColumnKind::Text,
            },
            ColumnDef {
                name: "qty".to_string(),
                kind: ColumnKind::Int,
            },
            ColumnDef {
                name: "active".to_string(),
                kind: ColumnKind::Bool,
            },
        ],
        rows: vec![
            vec![
                CellValue::Text("pen".to_string()),
                CellValue::Int(3),
                CellValue::Bool(true),
            ],
            vec![
                CellValue::Text("pad".to_string()),
                CellValue::Int(5),
                CellValue::Bool(false),
            ],
        ],
    }
}

fn double_qty(row: &[CellValue]) -> Result<CellValue, ProjectionError> {
    match row.get(1) {
        Some(CellValue::Int(n)) => n
            .checked_mul(2)
            .map(CellValue::Int)
            .ok_or(ProjectionError::ArithmeticOverflow),
        _ => Err(ProjectionError::TypeMismatch {
            column: "qty".to_string(),
            expected: ColumnKind::Int,
            actual: ColumnKind::Text,
        }),
    }
}

fn wrong_kind_task(_row: &[CellValue]) -> Result<CellValue, ProjectionError> {
    Ok(CellValue::Text("oops".to_string()))
}

#[test]
fn select_rename_and_derive_preserve_column_order_immutably() {
    let input = sample_table();
    let snapshot = input.clone();
    let spec = ProjectionSpec {
        items: vec![
            ProjectionItem::Derive {
                name: "doubled_qty".to_string(),
                task: DerivedTask {
                    pure: true,
                    output_kind: ColumnKind::Int,
                    step_cost_per_row: 2,
                    run: double_qty,
                },
            },
            ProjectionItem::Select {
                source: "item".to_string(),
                alias: Some("label".to_string()),
            },
        ],
        max_steps: 10,
    };

    let out = project_table(&input, &spec).unwrap();
    assert_eq!(input, snapshot);
    assert_eq!(
        out.schema,
        vec![
            ColumnDef {
                name: "doubled_qty".to_string(),
                kind: ColumnKind::Int,
            },
            ColumnDef {
                name: "label".to_string(),
                kind: ColumnKind::Text,
            },
        ]
    );
    assert_eq!(
        out.rows,
        vec![
            vec![CellValue::Int(6), CellValue::Text("pen".to_string())],
            vec![CellValue::Int(10), CellValue::Text("pad".to_string())],
        ]
    );
}

#[test]
fn schema_validation_rejects_missing_duplicate_and_impure_columns() {
    let input = sample_table();

    let missing = ProjectionSpec {
        items: vec![ProjectionItem::Select {
            source: "unknown".to_string(),
            alias: None,
        }],
        max_steps: 4,
    };
    assert_eq!(
        project_table(&input, &missing),
        Err(ProjectionError::MissingColumn("unknown".to_string()))
    );

    let duplicate = ProjectionSpec {
        items: vec![
            ProjectionItem::Select {
                source: "item".to_string(),
                alias: Some("same".to_string()),
            },
            ProjectionItem::Select {
                source: "qty".to_string(),
                alias: Some("same".to_string()),
            },
        ],
        max_steps: 4,
    };
    assert_eq!(
        project_table(&input, &duplicate),
        Err(ProjectionError::DuplicateColumn("same".to_string()))
    );

    let impure = ProjectionSpec {
        items: vec![ProjectionItem::Derive {
            name: "derived".to_string(),
            task: DerivedTask {
                pure: false,
                output_kind: ColumnKind::Int,
                step_cost_per_row: 1,
                run: double_qty,
            },
        }],
        max_steps: 4,
    };
    assert_eq!(
        project_table(&input, &impure),
        Err(ProjectionError::ImpureTask("derived".to_string()))
    );
}

#[test]
fn atomic_failure_on_type_mismatch_or_step_budget_exhaustion() {
    let input = sample_table();
    let snapshot = input.clone();

    let mismatch = ProjectionSpec {
        items: vec![ProjectionItem::Derive {
            name: "bad".to_string(),
            task: DerivedTask {
                pure: true,
                output_kind: ColumnKind::Int,
                step_cost_per_row: 1,
                run: wrong_kind_task,
            },
        }],
        max_steps: 10,
    };
    assert_eq!(
        project_table(&input, &mismatch),
        Err(ProjectionError::TypeMismatch {
            column: "bad".to_string(),
            expected: ColumnKind::Int,
            actual: ColumnKind::Text,
        })
    );
    assert_eq!(input, snapshot);

    let exhausted = ProjectionSpec {
        items: vec![ProjectionItem::Derive {
            name: "doubled_qty".to_string(),
            task: DerivedTask {
                pure: true,
                output_kind: ColumnKind::Int,
                step_cost_per_row: 3,
                run: double_qty,
            },
        }],
        max_steps: 5, // enough for row 1 (3), fails atomically on row 2 (6 > 5)
    };
    assert_eq!(
        project_table(&input, &exhausted),
        Err(ProjectionError::StepBudgetExhausted)
    );
    assert_eq!(input, snapshot);
}
