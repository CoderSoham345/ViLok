#![forbid(unsafe_code)]
//! Proposal-only assertion suite. No interpreter or CLI integration.
use std::collections::{BTreeMap, BTreeSet};
use vilok::decimal::Decimal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Number(Decimal),
    Text(&'a str),
    YesNo(bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    Text,
    YesNo,
}
impl Value<'_> {
    fn kind(self) -> Kind {
        match self {
            Self::Number(_) => Kind::Number,
            Self::Text(_) => Kind::Text,
            Self::YesNo(_) => Kind::YesNo,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Expr<'a> {
    Literal(Value<'a>),
    Name(&'a str),
}
#[derive(Clone, Copy, Debug)]
pub enum Step<'a> {
    Set(&'a str, Expr<'a>),
    ExpectEqual(Expr<'a>, Expr<'a>),
    ExpectCondition(Expr<'a>),
}
#[derive(Clone, Copy, Debug)]
pub struct Test<'a> {
    pub name: &'a str,
    pub steps: &'a [Step<'a>],
}
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    pub normal: &'a [Step<'a>],
    pub tests: &'a [Test<'a>],
}
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub tests: usize,
    pub nodes: usize,
    pub bytes: usize,
    pub work: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooManyTests,
    TooManyNodes,
    TooManyBytes,
    WorkExhausted,
    InvalidTestName,
    DuplicateTestName,
    InvalidBinding,
    UnknownBinding,
    TypeMismatch,
    MissingExpectation,
    ExpectationOutsideTest,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub step: usize,
    pub reason: &'static str,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome<'a> {
    pub name: &'a str,
    pub failure: Option<Failure>,
}

pub struct Checked<'a> {
    program: Program<'a>,
    limits: Limits,
}

fn charge(left: &mut usize, amount: usize, error: Error) -> Result<(), Error> {
    *left = left.checked_sub(amount).ok_or(error)?;
    Ok(())
}
fn binding(name: &str) -> bool {
    !name.is_empty()
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn kind_of(e: Expr<'_>, names: &BTreeMap<&str, Kind>, bytes: &mut usize) -> Result<Kind, Error> {
    match e {
        Expr::Literal(v) => {
            if let Value::Text(text) = v {
                charge(bytes, text.len(), Error::TooManyBytes)?;
            }
            Ok(v.kind())
        }
        Expr::Name(n) => {
            charge(bytes, n.len(), Error::TooManyBytes)?;
            names.get(n).copied().ok_or(Error::UnknownBinding)
        }
    }
}
fn check_steps<'a>(
    steps: &'a [Step<'a>],
    is_test: bool,
    nodes: &mut usize,
    bytes: &mut usize,
) -> Result<(), Error> {
    charge(nodes, steps.len(), Error::TooManyNodes)?;
    let mut names = BTreeMap::new();
    let mut expectation = false;
    for step in steps {
        match *step {
            Step::Set(n, e) => {
                charge(bytes, n.len(), Error::TooManyBytes)?;
                if !binding(n) {
                    return Err(Error::InvalidBinding);
                }
                let kind = kind_of(e, &names, bytes)?;
                if names.get(n).is_some_and(|old| *old != kind) {
                    return Err(Error::TypeMismatch);
                }
                names.insert(n, kind);
            }
            Step::ExpectEqual(a, b) => {
                if !is_test {
                    return Err(Error::ExpectationOutsideTest);
                }
                if kind_of(a, &names, bytes)? != kind_of(b, &names, bytes)? {
                    return Err(Error::TypeMismatch);
                }
                expectation = true;
            }
            Step::ExpectCondition(e) => {
                if !is_test {
                    return Err(Error::ExpectationOutsideTest);
                }
                if kind_of(e, &names, bytes)? != Kind::YesNo {
                    return Err(Error::TypeMismatch);
                }
                expectation = true;
            }
        }
    }
    if is_test && !expectation {
        return Err(Error::MissingExpectation);
    }
    Ok(())
}

/// Static pass over both partitions; never evaluates an expression or runs a step.
pub fn check(program: Program<'_>, limits: Limits) -> Result<Checked<'_>, Error> {
    if program.tests.len() > limits.tests {
        return Err(Error::TooManyTests);
    }
    let mut nodes = limits.nodes;
    let mut bytes = limits.bytes;
    let mut labels = BTreeSet::new();
    check_steps(program.normal, false, &mut nodes, &mut bytes)?;
    for t in program.tests {
        charge(&mut nodes, 1, Error::TooManyNodes)?;
        charge(&mut bytes, t.name.len(), Error::TooManyBytes)?;
        if t.name.trim().is_empty() {
            return Err(Error::InvalidTestName);
        }
        if !labels.insert(t.name) {
            return Err(Error::DuplicateTestName);
        }
        check_steps(t.steps, true, &mut nodes, &mut bytes)?;
    }
    Ok(Checked { program, limits })
}
fn eval<'a>(expr: Expr<'a>, names: &BTreeMap<&'a str, Value<'a>>) -> Value<'a> {
    match expr {
        Expr::Literal(v) => v,
        Expr::Name(n) => names[n],
    }
}
fn execute<'a>(
    steps: &'a [Step<'a>],
    work: &mut usize,
) -> Result<(BTreeMap<&'a str, Value<'a>>, Option<Failure>), Error> {
    let mut names = BTreeMap::new();
    for (index, step) in steps.iter().enumerate() {
        charge(work, 1, Error::WorkExhausted)?;
        let reason = match *step {
            Step::Set(n, e) => {
                names.insert(n, eval(e, &names));
                None
            }
            Step::ExpectEqual(a, b) => {
                (eval(a, &names) != eval(b, &names)).then_some("Expected equal values.")
            }
            Step::ExpectCondition(e) => {
                (eval(e, &names) != Value::YesNo(true)).then_some("Expected condition to be yes.")
            }
        };
        if let Some(reason) = reason {
            return Ok((
                names,
                Some(Failure {
                    step: index + 1,
                    reason,
                }),
            ));
        }
    }
    Ok((names, None))
}
impl<'a> Checked<'a> {
    /// Normal execution never executes or observes any test block.
    pub fn run_normal(&self) -> Result<BTreeMap<&'a str, Value<'a>>, Error> {
        let mut work = self.limits.work;
        execute(self.program.normal, &mut work).map(|(names, _)| names)
    }
    /// Explicit suite execution: every test receives fresh names. Ordinary assertion
    /// failures stop that test; work exhaustion aborts the whole suite without a pass report.
    pub fn run_tests(&self) -> Result<Vec<Outcome<'a>>, Error> {
        let mut work = self.limits.work;
        let mut outcomes = Vec::new();
        for t in self.program.tests {
            charge(&mut work, 1, Error::WorkExhausted)?;
            let (_, failure) = execute(t.steps, &mut work)?;
            outcomes.push(Outcome {
                name: t.name,
                failure,
            });
        }
        Ok(outcomes)
    }
}
