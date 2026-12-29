#![forbid(unsafe_code)]
#[path = "../src/assertions_prototype.rs"]
mod assertions_prototype;
use assertions_prototype::*;
fn limits() -> Limits {
    Limits {
        tests: 8,
        nodes: 40,
        bytes: 1000,
        work: 40,
    }
}
fn n(s: &str) -> Expr<'_> {
    Expr::Literal(Value::Number(s.parse().unwrap()))
}
fn yes(x: bool) -> Expr<'static> {
    Expr::Literal(Value::YesNo(x))
}
#[test]
fn passing_failing_and_fresh_state_in_order() {
    let normal = [Step::Set("total", n("9"))];
    let a = [
        Step::Set("total", n("1.00")),
        Step::ExpectEqual(Expr::Name("total"), n("1")),
    ];
    let b = [
        Step::Set("total", n("2")),
        Step::ExpectCondition(yes(false)),
        Step::ExpectCondition(yes(true)),
    ];
    let c = [
        Step::Set("total", Expr::Literal(Value::Text("tea"))),
        Step::ExpectEqual(Expr::Name("total"), Expr::Literal(Value::Text("tea"))),
    ];
    let tests = [
        Test {
            name: "a",
            steps: &a,
        },
        Test {
            name: "b",
            steps: &b,
        },
        Test {
            name: "c",
            steps: &c,
        },
    ];
    let c = check(
        Program {
            normal: &normal,
            tests: &tests,
        },
        limits(),
    )
    .unwrap();
    let before = c.run_normal().unwrap();
    let outcomes = c.run_tests().unwrap();
    assert_eq!(
        outcomes,
        vec![
            Outcome {
                name: "a",
                failure: None
            },
            Outcome {
                name: "b",
                failure: Some(Failure {
                    step: 2,
                    reason: "Expected condition to be yes."
                })
            },
            Outcome {
                name: "c",
                failure: None
            }
        ]
    );
    assert_eq!(c.run_normal().unwrap(), before);
    assert_eq!(before["total"], Value::Number("9".parse().unwrap()));
}
#[test]
fn empty_suite_and_expectation_outside_test() {
    assert!(
        check(
            Program {
                normal: &[],
                tests: &[]
            },
            limits()
        )
        .unwrap()
        .run_tests()
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        check(
            Program {
                normal: &[Step::ExpectCondition(yes(true))],
                tests: &[]
            },
            limits()
        )
        .err(),
        Some(Error::ExpectationOutsideTest)
    );
}
#[test]
fn invalid_suite_is_rejected_before_execution() {
    let cases = [
        (&[Step::Set("x", yes(true))][..], Error::MissingExpectation),
        (
            &[Step::ExpectEqual(n("1"), yes(true))][..],
            Error::TypeMismatch,
        ),
        (
            &[Step::ExpectEqual(Expr::Name("unknown"), n("1"))][..],
            Error::UnknownBinding,
        ),
        (&[Step::ExpectCondition(n("1"))][..], Error::TypeMismatch),
        (
            &[Step::Set("Bad", n("1")), Step::ExpectCondition(yes(true))][..],
            Error::InvalidBinding,
        ),
    ];
    for (steps, error) in cases {
        assert_eq!(
            check(
                Program {
                    normal: &[],
                    tests: &[Test {
                        name: "fixture",
                        steps
                    }]
                },
                limits()
            )
            .err(),
            Some(error)
        );
    }
}
#[test]
fn test_cannot_read_normal_or_other_test_state() {
    let normal = [Step::Set("hidden", n("7"))];
    let first = [Step::Set("other", n("8")), Step::ExpectCondition(yes(true))];
    let second = [Step::ExpectEqual(Expr::Name("other"), n("8"))];
    let cases = [
        Test {
            name: "first",
            steps: &first,
        },
        Test {
            name: "second",
            steps: &second,
        },
    ];
    assert_eq!(
        check(
            Program {
                normal: &normal,
                tests: &cases
            },
            limits()
        )
        .err(),
        Some(Error::UnknownBinding)
    );
    let third = [Step::ExpectEqual(Expr::Name("hidden"), n("7"))];
    assert_eq!(
        check(
            Program {
                normal: &normal,
                tests: &[Test {
                    name: "third",
                    steps: &third
                }]
            },
            limits()
        )
        .err(),
        Some(Error::UnknownBinding)
    );
}
#[test]
fn duplicate_names_and_host_bounds() {
    let steps = [Step::ExpectCondition(yes(true))];
    let tests = [
        Test {
            name: "one",
            steps: &steps,
        },
        Test {
            name: "two",
            steps: &steps,
        },
    ];
    let program = Program {
        normal: &[],
        tests: &tests,
    };
    assert_eq!(
        check(
            program,
            Limits {
                tests: 1,
                ..limits()
            }
        )
        .err(),
        Some(Error::TooManyTests)
    );
    assert_eq!(
        check(
            program,
            Limits {
                nodes: 3,
                ..limits()
            }
        )
        .err(),
        Some(Error::TooManyNodes)
    );
    assert_eq!(
        check(
            program,
            Limits {
                bytes: 5,
                ..limits()
            }
        )
        .err(),
        Some(Error::TooManyBytes)
    );
    assert_eq!(
        check(
            program,
            Limits {
                work: 3,
                ..limits()
            }
        )
        .unwrap()
        .run_tests(),
        Err(Error::WorkExhausted)
    );
    assert_eq!(
        check(
            program,
            Limits {
                work: 4,
                ..limits()
            }
        )
        .unwrap()
        .run_tests()
        .unwrap()
        .len(),
        2
    );
    assert_eq!(
        check(
            Program {
                normal: &[],
                tests: &[tests[0], tests[0]]
            },
            limits()
        )
        .err(),
        Some(Error::DuplicateTestName)
    );
    assert_eq!(
        check(
            Program {
                normal: &[],
                tests: &[Test {
                    name: " ",
                    steps: &steps
                }]
            },
            limits()
        )
        .err(),
        Some(Error::InvalidTestName)
    );
}
#[test]
fn equality_failure_is_explicit_and_case_sensitive() {
    let steps = [Step::ExpectEqual(
        Expr::Literal(Value::Text("A")),
        Expr::Literal(Value::Text("a")),
    )];
    assert_eq!(
        check(
            Program {
                normal: &[],
                tests: &[Test {
                    name: "case",
                    steps: &steps
                }]
            },
            limits()
        )
        .unwrap()
        .run_tests()
        .unwrap()[0]
            .failure,
        Some(Failure {
            step: 1,
            reason: "Expected equal values."
        })
    );
}
