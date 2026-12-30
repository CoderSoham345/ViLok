#![forbid(unsafe_code)]

#[path = "../src/pure_task_memo_prototype.rs"]
mod pure_task_memo_prototype;

use pure_task_memo_prototype::{BoundedMemo, Budget, TaskError, TaskSpec, eval_no_cache};

#[test]
fn disabled_by_default_matches_no_cache_reference() {
    let spec = TaskSpec {
        task_id: 7,
        pure: true,
        step_cost: 3,
    };
    let mut memo = BoundedMemo::disabled();
    let mut b_memo = Budget::new(10);
    let mut b_ref = Budget::new(10);

    for arg in [2, 2, 4, 2] {
        assert_eq!(
            memo.eval(spec, arg, &mut b_memo),
            eval_no_cache(spec, arg, &mut b_ref)
        );
        assert_eq!(b_memo.remaining(), b_ref.remaining());
    }
    assert_eq!(memo.hits(), 0);
    assert!(memo.is_empty());
    assert_eq!(memo.len(), 0);
}

#[test]
fn pure_hits_preserve_output_and_budget_semantics() {
    let spec = TaskSpec {
        task_id: 1,
        pure: true,
        step_cost: 4,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b_memo = Budget::new(9);
    let mut b_ref = Budget::new(9);

    assert_eq!(
        memo.eval(spec, 3, &mut b_memo),
        eval_no_cache(spec, 3, &mut b_ref)
    );
    assert_eq!(
        memo.eval(spec, 3, &mut b_memo),
        eval_no_cache(spec, 3, &mut b_ref)
    );
    assert_eq!(memo.misses(), 1);
    assert_eq!(memo.hits(), 1);
    assert_eq!(b_memo.remaining(), b_ref.remaining());

    assert_eq!(
        memo.eval(spec, 3, &mut b_memo),
        Err(TaskError::BudgetExhausted)
    );
    assert_eq!(
        eval_no_cache(spec, 3, &mut b_ref),
        Err(TaskError::BudgetExhausted)
    );
}

#[test]
fn impure_task_and_error_ordering_match_reference() {
    let impure = TaskSpec {
        task_id: 2,
        pure: false,
        step_cost: 5,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b_memo = Budget::new(2);
    let mut b_ref = Budget::new(2);

    assert_eq!(
        memo.eval(impure, -1, &mut b_memo),
        Err(TaskError::NegativeInput)
    );
    assert_eq!(
        eval_no_cache(impure, -1, &mut b_ref),
        Err(TaskError::NegativeInput)
    );
    assert_eq!(b_memo.remaining(), b_ref.remaining());
    assert_eq!(memo.hits(), 0);
    assert_eq!(memo.misses(), 0);
}

#[test]
fn bounded_eviction_keeps_entry_limit() {
    let spec = TaskSpec {
        task_id: 3,
        pure: true,
        step_cost: 1,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b = Budget::new(20);

    for arg in [1, 2, 3] {
        memo.eval(spec, arg, &mut b).unwrap();
    }
    assert_eq!(memo.len(), 2);
    assert_eq!(memo.misses(), 3);
    assert_eq!(memo.hits(), 0);
}
