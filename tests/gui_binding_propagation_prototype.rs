#![forbid(unsafe_code)]

#[path = "../src/gui_binding_propagation_prototype.rs"]
mod gui_binding_propagation_prototype;

use gui_binding_propagation_prototype::{
    Bindings, DerivedSpec, Error, Id, InputSpec, Limits, MAX_DEPENDENCIES, MAX_PROPERTIES,
    MAX_TEXT_BYTES, MAX_WORK_UNITS, Rule, Validator, Value,
};

// Calculator fixture: two number inputs and an allow switch feed a sum and a
// product; a combined total depends on both (a diamond), the display text
// follows the sum, and the equals button is enabled only when the switch is
// on and the sum is positive.
const LEFT: Id = Id(1);
const RIGHT: Id = Id(2);
const ALLOW: Id = Id(3);
const SUM: Id = Id(4);
const PRODUCT: Id = Id(5);
const COMBINED: Id = Id(6);
const SUM_TEXT: Id = Id(7);
const DISPLAY: Id = Id(8);
const SUM_POSITIVE: Id = Id(9);
const ENABLED: Id = Id(10);

fn input(id: Id, initial: Value) -> InputSpec {
    InputSpec {
        id,
        initial,
        validator: Validator::Any,
    }
}

fn derived(id: Id, dependencies: Vec<Id>, rule: Rule) -> DerivedSpec {
    DerivedSpec {
        id,
        dependencies,
        rule,
        validator: Validator::Any,
    }
}

fn calculator(limits: Limits) -> Bindings {
    Bindings::new(
        vec![
            input(LEFT, Value::Int(2)),
            input(RIGHT, Value::Int(3)),
            input(ALLOW, Value::Bool(true)),
        ],
        vec![
            derived(SUM, vec![LEFT, RIGHT], Rule::SumInts),
            derived(PRODUCT, vec![LEFT, RIGHT], Rule::ProductInts),
            derived(COMBINED, vec![SUM, PRODUCT], Rule::SumInts),
            derived(SUM_TEXT, vec![SUM], Rule::IntToText),
            derived(
                DISPLAY,
                vec![SUM_TEXT],
                Rule::ConcatText {
                    separator: String::new(),
                },
            ),
            derived(SUM_POSITIVE, vec![SUM], Rule::IntIsPositive),
            derived(ENABLED, vec![ALLOW, SUM_POSITIVE], Rule::AndBools),
        ],
        limits,
    )
    .unwrap()
}

#[test]
fn calculator_fixture_derives_display_and_enabled_state() {
    let bindings = calculator(Limits::default());
    assert_eq!(bindings.get(SUM), Some(&Value::Int(5)));
    assert_eq!(bindings.get(PRODUCT), Some(&Value::Int(6)));
    assert_eq!(bindings.get(COMBINED), Some(&Value::Int(11)));
    assert_eq!(bindings.get(DISPLAY), Some(&Value::Text("5".to_string())));
    assert_eq!(bindings.get(ENABLED), Some(&Value::Bool(true)));
    assert_eq!(bindings.get(Id(99)), None);
}

#[test]
fn diamond_dependencies_recompute_once_in_topological_order() {
    let mut bindings = calculator(Limits::default());
    let outcome = bindings.apply(&[(LEFT, Value::Int(4))]).unwrap();
    // SUM and PRODUCT both feed COMBINED; COMBINED is evaluated once, after
    // both of them, and declaration order breaks every other tie.
    assert_eq!(
        outcome.recomputed,
        vec![
            SUM,
            PRODUCT,
            COMBINED,
            SUM_TEXT,
            DISPLAY,
            SUM_POSITIVE,
            ENABLED
        ]
    );
    assert_eq!(bindings.get(SUM), Some(&Value::Int(7)));
    assert_eq!(bindings.get(PRODUCT), Some(&Value::Int(12)));
    assert_eq!(bindings.get(COMBINED), Some(&Value::Int(19)));
    assert_eq!(bindings.get(DISPLAY), Some(&Value::Text("7".to_string())));
    // ENABLED was recomputed but stayed true, so it is not a change.
    assert!(!outcome.changed.contains(&ENABLED));
    assert!(outcome.changed.contains(&LEFT));
    assert!(outcome.changed.contains(&COMBINED));
}

