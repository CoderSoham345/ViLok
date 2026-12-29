#![forbid(unsafe_code)]

#[path = "../src/collections_ranges_surface_prototype.rs"]
mod collections_ranges_surface_prototype;

use collections_ranges_surface_prototype::{
    Budget, CollectionErrorKind, RangeDesc, enumerate_one_based, range_len, slice_range,
    sorted_binary_search, stable_partition, traverse_range, zip_exact,
};

#[test]
fn zip_enumerate_partition_and_sorted_search_work_together() {
    let mut b = Budget::new(64, 128, 4096);
    let z = zip_exact(&[1, 2], &["a", "b"], &mut b).unwrap();
    assert_eq!(z, vec![(1, "a"), (2, "b")]);
    assert_eq!(
        enumerate_one_based(&["x", "y"], &mut b).unwrap(),
        vec![(1, "x"), (2, "y")]
    );
    let (evens, odds) = stable_partition(&[3, 2, 5, 4, 1], |x| x % 2 == 0, &mut b).unwrap();
    assert_eq!(evens, vec![2, 4]);
    assert_eq!(odds, vec![3, 5, 1]);
    assert_eq!(
        sorted_binary_search(&[1, 3, 5, 7], &5, &mut b).unwrap(),
        Some(2)
    );
    assert_eq!(
        sorted_binary_search(&[1, 3, 5, 7], &4, &mut b).unwrap(),
        None
    );
    assert_eq!(
        sorted_binary_search(&[3, 1, 2], &1, &mut b)
            .unwrap_err()
            .kind,
        CollectionErrorKind::UnsortedInput
    );
}

#[test]
fn slices_huge_range_in_constant_space_and_rejects_bad_step_or_length() {
    let huge = RangeDesc {
        start: 0,
        end_exclusive: 1_000_000_000_000,
        step: 2,
    };
    assert_eq!(range_len(huge).unwrap(), 500_000_000_000);
    let sub = slice_range(huge, 10, 3).unwrap();
    let mut b = Budget::new(8, 16, 256);
    assert_eq!(traverse_range(sub, &mut b).unwrap(), vec![20, 22, 24]);
    assert_eq!(
        range_len(RangeDesc {
            start: 0,
            end_exclusive: 5,
            step: 0
        })
        .unwrap_err()
        .kind,
        CollectionErrorKind::InvalidStep
    );
    assert_eq!(
        slice_range(
            RangeDesc {
                start: 0,
                end_exclusive: 4,
                step: 1
            },
            5,
            1
        )
        .unwrap_err()
        .kind,
        CollectionErrorKind::InvalidBounds
    );
    assert_eq!(
        zip_exact(&[1], &[1, 2], &mut b).unwrap_err().kind,
        CollectionErrorKind::LengthMismatch
    );
}

#[test]
fn enforces_cumulative_item_step_and_alloc_budgets() {
    let mut bi = Budget::new(3, 32, 1024);
    let _ = enumerate_one_based(&[1, 2], &mut bi).unwrap();
    let ei = enumerate_one_based(&[3, 4], &mut bi).unwrap_err();
    assert_eq!(ei.kind, CollectionErrorKind::ItemLimitExceeded);
    assert!(ei.is_uncatchable());
    let mut bs = Budget::new(32, 2, 1024);
    let es = stable_partition(&[1, 2, 3], |x| *x > 1, &mut bs).unwrap_err();
    assert_eq!(es.kind, CollectionErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
    let mut ba = Budget::new(32, 32, 16);
    let ea = traverse_range(
        RangeDesc {
            start: 0,
            end_exclusive: 2,
            step: 1,
        },
        &mut ba,
    )
    .unwrap_err();
    assert_eq!(ea.kind, CollectionErrorKind::AllocLimitExceeded);
    assert!(ea.is_uncatchable());
}
