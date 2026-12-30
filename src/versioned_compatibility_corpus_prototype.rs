#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusCategory {
    ApprovedGrammar,
    LegacyAlias,
    DisabledProposal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpusCase<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub category: CorpusCategory,
    pub source: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpectedOutcome<'a> {
    Accepted,
    RejectedContaining(&'a str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedOutcome {
    Accepted,
    Rejected(String),
}

/// Independently observes ViLok's real checker outcome for `case.source`.
/// Does not echo or inspect any expected outcome.
pub fn observe_source(case: &CorpusCase<'_>) -> ObservedOutcome {
    match vilok::engine::check(case.source) {
        Ok(_) => ObservedOutcome::Accepted,
        Err(diag) => ObservedOutcome::Rejected(diag),
    }
}

/// Compares an independently observed outcome against a separately stored expectation.
pub fn matches_expectation(observed: &ObservedOutcome, expected: &ExpectedOutcome<'_>) -> bool {
    match (observed, expected) {
        (ObservedOutcome::Accepted, ExpectedOutcome::Accepted) => true,
        (ObservedOutcome::Rejected(actual), ExpectedOutcome::RejectedContaining(needle)) => {
            actual.contains(needle)
        }
        _ => false,
    }
}
