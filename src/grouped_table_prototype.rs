//! Design prototype for grouped expense summaries over real ViLok table values.
#![forbid(unsafe_code)]
use vilok::{
    decimal::Decimal,
    table_prototype::{Cell, Column, ColumnKind, Table, TableBudget},
};
type R<T> = Result<T, String>;
fn spend(w: &mut usize, b: TableBudget, n: usize) -> R<()> {
    *w = w
        .checked_add(n)
        .filter(|v| *v <= b.max_work)
        .ok_or("grouping work limit exceeded")?;
    Ok(())
}
fn bytes(c: &Cell) -> usize {
    match c {
        Cell::Text(s) | Cell::Number(s) => s.len(),
        Cell::Flag(_) => 1,
    }
}
fn field(t: &Table, k: &str) -> R<usize> {
    t.schema()
        .iter()
        .position(|c| c.name == k)
        .ok_or_else(|| "unknown grouping or amount column".into())
}
fn dec(c: &Cell) -> R<Decimal> {
    if let Cell::Number(n) = c {
        Decimal::parse(n).map_err(|e| e.to_string())
    } else {
        Err("expected a Number cell".into())
    }
}
#[derive(PartialEq)]
enum Key<'a> {
    N(Decimal),
    T(&'a str),
    F(bool),
}
impl<'a> Key<'a> {
    fn of(c: &'a Cell) -> R<Self> {
        Ok(match c {
            Cell::Number(_) => Self::N(dec(c)?),
            Cell::Text(s) => Self::T(s),
            Cell::Flag(v) => Self::F(*v),
        })
    }
}
struct Acc<'a> {
    key: Key<'a>,
    original: &'a Cell,
    count: usize,
    total: Decimal,
    min: Decimal,
    max: Decimal,
}
/// Output order after the group key: count, total, average, minimum, maximum.
pub fn summarize(
    t: &Table,
    group: &str,
    amount: &str,
    names: [&str; 5],
    budget: TableBudget,
    max_groups: usize,
) -> R<Table> {
    let mut work = 0;
    t.validate_for_budget(budget, &mut work)?;
    let k = field(t, group)?;
    let a = field(t, amount)?;
    if t.schema()[a].kind != ColumnKind::Number {
        return Err("amount column must contain Number".into());
    }
    if budget.max_columns < 6 {
        return Err("six output columns exceed the host column limit".into());
    }
    let mut payload = t.schema()[k].name.len();
    for name in names {
        payload = payload
            .checked_add(name.len())
            .filter(|n| *n <= budget.max_bytes)
            .ok_or("group schema exceeds byte limit")?;
        spend(&mut work, budget, name.len().max(1))?
    }
    let mut schema = vec![t.schema()[k].clone()];
    schema.extend(names.into_iter().map(|name| Column {
        name: name.into(),
        kind: ColumnKind::Number,
    }));
    let mut out = Table::empty(schema, budget)?;
    let mut groups: Vec<Acc<'_>> = Vec::new();
    for row in t.rows() {
        let raw = &row[k];
        spend(&mut work, budget, bytes(raw).max(1))?;
        spend(&mut work, budget, bytes(&row[a]).max(1))?;
        let key = Key::of(raw)?;
        let number = dec(&row[a])?;
        let mut at = None;
        for (i, g) in groups.iter().enumerate() {
            spend(
                &mut work,
                budget,
                match (&g.key, &key) {
                    (Key::T(x), Key::T(y)) => x.len().min(y.len()).max(1),
                    _ => 1,
                },
            )?;
            if key == g.key {
                at = Some(i);
                break;
            }
        }
        if let Some(i) = at {
            let g = &mut groups[i];
            g.count = g.count.checked_add(1).ok_or("group row count overflow")?;
            g.total = g.total.checked_add(number).map_err(|e| e.to_string())?;
            g.min = g.min.min(number);
            g.max = g.max.max(number)
        } else {
            if groups.len() >= max_groups.min(budget.max_rows) {
                return Err("distinct groups exceed host limit".into());
            }
            groups
                .try_reserve(1)
                .map_err(|_| "not enough memory for groups")?;
            groups.push(Acc {
                key,
                original: raw,
                count: 1,
                total: number,
                min: number,
                max: number,
            })
        }
    }
    let mut rows = Vec::new();
    rows.try_reserve_exact(groups.len())
        .map_err(|_| "not enough memory for grouped rows")?;
    for g in groups {
        let count = g.count.to_string();
        let denom = Decimal::parse(&count).map_err(|e| e.to_string())?;
        let avg = g.total.checked_div(denom).map_err(|e| e.to_string())?;
        let nums = [
            count,
            g.total.to_string(),
            avg.to_string(),
            g.min.to_string(),
            g.max.to_string(),
        ];
        for len in std::iter::once(bytes(g.original)).chain(nums.iter().map(String::len)) {
            if len > budget.max_cell_bytes {
                return Err("grouped cell exceeds byte limit".into());
            }
            payload = payload
                .checked_add(len)
                .filter(|n| *n <= budget.max_bytes)
                .ok_or("grouped output exceeds byte limit")?;
            spend(&mut work, budget, len.max(1))?;
        }
        let mut row = vec![g.original.clone()];
        row.extend(nums.map(Cell::Number));
        rows.push(row);
    }
    out.add_rows_with_work(rows, budget, &mut work)?;
    Ok(out)
}
