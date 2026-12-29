#![forbid(unsafe_code)]

#[path = "../src/sorted_search_prototype.rs"]
mod sorted_search_prototype;

use sorted_search_prototype::{
    Decimal, DecimalError, MAX_SCALE, SearchErrorKind, SearchLimits, SearchMatch, SearchOutcome,
    SearchTarget, TypedSortedList, search_sorted, search_sorted_with_work,
};

fn dec(text: &str) -> Decimal {
    Decimal::parse(text).expect("valid ViLok decimal literal")
}

fn lim() -> SearchLimits {
    SearchLimits {
        max_items: 128,
        max_steps: 512,
    }
}

#[test]
fn finds_exact_numeric_values_including_equivalent_scales_and_negatives() {
    let nums = TypedSortedList::Numbers(vec![
        dec("-10"),
        dec("0.00"),
        dec("1.5"),
        dec("2.75"),
        dec("100"),
    ]);

    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("1.50")), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 3,
            last_position: 3,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("-0.0")), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 2,
            last_position: 2,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("-10")), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 1,
            count: 1,
        })
    );
}

#[test]
fn finds_sorted_text_values_with_exact_case_sensitive_order() {
    let words = TypedSortedList::Texts(vec![
        "".to_string(),
        "Apple".to_string(),
        "apple".to_string(),
        "banana".to_string(),
        "éclair".to_string(),
    ]);

    assert_eq!(
        search_sorted(&words, SearchTarget::Text("Apple"), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 2,
            last_position: 2,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&words, SearchTarget::Text("éclair"), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 5,
            last_position: 5,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&words, SearchTarget::Text(""), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 1,
            count: 1,
        })
    );
}

#[test]
fn handles_duplicate_elements_deterministically() {
    let nums =
        TypedSortedList::Numbers(vec![dec("1"), dec("2.0"), dec("2"), dec("2.00"), dec("5")]);
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("2")), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 2,
            last_position: 4,
            count: 3,
        })
    );

    let texts = TypedSortedList::Texts(vec![
        "a".to_string(),
        "a".to_string(),
        "b".to_string(),
        "c".to_string(),
        "c".to_string(),
    ]);
    assert_eq!(
        search_sorted(&texts, SearchTarget::Text("a"), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 2,
            count: 2,
        })
    );
    assert_eq!(
        search_sorted(&texts, SearchTarget::Text("c"), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 4,
            last_position: 5,
            count: 2,
        })
    );
}

#[test]
fn reports_absent_values_with_one_based_insertion_positions() {
    let nums = TypedSortedList::Numbers(vec![dec("10"), dec("20"), dec("30")]);
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("5")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("25")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 3
        }
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec("40")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 4
        }
    );
}

#[test]
fn handles_empty_and_single_element_boundary_inputs() {
    let empty_nums = TypedSortedList::Numbers(vec![]);
    assert!(empty_nums.is_empty());
    assert_eq!(empty_nums.len(), 0);
    assert_eq!(
        search_sorted(&empty_nums, SearchTarget::Number(dec("1")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );

    let empty_texts = TypedSortedList::Texts(vec![]);
    assert!(empty_texts.is_empty());
    assert_eq!(
        search_sorted(&empty_texts, SearchTarget::Text("x"), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );

    let single = TypedSortedList::Numbers(vec![dec("42")]);
    assert!(!single.is_empty());
    assert_eq!(single.len(), 1);
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec("42")), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 1,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec("41")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec("43")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 2
        }
    );
}

#[test]
fn rejects_unsorted_lists_with_structured_error_and_offending_position() {
    let unsorted_nums = TypedSortedList::Numbers(vec![dec("1"), dec("5"), dec("3"), dec("7")]);
    let err = search_sorted(&unsorted_nums, SearchTarget::Number(dec("1")), lim()).unwrap_err();
    assert_eq!(err.kind, SearchErrorKind::UnsortedInput);
    assert_eq!(err.offending_index, Some(3));
    assert!(!err.is_uncatchable());

    let unsorted_texts = TypedSortedList::Texts(vec!["beta".to_string(), "alpha".to_string()]);
    let err = search_sorted(&unsorted_texts, SearchTarget::Text("alpha"), lim()).unwrap_err();
    assert_eq!(err.kind, SearchErrorKind::UnsortedInput);
    assert_eq!(err.offending_index, Some(2));
    assert!(!err.is_uncatchable());
}

