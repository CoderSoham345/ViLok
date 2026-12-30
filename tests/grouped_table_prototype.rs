#![forbid(unsafe_code)]
#[path = "../src/grouped_table_prototype.rs"]
mod grouped_table_prototype;
use grouped_table_prototype::summarize;
use vilok::table_prototype::{Cell, Column, ColumnKind, Table, TableBudget};
const N: [&str; 5] = ["entries", "total", "average", "minimum", "maximum"];
fn table(kind: ColumnKind, rows: Vec<(Cell, &str)>) -> Table {
    let b = TableBudget::default();
    let mut t = Table::empty(
        vec![
            Column {
                name: "category".into(),
                kind,
            },
            Column {
                name: "amount".into(),
                kind: ColumnKind::Number,
            },
        ],
        b,
    )
    .unwrap();
    for (k, n) in rows {
        t.add_row(vec![k, Cell::Number(n.into())], b).unwrap()
    }
    t
}
fn text(s: &str) -> Cell {
    Cell::Text(s.into())
}
fn num(s: &str) -> Cell {
    Cell::Number(s.into())
}
#[test]
fn budget_report() {
    let t = table(
        ColumnKind::Text,
        vec![
            (text("travel"), "10.25"),
            (text("food"), "0"),
            (text("travel"), "-2.75"),
            (text("food"), "-1"),
            (text("food"), "0"),
        ],
    );
    let original = t.clone();
    let out = summarize(&t, "category", "amount", N, TableBudget::default(), 2).unwrap();
    assert_eq!(
        out.rows(),
        &[
            vec![
                text("travel"),
                num("2"),
                num("7.5"),
                num("3.75"),
                num("-2.75"),
                num("10.25")
            ],
            vec![
                text("food"),
                num("3"),
                num("-1"),
                num("-0.3333333333"),
                num("-1"),
                num("0")
            ]
        ]
    );
    assert_eq!(original, t)
}
#[test]
fn canonical_numbers_and_flags() {
    let l = TableBudget::default();
    let t = table(
        ColumnKind::Number,
        vec![(num("2.00"), "1"), (num("2"), "2")],
    );
    let r = summarize(&t, "category", "amount", N, l, 1).unwrap();
    assert_eq!(r.row_count(), 1);
    assert_eq!(r.rows()[0][0], num("2.00"));
    let t = table(
        ColumnKind::Flag,
        vec![
            (Cell::Flag(false), "-0.0000000001"),
            (Cell::Flag(false), "0"),
        ],
    );
    assert_eq!(
        summarize(&t, "category", "amount", N, l, 1).unwrap().rows()[0][3],
        num("-0.0000000001")
    );
}
#[test]
fn empty_and_schema_errors() {
    let t = table(ColumnKind::Text, vec![]);
    let l = TableBudget::default();
    assert_eq!(
        summarize(&t, "category", "amount", N, l, 0)
            .unwrap()
            .schema()
            .len(),
        6
    );
    assert_eq!(
        summarize(&t, "category", "amount", N, l, 0)
            .unwrap()
            .row_count(),
        0
    );
    for (k, a) in [
        ("absent", "amount"),
        ("category", "absent"),
        ("amount", "category"),
    ] {
        assert!(summarize(&t, k, a, N, l, 5).is_err())
    }
    for alias in [
        ["category", "t", "a", "mi", "ma"],
        ["n", "n", "a", "mi", "ma"],
        ["!", "t", "a", "mi", "ma"],
    ] {
        assert!(summarize(&t, "category", "amount", alias, l, 5).is_err())
    }
}
#[test]
fn atomic_boundaries() {
    let l = TableBudget::default();
    let t = table(ColumnKind::Text, vec![(text("X"), "1"), (text("Y"), "2")]);
    for (b, n) in [
        (l, 1),
        (TableBudget { max_work: 1, ..l }, 3),
        (TableBudget { max_rows: 1, ..l }, 3),
        (TableBudget { max_bytes: 32, ..l }, 3),
        (
            TableBudget {
                max_columns: 5,
                ..l
            },
            3,
        ),
    ] {
        assert!(summarize(&t, "category", "amount", N, b, n).is_err());
        assert_eq!(t.row_count(), 2)
    }
    let t = table(
        ColumnKind::Text,
        vec![(text("a"), "9223372036854775807"), (text("a"), "1")],
    );
    assert!(summarize(&t, "category", "amount", N, l, 1).is_err());
    assert_eq!(t.row_count(), 2)
}
