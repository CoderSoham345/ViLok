#![forbid(unsafe_code)]

#[path = "../src/csv_prototype.rs"]
mod csv_prototype;
#[path = "../src/csv_range_prototype.rs"]
mod csv_range_prototype;
#[path = "../src/csv_table_prototype.rs"]
mod csv_table_prototype;
#[path = "../src/table_prototype.rs"]
mod table_prototype;

use csv_prototype::CsvLimits;
use csv_range_prototype::{CsvRangeError, CsvRowRange, format_table_range};
use csv_table_prototype::{format_table, parse_table};
use table_prototype::{Column, ColumnKind, Table};

fn schema() -> Vec<Column> {
    vec![
        Column {
            name: "item".into(),
            kind: ColumnKind::Text,
        },
        Column {
            name: "qty".into(),
            kind: ColumnKind::Number,
        },
        Column {
            name: "active".into(),
            kind: ColumnKind::Flag,
        },
    ]
}

fn table() -> Table {
    parse_table(
        "item,qty,active\nTea,2,true\nCoffee,3,false\nRice,4,true\nDal,5,false",
        schema(),
        CsvLimits::default(),
    )
    .unwrap()
}

fn range(table: &Table, start: usize, count: usize) -> Result<String, CsvRangeError> {
    format_table_range(table, CsvRowRange::new(start, count), CsvLimits::default())
}

#[test]
fn first_middle_and_final_ranges_include_header() {
    let table = table();
    assert_eq!(range(&table, 1, 1).unwrap(), "item,qty,active\nTea,2,true");
    assert_eq!(
        range(&table, 2, 2).unwrap(),
        "item,qty,active\nCoffee,3,false\nRice,4,true"
    );
    assert_eq!(range(&table, 4, 1).unwrap(), "item,qty,active\nDal,5,false");
    assert_eq!(range(&table, 3, 0).unwrap(), "item,qty,active");
}

#[test]
fn empty_and_one_past_the_end_are_header_only() {
    let empty = parse_table("item,qty,active", schema(), CsvLimits::default()).unwrap();
    assert_eq!(range(&empty, 1, 0).unwrap(), "item,qty,active");
    assert!(matches!(
        range(&empty, 1, 1),
        Err(CsvRangeError::InvalidRange { .. })
    ));
    assert!(matches!(
        range(&empty, 2, 0),
        Err(CsvRangeError::InvalidRange { .. })
    ));

    let table = table();
    assert_eq!(range(&table, 5, 0).unwrap(), "item,qty,active");
    assert!(matches!(
        range(&table, 5, 1),
        Err(CsvRangeError::InvalidRange { .. })
    ));
}

#[test]
fn invalid_starts_error_and_final_partial_range_clamps() {
    let table = table();
    for start in [0, 6, usize::MAX] {
        assert!(matches!(
            range(&table, start, 1),
            Err(CsvRangeError::InvalidRange { .. })
        ));
    }
    assert_eq!(
        range(&table, 3, usize::MAX).unwrap(),
        "item,qty,active\nRice,4,true\nDal,5,false"
    );
}

#[test]
fn split_ranges_cover_the_table_without_overlap() {
    let table = table();
    let first = range(&table, 1, 2).unwrap();
    let second = range(&table, 3, 2).unwrap();
    let body = |csv: &str| csv.split_once('\n').unwrap().1.to_owned();
    assert_eq!(
        format!("item,qty,active\n{}\n{}", body(&first), body(&second)),
        format_table(&table, CsvLimits::default()).unwrap()
    );
}

#[test]
fn escaping_is_exact_and_round_trips() {
    let input = "item,qty,active\n\"Tea, green\",2,true\n\"Say \"\"hi\"\"\",3,false\n\"line1\nline2\",4,true\n\"carriage\rreturn\",5,false\ncaf\u{e9} \u{2615},6,true";
    let table = parse_table(input, schema(), CsvLimits::default()).unwrap();
    let output = range(&table, 1, 5).unwrap();
    assert_eq!(output, input);
    let reparsed = parse_table(&output, schema(), CsvLimits::default()).unwrap();
    assert_eq!(reparsed.rows().len(), 5);
    assert_eq!(
        format_table(&reparsed, CsvLimits::default()).unwrap(),
        output
    );
    // A middle slice keeps the same escaping for quote and newline cells.
    assert_eq!(
        range(&table, 2, 2).unwrap(),
        "item,qty,active\n\"Say \"\"hi\"\"\",3,false\n\"line1\nline2\",4,true"
    );
}

#[test]
fn row_cell_and_column_limits_apply_to_the_selection() {
    let table = table();
    let limits = CsvLimits {
        max_rows: 1,
        ..CsvLimits::default()
    };
    assert_eq!(
        format_table_range(&table, CsvRowRange::new(1, 2), limits),
        Err(CsvRangeError::TooManyRows {
            actual: 2,
            limit: 1
        })
    );
    // Clamping happens before the row limit, so an oversized count that
    // clamps to one row is accepted.
    assert!(format_table_range(&table, CsvRowRange::new(4, 99), limits).is_ok());

    let limits = CsvLimits {
        max_cell_len: 5,
        ..CsvLimits::default()
    };
    assert!(matches!(
        format_table_range(&table, CsvRowRange::new(2, 1), limits),
        Err(CsvRangeError::CellTooLarge { .. })
    ));

    let limits = CsvLimits {
        max_columns: 2,
        ..CsvLimits::default()
    };
    assert_eq!(
        format_table_range(&table, CsvRowRange::new(1, 1), limits),
        Err(CsvRangeError::TooManyColumns {
            actual: 3,
            limit: 2
        })
    );
}

#[test]
fn exact_byte_and_work_boundaries() {
    let table = table();
    let output = range(&table, 2, 2).unwrap();
    let exact_bytes = output.len();
    // Work is output bytes plus one unit per visited cell: the header row
    // plus two selected rows, three columns each.
    let exact_work = exact_bytes + 9;

    let at_limit = CsvLimits {
        max_bytes: exact_bytes,
        max_work: exact_work,
        ..CsvLimits::default()
    };
    assert_eq!(
        format_table_range(&table, CsvRowRange::new(2, 2), at_limit).unwrap(),
        output
    );

    let byte_short = CsvLimits {
        max_bytes: exact_bytes - 1,
        ..CsvLimits::default()
    };
    assert!(matches!(
        format_table_range(&table, CsvRowRange::new(2, 2), byte_short),
        Err(CsvRangeError::OutputTooLarge { .. })
    ));

    let work_short = CsvLimits {
        max_work: exact_work - 1,
        ..CsvLimits::default()
    };
    assert!(matches!(
        format_table_range(&table, CsvRowRange::new(2, 2), work_short),
        Err(CsvRangeError::WorkLimitExceeded { .. })
    ));
}

#[test]
fn unselected_rows_are_not_scanned() {
    let long = "x".repeat(500);
    let input = format!("item,qty,active\nTea,2,true\n{long},3,false");
    let table = parse_table(&input, schema(), CsvLimits::default()).unwrap();
    // The unselected 500-byte cell would break every limit below if it were
    // scanned or copied; selecting only the first row must still succeed.
    let limits = CsvLimits {
        max_cell_len: 10,
        max_bytes: 64,
        max_work: 128,
        ..CsvLimits::default()
    };
    assert_eq!(
        format_table_range(&table, CsvRowRange::new(1, 1), limits).unwrap(),
        "item,qty,active\nTea,2,true"
    );
}
