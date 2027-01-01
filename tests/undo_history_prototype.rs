#![forbid(unsafe_code)]

#[path = "../src/undo_history_prototype.rs"]
mod undo_history_prototype;

use undo_history_prototype::{
    Change, Error, History, Limits, MAX_CHANGES, MAX_FIELDS, MAX_HISTORY, MAX_NAME_BYTES,
    MAX_VALUE_BYTES,
};

const ROOMY: Limits = Limits {
    history: 8,
    work: 10_000,
};

fn set<'a>(name: &'a str, value: &'a str) -> Change<'a> {
    Change::Set { name, value }
}

fn remove(name: &str) -> Change<'_> {
    Change::Remove { name }
}

/// Everything a failed call must leave alone.
fn snapshot(history: &History, names: &[&str]) -> (Vec<Option<String>>, [usize; 4]) {
    (
        names
            .iter()
            .map(|name| history.get(name).map(str::to_owned))
            .collect(),
        [
            history.len(),
            history.undo_len(),
            history.redo_len(),
            history.work_left(),
        ],
    )
}

#[test]
fn multiple_edits_undo_and_redo_in_order() {
    let mut h = History::new(&[("title", "draft"), ("note", "x")], ROOMY).unwrap();
    h.apply(&[set("title", "one"), set("author", "sam"), remove("note")])
        .unwrap();
    h.apply(&[set("title", "two")]).unwrap();

    h.undo().unwrap();
    assert_eq!(h.get("title"), Some("one"));
    h.undo().unwrap();
    assert_eq!(h.get("title"), Some("draft"));
    assert_eq!(h.get("author"), None);
    assert_eq!(h.get("note"), Some("x"));

    h.redo().unwrap();
    assert_eq!(h.get("title"), Some("one"));
    assert_eq!(h.get("author"), Some("sam"));
    assert_eq!(h.get("note"), None);
    h.redo().unwrap();
    assert_eq!(h.get("title"), Some("two"));
    assert_eq!((h.undo_len(), h.redo_len()), (2, 0));
}

#[test]
fn empty_undo_and_redo_change_nothing() {
    let mut h = History::new(&[("a", "1")], ROOMY).unwrap();
    let before = snapshot(&h, &["a"]);
    assert_eq!(h.undo(), Err(Error::NothingToUndo));
    assert_eq!(h.redo(), Err(Error::NothingToRedo));
    assert_eq!(snapshot(&h, &["a"]), before);
}

#[test]
fn a_new_edit_invalidates_redo() {
    let mut h = History::new(&[("a", "0")], ROOMY).unwrap();
    h.apply(&[set("a", "1")]).unwrap();
    h.apply(&[set("a", "2")]).unwrap();
    h.undo().unwrap();
    h.undo().unwrap();
    assert_eq!(h.redo_len(), 2);

    h.apply(&[set("a", "3")]).unwrap();
    assert_eq!(h.redo_len(), 0);
    assert_eq!(h.redo(), Err(Error::NothingToRedo));
    h.undo().unwrap();
    assert_eq!(h.get("a"), Some("0"));
}

