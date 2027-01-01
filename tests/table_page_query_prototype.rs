#![forbid(unsafe_code)]

#[path = "../src/table_page_query_prototype.rs"]
mod table_page_query_prototype;
#[path = "../src/table_prototype.rs"]
mod table_prototype;

use table_page_query_prototype::{page_query, PageBudget, PageRequest, SortKey};
use table_prototype::{Cell, Column, ColumnKind, Table, TableBudget};

fn schema() -> Vec<Column> {
    vec![
        Column {
            name: "item".into(),
            kind: ColumnKind::Text,
        },
        Column {
            name: "amount".into(),
            kind: ColumnKind::Number,
        },
        Column {
            name: "paid".into(),
            kind: ColumnKind::Flag,
        },
    ]
}

fn table_with(rows: &[(&str, &str, bool)]) -> Table {
    let mut table = Table::empty(schema(), TableBudget::default()).unwrap();
    for &(item, amount, paid) in rows {
        table
            .add_row(
                vec![
                    Cell::Text(item.into()),
                    Cell::Number(amount.into()),
                    Cell::Flag(paid),
                ],
                TableBudget::default(),
            )
            .unwrap();
    }
    table
}

fn expenses() -> Table {
    table_with(&[
        ("Laptop", "900.00", true),
        ("Tea", "5.50", true),
        ("Monitor", "250", false),
        ("Desk", "250.00", true),
        ("Refund", "-40.25", true),
        ("Notebook", "5.5", false),
    ])
}

fn item_names(rows: &[Vec<Cell>]) -> Vec<&str> {
    rows.iter()
        .map(|row| match &row[0] {
            Cell::Text(name) => name.as_str(),
            other => panic!("expected a text item cell, got {other:?}"),
        })
        .collect()
}

