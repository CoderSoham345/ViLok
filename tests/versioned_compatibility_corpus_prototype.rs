#![forbid(unsafe_code)]

#[path = "../src/versioned_compatibility_corpus_prototype.rs"]
mod versioned_compatibility_corpus_prototype;

use versioned_compatibility_corpus_prototype::{
    CorpusCase, CorpusCategory, ExpectedOutcome, matches_expectation, observe_source,
};

#[test]
fn approved_vilok_source_is_accepted_by_engine_check() {
    let case = CorpusCase {
        id: "approved-001",
        version: "0.2",
        category: CorpusCategory::ApprovedGrammar,
        source: "show \"ok\"",
    };
    let observed = observe_source(&case);
    assert!(
        matches_expectation(&observed, &ExpectedOutcome::Accepted),
        "unexpected observation: {observed:?}"
    );
}

#[test]
fn documented_legacy_alias_is_checked_by_engine() {
    let case = CorpusCase {
        id: "legacy-001",
        version: "0.2",
        category: CorpusCategory::LegacyAlias,
        source: "count from 1 to 2 as n\n  stop repeating\nend count",
    };
    let observed = observe_source(&case);
    assert!(
        matches_expectation(&observed, &ExpectedOutcome::Accepted),
        "expected documented legacy alias to be accepted, got: {observed:?}"
    );
}

#[test]
fn disabled_proposal_syntax_is_rejected_by_engine_check() {
    let case = CorpusCase {
        id: "proposal-001",
        version: "0.2",
        category: CorpusCategory::DisabledProposal,
        source: "choose x when 1",
    };
    let expected = ExpectedOutcome::RejectedContaining(
        "Line 1: Start with 'set', 'keep', 'show', 'ask', 'if', 'repeat', 'while', 'for', 'try', 'fail', 'add', 'remove', 'replace', 'break', 'continue', 'note' or 'task'.",
    );
    let observed = observe_source(&case);
    assert!(
        matches_expectation(&observed, &expected),
        "expected diagnostic matching {expected:?}, got: {observed:?}"
    );
}

#[test]
fn negative_control_wrong_expectation_fails_comparison() {
    let case = CorpusCase {
        id: "neg-001",
        version: "0.2",
        category: CorpusCategory::ApprovedGrammar,
        source: "show \"ok\"",
    };
    let observed = observe_source(&case);
    assert!(!matches_expectation(
        &observed,
        &ExpectedOutcome::RejectedContaining("deliberately wrong expectation")
    ));
}

// The original four checker-only tests above remain unchanged. V1 adds actual
// execution outcomes and real Cargo feature-profile coverage.
#[path = "compatibility_corpus/v1.rs"]
mod v1;

use std::{
    collections::BTreeSet,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use versioned_compatibility_corpus_prototype::{ObservedOutcome, observe_run};

fn enabled_features() -> Vec<v1::Feature> {
    v1::FEATURES
        .into_iter()
        .filter(|feature| feature.enabled())
        .collect()
}

#[test]
fn v1_corpus_is_complete_and_feature_dependencies_are_real() {
    let ids: BTreeSet<_> = v1::FIXTURES.iter().map(|fixture| fixture.case.id).collect();
    assert_eq!(ids.len(), v1::FIXTURES.len());
    assert_eq!(ids.len(), 24);
    for fixture in v1::FIXTURES {
        assert_eq!(fixture.case.version, v1::VERSION, "{}", fixture.case.id);
        assert!(
            !fixture.case.source.trim().is_empty(),
            "{}",
            fixture.case.id
        );
    }
    // Prevent adding an unregistered source file (or silently dropping one).
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compatibility_corpus/v1");
    let files: BTreeSet<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "vilok")
        })
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    assert_eq!(files, ids.iter().map(|id| (*id).to_owned()).collect());
    for feature in v1::FEATURES {
        assert!(
            v1::FIXTURES
                .iter()
                .any(|fixture| fixture.gates.iter().any(|gate| gate.feature == feature)),
            "missing a versioned fixture for {feature:?}"
        );
    }
    for category in [
        CorpusCategory::ApprovedGrammar,
        CorpusCategory::LegacyAlias,
        CorpusCategory::DisabledProposal,
        CorpusCategory::OptInProposal,
    ] {
        assert!(
            v1::FIXTURES
                .iter()
                .any(|fixture| fixture.case.category == category)
        );
    }
    if v1::Feature::Library.enabled() {
        assert!(v1::Feature::Dictionaries.enabled());
        assert!(v1::Feature::Tables.enabled());
        assert!(v1::Feature::Nested.enabled());
    }
    if v1::Feature::ExtendedLibrary.enabled() {
        assert!(v1::Feature::Library.enabled());
    }
}

