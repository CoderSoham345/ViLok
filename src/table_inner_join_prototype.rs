//! Proposal-only equijoin over existing typed tables, never host data.
#![forbid(unsafe_code)]
use vilok::{
    decimal::Decimal,
    table_prototype::{Cell, Table, TableBudget},
};
type R<T> = Result<T, String>;
fn charge(work: &mut usize, b: TableBudget, n: usize) -> R<()> {
    *work = work
        .checked_add(n)
        .filter(|v| *v <= b.max_work)
        .ok_or("join work limit exceeded")?;
    Ok(())
}
fn plus(a: usize, b: usize) -> R<usize> {
    a.checked_add(b).ok_or_else(|| "join size overflow".into())
}
fn bytes(c: &Cell) -> usize {
    match c {
        Cell::Flag(_) => 1,
        Cell::Text(x) | Cell::Number(x) => x.len(),
    }
}
fn index(t: &Table, k: &str) -> R<usize> {
    t.schema()
        .iter()
        .position(|c| c.name == k)
        .ok_or_else(|| "unknown join column".into())
}
#[derive(PartialEq)]
enum Key<'a> {
    Number(Decimal),
    Text(&'a str),
    Flag(bool),
}
fn keys<'a>(t: &'a Table, i: usize, b: TableBudget, work: &mut usize) -> R<Vec<Key<'a>>> {
    let mut out = Vec::new();
    out.try_reserve_exact(t.row_count())
        .map_err(|_| "join memory limit exceeded")?;
    for row in t.rows() {
        charge(work, b, bytes(&row[i]).max(1))?;
        out.push(match &row[i] {
            Cell::Text(x) => Key::Text(x),
            Cell::Flag(x) => Key::Flag(*x),
            Cell::Number(x) => {
                Key::Number(Decimal::parse(x).map_err(|_| "join key is outside Number range")?)
            }
        })
    }
    Ok(out)
}
fn equal(a: &Key, b: &Key, limit: TableBudget, work: &mut usize) -> R<bool> {
    charge(
        work,
        limit,
        match (a, b) {
            (Key::Text(x), Key::Text(y)) => x.len().min(y.len()).max(1),
            _ => 1,
        },
    )?;
    Ok(a == b)
}
pub fn inner_join(
    a: &Table,
    ak: &str,
    b: &Table,
    bk: &str,
    limit: TableBudget,
    max_cells: usize,
) -> R<Table> {
    let mut work = 0;
    a.validate_for_budget(limit, &mut work)?;
    b.validate_for_budget(limit, &mut work)?;
    let ai = index(a, ak)?;
    let bi = index(b, bk)?;
    if a.schema()[ai].kind != b.schema()[bi].kind {
        return Err("join columns have incompatible types".into());
    }
    let width = plus(a.schema().len(), b.schema().len() - 1)?;
    if width > limit.max_columns {
        return Err("join column limit exceeded".into());
    }
    let right_cols = || b.schema().iter().enumerate().filter(|(i, _)| *i != bi);
    for (_, c) in right_cols() {
        for left in a.schema() {
            charge(&mut work, limit, c.name.len().min(left.name.len()).max(1))?;
            if left.name == c.name {
                return Err("duplicate output column name: rename before joining".into());
            }
        }
    }
    let mut total = 0usize;
    for col in a.schema().iter().chain(right_cols().map(|(_, c)| c)) {
        total = plus(total, col.name.len())?;
    }
    if total > limit.max_bytes {
        return Err("join schema exceeds byte limit".into());
    }
    let left = keys(a, ai, limit, &mut work)?;
    let right = keys(b, bi, limit, &mut work)?;
    let mut count = 0usize;
    for (i, x) in left.iter().enumerate() {
        for (j, y) in right.iter().enumerate() {
            if equal(x, y, limit, &mut work)? {
                count = plus(count, 1)?;
                if count > limit.max_rows || count.checked_mul(width).is_none_or(|v| v > max_cells)
                {
                    return Err("join output row or cell limit exceeded".into());
                }
                for cell in a.rows()[i].iter().chain(
                    b.rows()[j]
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| *k != bi)
                        .map(|(_, c)| c),
                ) {
                    charge(&mut work, limit, 1)?;
                    total = plus(total, bytes(cell))?;
                    if total > limit.max_bytes {
                        return Err("join output byte limit exceeded".into());
                    }
                }
            }
        }
    }
    let mut result = Table::empty(
        a.schema()
            .iter()
            .chain(right_cols().map(|(_, c)| c))
            .cloned()
            .collect(),
        limit,
    )?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .map_err(|_| "join memory limit exceeded")?;
    for (i, x) in left.iter().enumerate() {
        for (j, y) in right.iter().enumerate() {
            if equal(x, y, limit, &mut work)? {
                charge(&mut work, limit, width)?;
                let mut row = Vec::new();
                row.try_reserve_exact(width)
                    .map_err(|_| "join memory limit exceeded")?;
                row.extend(a.rows()[i].iter().cloned());
                row.extend(
                    b.rows()[j]
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| *k != bi)
                        .map(|(_, c)| c.clone()),
                );
                rows.push(row)
            }
        }
    }
    result.add_rows_with_work(rows, limit, &mut work)?;
    Ok(result)
}
