#![forbid(unsafe_code)]

#[path = "../src/sorted_search_prototype.rs"]
mod sorted_search_prototype;

use sorted_search_prototype::{
    ExactDecimal, SearchErrorKind, SearchLimits, SearchMatch, SearchOutcome, SearchTarget,
    TypedSortedList, search_sorted,
};

fn dec(unscaled: i128, scale: u32) -> ExactDecimal {
    ExactDecimal::new(unscaled, scale)
}

fn lim() -> SearchLimits {
    SearchLimits {
        max_items: 128,
        max_steps: 256,
    }
}

#[test]
fn finds_exact_numeric_values_including_equivalent_scales_and_negatives() {
    let nums = TypedSortedList::Numbers(vec![
        dec(-10, 0),
        dec(0, 2),
        dec(15, 1),  // 1.5
        dec(275, 2), // 2.75
        dec(100, 0),
    ]);

    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(150, 2)), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 3,
            last_position: 3,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(0, 0)), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 2,
            last_position: 2,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(-10, 0)), lim()).unwrap(),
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
    let nums = TypedSortedList::Numbers(vec![
        dec(1, 0),
        dec(20, 1), // 2.0
        dec(2, 0),  // 2
        dec(200, 2),
        dec(5, 0),
    ]);
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(2, 0)), lim()).unwrap(),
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
    let nums = TypedSortedList::Numbers(vec![dec(10, 0), dec(20, 0), dec(30, 0)]);
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(5, 0)), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(25, 0)), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 3
        }
    );
    assert_eq!(
        search_sorted(&nums, SearchTarget::Number(dec(40, 0)), lim()).unwrap(),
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
        search_sorted(&empty_nums, SearchTarget::Number(dec(1, 0)), lim()).unwrap(),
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

    let single = TypedSortedList::Numbers(vec![dec(42, 0)]);
    assert!(!single.is_empty());
    assert_eq!(single.len(), 1);
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec(42, 0)), lim()).unwrap(),
        SearchOutcome::Found(SearchMatch {
            first_position: 1,
            last_position: 1,
            count: 1,
        })
    );
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec(41, 0)), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 1
        }
    );
    assert_eq!(
        search_sorted(&single, SearchTarget::Number(dec(43, 0)), lim()).unwrap(),
        SearchOutcome::NotFound {
            insertion_position: 2
        }
    );
}

#[test]
fn rejects_unsorted_lists_with_structured_error_and_offending_position() {
    let unsorted_nums = TypedSortedList::Numbers(vec![dec(1, 0), dec(5, 0), dec(3, 0), dec(7, 0)]);
    let err = search_sorted(&unsorted_nums, SearchTarget::Number(dec(1, 0)), lim()).unwrap_err();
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
fn rejects_type_mismatches_and_enforces_item_step_and_overflow_bounds() {
    let nums = TypedSortedList::Numbers(vec![dec(1, 0), dec(2, 0), dec(3, 0)]);
    let tm = search_sorted(&nums, SearchTarget::Text("1"), lim()).unwrap_err();
    assert_eq!(tm.kind, SearchErrorKind::TypeMismatch);
    assert!(!tm.is_uncatchable());

    let item_err = search_sorted(
        &nums,
        SearchTarget::Number(dec(2, 0)),
        SearchLimits {
            max_items: 2,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(item_err.kind, SearchErrorKind::ItemLimitExceeded);
    assert!(item_err.is_uncatchable());

    let step_err = search_sorted(
        &nums,
        SearchTarget::Number(dec(2, 0)),
        SearchLimits {
            max_items: 10,
            max_steps: 2,
        },
    )
    .unwrap_err();
    assert_eq!(step_err.kind, SearchErrorKind::StepLimitExceeded);
    assert!(step_err.is_uncatchable());

    let overflow_list = TypedSortedList::Numbers(vec![dec(1, 1), dec(i128::MAX, 0)]);
    let ov = search_sorted(&overflow_list, SearchTarget::Number(dec(1, 0)), lim()).unwrap_err();
    assert_eq!(ov.kind, SearchErrorKind::ArithmeticOverflow);
    assert!(ov.is_uncatchable());
}