#[test]
fn failed_operations_are_atomic_and_keep_redo() {
    let mut h = History::new(&[("a", "0"), ("b", "0")], ROOMY).unwrap();
    h.apply(&[set("a", "1")]).unwrap();
    h.apply(&[set("b", "1")]).unwrap();
    h.undo().unwrap();

    let long_name = "n".repeat(MAX_NAME_BYTES + 1);
    let long_value = "v".repeat(MAX_VALUE_BYTES + 1);
    let too_many = vec![set("a", "9"); MAX_CHANGES + 1];
    // Each command starts with a valid change that must not be kept.
    let cases: [(Vec<Change<'_>>, Error); 7] = [
        (vec![set("b", "9"), remove("missing")], Error::UnknownName),
        (vec![set("b", "9"), set("b", "8")], Error::DuplicateName),
        (vec![set("b", "9"), set("", "x")], Error::InvalidName),
        (vec![set("b", "9"), remove(&long_name)], Error::InvalidName),
        (
            vec![set("b", "9"), set("a", &long_value)],
            Error::ValueTooLong,
        ),
        (vec![set("a", "1")], Error::NoChange),
        (too_many, Error::TooManyChanges),
    ];

    let before = snapshot(&h, &["a", "b", "missing"]);
    for (changes, error) in cases {
        assert_eq!(h.apply(&changes), Err(error));
        assert_eq!(snapshot(&h, &["a", "b", "missing"]), before);
    }
    assert_eq!(h.apply(&[]), Err(Error::NoChange));
    assert_eq!(snapshot(&h, &["a", "b", "missing"]), before);
    h.redo().unwrap();
    assert_eq!(h.get("b"), Some("1"));
}

#[test]
fn unchanged_fields_inside_a_command_are_not_recorded() {
    let mut h = History::new(&[("a", "1"), ("b", "1")], ROOMY).unwrap();
    h.apply(&[set("a", "1"), set("b", "2")]).unwrap();
    h.undo().unwrap();
    assert_eq!((h.get("a"), h.get("b")), (Some("1"), Some("1")));
    // Apply charged both changes ("1" and "2"); undo only restored "b".
    assert_eq!(h.work_left(), ROOMY.work - 4 - 2);
}

#[test]
fn the_oldest_command_is_evicted() {
    let limits = Limits {
        history: 2,
        ..ROOMY
    };
    let mut h = History::new(&[("a", "0")], limits).unwrap();
    for value in ["1", "2", "3"] {
        h.apply(&[set("a", value)]).unwrap();
    }
    assert_eq!(h.undo_len(), 2);
    h.undo().unwrap();
    h.undo().unwrap();
    assert_eq!(h.get("a"), Some("1"));
    assert_eq!(h.undo(), Err(Error::NothingToUndo));
    h.redo().unwrap();
    h.redo().unwrap();
    assert_eq!(h.get("a"), Some("3"));
}

#[test]
fn zero_history_applies_edits_without_undo() {
    let limits = Limits {
        history: 0,
        ..ROOMY
    };
    let mut h = History::new(&[], limits).unwrap();
    assert!(h.is_empty());
    h.apply(&[set("a", "1")]).unwrap();
    assert_eq!(h.get("a"), Some("1"));
    assert_eq!(h.undo(), Err(Error::NothingToUndo));
}

#[test]
fn apply_budget_exhaustion_is_atomic() {
    // "ab" and "c" cost (1 + 2) + (1 + 1) = 5.
    let changes = [set("a", "ab"), set("b", "c")];
    let mut short = History::new(
        &[],
        Limits {
            history: 8,
            work: 4,
        },
    )
    .unwrap();
    let before = snapshot(&short, &["a", "b"]);
    assert_eq!(short.apply(&changes), Err(Error::WorkExhausted));
    assert_eq!(snapshot(&short, &["a", "b"]), before);
    // A cheaper command still fits.
    short.apply(&[set("a", "ab")]).unwrap();
    assert_eq!(short.work_left(), 1);

    let mut exact = History::new(
        &[],
        Limits {
            history: 8,
            work: 5,
        },
    )
    .unwrap();
    exact.apply(&changes).unwrap();
    assert_eq!(exact.work_left(), 0);
}

#[test]
fn undo_and_redo_budget_exhaustion_is_atomic() {
    // Apply costs 4, undo costs 2, redo costs 4.
    let changes = [set("a", "new")];
    let mut h = History::new(
        &[("a", "o")],
        Limits {
            history: 8,
            work: 5,
        },
    )
    .unwrap();
    h.apply(&changes).unwrap();
    let before = snapshot(&h, &["a"]);
    assert_eq!(h.undo(), Err(Error::WorkExhausted));
    assert_eq!(snapshot(&h, &["a"]), before);

    let mut h = History::new(
        &[("a", "o")],
        Limits {
            history: 8,
            work: 9,
        },
    )
    .unwrap();
    h.apply(&changes).unwrap();
    h.undo().unwrap();
    let before = snapshot(&h, &["a"]);
    assert_eq!(h.redo(), Err(Error::WorkExhausted));
    assert_eq!(snapshot(&h, &["a"]), before);
    // A rejected edit keeps the redo entry too.
    assert_eq!(h.apply(&[set("a", "long")]), Err(Error::WorkExhausted));
    assert_eq!(snapshot(&h, &["a"]), before);
}

#[test]
fn field_and_history_limits_are_enforced() {
    let names: Vec<String> = (0..=MAX_FIELDS).map(|i| format!("f{i}")).collect();
    let initial: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "")).collect();
    assert_eq!(
        History::new(&initial, ROOMY).unwrap_err(),
        Error::TooManyFields
    );

    let mut full = History::new(&initial[..MAX_FIELDS], ROOMY).unwrap();
    let extra = names[MAX_FIELDS].as_str();
    let before = snapshot(&full, &["f0", extra]);
    assert_eq!(full.apply(&[set(extra, "x")]), Err(Error::TooManyFields));
    assert_eq!(snapshot(&full, &["f0", extra]), before);
    // Removing and adding in one command stays inside the limit.
    full.apply(&[set(extra, "x"), remove("f0")]).unwrap();
    assert_eq!(full.len(), MAX_FIELDS);

    let limits = Limits {
        history: MAX_HISTORY + 1,
        ..ROOMY
    };
    assert_eq!(
        History::new(&[], limits).unwrap_err(),
        Error::HistoryLimitTooLarge
    );
    assert_eq!(
        History::new(&[("a", ""), ("a", "")], ROOMY).unwrap_err(),
        Error::DuplicateName
    );
    assert_eq!(
        History::new(&[("", "")], ROOMY).unwrap_err(),
        Error::InvalidName
    );
    let long = "v".repeat(MAX_VALUE_BYTES + 1);
    assert_eq!(
        History::new(&[("a", &long)], ROOMY).unwrap_err(),
        Error::ValueTooLong
    );
}
