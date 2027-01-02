#![forbid(unsafe_code)]

#[path = "../src/installment_schedule_prototype.rs"]
mod installment_schedule_prototype;

use installment_schedule_prototype::{Error, Limits, build_schedule};
use vilok::decimal::Decimal;

fn d(text: &str) -> Decimal {
    Decimal::parse(text).unwrap()
}

fn limits() -> Limits {
    Limits {
        max_periods: 60,
        work: 4096,
    }
}

#[test]
fn zero_rate_schedule_reconciles_final_rounding_adjustment() {
    let schedule = build_schedule(d("100"), d("0"), 3, 2, limits()).unwrap();
    assert_eq!(schedule.scheduled_payment, d("33.33"));
    assert_eq!(schedule.rows.len(), 3);
    assert_eq!(schedule.rows[0].payment, d("33.33"));
    assert_eq!(schedule.rows[1].payment, d("33.33"));
    assert_eq!(schedule.rows[2].payment, d("33.34"));
    assert_eq!(schedule.rows[2].remaining_balance, Decimal::ZERO);
    assert_eq!(schedule.final_adjustment, d("0.01"));
    assert_eq!(schedule.total_interest, Decimal::ZERO);
    assert_eq!(schedule.total_principal, d("100"));
    assert_eq!(schedule.total_paid, d("100"));
}

#[test]
fn positive_rate_schedule_reconciles_every_row_and_totals() {
    let principal = d("1000");
    let schedule = build_schedule(principal, d("0.01"), 6, 2, limits()).unwrap();
    assert_eq!(schedule.rows.len(), 6);

    let mut running = principal;
    let mut sum_interest = Decimal::ZERO;
    let mut sum_principal = Decimal::ZERO;
    let mut sum_paid = Decimal::ZERO;

    for row in &schedule.rows {
        assert_eq!(
            row.payment,
            row.interest.checked_add(row.principal).unwrap()
        );
        running = running.checked_sub(row.principal).unwrap();
        assert_eq!(row.remaining_balance, running);
        sum_interest = sum_interest.checked_add(row.interest).unwrap();
        sum_principal = sum_principal.checked_add(row.principal).unwrap();
        sum_paid = sum_paid.checked_add(row.payment).unwrap();
    }

    assert_eq!(running, Decimal::ZERO);
    assert_eq!(schedule.total_principal, principal);
    assert_eq!(schedule.total_principal, sum_principal);
    assert_eq!(schedule.total_interest, sum_interest);
    assert_eq!(schedule.total_paid, sum_paid);
    assert!(schedule.total_interest > Decimal::ZERO);
}

#[test]
fn rejects_invalid_inputs_and_enforces_limits() {
    assert_eq!(
        build_schedule(d("0"), d("0.01"), 3, 2, limits()),
        Err(Error::InvalidPrincipal)
    );
    assert_eq!(
        build_schedule(d("-10"), d("0.01"), 3, 2, limits()),
        Err(Error::InvalidPrincipal)
    );
    assert_eq!(
        build_schedule(d("100"), d("-0.01"), 3, 2, limits()),
        Err(Error::InvalidRate)
    );
    assert_eq!(
        build_schedule(d("100"), d("0.01"), 0, 2, limits()),
        Err(Error::InvalidPeriods)
    );
    assert_eq!(
        build_schedule(d("100"), d("0.01"), 3, 19, limits()),
        Err(Error::InvalidRoundPlaces)
    );
    assert_eq!(
        build_schedule(
            d("100"),
            d("0.01"),
            5,
            2,
            Limits {
                max_periods: 4,
                work: 100,
            },
        ),
        Err(Error::Limit)
    );
    assert_eq!(
        build_schedule(
            d("100"),
            d("0.01"),
            5,
            2,
            Limits {
                max_periods: 10,
                work: 2,
            },
        ),
        Err(Error::Limit)
    );
}
