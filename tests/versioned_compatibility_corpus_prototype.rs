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
