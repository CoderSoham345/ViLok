#![forbid(unsafe_code)]
use std::process::Command;

#[test]
fn approved_default_or_explicit_opt_out_cli_and_playground() {
    let run = |action| {
        Command::new(env!("CARGO_BIN_EXE_vilok"))
            .args([action, "docs/design/dictionary-preview.vilok"])
            .output()
            .unwrap()
    };
    let source = include_str!("../docs/design/dictionary-preview.vilok");
    let play = vilok::web::play::run(source, "", 4096);
    let check = run("check");
    let result = run("run");
    if cfg!(feature = "candidate-dictionaries") {
        assert!(play.ok, "{}", play.message);
        assert_eq!(play.output, b"275\nCoffee\nTea\n1\n");
        assert!(
            check.status.success(),
            "{}",
            String::from_utf8_lossy(&check.stderr)
        );
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&result.stdout).replace("\r\n", "\n"),
            "275\nCoffee\nTea\n1\n"
        );
    } else {
        assert!(!play.ok);
        assert!(play.output.is_empty());
        assert!(!check.status.success());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}

#[cfg(feature = "candidate-dictionaries")]
mod candidate {
    use vilok::engine::check;

    fn run(source: &str) -> Result<String, String> {
        let mut out = Vec::new();
        check(source)?.run(&mut &b""[..], &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn unicode_keys_exact_values_and_stable_order() {
        let source = r#"set prices to an empty dictionary of number
set key "café" of prices to 1.20
set key "CAFÉ" of prices to 5
set key "café" of prices to 1.2 + 0.1
set key "" of prices to 2
set names to keys of prices
set amount to value of key "café" in prices
show amount
remove key "café" from prices
set key "café" of prices to 3
for each entry in names
show entry
end for
set updated to keys of prices
for each entry in updated
show entry
end for
set count to number of keys in prices
show count"#;
        assert_eq!(run(source).unwrap(), "1.3\ncafé\nCAFÉ\n\nCAFÉ\n\ncafé\n3\n");
    }

    #[test]
    fn type_checks_reject_wrong_keys_values_and_aliases() {
        let prefix = "set prices to an empty dictionary of number\n";
        for source in [
            "set key 1 of prices to 5",
            "set key \"x\" of prices to \"wrong\"",
            "set copy to prices",
            "show prices",
            "set prices to an empty dictionary of text",
            "keep result to 2\nset result to value of key \"x\" in prices",
        ] {
            assert!(check(&format!("{prefix}{source}")).is_err(), "{source}");
        }
        assert_eq!(run("set note_info to record\nkeys: \"record field\"\nend record\nset result to keys of note_info\nshow result").unwrap(), "record field\n");
    }

    #[test]
    fn missing_operations_catchable_and_failed_reads_preserve_scalar() {
        let source = r#"set labels to an empty dictionary of text
set key "one" of labels to "old"
set result to "retained"
try
set result to value of key "missing" in labels
otherwise
show result
end try
try
remove key "missing" from labels
otherwise
show "caught"
end try
set result to value of key "one" in labels
show result
set count to number of keys in labels
show count"#;
        assert_eq!(run(source).unwrap(), "retained\ncaught\nold\n1\n");
    }

    #[test]
    fn bool_values_and_dynamic_keys() {
        let source = "set flags to an empty dictionary of boolean\nset label to \"ready\"\nset key label of flags to yes\nset active to value of key label in flags\nshow active";
        assert_eq!(run(source).unwrap(), "yes\n");
    }

    #[test]
    fn resource_failure_is_not_caught() {
        let long = "x".repeat(262145);
        let source = format!(
            "set labels to an empty dictionary of text\ntry\nset key \"{long}\" of labels to \"x\"\notherwise\nshow \"must not catch\"\nend try"
        );
        assert!(run(&source).unwrap_err().contains("limit"));
    }

    #[test]
    fn dictionary_mutation_failure_leaves_previous_values_unchanged() {
        let source = r#"set prices to an empty dictionary of number
set key "tea" of prices to 120
try
set key "tea" of prices to 1 / 0
otherwise
show "replace_failed"
end try
try
remove key "missing" from prices
otherwise
show "remove_failed"
end try
set amount to value of key "tea" in prices
show amount"#;
        assert_eq!(
            run(source).unwrap(),
            "replace_failed\nremove_failed\n120\n"
        );
    }
}