#[test]
fn repeated_edits_and_unrelated_edits() {
    let mut bindings = calculator(Limits::default());
    bindings.apply(&[(LEFT, Value::Int(10))]).unwrap();
    bindings.apply(&[(LEFT, Value::Int(10))]).unwrap();
    assert_eq!(bindings.get(SUM), Some(&Value::Int(13)));

    // Toggling ALLOW affects only ENABLED: 1 edit + (1 + 2 dependencies).
    let outcome = bindings.apply(&[(ALLOW, Value::Bool(false))]).unwrap();
    assert_eq!(outcome.recomputed, vec![ENABLED]);
    assert_eq!(outcome.work_units, 4);
    assert_eq!(bindings.get(ENABLED), Some(&Value::Bool(false)));
    assert_eq!(bindings.get(SUM), Some(&Value::Int(13)));

    // A negative sum disables the button even with the switch back on.
    bindings
        .apply(&[(ALLOW, Value::Bool(true)), (RIGHT, Value::Int(-20))])
        .unwrap();
    assert_eq!(bindings.get(SUM), Some(&Value::Int(-10)));
    assert_eq!(bindings.get(ENABLED), Some(&Value::Bool(false)));
}

#[test]
fn cycles_and_unknown_references_are_refused_at_construction() {
    let cycle = Bindings::new(
        vec![input(LEFT, Value::Int(1))],
        vec![
            derived(SUM, vec![PRODUCT], Rule::NegateInt),
            derived(PRODUCT, vec![SUM], Rule::NegateInt),
        ],
        Limits::default(),
    );
    assert_eq!(cycle.err(), Some(Error::Cycle(SUM)));

    let self_cycle = Bindings::new(
        vec![],
        vec![derived(SUM, vec![SUM], Rule::NegateInt)],
        Limits::default(),
    );
    assert_eq!(self_cycle.err(), Some(Error::Cycle(SUM)));

    let unknown = Bindings::new(
        vec![input(LEFT, Value::Int(1))],
        vec![derived(SUM, vec![Id(42)], Rule::NegateInt)],
        Limits::default(),
    );
    assert_eq!(
        unknown.err(),
        Some(Error::UnknownDependency {
            property: SUM,
            dependency: Id(42)
        })
    );
}

#[test]
fn failed_validation_publishes_nothing() {
    let mut bindings = Bindings::new(
        vec![
            InputSpec {
                id: LEFT,
                initial: Value::Int(2),
                validator: Validator::IntInRange { min: 0, max: 9 },
            },
            input(RIGHT, Value::Int(3)),
        ],
        vec![DerivedSpec {
            id: SUM,
            dependencies: vec![LEFT, RIGHT],
            rule: Rule::SumInts,
            validator: Validator::IntInRange { min: 0, max: 10 },
        }],
        Limits::default(),
    )
    .unwrap();
    let before = bindings.snapshot();

    // Input validation failure: the whole multi-edit is refused.
    assert_eq!(
        bindings.apply(&[(RIGHT, Value::Int(8)), (LEFT, Value::Int(99))]),
        Err(Error::ValidationFailed(LEFT))
    );
    assert_eq!(bindings.snapshot(), before);

    // Derived validation failure: inputs pass, the sum does not, and the
    // edited input is not published either (atomic publish).
    assert_eq!(
        bindings.apply(&[(LEFT, Value::Int(9))]),
        Err(Error::ValidationFailed(SUM))
    );
    assert_eq!(bindings.snapshot(), before);
    assert_eq!(bindings.get(LEFT), Some(&Value::Int(2)));
}

#[test]
fn invalid_edits_are_refused_without_changes() {
    let mut bindings = calculator(Limits::default());
    let before = bindings.snapshot();
    assert_eq!(
        bindings.apply(&[(Id(42), Value::Int(1))]),
        Err(Error::UnknownProperty(Id(42)))
    );
    assert_eq!(
        bindings.apply(&[(SUM, Value::Int(1))]),
        Err(Error::EditDerived(SUM))
    );
    assert_eq!(
        bindings.apply(&[(LEFT, Value::Int(1)), (LEFT, Value::Int(2))]),
        Err(Error::DuplicateEdit(LEFT))
    );
    assert_eq!(bindings.snapshot(), before);
}

#[test]
fn type_mismatch_and_overflow_are_refused_without_changes() {
    let mut bindings = calculator(Limits::default());
    let before = bindings.snapshot();
    assert_eq!(
        bindings.apply(&[(LEFT, Value::Text("two".to_string()))]),
        Err(Error::TypeMismatch {
            property: SUM,
            expected: "int",
            found: "text"
        })
    );
    assert_eq!(bindings.snapshot(), before);

    assert_eq!(
        bindings.apply(&[(LEFT, Value::Int(i64::MAX)), (RIGHT, Value::Int(2))]),
        Err(Error::Overflow(SUM))
    );
    assert_eq!(bindings.snapshot(), before);
}

