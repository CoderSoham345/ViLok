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
fn pure_hits_preserve_output_and_step_budget_semantics() {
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
fn arithmetic_overflow_matches_reference_and_is_never_cached() {
    let spec = TaskSpec {
        task_id: 1,
        pure: true,
        step_cost: 2,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b_memo = Budget::new(10);
    let mut b_ref = Budget::new(10);

    for _ in 0..2 {
        assert_eq!(
            memo.eval(spec, i64::MAX, &mut b_memo),
            Err(TaskError::ArithmeticOverflow)
        );
        assert_eq!(
            eval_no_cache(spec, i64::MAX, &mut b_ref),
            Err(TaskError::ArithmeticOverflow)
        );
        assert_eq!(b_memo.remaining(), b_ref.remaining());
        assert!(memo.is_empty());
        assert_eq!(memo.hits(), 0);
        assert_eq!(memo.misses(), 0);
    }
}

#[test]
fn impure_task_errors_and_successes_bypass_cache() {
    let impure = TaskSpec {
        task_id: 2,
        pure: false,
        step_cost: 2,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b_memo = Budget::new(10);
    let mut b_ref = Budget::new(10);

    assert_eq!(
        memo.eval(impure, -1, &mut b_memo),
        Err(TaskError::NegativeInput)
    );
    assert_eq!(
        eval_no_cache(impure, -1, &mut b_ref),
        Err(TaskError::NegativeInput)
    );
    assert_eq!(b_memo.remaining(), b_ref.remaining());

    // Successful repeated impure calls must still bypass the cache.
    for _ in 0..2 {
        assert_eq!(
            memo.eval(impure, 3, &mut b_memo),
            eval_no_cache(impure, 3, &mut b_ref)
        );
        assert_eq!(b_memo.remaining(), b_ref.remaining());
    }
    assert!(memo.is_empty());
    assert_eq!(memo.hits(), 0);
    assert_eq!(memo.misses(), 0);
}

#[test]
fn fifo_eviction_order_evicts_oldest_entry() {
    let spec = TaskSpec {
        task_id: 3,
        pure: true,
        step_cost: 1,
    };
    let mut memo = BoundedMemo::new(true, 2);
    let mut b = Budget::new(20);

    // Fill cache with keys 1 and 2, then insert 3 (evicts 1).
    memo.eval(spec, 1, &mut b).unwrap();
    memo.eval(spec, 2, &mut b).unwrap();
    memo.eval(spec, 3, &mut b).unwrap();
    assert_eq!(memo.len(), 2);
    assert_eq!(memo.misses(), 3);
    assert_eq!(memo.hits(), 0);

    // Key 2 must still be cached (hit).
    memo.eval(spec, 2, &mut b).unwrap();
    assert_eq!(memo.hits(), 1);
    assert_eq!(memo.misses(), 3);

    // Key 1 was evicted, so calling it again must miss (and evict 2).
    memo.eval(spec, 1, &mut b).unwrap();
    assert_eq!(memo.hits(), 1);
    assert_eq!(memo.misses(), 4);
    assert_eq!(memo.len(), 2);
}
