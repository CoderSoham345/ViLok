#![forbid(unsafe_code)]

#[path = "../src/versioned_compatibility_corpus_prototype.rs"]
mod versioned_compatibility_corpus_prototype;

use versioned_compatibility_corpus_prototype::{
    CorpusCase, CorpusCategory, FeatureSet, evaluate_case,
};

#[test]
fn approved_grammar_is_stable_across_feature_sets() {
    let case = CorpusCase {
        id: "approved-001",
        version: "0.2",
        category: CorpusCategory::ApprovedGrammar,
        source: "let x = 1",
        expected_output: Some("1"),
        expected_diagnostic: None,
    };
    for legacy_aliases in [false, true] {
        for proposal_syntax in [false, true] {
            let out = evaluate_case(
                &case,
                FeatureSet {
                    legacy_aliases,
                    proposal_syntax,
                },
            );
            assert_eq!(out.output, Some("1"));
            assert_eq!(out.diagnostic, None);
        }
    }
}

#[test]
fn legacy_alias_respects_feature_flag() {
    let case = CorpusCase {
        id: "legacy-001",
        version: "0.2",
        category: CorpusCategory::LegacyAlias,
        source: "old_name 1",
        expected_output: Some("1"),
        expected_diagnostic: Some("deprecation: legacy alias used"),
    };
    let enabled = evaluate_case(
        &case,
        FeatureSet {
            legacy_aliases: true,
            proposal_syntax: false,
        },
    );
    assert_eq!(enabled.output, Some("1"));
    assert_eq!(enabled.diagnostic, Some("deprecation: legacy alias used"));

    let disabled = evaluate_case(
        &case,
        FeatureSet {
            legacy_aliases: false,
            proposal_syntax: false,
        },
    );
    assert_eq!(disabled.output, None);
    assert_eq!(
        disabled.diagnostic,
        Some("legacy alias disabled by feature set")
    );
}

#[test]
fn disabled_proposal_syntax_is_rejected() {
    let case = CorpusCase {
        id: "proposal-001",
        version: "0.2",
        category: CorpusCategory::DisabledProposal,
        source: "choose x when 1",
        expected_output: None,
        expected_diagnostic: Some("error: proposal syntax disabled"),
    };
    let out = evaluate_case(
        &case,
        FeatureSet {
            legacy_aliases: false,
            proposal_syntax: false,
        },
    );
    assert_eq!(out.output, None);
    assert_eq!(out.diagnostic, Some("error: proposal syntax disabled"));
}