#[test]
fn reentrant_updates_are_refused_and_the_outer_update_publishes() {
    let mut bindings = calculator(Limits::default());
    let mut nested = None;
    let outcome = bindings
        .apply_with_observer(&[(LEFT, Value::Int(5))], &mut |inner| {
            assert!(inner.is_updating());
            // The observer still sees the previously published state.
            assert_eq!(inner.get(LEFT), Some(&Value::Int(2)));
            nested = Some(inner.apply(&[(RIGHT, Value::Int(100))]));
        })
        .unwrap();
    assert_eq!(nested, Some(Err(Error::ReentrantUpdate)));
    assert!(!bindings.is_updating());
    assert_eq!(bindings.get(LEFT), Some(&Value::Int(5)));
    assert_eq!(bindings.get(RIGHT), Some(&Value::Int(3)));
    assert_eq!(bindings.get(SUM), Some(&Value::Int(8)));
    assert!(outcome.changed.contains(&SUM));
}

#[test]
fn work_budget_boundary_is_exact() {
    // Editing LEFT costs 1 (the edit) + (1 + deps) for each of the seven
    // derived properties: SUM 3, PRODUCT 3, COMBINED 3, SUM_TEXT 2,
    // DISPLAY 2, SUM_POSITIVE 2, ENABLED 3 = 19 units in total.
    // Construction costs 3 inputs + the same 18 derived units = 21.
    let exact = Limits {
        max_work_units: 21,
        ..Limits::default()
    };
    let mut bindings = calculator(exact);
    let outcome = bindings.apply(&[(LEFT, Value::Int(4))]).unwrap();
    assert_eq!(outcome.work_units, 19);

    // One unit under the construction cost refuses construction.
    let under = Limits {
        max_work_units: 20,
        ..Limits::default()
    };
    let refused = Bindings::new(
        vec![
            input(LEFT, Value::Int(2)),
            input(RIGHT, Value::Int(3)),
            input(ALLOW, Value::Bool(true)),
        ],
        vec![
            derived(SUM, vec![LEFT, RIGHT], Rule::SumInts),
            derived(PRODUCT, vec![LEFT, RIGHT], Rule::ProductInts),
            derived(COMBINED, vec![SUM, PRODUCT], Rule::SumInts),
            derived(SUM_TEXT, vec![SUM], Rule::IntToText),
            derived(
                DISPLAY,
                vec![SUM_TEXT],
                Rule::ConcatText {
                    separator: String::new(),
                },
            ),
            derived(SUM_POSITIVE, vec![SUM], Rule::IntIsPositive),
            derived(ENABLED, vec![ALLOW, SUM_POSITIVE], Rule::AndBools),
        ],
        under,
    );
    assert_eq!(
        refused.err(),
        Some(Error::WorkBudgetExceeded {
            needed: 21,
            budget: 20
        })
    );

    // A budget that covers construction of a smaller set but not a wide
    // update refuses the update and publishes nothing.
    let mut small = Bindings::new(
        vec![input(LEFT, Value::Int(1)), input(RIGHT, Value::Int(2))],
        vec![derived(SUM, vec![LEFT, RIGHT], Rule::SumInts)],
        Limits {
            max_work_units: 5,
            ..Limits::default()
        },
    )
    .unwrap();
    // Construction cost 2 + 3 = 5 exactly; editing both inputs costs
    // 2 + 3 = 5, editing one costs 1 + 3 = 4.
    assert_eq!(
        small
            .apply(&[(LEFT, Value::Int(3)), (RIGHT, Value::Int(4))])
            .unwrap()
            .work_units,
        5
    );
    let mut tight = Bindings::new(
        vec![input(LEFT, Value::Int(1))],
        vec![
            derived(SUM, vec![LEFT], Rule::NegateInt),
            derived(PRODUCT, vec![SUM], Rule::NegateInt),
        ],
        Limits {
            max_work_units: 5,
            ..Limits::default()
        },
    )
    .unwrap();
    // Construction: 1 + 2 + 2 = 5. Editing LEFT: 1 + 2 + 2 = 5, exact.
    assert_eq!(tight.apply(&[(LEFT, Value::Int(7))]).unwrap().work_units, 5);
    assert_eq!(tight.get(PRODUCT), Some(&Value::Int(7)));
}

