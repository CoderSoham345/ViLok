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
