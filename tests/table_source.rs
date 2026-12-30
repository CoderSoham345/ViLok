#![forbid(unsafe_code)]
use std::process::Command;
const SOURCE: &str = include_str!("../docs/design/table-source.vilok");

#[test]
fn default_table_cli_playground_or_explicit_legacy_opt_out() {
    let run = |action| {
        Command::new(env!("CARGO_BIN_EXE_vilok"))
            .args([action, "docs/design/table-source.vilok"])
            .output()
            .unwrap()
    };
    let checked = run("check");
    let actual = run("run");
    let play = vilok::web::play::run(SOURCE, "", 4096);
    if cfg!(feature = "candidate-tables") {
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        assert!(
            actual.status.success(),
            "{}",
            String::from_utf8_lossy(&actual.stderr)
        );
        assert!(play.ok, "{}", play.message);
        assert_eq!(actual.stdout, b"250\n250.25\nno\n2\nTea\n1\n");
        assert_eq!(play.output, actual.stdout);
    } else {
        assert!(!checked.status.success());
        assert!(!actual.status.success());
        assert!(actual.stdout.is_empty());
        assert!(!play.ok);
        assert!(play.output.is_empty());
    }
}

#[cfg(feature = "candidate-tables")]
mod source {
    use vilok::engine::check;

    fn run(source: &str) -> Result<String, String> {
        let mut out = Vec::new();
        check(source)?.run(&mut &b""[..], &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    const BASE: &str =
        "set expenses to table\ncolumn item as text\ncolumn amount as number\nend table\n";

    #[test]
    fn checker_rejects_invalid_schemas_rows_and_aliases() {
        for schema in [
            "set x to table\nend table",
            "set x to table\ncolumn name as text\ncolumn name as number\nend table",
            "set x to table\ncolumn Bad as text\nend table",
            "set x to table\ncolumn amount as collection\nend table",
            "set x to table\ncolumn amount as number",
        ] {
            assert!(check(schema).is_err(), "{schema}");
        }
        for op in [
            "add row \"Coffee\" to expenses",
            "add row \"Coffee\", 2, no to expenses",
            "add row 1, 2 to expenses",
            "set cell amount of row 1 of expenses to \"wrong\"",
            "show cell missing of row 1 of expenses",
            "show cell amount of row \"first\" of expenses",
            "set alias to expenses",
            "show expenses",
        ] {
            assert!(check(&format!("{BASE}{op}")).is_err(), "{op}");
        }
    }

    #[test]
    fn decimal_values_and_row_order_exact() {
        let body = r#"add row "café", 0.1 + 0.2 to expenses
add row "tea", 1.200 to expenses
show cell amount of row 1 of expenses
show cell amount of row 2 of expenses
set cell amount of row 2 of expenses to (cell amount of row 2 of expenses) + 0.05
show cell amount of row 2 of expenses
remove row 1 from expenses
show cell item of row 1 of expenses
show rows of expenses"#;
        assert_eq!(
            run(&format!("{BASE}{body}")).unwrap(),
            "0.3\n1.2\n1.25\ntea\n1\n"
        );
    }

    #[test]
    fn missing_rows_are_recoverable_and_failed_updates_atomic() {
        let body = r#"add row "coffee", 10 to expenses
try
set cell amount of row 0 of expenses to 99
otherwise
show "no zero"
end try
try
remove row 2 from expenses
otherwise
show "no second"
end try
try
show cell amount of row 1.5 of expenses
otherwise
show "whole only"
end try
show cell amount of row 1 of expenses
show rows of expenses"#;
        assert_eq!(
            run(&format!("{BASE}{body}")).unwrap(),
            "no zero\nno second\nwhole only\n10\n1\n"
        );
    }

    #[test]
    fn scalar_projection_is_independent_and_names_remain_contextual() {
        let body = r#"add row "coffee", 10 to expenses
set result to cell item of row 1 of expenses
set cell item of row 1 of expenses to "tea"
show result
set table to 3
set another to table
show another
set notes to record
rows: 7
end record
show rows of notes"#;
        assert_eq!(run(&format!("{BASE}{body}")).unwrap(), "coffee\n3\n7\n");
    }

    #[test]
    fn branch_schema_must_be_identical_before_use() {
        let valid = "if 1 is 1\nset entries to table\ncolumn item as text\nend table\notherwise\nset entries to table\ncolumn item as text\nend table\nend if\nadd row \"x\" to entries\nshow rows of entries";
        assert_eq!(run(valid).unwrap(), "1\n");
        let invalid = valid.replacen(
            "otherwise\nset entries to table\ncolumn item as text",
            "otherwise\nset entries to table\ncolumn amount as number",
            1,
        );
        assert!(check(&invalid).is_err());
    }

    #[test]
    fn resource_limits_are_not_caught() {
        let value = "x".repeat(1025);
        let source = format!(
            "{BASE}try\nadd row \"{value}\", 2 to expenses\notherwise\nshow \"wrong\"\nend try"
        );
        assert!(run(&source).unwrap_err().contains("limit"));
        let source = format!(
            "{BASE}try\nrepeat 10000 times\nadd row \"x\", 1 to expenses\nend repeat\notherwise\nshow \"wrong\"\nend try"
        );
        assert!(run(&source).unwrap_err().contains("limit"));
    }

    #[test]
    fn table_mutation_failure_leaves_previous_values_unchanged() {
        let source = format!(
            "{BASE}add row \"Tea\", 120 to expenses\ntry\nadd row \"Milk\", 1 / 0 to expenses\notherwise\nshow \"row_failed\"\nend try\ntry\nset cell amount of row 1 of expenses to 1 / 0\notherwise\nshow \"cell_failed\"\nend try\nshow rows of expenses\nshow cell item of row 1 of expenses\nshow cell amount of row 1 of expenses"
        );
        assert_eq!(
            run(&source).unwrap(),
            "row_failed\ncell_failed\n1\nTea\n120\n"
        );
        assert!(check(&format!("{BASE}add row \"Tea\" to expenses")).is_err());
        assert!(check(&format!("{BASE}add row 1, 2 to expenses")).is_err());
        assert!(check(&format!(
            "{BASE}add row \"Tea\", 120 to expenses\nset cell amount of row 1 of expenses to \"bad\""
        ))
        .is_err());
    }
}