#[test]
fn shape_caps_are_enforced_at_their_boundaries() {
    // Property cap: exactly the limit passes, one more fails.
    let inputs: Vec<InputSpec> = (0..MAX_PROPERTIES)
        .map(|i| input(Id(i as u16), Value::Int(0)))
        .collect();
    assert!(Bindings::new(inputs, vec![], Limits::default()).is_ok());
    let inputs: Vec<InputSpec> = (0..=MAX_PROPERTIES)
        .map(|i| input(Id(i as u16), Value::Int(0)))
        .collect();
    assert_eq!(
        Bindings::new(inputs, vec![], Limits::default()).err(),
        Some(Error::TooManyProperties)
    );

    // Per-property dependency cap.
    let many: Vec<InputSpec> = (0..=MAX_DEPENDENCIES)
        .map(|i| input(Id(i as u16), Value::Int(1)))
        .collect();
    let deps: Vec<Id> = (0..=MAX_DEPENDENCIES).map(|i| Id(i as u16)).collect();
    assert_eq!(
        Bindings::new(
            many,
            vec![derived(Id(100), deps, Rule::SumInts)],
            Limits::default()
        )
        .err(),
        Some(Error::TooManyDependencies(Id(100)))
    );

    // Total dependency cap, tightened by the host.
    let tight = Limits {
        max_total_dependencies: 3,
        ..Limits::default()
    };
    assert_eq!(
        Bindings::new(
            vec![
                input(LEFT, Value::Int(1)),
                input(RIGHT, Value::Int(2)),
                input(ALLOW, Value::Bool(true)),
            ],
            vec![
                derived(SUM, vec![LEFT, RIGHT], Rule::SumInts),
                derived(ENABLED, vec![ALLOW, SUM], Rule::AndBools),
            ],
            tight,
        )
        .err(),
        Some(Error::TooManyTotalDependencies)
    );

    // Duplicate ids, duplicate dependencies and wrong arity.
    assert_eq!(
        Bindings::new(
            vec![input(LEFT, Value::Int(1)), input(LEFT, Value::Int(2))],
            vec![],
            Limits::default()
        )
        .err(),
        Some(Error::DuplicateProperty(LEFT))
    );
    assert_eq!(
        Bindings::new(
            vec![input(LEFT, Value::Int(1))],
            vec![derived(SUM, vec![LEFT, LEFT], Rule::SumInts)],
            Limits::default()
        )
        .err(),
        Some(Error::DuplicateDependency {
            property: SUM,
            dependency: LEFT
        })
    );
    assert_eq!(
        Bindings::new(
            vec![input(LEFT, Value::Int(1)), input(RIGHT, Value::Int(2))],
            vec![derived(SUM, vec![LEFT, RIGHT], Rule::NegateInt)],
            Limits::default()
        )
        .err(),
        Some(Error::InvalidArity(SUM))
    );
    assert_eq!(
        Bindings::new(vec![], vec![], Limits::default()).err(),
        Some(Error::NoProperties)
    );
}

#[test]
fn text_caps_and_validators_are_enforced() {
    let at_cap = "x".repeat(MAX_TEXT_BYTES);
    let over_cap = "x".repeat(MAX_TEXT_BYTES + 1);
    let bindings = Bindings::new(
        vec![input(LEFT, Value::Text(at_cap.clone()))],
        vec![derived(SUM, vec![LEFT], Rule::TextLength)],
        Limits::default(),
    )
    .unwrap();
    assert_eq!(bindings.get(SUM), Some(&Value::Int(MAX_TEXT_BYTES as i64)));

    assert_eq!(
        Bindings::new(
            vec![input(LEFT, Value::Text(over_cap))],
            vec![],
            Limits::default()
        )
        .err(),
        Some(Error::TextTooLarge(LEFT))
    );

    // A derived text result over the cap refuses the update atomically.
    let mut bindings = Bindings::new(
        vec![
            input(LEFT, Value::Text("a".repeat(200))),
            input(RIGHT, Value::Text("b".to_string())),
        ],
        vec![derived(
            DISPLAY,
            vec![LEFT, RIGHT],
            Rule::ConcatText {
                separator: "-".to_string(),
            },
        )],
        Limits::default(),
    )
    .unwrap();
    let before = bindings.snapshot();
    assert_eq!(
        bindings.apply(&[(RIGHT, Value::Text("b".repeat(100)))]),
        Err(Error::TextTooLarge(DISPLAY))
    );
    assert_eq!(bindings.snapshot(), before);

    // Non-empty text validator, including whitespace-only text.
    let mut bindings = Bindings::new(
        vec![InputSpec {
            id: LEFT,
            initial: Value::Text("label".to_string()),
            validator: Validator::TextNonEmpty,
        }],
        vec![],
        Limits::default(),
    )
    .unwrap();
    assert_eq!(
        bindings.apply(&[(LEFT, Value::Text("   ".to_string()))]),
        Err(Error::ValidationFailed(LEFT))
    );
    assert_eq!(bindings.get(LEFT), Some(&Value::Text("label".to_string())));
}

