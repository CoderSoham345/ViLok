#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusCategory {
    ApprovedGrammar,
    LegacyAlias,
    DisabledProposal,
    OptInProposal,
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
    RejectedExactly(&'a str),
    Output(&'a str),
    RuntimeRejected {
        output: &'a str,
        diagnostic: &'a str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedOutcome {
    Accepted,
    Rejected(String),
    Output(String),
    RuntimeRejected { output: String, diagnostic: String },
}

/// Independently observes ViLok's real checker outcome for `case.source`.
/// Does not echo or inspect any expected outcome.
pub fn observe_source(case: &CorpusCase<'_>) -> ObservedOutcome {
    match vilok::engine::check(case.source) {
        Ok(_) => ObservedOutcome::Accepted,
        Err(diag) => ObservedOutcome::Rejected(diag),
    }
}

/// Executes only a successfully checked program, with fresh host budgets and
/// supplied in-memory input. A rejected check cannot produce any output.
/// Runtime errors retain the output of preceding steps, so rejection phases
/// are not conflated. The observation never receives the golden expectation.
pub fn observe_run(case: &CorpusCase<'_>, input: &str) -> ObservedOutcome {
    let program = match vilok::engine::check(case.source) {
        Ok(program) => program,
        Err(diagnostic) => return ObservedOutcome::Rejected(diagnostic),
    };
    let mut output = Vec::new();
    let result = program.run(&mut input.as_bytes(), &mut output);
    let output = String::from_utf8(output).expect("ViLok output is UTF-8");
    match result {
        Ok(()) => ObservedOutcome::Output(output),
        Err(diagnostic) => ObservedOutcome::RuntimeRejected { output, diagnostic },
    }
}

/// Compares an independently observed outcome against a separately stored expectation.
/// Legacy checker fragments remain supported for the original prototype; v1
/// uses complete output and complete diagnostics.
pub fn matches_expectation(observed: &ObservedOutcome, expected: &ExpectedOutcome<'_>) -> bool {
    match (observed, expected) {
        (ObservedOutcome::Accepted, ExpectedOutcome::Accepted) => true,
        (ObservedOutcome::Rejected(actual), ExpectedOutcome::RejectedContaining(needle)) => {
            actual.contains(needle)
        }
        (ObservedOutcome::Rejected(actual), ExpectedOutcome::RejectedExactly(expected))
        | (ObservedOutcome::Output(actual), ExpectedOutcome::Output(expected)) => {
            actual == expected
        }
        (
            ObservedOutcome::RuntimeRejected { output, diagnostic },
            ExpectedOutcome::RuntimeRejected {
                output: expected_output,
                diagnostic: expected_diagnostic,
            },
        ) => output == expected_output && diagnostic == expected_diagnostic,
        _ => false,
    }
}