#[test]
fn v1_real_checker_and_runtime_match_complete_expected_outcomes() {
    let profile = enabled_features();
    let mut mismatches = Vec::new();
    for fixture in v1::FIXTURES {
        let expected = fixture.expected();
        let actual = observe_run(&fixture.case, fixture.input);
        if !matches_expectation(&actual, &expected) {
            mismatches.push(format!(
                "{} / {} / {:?}: expected {expected:?}; observed {actual:?}",
                fixture.case.version, fixture.case.id, fixture.case.category
            ));
        }
        // The checker-only phase is separately observable even if the
        // execution is expected to fail at runtime.
        let checked = observe_source(&fixture.case);
        let check_expected = match expected {
            ExpectedOutcome::RejectedExactly(_) => expected,
            _ => ExpectedOutcome::Accepted,
        };
        if !matches_expectation(&checked, &check_expected) {
            mismatches.push(format!(
                "{} / {} check: expected {check_expected:?}; observed {checked:?}",
                fixture.case.version, fixture.case.id,
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "Cargo features {profile:?}:\n{}",
        mismatches.join("\n")
    );
}

fn invoke_cli(fixture: &v1::Fixture, action: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([action, fixture.path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    if action == "run" && !fixture.input.is_empty() {
        stdin.write_all(fixture.input.as_bytes()).unwrap();
    }
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[test]
fn v1_representative_cli_cases_preserve_check_and_execution_phases() {
    let profile = enabled_features();
    for fixture in v1::FIXTURES.iter().filter(|fixture| fixture.cli) {
        let expected = fixture.expected();
        let checked = invoke_cli(fixture, "check");
        let run = invoke_cli(fixture, "run");
        let describe = format!(
            "{} / {} / {profile:?}",
            fixture.case.version, fixture.case.id
        );
        match expected {
            ExpectedOutcome::RejectedExactly(diagnostic) => {
                for output in [checked, run] {
                    assert!(!output.status.success(), "{describe}");
                    assert!(output.stdout.is_empty(), "{describe}");
                    assert_eq!(
                        String::from_utf8(output.stderr).unwrap(),
                        format!("{diagnostic}\n"),
                        "{describe}"
                    );
                }
            }
            ExpectedOutcome::Output(output) => {
                assert!(checked.status.success(), "{describe}");
                assert_eq!(
                    checked.stdout, b"Check passed. No steps ran.\n",
                    "{describe}"
                );
                assert!(checked.stderr.is_empty(), "{describe}");
                assert!(run.status.success(), "{describe}: {:?}", run.stderr);
                assert_eq!(run.stdout, output.as_bytes(), "{describe}");
                assert!(run.stderr.is_empty(), "{describe}");
            }
            ExpectedOutcome::RuntimeRejected { output, diagnostic } => {
                assert!(checked.status.success(), "{describe}");
                assert_eq!(
                    checked.stdout, b"Check passed. No steps ran.\n",
                    "{describe}"
                );
                assert!(checked.stderr.is_empty(), "{describe}");
                assert!(!run.status.success(), "{describe}");
                assert_eq!(run.stdout, output.as_bytes(), "{describe}");
                assert_eq!(
                    String::from_utf8(run.stderr).unwrap(),
                    format!("{diagnostic}\n"),
                    "{describe}"
                );
            }
            _ => panic!("{describe}: v1 CLI fixtures require a complete outcome"),
        }
    }
}

#[test]
fn v1_legacy_aliases_remain_equivalent_and_wrong_goldens_fail() {
    let lookup = |id| {
        v1::FIXTURES
            .iter()
            .find(|fixture| fixture.case.id == id)
            .unwrap()
    };
    let canonical = lookup("canonical-loop");
    let legacy = lookup("legacy-loop");
    let canonical_observed = observe_run(&canonical.case, canonical.input);
    let legacy_observed = observe_run(&legacy.case, legacy.input);
    assert_eq!(canonical_observed, legacy_observed);
    assert!(matches_expectation(
        &canonical_observed,
        &ExpectedOutcome::Output("4\n")
    ));
    assert!(!matches_expectation(
        &canonical_observed,
        &ExpectedOutcome::Output("5\n")
    ));
    assert!(!matches_expectation(
        &canonical_observed,
        &ExpectedOutcome::Accepted
    ));

    let declined = lookup("unimplemented-choice");
    let rejected = observe_run(&declined.case, declined.input);
    assert!(!matches_expectation(
        &rejected,
        &ExpectedOutcome::RejectedExactly("wrong diagnostic")
    ));
    assert!(!matches_expectation(
        &rejected,
        &ExpectedOutcome::Output("")
    ));

    let failing = lookup("runtime-failure");
    let observed = observe_run(&failing.case, failing.input);
    let diagnostic = "Line 2: You cannot divide by zero. Steps completed: 1.";
    assert!(!matches_expectation(
        &observed,
        &ExpectedOutcome::RejectedExactly(diagnostic)
    ));
    assert!(!matches_expectation(
        &observed,
        &ExpectedOutcome::RuntimeRejected {
            output: "",
            diagnostic,
        }
    ));
    assert!(matches!(
        observed,
        ObservedOutcome::RuntimeRejected { output, .. } if output == "before\n"
    ));
}