#[test]
fn invalid_limits_are_refused() {
    for limits in [
        Limits {
            max_properties: 0,
            ..Limits::default()
        },
        Limits {
            max_properties: MAX_PROPERTIES + 1,
            ..Limits::default()
        },
        Limits {
            max_work_units: 0,
            ..Limits::default()
        },
        Limits {
            max_work_units: MAX_WORK_UNITS + 1,
            ..Limits::default()
        },
        Limits {
            max_text_bytes: MAX_TEXT_BYTES + 1,
            ..Limits::default()
        },
    ] {
        assert_eq!(
            Bindings::new(vec![input(LEFT, Value::Int(1))], vec![], limits).err(),
            Some(Error::InvalidLimits)
        );
    }
}

#[test]
fn choose_text_and_remaining_rules() {
    let bindings = Bindings::new(
        vec![
            input(ALLOW, Value::Bool(false)),
            input(LEFT, Value::Text("ready".to_string())),
            input(RIGHT, Value::Text("waiting".to_string())),
            input(Id(20), Value::Int(42)),
        ],
        vec![
            derived(DISPLAY, vec![ALLOW, LEFT, RIGHT], Rule::ChooseText),
            derived(SUM, vec![Id(20)], Rule::IntEquals(42)),
            derived(PRODUCT, vec![SUM], Rule::NotBool),
            derived(ENABLED, vec![SUM, PRODUCT], Rule::OrBools),
        ],
        Limits::default(),
    )
    .unwrap();
    assert_eq!(
        bindings.get(DISPLAY),
        Some(&Value::Text("waiting".to_string()))
    );
    assert_eq!(bindings.get(SUM), Some(&Value::Bool(true)));
    assert_eq!(bindings.get(PRODUCT), Some(&Value::Bool(false)));
    assert_eq!(bindings.get(ENABLED), Some(&Value::Bool(true)));
}

#[test]
fn evaluation_order_is_deterministic_regardless_of_declaration_order() {
    // Declaring COMBINED before its dependencies still evaluates SUM and
    // PRODUCT first; ties keep declaration order.
    let mut bindings = Bindings::new(
        vec![input(LEFT, Value::Int(2)), input(RIGHT, Value::Int(3))],
        vec![
            derived(COMBINED, vec![SUM, PRODUCT], Rule::SumInts),
            derived(PRODUCT, vec![LEFT, RIGHT], Rule::ProductInts),
            derived(SUM, vec![LEFT, RIGHT], Rule::SumInts),
        ],
        Limits::default(),
    )
    .unwrap();
    assert_eq!(bindings.get(COMBINED), Some(&Value::Int(11)));
    let outcome = bindings.apply(&[(LEFT, Value::Int(1))]).unwrap();
    assert_eq!(outcome.recomputed, vec![PRODUCT, SUM, COMBINED]);
    assert_eq!(bindings.get(COMBINED), Some(&Value::Int(7)));
}

#[test]
fn text_max_bytes_validator_boundary() {
    let mut bindings = Bindings::new(
        vec![InputSpec {
            id: LEFT,
            initial: Value::Text("abc".to_string()),
            validator: Validator::TextMaxBytes(3),
        }],
        vec![],
        Limits::default(),
    )
    .unwrap();
    assert!(
        bindings
            .apply(&[(LEFT, Value::Text("xyz".to_string()))])
            .is_ok()
    );
    assert_eq!(
        bindings.apply(&[(LEFT, Value::Text("wxyz".to_string()))]),
        Err(Error::ValidationFailed(LEFT))
    );
    assert_eq!(bindings.get(LEFT), Some(&Value::Text("xyz".to_string())));
}
