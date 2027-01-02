#![forbid(unsafe_code)]

#[path = "../src/rational_linear_system_prototype.rs"]
mod rational_linear_system_prototype;

use rational_linear_system_prototype::{
    LinearSystemError, LinearSystemLimits, SystemSolution,
    rational_fraction_prototype::{Error as FractionError, Fraction, Limits as FractionLimits},
    solve_rational_system,
};

fn f(n: i64, d: i64) -> Fraction {
    Fraction::new(n, d, LinearSystemLimits::default().fraction).unwrap()
}

#[test]
fn exact_two_variable_crossing_and_three_variable_balance() {
    // 2x + 3y = 8
    // 4x -  y = 2  =>  x = 1, y = 2
    let a2 = vec![vec![f(2, 1), f(3, 1)], vec![f(4, 1), f(-1, 1)]];
    let b2 = vec![f(8, 1), f(2, 1)];
    let res2 = solve_rational_system(&a2, &b2, LinearSystemLimits::default()).unwrap();
    match res2.classification {
        SystemSolution::Unique { rank, solution, .. } => {
            assert_eq!(rank, 2);
            assert_eq!(solution, vec![f(1, 1), f(2, 1)]);
        }
        other => panic!("expected Unique, got {other:?}"),
    }

    // 3-variable balance:
    //  x +  y +  z = 10
    // 2x -  y      =  1
    //      3y - 2z =  1  => x = 2, y = 3, z = 5? Wait: 2(2)-3=1, 3(3)-2(5)=-1. Let's use 3y - 2z = -1 -> x=2,y=3,z=5.
    let a3 = vec![
        vec![f(1, 1), f(1, 1), f(1, 1)],
        vec![f(2, 1), f(-1, 1), f(0, 1)],
        vec![f(0, 1), f(3, 1), f(-2, 1)],
    ];
    let b3 = vec![f(10, 1), f(1, 1), f(-1, 1)];
    let res3 = solve_rational_system(&a3, &b3, LinearSystemLimits::default()).unwrap();
    match res3.classification {
        SystemSolution::Unique { rank, solution, .. } => {
            assert_eq!(rank, 3);
            assert_eq!(solution, vec![f(2, 1), f(3, 1), f(5, 1)]);
        }
        other => panic!("expected Unique, got {other:?}"),
    }
}

#[test]
fn singular_underdetermined_inconsistent_and_rectangular_systems() {
    // Underdetermined rectangular (2x3):
    // x + 2y + 3z = 6
    // 2x + 4y + 5z = 11  => z = 1, x = 3 - 2y -> particular (y=0): (3, 0, 1)
    let a_rect = vec![
        vec![f(1, 1), f(2, 1), f(3, 1)],
        vec![f(2, 1), f(4, 1), f(5, 1)],
    ];
    let b_rect = vec![f(6, 1), f(11, 1)];
    let under = solve_rational_system(&a_rect, &b_rect, LinearSystemLimits::default()).unwrap();
    match under.classification {
        SystemSolution::Underdetermined {
            rank,
            pivot_columns,
            free_columns,
            particular_solution,
            ..
        } => {
            assert_eq!(rank, 2);
            assert_eq!(pivot_columns, vec![0, 2]);
            assert_eq!(free_columns, vec![1]);
            assert_eq!(particular_solution, vec![f(3, 1), f(0, 1), f(1, 1)]);
        }
        other => panic!("expected Underdetermined, got {other:?}"),
    }

    // Inconsistent singular system:
    // x + y = 1
    // 2x + 2y = 5
    let a_inc = vec![vec![f(1, 1), f(1, 1)], vec![f(2, 1), f(2, 1)]];
    let b_inc = vec![f(1, 1), f(5, 1)];
    let inc = solve_rational_system(&a_inc, &b_inc, LinearSystemLimits::default()).unwrap();
    assert!(matches!(
        inc.classification,
        SystemSolution::Inconsistent { rank: 1, .. }
    ));
}

#[test]
fn zero_dimensions_coefficient_growth_and_budget_limits() {
    assert_eq!(
        solve_rational_system(&[], &[], LinearSystemLimits::default()).unwrap_err(),
        LinearSystemError::ZeroDimensions
    );

    // Coefficient growth beyond magnitude limit.
    let small_mag = LinearSystemLimits {
        fraction: FractionLimits {
            magnitude: 20,
            places: 4,
        },
        ..LinearSystemLimits::default()
    };
    let a_grow = vec![vec![f(3, 1), f(7, 1)], vec![f(5, 1), f(11, 1)]];
    let b_grow = vec![f(13, 1), f(19, 1)];
    let err_grow = solve_rational_system(&a_grow, &b_grow, small_mag).unwrap_err();
    assert_eq!(
        err_grow,
        LinearSystemError::CoefficientGrowth(FractionError::Limit)
    );

    // Work budget exhaustion.
    let low_work = LinearSystemLimits {
        max_work: 3,
        ..LinearSystemLimits::default()
    };
    let err_work = solve_rational_system(&a_grow, &b_grow, low_work).unwrap_err();
    assert!(matches!(err_work, LinearSystemError::LimitExceeded(_)));
}
