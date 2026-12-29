use vilok::decimal::Decimal;
use vilok::moving_window_prototype::{
    MAX_WINDOW_VALUES, MovingAverageRounding, WindowError, cumulative_sums, moving_averages,
    sliding_sums,
};

fn dec(s: &str) -> Decimal {
    Decimal::parse(s).expect("valid decimal fixture")
}

#[test]
fn hand_computed_integer_fixtures() {
    let values = vec![dec("10"), dec("20"), dec("30"), dec("40")];
    assert_eq!(
        sliding_sums(&values, 2).unwrap(),
        vec![dec("30"), dec("50"), dec("70")]
    );
    assert_eq!(
        moving_averages(&values, 2, MovingAverageRounding::HalfUp(2)).unwrap(),
        vec![dec("15"), dec("25"), dec("35")]
    );
    assert_eq!(
        cumulative_sums(&values).unwrap(),
        vec![dec("10"), dec("30"), dec("60"), dec("100")]
    );
}

#[test]
fn hand_computed_decimal_rounding_fixtures() {
    let values = vec![dec("1.25"), dec("2.50"), dec("3.75")];
    assert_eq!(
        sliding_sums(&values, 2).unwrap(),
        vec![dec("3.75"), dec("6.25")]
    );
    assert_eq!(
        moving_averages(&values, 2, MovingAverageRounding::HalfUp(2)).unwrap(),
        vec![dec("1.88"), dec("3.13")]
    );
    assert_eq!(
        moving_averages(&values, 2, MovingAverageRounding::Exact).unwrap(),
        vec![dec("1.875"), dec("3.125")]
    );
}

#[test]
fn distinguishes_empty_invalid_length_and_incomplete_windows() {
    assert_eq!(sliding_sums(&[], 2), Err(WindowError::EmptyInput));
    assert_eq!(cumulative_sums(&[]), Err(WindowError::EmptyInput));

    let values = vec![dec("1"), dec("2")];
    assert_eq!(
        sliding_sums(&values, 0),
        Err(WindowError::InvalidWindowLength(0))
    );
    assert_eq!(
        sliding_sums(&values, 3),
        Err(WindowError::WindowExceedsInput { window: 3, len: 2 })
    );
}

#[test]
fn enforces_bounded_capacity() {
    let oversized = vec![dec("1"); MAX_WINDOW_VALUES + 1];
    assert_eq!(
        cumulative_sums(&oversized),
        Err(WindowError::TooManyValues {
            len: MAX_WINDOW_VALUES + 1,
            max: MAX_WINDOW_VALUES,
        })
    );
}
