#![forbid(unsafe_code)]

#[path = "../src/csv_validation_report_prototype.rs"]
mod csv_validation_report_prototype;

use csv_validation_report_prototype::{
    ValidationErrorKind, ValidationLimits,
    csv::{self, CsvColumnKind, CsvColumnSpec, CsvLimits, CsvSchema},
    validate_csv,
};

fn sample_schema() -> CsvSchema {
    CsvSchema {
        columns: vec![
            CsvColumnSpec {
                name: "item".to_string(),
                kind: CsvColumnKind::Text,
            },
            CsvColumnSpec {
                name: "price".to_string(),
                kind: CsvColumnKind::Decimal,
            },
            CsvColumnSpec {
                name: "taxed".to_string(),
                kind: CsvColumnKind::Flag,
            },
        ],
    }
}

#[test]
fn valid_quoted_multiline_unicode_matches_csv_prototype() {
    let schema = sample_schema();
    let input = "item,price,taxed\n\"Notebook, \"\"Pro\"\"\nLine 2\",125.50,true\n\"हिंदी café\",-0.75,false\n";
    let report = validate_csv(input, &schema, ValidationLimits::default());
    let expected = csv::decode_csv(input, &schema, CsvLimits::default()).unwrap();

    assert!(report.is_valid());
    assert!(report.diagnostics.is_empty());
    assert!(!report.truncated);
    assert_eq!(report.valid_table.unwrap(), expected);
}

#[test]
fn mixed_invalid_rows_collect_errors_without_partial_table() {
    let schema = sample_schema();
    let input = "item,price,taxed\nok,10.00,true\nbad,12.x,maybe\nshort,5.00\nok2,20,false\n";
    let report = validate_csv(input, &schema, ValidationLimits::default());

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(!report.truncated);
    assert_eq!(report.diagnostics.len(), 3);
    assert_eq!(
        report.diagnostics[0].kind,
        ValidationErrorKind::InvalidDecimal
    );
    assert_eq!(report.diagnostics[0].row, Some(3));
    assert_eq!(report.diagnostics[0].column, Some(2));
    assert_eq!(report.diagnostics[1].kind, ValidationErrorKind::InvalidFlag);
    assert_eq!(report.diagnostics[1].row, Some(3));
    assert_eq!(report.diagnostics[1].column, Some(3));
    assert_eq!(
        report.diagnostics[2].kind,
        ValidationErrorKind::ColumnCountMismatch
    );
    assert_eq!(report.diagnostics[2].row, Some(4));
}

#[test]
fn malformed_final_quoted_field_is_reported() {
    let schema = sample_schema();
    let input = "item,price,taxed\nok,1.00,\"unterminated";
    let report = validate_csv(input, &schema, ValidationLimits::default());

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].kind,
        ValidationErrorKind::UnterminatedQuote
    );
    assert_eq!(report.diagnostics[0].row, Some(2));
    assert_eq!(report.diagnostics[0].column, Some(3));
}

#[test]
fn diagnostic_cap_truncates_cleanly() {
    let schema = sample_schema();
    let mut input = String::from("item,price,taxed\n");
    for i in 0..10 {
        input.push_str(&format!("row{i},notnum,bad\n"));
    }
    let limits = ValidationLimits {
        max_diagnostics: 3,
        ..ValidationLimits::default()
    };
    let report = validate_csv(&input, &schema, limits);

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 3);
}

#[test]
fn cumulative_work_budget_stops_scanning() {
    let schema = sample_schema();
    let input = "item,price,taxed\na,1.00,true\nb,2.00,false\n";
    let limits = ValidationLimits {
        csv: CsvLimits {
            max_work: 12,
            ..CsvLimits::default()
        },
        max_diagnostics: 10,
    };
    let report = validate_csv(input, &schema, limits);

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(
        report.diagnostics.last().unwrap().kind,
        ValidationErrorKind::WorkBudgetExceeded
    );
}

#[test]
fn malformed_rows_count_against_max_rows() {
    let schema = sample_schema();
    let input = "item,price,taxed\nbad\"1,1.00,true\n";
    let limits = ValidationLimits {
        csv: CsvLimits {
            max_rows: 0,
            ..CsvLimits::default()
        },
        max_diagnostics: 10,
    };
    let report = validate_csv(input, &schema, limits);

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].kind,
        ValidationErrorKind::RowLimitExceeded
    );
}

#[test]
fn error_before_later_quoted_multiline_field_stops_safely() {
    let schema = sample_schema();
    // Col 1 is overlong and col 2 contains a quoted newline. Stopping safely must emit only
    // the col 1 error and never treat the embedded newline inside col 2 as a new record.
    let input = "item,price,taxed\ntoolongcell,\"1.00\nstill_quoted\",true\nok,2.00,false\n";
    let limits = ValidationLimits {
        csv: CsvLimits {
            max_cell_len: 5,
            ..CsvLimits::default()
        },
        max_diagnostics: 10,
    };
    let report = validate_csv(input, &schema, limits);

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].kind, ValidationErrorKind::CellTooLong);
    assert_eq!(report.diagnostics[0].row, Some(2));
    assert_eq!(report.diagnostics[0].column, Some(1));
}

#[test]
fn header_framing_error_sets_truncated() {
    let schema = sample_schema();
    let input = "item\"bad,price,taxed\na,1.00,true\n";
    let report = validate_csv(input, &schema, ValidationLimits::default());

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].kind,
        ValidationErrorKind::UnexpectedQuote
    );
    assert_eq!(report.diagnostics[0].row, Some(1));
}

#[test]
fn overlong_quoted_field_with_newline_stops_cleanly() {
    let schema = sample_schema();
    let input = "item,price,taxed\n\"abcdef\nghi\",1.00,true\nok,2.00,false\n";
    let limits = ValidationLimits {
        csv: CsvLimits {
            max_cell_len: 5,
            ..CsvLimits::default()
        },
        max_diagnostics: 10,
    };
    let report = validate_csv(input, &schema, limits);

    assert!(!report.is_valid());
    assert!(report.valid_table.is_none());
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].kind, ValidationErrorKind::CellTooLong);
    assert_eq!(report.diagnostics[0].row, Some(2));
}

#[test]
fn cumulative_work_budget_boundary_includes_delimiters() {
    let schema = sample_schema();
    let input = "item,price,taxed\na,1.00,true\n";
    let baseline = validate_csv(input, &schema, ValidationLimits::default());
    assert!(baseline.is_valid());
    let exact_work = baseline.work_used;
    // Must exceed raw input bytes alone since header comparison, cell conversion, and delimiters are charged.
    assert!(exact_work > input.len());

    let ok_report = validate_csv(
        input,
        &schema,
        ValidationLimits {
            csv: CsvLimits {
                max_work: exact_work,
                ..CsvLimits::default()
            },
            max_diagnostics: 10,
        },
    );
    assert!(ok_report.is_valid());
    assert!(!ok_report.truncated);
    assert_eq!(ok_report.work_used, exact_work);

    let short_report = validate_csv(
        input,
        &schema,
        ValidationLimits {
            csv: CsvLimits {
                max_work: exact_work - 1,
                ..CsvLimits::default()
            },
            max_diagnostics: 10,
        },
    );
    assert!(!short_report.is_valid());
    assert!(short_report.valid_table.is_none());
    assert!(short_report.truncated);
    assert_eq!(
        short_report.diagnostics.last().unwrap().kind,
        ValidationErrorKind::WorkBudgetExceeded
    );
}