#[test]
fn ascending_pages_keep_duplicate_keys_in_original_order() {
    let table = expenses();
    let first = page_query(
        &table,
        &SortKey::ascending("amount"),
        PageRequest {
            page_size: 4,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap();
    // 5.50 and 5.5 are the same exact value, so Tea stays before Notebook.
    assert_eq!(
        item_names(&first.rows),
        ["Refund", "Tea", "Notebook", "Monitor"]
    );
    assert_eq!(first.total_rows, 6);
    assert_eq!(first.total_pages, 2);
    assert!(!first.has_previous);
    assert!(first.has_next);

    let second = page_query(
        &table,
        &SortKey::ascending("amount"),
        PageRequest {
            page_size: 4,
            page_index: 2,
        },
        PageBudget::default(),
    )
    .unwrap();
    // Partial final page: two rows, and 250 ties with 250.00 in table order.
    assert_eq!(item_names(&second.rows), ["Desk", "Laptop"]);
    assert!(second.has_previous);
    assert!(!second.has_next);

    // The source table is never reordered by a query.
    assert_eq!(item_names(table.rows())[0], "Laptop");
}

#[test]
fn descending_reverses_keys_but_not_equal_rows() {
    let table = expenses();
    let page = page_query(
        &table,
        &SortKey::descending("amount"),
        PageRequest {
            page_size: 6,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap();
    assert_eq!(
        item_names(&page.rows),
        ["Laptop", "Monitor", "Desk", "Tea", "Notebook", "Refund"]
    );
    assert_eq!(page.total_pages, 1);
    assert!(!page.has_next);
}

#[test]
fn number_keys_compare_by_exact_decimal_value_not_text() {
    let table = table_with(&[
        ("ten", "10", true),
        ("two", "2", true),
        ("negative", "-1", true),
        ("zero", "0.00", true),
        ("also-zero", "-0", true),
        ("half", "0.5", true),
        ("big", "12345678901234567890.25", true),
        ("bigger", "12345678901234567890.5", true),
    ]);
    let page = page_query(
        &table,
        &SortKey::ascending("amount"),
        PageRequest {
            page_size: 8,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap();
    assert_eq!(
        item_names(&page.rows),
        [
            "negative",
            "zero",
            "also-zero",
            "half",
            "two",
            "ten",
            "big",
            "bigger"
        ]
    );
}

#[test]
fn text_keys_sort_lexicographically_across_pages() {
    let table = expenses();
    let page = page_query(
        &table,
        &SortKey::ascending("item"),
        PageRequest {
            page_size: 2,
            page_index: 3,
        },
        PageBudget::default(),
    )
    .unwrap();
    assert_eq!(item_names(&page.rows), ["Notebook", "Tea"]);
    assert_eq!(page.total_pages, 3);
}

#[test]
fn empty_table_has_one_valid_empty_page() {
    let table = table_with(&[]);
    let page = page_query(
        &table,
        &SortKey::ascending("amount"),
        PageRequest {
            page_size: 10,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap();
    assert!(page.rows.is_empty());
    assert_eq!(page.total_rows, 0);
    assert_eq!(page.total_pages, 0);
    assert!(!page.has_previous);
    assert!(!page.has_next);

    let failure = page_query(
        &table,
        &SortKey::ascending("amount"),
        PageRequest {
            page_size: 10,
            page_index: 2,
        },
        PageBudget::default(),
    )
    .unwrap_err();
    assert!(failure.contains("valid pages are 1 through 1"), "{failure}");
}

#[test]
fn invalid_page_inputs_and_sort_keys_are_rejected() {
    let table = expenses();
    for (request, expected) in [
        (
            PageRequest {
                page_size: 0,
                page_index: 1,
            },
            "page size must be at least 1",
        ),
        (
            PageRequest {
                page_size: 2,
                page_index: 0,
            },
            "page index is one-based",
        ),
        (
            PageRequest {
                page_size: 2,
                page_index: 4,
            },
            "valid pages are 1 through 3",
        ),
    ] {
        let failure = page_query(
            &table,
            &SortKey::ascending("amount"),
            request,
            PageBudget::default(),
        )
        .unwrap_err();
        assert!(failure.contains(expected), "{failure}");
    }

    let unknown = page_query(
        &table,
        &SortKey::ascending("missing"),
        PageRequest {
            page_size: 2,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap_err();
    assert!(unknown.contains("unknown column"), "{unknown}");

    let flag = page_query(
        &table,
        &SortKey::ascending("paid"),
        PageRequest {
            page_size: 2,
            page_index: 1,
        },
        PageBudget::default(),
    )
    .unwrap_err();
    assert!(flag.contains("no total order defined"), "{flag}");
}

#[test]
fn scan_comparison_and_output_bounds_are_enforced() {
    let table = expenses();
    let request = PageRequest {
        page_size: 2,
        page_index: 1,
    };
    for (budget, expected) in [
        (
            PageBudget {
                max_scan_rows: 5,
                ..PageBudget::default()
            },
            "scan row count 6 exceeds limit 5",
        ),
        (
            // Six rows need up to 6 * 3 = 18 comparisons in the worst case.
            PageBudget {
                max_comparisons: 17,
                ..PageBudget::default()
            },
            "needs up to 18 comparisons",
        ),
        (
            PageBudget {
                max_output_rows: 1,
                ..PageBudget::default()
            },
            "page size 2 exceeds output row limit 1",
        ),
        (
            PageBudget {
                max_output_bytes: 4,
                ..PageBudget::default()
            },
            "exceeds output byte limit 4",
        ),
    ] {
        let failure =
            page_query(&table, &SortKey::ascending("amount"), request, budget).unwrap_err();
        assert!(failure.contains(expected), "{failure}");
    }

    // A budget that exactly fits the bounds is accepted.
    let page = page_query(
        &table,
        &SortKey::ascending("amount"),
        request,
        PageBudget {
            max_scan_rows: 6,
            max_comparisons: 18,
            max_output_rows: 2,
            max_output_bytes: 65_536,
        },
    )
    .unwrap();
    assert_eq!(item_names(&page.rows), ["Refund", "Tea"]);
}
