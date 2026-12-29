#![forbid(unsafe_code)]

#[path = "../src/collections_ranges_surface_prototype.rs"]
mod collections_ranges_surface_prototype;

use collections_ranges_surface_prototype::{
    BoundKind, BoundedRange, PairLimits, RangeLimits, SharedBudget, SurfaceErrorKind, TypedList,
    ValueKind, charge_operation, enumerate_list, range_descriptor_len, zip_lists,
};

#[test]
fn reuses_range_and_list_pair_prototypes_with_cumulative_budget() {
    let mut b = SharedBudget::new(6, 6);
    let r = BoundedRange::new(
        0,
        10,
        2,
        BoundKind::Exclusive,
        RangeLimits {
            max_range_len: 16,
            max_steps: 16,
        },
    )
    .unwrap();
    assert_eq!(range_descriptor_len(&r, &mut b).unwrap(), 5);
    let left = TypedList::new(ValueKind::Text, vec!["a".to_string(), "b".to_string()]);
    let right = TypedList::new(ValueKind::Text, vec!["1".to_string(), "2".to_string()]);
    let pairs = zip_lists(
        &left,
        &right,
        PairLimits {
            max_items: b.remaining_items(),
            max_steps: b.remaining_steps(),
        },
    )
    .unwrap();
    assert_eq!(pairs.pairs().len(), 2);
    b.charge(pairs.pairs().len(), pairs.pairs().len()).unwrap();
    let en = enumerate_list(
        &left,
        PairLimits {
            max_items: b.remaining_items(),
            max_steps: b.remaining_steps(),
        },
    )
    .unwrap();
    assert_eq!(en.pairs().len(), 2);
    b.charge(en.pairs().len(), en.pairs().len()).unwrap();
    let e = b.charge(3, 1).unwrap_err();
    assert_eq!(e.kind, SurfaceErrorKind::ItemLimitExceeded);
    assert!(e.is_uncatchable());
    assert_eq!(b.used_items, 4);
    assert_eq!(b.used_steps, 5);
}

#[test]
fn charge_operation_accounts_items_and_steps() {
    let mut b = SharedBudget::new(4, 3);
    charge_operation(2, 1, &mut b).unwrap();
    assert_eq!(b.remaining_items(), 2);
    assert_eq!(b.remaining_steps(), 2);
    assert!(charge_operation(3, 1, &mut b).unwrap_err().is_uncatchable());
    assert_eq!(b.remaining_items(), 2);
    assert_eq!(b.remaining_steps(), 2);
}
