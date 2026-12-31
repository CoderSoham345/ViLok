#![forbid(unsafe_code)]

#[path = "../src/table_projection_prototype.rs"]
mod table_projection_prototype;

use table_projection_prototype::{
    DerivedTask, ProjectionError, ProjectionItem, ProjectionSpec, project_table,
};
use vilok::table_prototype::{Cell, Column, ColumnKind, Table, TableBudget};

fn sample_table(budget: TableBudget) -> Table {
    let mut table = Table::empty(
        vec![
            Column {
                name: "item".to_string(),
                kind: ColumnKind::Text,
            },
            Column {
                name: "price".to_string(),
                kind: ColumnKind::Number,
            },
            Column {
                name: "active".to_string(),
                kind: ColumnKind::Flag,
            },
        ],
        budget,
    )
    .unwrap();
    table
        .add_row(
            vec![
                Cell::Text("pen".to_string()),
                Cell::Number("12.50".to_string()),
                Cell::Flag(true),
            ],
            budget,
        )
        .unwrap();
    table
        .add_row(
            vec![
                Cell::Text("pad".to_string()),
                Cell::Number("0.10".to_string()),
                Cell::Flag(false),
            ],
            budget,
        )
        .unwrap();
    table
}

fn exact_price_copy(row: &[Cell]) -> Result<Cell, ProjectionError> {
    match row.get(1) {
        Some(Cell::Number(n)) => Ok(Cell::Number(n.clone())),
        _ => Err(ProjectionError::InvalidNumber(
            "expected exact number".to_string(),
        )),
    }
}

fn wrong_kind_callback(_row: &[Cell]) -> Result<Cell, ProjectionError> {
    Ok(Cell::Text("oops".to_string()))
}

#[test]
fn select_rename_and_exact_decimal_projection_preserve_order_immutably() {
    let budget = TableBudget::default();
    let input = sample_table(budget);
    let snapshot = input.clone();
    let spec = ProjectionSpec {
        items: vec![
            ProjectionItem::Derive {
                name: "exact_price".to_string(),
                task: DerivedTask {
                    output_kind: ColumnKind::Number,
                    work_cost_per_row: 1,
                    run: exact_price_copy,
                },
            },
            ProjectionItem::Select {
                source: "item".to_string(),
                alias: Some("label".to_string()),
            },
        ],
        budget,
    };

    let out = project_table(&input, &spec).unwrap();
    assert_eq!(input, snapshot);
    assert_eq!(
        out.schema(),
        &[
            Column {
                name: "exact_price".to_string(),
                kind: ColumnKind::Number,
            },
            Column {
                name: "label".to_string(),
                kind: ColumnKind::Text,
            },
        ]
    );
    assert_eq!(
        out.rows(),
        &[
            vec![
                Cell::Number("12.50".to_string()),
                Cell::Text("pen".to_string()),
            ],
            vec![
                Cell::Number("0.10".to_string()),
                Cell::Text("pad".to_string()),
            ],
        ]
    );
}

#[test]
fn schema_validation_rejects_missing_duplicate_and_type_mismatch() {
    let budget = TableBudget::default();
    let input = sample_table(budget);

    let missing = ProjectionSpec {
        items: vec![ProjectionItem::Select {
            source: "unknown".to_string(),
            alias: None,
        }],
        budget,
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
                source: "price".to_string(),
                alias: Some("same".to_string()),
            },
        ],
        budget,
    };
    assert_eq!(
        project_table(&input, &duplicate),
        Err(ProjectionError::DuplicateColumn("same".to_string()))
    );

    let mismatch = ProjectionSpec {
        items: vec![ProjectionItem::Derive {
            name: "bad".to_string(),
            task: DerivedTask {
                output_kind: ColumnKind::Number,
                work_cost_per_row: 1,
                run: wrong_kind_callback,
            },
        }],
        budget,
    };
    assert_eq!(
        project_table(&input, &mismatch),
        Err(ProjectionError::TypeMismatch {
            column: "bad".to_string(),
            expected: ColumnKind::Number,
            actual: ColumnKind::Text,
        })
    );
}

#[test]
fn budget_rejection_fails_atomically_on_cell_column_and_cumulative_work_limits() {
    let input = sample_table(TableBudget::default());
    let snapshot = input.clone();

    let tight_cell = ProjectionSpec {
        items: vec![ProjectionItem::Select {
            source: "price".to_string(),
            alias: None,
        }],
        budget: TableBudget {
            max_cell_bytes: 2, // "12.50" exceeds 2 bytes
            ..TableBudget::default()
        },
    };
    assert!(matches!(
        project_table(&input, &tight_cell),
        Err(ProjectionError::TableLimit(_))
    ));
    assert_eq!(input, snapshot);

    let tight_columns = ProjectionSpec {
        items: vec![
            ProjectionItem::Select {
                source: "item".to_string(),
                alias: Some("c1".to_string()),
            },
            ProjectionItem::Select {
                source: "price".to_string(),
                alias: Some("c2".to_string()),
            },
            ProjectionItem::Select {
                source: "item".to_string(),
                alias: Some("c3".to_string()),
            },
            ProjectionItem::Select {
                source: "price".to_string(),
                alias: Some("c4".to_string()),
            },
        ],
        budget: TableBudget {
            max_columns: 3,
            ..TableBudget::default()
        },
    };
    assert_eq!(
        project_table(&input, &tight_columns),
        Err(ProjectionError::TableLimit(
            "projection column count 4 exceeds limit 3".to_string()
        ))
    );
    assert_eq!(input, snapshot);

    // Input validation + 1 row fits under max_work, but 2 rows cumulatively exceed it.
    let cumulative_work = ProjectionSpec {
        items: vec![ProjectionItem::Derive {
            name: "exact_price".to_string(),
            task: DerivedTask {
                output_kind: ColumnKind::Number,
                work_cost_per_row: 10,
                run: exact_price_copy,
            },
        }],
        budget: TableBudget {
            max_work: 25,
            ..TableBudget::default()
        },
    };
    assert!(matches!(
        project_table(&input, &cumulative_work),
        Err(ProjectionError::TableLimit(_))
    ));
    assert_eq!(input, snapshot);
}
