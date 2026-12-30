#![forbid(unsafe_code)]
#[path = "../src/table_inner_join_prototype.rs"]
mod table_inner_join_prototype;
use table_inner_join_prototype::inner_join;
use vilok::table_prototype::{Cell, Column, ColumnKind, Table, TableBudget};
fn t(key: &str, name: &str, rows: &[(&str, &str)]) -> Table {
    let b = TableBudget::default();
    let mut t = Table::empty(
        vec![
            Column {
                name: key.into(),
                kind: ColumnKind::Number,
            },
            Column {
                name: name.into(),
                kind: ColumnKind::Text,
            },
        ],
        b,
    )
    .unwrap();
    for &(n, s) in rows {
        t.add_row(vec![Cell::Number(n.into()), Cell::Text(s.into())], b)
            .unwrap()
    }
    t
}
#[test]
fn explicit_keys_keep_stable_duplicate_matches() {
    let a = t(
        "id",
        "item",
        &[("2", "A"), ("1", "B"), ("2.0", "C"), ("4", "D")],
    );
    let b = t("customer", "name", &[("1", "x"), ("2.00", "y"), ("2", "z")]);
    let joined = inner_join(&a, "id", &b, "customer", TableBudget::default(), 15).unwrap();
    let pairs: Vec<_> = joined.rows().iter().map(|r| (&r[1], &r[2])).collect();
    let expected = [("A", "y"), ("A", "z"), ("B", "x"), ("C", "y"), ("C", "z")]
        .map(|(x, y)| (Cell::Text(x.into()), Cell::Text(y.into())));
    assert!(
        pairs
            .iter()
            .zip(expected)
            .all(|((a, b), (x, y))| **a == x && **b == y)
    );
    assert_eq!(joined.row_count(), 5);
    assert_eq!(joined.schema().len(), 3);
    assert_eq!(a.row_count(), 4);
    assert_eq!(b.row_count(), 3)
}
#[test]
fn empty_and_bad_schema() {
    let a = t("id", "item", &[]);
    let b = t("customer", "name", &[]);
    let l = TableBudget::default();
    assert_eq!(
        inner_join(&a, "id", &b, "customer", l, 0)
            .unwrap()
            .row_count(),
        0
    );
    for (x, y) in [("id", "missing"), ("id", "name"), ("missing", "customer")] {
        assert!(inner_join(&a, x, &b, y, l, 100).is_err())
    }
    assert!(
        inner_join(&a, "id", &t("other", "item", &[]), "other", l, 100)
            .unwrap_err()
            .contains("duplicate")
    );
    let large = t("id", "item", &[("999999999999999999999", "large")]);
    assert!(inner_join(&large, "id", &b, "customer", l, 100).is_err())
}
#[test]
fn preflight_prevents_expansion() {
    let a = t("id", "item", &[("1", "test"), ("1", "again")]);
    let b = t("id", "name", &[("1", "t"), ("1", "u")]);
    let l = TableBudget::default();
    for (cap, cells) in [
        (TableBudget { max_rows: 3, ..l }, 20),
        (l, 11),
        (TableBudget { max_bytes: 22, ..l }, 20),
        (TableBudget { max_work: 2, ..l }, 20),
    ] {
        assert!(inner_join(&a, "id", &b, "id", cap, cells).is_err());
        assert_eq!(a.row_count(), 2)
    }
}
#[test]
fn text_keys_do_not_fold_case() {
    let a = t("id", "item", &[("1", "x"), ("2", "X")]);
    let b = t("other", "name", &[("3", "x")]);
    let j = inner_join(&a, "item", &b, "name", TableBudget::default(), 3).unwrap();
    assert_eq!(j.row_count(), 1);
    assert_eq!(j.cell(1, "other").unwrap(), &Cell::Number("3".into()))
}
