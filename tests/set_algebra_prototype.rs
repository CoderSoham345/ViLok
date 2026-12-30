#![forbid(unsafe_code)]

#[path = "../src/set_algebra_prototype.rs"]
mod set_algebra_prototype;

use set_algebra_prototype::{difference, intersection, union};
use vilok::set_prototype::{BoundedSet, MAX_TEXT_LEN, SetKind, SetValue};

fn make_number_set(nums: &[&str], max_items: usize) -> BoundedSet {
    let mut s = BoundedSet::with_budgets(SetKind::Number, max_items, MAX_TEXT_LEN);
    for n in nums {
        s.add(SetValue::Number((*n).to_string())).unwrap();
    }
    s
}

#[test]
fn union_intersection_difference_preserve_order_and_immutability() {
    let a = make_number_set(&["1.0", "2", "3"], 10);
    let b = make_number_set(&["2", "4", "1"], 10);

    let u = union(&a, &b).unwrap();
    assert_eq!(
        u.items(),
        &[
            SetValue::Number("1".to_string()),
            SetValue::Number("2".to_string()),
            SetValue::Number("3".to_string()),
            SetValue::Number("4".to_string()),
        ]
    );

    let i = intersection(&a, &b).unwrap();
    assert_eq!(
        i.items(),
        &[
            SetValue::Number("1".to_string()),
            SetValue::Number("2".to_string()),
        ]
    );

    let d = difference(&a, &b).unwrap();
    assert_eq!(d.items(), &[SetValue::Number("3".to_string())]);

    // Inputs remain unchanged.
    assert_eq!(a.len(), 3);
    assert_eq!(b.len(), 3);
}

#[test]
fn set_algebra_rejects_kind_mismatch_and_enforces_limits() {
    let mut nums = BoundedSet::new(SetKind::Number);
    for i in 0..vilok::set_prototype::MAX_SET_ITEMS {
        nums.add(SetValue::Number(i.to_string())).unwrap();
    }
    let more_nums = make_number_set(&["999999"], 2);
    let texts = BoundedSet::new(SetKind::Text);

    assert!(union(&nums, &texts).is_err());
    assert!(intersection(&nums, &texts).is_err());
    assert!(difference(&nums, &texts).is_err());

    // Union exceeding MAX_SET_ITEMS fails cleanly.
    assert!(union(&nums, &more_nums).is_err());
}

#[test]
fn preserves_left_operand_custom_capacity_and_text_length_budgets() {
    let mut lhs_small_cap = BoundedSet::with_budgets(SetKind::Number, 2, MAX_TEXT_LEN);
    lhs_small_cap
        .add(SetValue::Number("1".to_string()))
        .unwrap();
    lhs_small_cap
        .add(SetValue::Number("2".to_string()))
        .unwrap();
    let rhs_more = make_number_set(&["2", "3"], 4);

    // Union must fail when adding "3" would exceed lhs's custom max_items of 2.
    assert!(union(&lhs_small_cap, &rhs_more).is_err());

    let inter = intersection(&lhs_small_cap, &rhs_more).unwrap();
    assert_eq!(inter.max_items(), 2);
    let diff = difference(&lhs_small_cap, &rhs_more).unwrap();
    assert_eq!(diff.max_items(), 2);

    // Preserved custom item budget rejects adding a 3rd distinct item to derived sets.
    let mut extended = inter;
    extended.add(SetValue::Number("9".to_string())).unwrap();
    assert!(extended.add(SetValue::Number("10".to_string())).is_err());

    let mut lhs_short_text = BoundedSet::with_budgets(SetKind::Text, 4, 5);
    lhs_short_text
        .add(SetValue::Text("ok".to_string()))
        .unwrap();
    lhs_short_text
        .add(SetValue::Text("hi".to_string()))
        .unwrap();

    let mut rhs_long_text = BoundedSet::with_budgets(SetKind::Text, 4, MAX_TEXT_LEN);
    rhs_long_text.add(SetValue::Text("hi".to_string())).unwrap();
    rhs_long_text
        .add(SetValue::Text("toolong".to_string()))
        .unwrap();

    // Union rejects rhs items exceeding lhs's custom max_text_len of 5.
    assert!(union(&lhs_short_text, &rhs_long_text).is_err());

    let text_inter = intersection(&lhs_short_text, &rhs_long_text).unwrap();
    let text_diff = difference(&lhs_short_text, &rhs_long_text).unwrap();
    assert_eq!(text_inter.max_text_len(), 5);
    assert_eq!(text_diff.max_text_len(), 5);

    let mut capped_inter = text_inter;
    assert!(
        capped_inter
            .add(SetValue::Text("exceeds".to_string()))
            .is_err()
    );
    let mut capped_diff = text_diff;
    assert!(
        capped_diff
            .add(SetValue::Text("exceeds".to_string()))
            .is_err()
    );
}
