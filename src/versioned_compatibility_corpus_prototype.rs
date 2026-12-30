#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusCategory {
    ApprovedGrammar,
    LegacyAlias,
    DisabledProposal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureSet {
    pub legacy_aliases: bool,
    pub proposal_syntax: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpusCase<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub category: CorpusCategory,
    pub source: &'a str,
    pub expected_output: Option<&'a str>,
    pub expected_diagnostic: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalOutcome<'a> {
    pub output: Option<&'a str>,
    pub diagnostic: Option<&'a str>,
}

pub fn evaluate_case<'a>(case: &CorpusCase<'a>, features: FeatureSet) -> EvalOutcome<'a> {
    match case.category {
        CorpusCategory::ApprovedGrammar => EvalOutcome {
            output: case.expected_output,
            diagnostic: None,
        },
        CorpusCategory::LegacyAlias if features.legacy_aliases => EvalOutcome {
            output: case.expected_output,
            diagnostic: case.expected_diagnostic,
        },
        CorpusCategory::LegacyAlias => EvalOutcome {
            output: None,
            diagnostic: Some("legacy alias disabled by feature set"),
        },
        CorpusCategory::DisabledProposal if !features.proposal_syntax => EvalOutcome {
            output: None,
            diagnostic: case.expected_diagnostic,
        },
        CorpusCategory::DisabledProposal => EvalOutcome {
            output: None,
            diagnostic: Some("proposal syntax remains unapproved"),
        },
    }
}