#[test]
fn rejects_type_mismatches_and_enforces_item_and_small_step_budgets() {
    let nums = TypedSortedList::Numbers(vec![dec("1"), dec("2"), dec("3")]);
    let tm = search_sorted(&nums, SearchTarget::Text("1"), lim()).unwrap_err();
    assert_eq!(tm.kind, SearchErrorKind::TypeMismatch);
    assert!(!tm.is_uncatchable());

    let item_err = search_sorted(
        &nums,
        SearchTarget::Number(dec("2")),
        SearchLimits {
            max_items: 2,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(item_err.kind, SearchErrorKind::ItemLimitExceeded);
    assert!(item_err.is_uncatchable());

    // Zero budget fails before the very first comparison on a 1-element list.
    let single = TypedSortedList::Numbers(vec![dec("7")]);
    let zero_err = search_sorted(
        &single,
        SearchTarget::Number(dec("7")),
        SearchLimits {
            max_items: 10,
            max_steps: 0,
        },
    )
    .unwrap_err();
    assert_eq!(zero_err.kind, SearchErrorKind::StepLimitExceeded);
    assert!(zero_err.is_uncatchable());

    // A single-element list takes 1 work for lower-bound + 1 work for final equality check (total 2).
    // Budget 1 must fail *before* the final equality check executes.
    let final_check_err = search_sorted(
        &single,
        SearchTarget::Number(dec("7")),
        SearchLimits {
            max_items: 10,
            max_steps: 1,
        },
    )
    .unwrap_err();
    assert_eq!(final_check_err.kind, SearchErrorKind::StepLimitExceeded);
    assert!(final_check_err.is_uncatchable());

    let (_, single_work) = search_sorted_with_work(
        &single,
        SearchTarget::Number(dec("7")),
        SearchLimits {
            max_items: 10,
            max_steps: 2,
        },
    )
    .unwrap();
    assert_eq!(single_work, 2);
}

#[test]
fn accounts_for_decimal_alignment_and_text_comparison_length_work() {
    // Same-scale decimals cost 1 per comparison: [1, 2] searching for 1 costs:
    // sortedness (1) + lower-bound (2: mid=1, mid=0) + final check (1) + upper-bound (1) = 5.
    let same_scale = TypedSortedList::Numbers(vec![dec("1"), dec("2")]);
    let (_, same_scale_work) = search_sorted_with_work(
        &same_scale,
        SearchTarget::Number(dec("1")),
        SearchLimits {
            max_items: 10,
            max_steps: 5,
        },
    )
    .unwrap();
    assert_eq!(same_scale_work, 5);

    // High scale difference (0 vs 18) charges 1 + 18 = 19 work per alignment comparison,
    // so a small budget of 10 fails even on a 1-element list.
    let aligned = TypedSortedList::Numbers(vec![dec("0.000000000000000001")]);
    let align_err = search_sorted(
        &aligned,
        SearchTarget::Number(dec("0")),
        SearchLimits {
            max_items: 10,
            max_steps: 10,
        },
    )
    .unwrap_err();
    assert_eq!(align_err.kind, SearchErrorKind::StepLimitExceeded);
    let (_, align_work) = search_sorted_with_work(
        &aligned,
        SearchTarget::Number(dec("0")),
        SearchLimits {
            max_items: 10,
            max_steps: 40,
        },
    )
    .unwrap();
    assert_eq!(align_work, 38); // 2 comparisons * (1 + 18)

    // Long text comparison charges 1 + min(len_a, len_b) per comparison, so small budgets fail.
    let long_a = "a".repeat(32);
    let long_b = "b".repeat(32);
    let long_texts = TypedSortedList::Texts(vec![long_a.clone(), long_b]);
    let text_err = search_sorted(
        &long_texts,
        SearchTarget::Text(&long_a),
        SearchLimits {
            max_items: 10,
            max_steps: 40,
        },
    )
    .unwrap_err();
    assert_eq!(text_err.kind, SearchErrorKind::StepLimitExceeded);
    let (_, long_work) = search_sorted_with_work(
        &long_texts,
        SearchTarget::Text(&long_a),
        SearchLimits {
            max_items: 10,
            max_steps: 200,
        },
    )
    .unwrap();
    assert_eq!(long_work, 5 * (1 + 32));
}

#[test]
fn enforces_vilok_decimal_scale_and_magnitude_bounds() {
    assert_eq!(MAX_SCALE, 18);
    assert_eq!(
        Decimal::parse("0.0000000000000000001"),
        Err(DecimalError::TooManyFractionDigits)
    );
    assert_eq!(
        Decimal::parse("9223372036854775808"),
        Err(DecimalError::LiteralTooLarge)
    );
    assert_eq!(
        Decimal::parse("-9223372036854775809"),
        Err(DecimalError::LiteralTooSmall)
    );

    let min_val = dec("-9223372036854775808");
    let tiny_neg = dec("-0.000000000000000001");
    let tiny_pos = dec("0.000000000000000001");
    let max_val = dec("9223372036854775807.999999999999999999");

    let boundary_list = TypedSortedList::Numbers(vec![min_val, tiny_neg, tiny_pos, max_val]);
    assert_eq!(
        search_sorted(&boundary_list, SearchTarget::Number(min_val), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 1,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&boundary_list, SearchTarget::Number(max_val), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 4,
            last_position: 4,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&boundary_list, SearchTarget::Number(dec("0")), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 3
        }
    );
}
