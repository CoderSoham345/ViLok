#![forbid(unsafe_code)]

use vilok::set_algebra_prototype::{difference, intersection, union};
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
