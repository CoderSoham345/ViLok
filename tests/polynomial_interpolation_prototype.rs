#![forbid(unsafe_code)]
#[path = "../src/polynomial_interpolation_prototype.rs"]
mod polynomial_interpolation_prototype;

use polynomial_interpolation_prototype::{
    Error, Fraction, FractionError, FractionLimits, Limits, MAX_POINTS, interpolate,
};

fn default_limits() -> Limits {
    Limits {
        max_points: MAX_POINTS,
        max_work: 20_000,
        fraction: FractionLimits {
            magnitude: u64::MAX,
            places: 18,
        },
    }
}

fn wide_fraction_limits() -> FractionLimits {
    FractionLimits {
        magnitude: u64::MAX,
        places: 18,
    }
}

fn frac(n: i64, d: i64) -> Fraction {
    Fraction::new(n, d, wide_fraction_limits()).unwrap()
}

fn int(n: i64) -> Fraction {
    frac(n, 1)
}

#[test]
fn recovers_fractional_quadratic_and_predicts_fourth_value() {
    // p(x) = 1/4 - (1/3)x + (1/2)x^2
    // p(0) = 1/4
    // p(1) = 1/2 - 1/3 + 1/4 = 5/12
    // p(2) = 2 - 2/3 + 1/4 = 19/12
    // p(3) = 9/2 - 1 + 1/4 = 15/4
    // p(-1/2) = 1/8 + 1/6 + 1/4 = 13/24
    let points = [
        (int(0), frac(1, 4)),
        (int(1), frac(5, 12)),
        (int(2), frac(19, 12)),
    ];
    let poly = interpolate(&points, default_limits()).unwrap();
    assert_eq!(poly.degree(), 2);
    assert_eq!(poly.coefficients(), &[frac(1, 4), frac(-1, 3), frac(1, 2)]);
    assert_eq!(poly.evaluate(int(3), default_limits()), Ok(frac(15, 4)));
    assert_eq!(
        poly.evaluate(frac(-1, 2), default_limits()),
        Ok(frac(13, 24))
    );
}

#[test]
fn all_permutations_produce_same_polynomial() {
    let base = [
        (int(0), frac(1, 4)),
        (int(1), frac(5, 12)),
        (int(2), frac(19, 12)),
    ];
    let expected = interpolate(&base, default_limits()).unwrap();
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let permuted = [base[order[0]], base[order[1]], base[order[2]]];
        let poly = interpolate(&permuted, default_limits()).unwrap();
        assert_eq!(poly, expected);
    }
}

#[test]
fn single_constant_zero_and_empty_inputs() {
    let single = interpolate(&[(int(5), frac(-3, 7))], default_limits()).unwrap();
    assert_eq!(single.degree(), 0);
    assert_eq!(single.coefficients(), &[frac(-3, 7)]);
    assert_eq!(single.evaluate(int(99), default_limits()), Ok(frac(-3, 7)));

    let constant = interpolate(
        &[(int(-2), int(7)), (int(0), int(7)), (int(4), int(7))],
        default_limits(),
    )
    .unwrap();
    assert_eq!(constant.degree(), 0);
    assert_eq!(constant.coefficients(), &[int(7)]);

    let zero = interpolate(
        &[(int(-1), int(0)), (int(2), int(0)), (int(5), int(0))],
        default_limits(),
    )
    .unwrap();
    assert_eq!(zero.degree(), 0);
    assert_eq!(zero.coefficients(), &[int(0)]);

    assert_eq!(interpolate(&[], default_limits()), Err(Error::EmptyPoints));
}

#[test]
fn extra_points_on_line_or_quadratic_keep_low_degree() {
    // Line y = 2x - 3 with 5 points.
    let line_points = [
        (int(-2), int(-7)),
        (int(-1), int(-5)),
        (int(0), int(-3)),
        (int(1), int(-1)),
        (int(3), int(3)),
    ];
    let line = interpolate(&line_points, default_limits()).unwrap();
    assert_eq!(line.degree(), 1);
    assert_eq!(line.coefficients(), &[int(-3), int(2)]);

    // Quadratic y = 1 + 0x + x^2 with 5 points.
    let quad_points = [
        (int(-2), int(5)),
        (int(-1), int(2)),
        (int(0), int(1)),
        (int(2), int(5)),
        (int(3), int(10)),
    ];
    let quad = interpolate(&quad_points, default_limits()).unwrap();
    assert_eq!(quad.degree(), 2);
    assert_eq!(quad.coefficients(), &[int(1), int(0), int(1)]);
}

#[test]
fn fractional_and_negative_x_values() {
    // p(x) = 3/2 - 2x + 4x^2
    // p(-3/2) = 3/2 + 3 + 9 = 27/2
    // p(-1/2) = 3/2 + 1 + 1 = 7/2
    // p(1/4)  = 3/2 - 1/2 + 1/4 = 5/4
    let points = [
        (frac(1, 4), frac(5, 4)),
        (frac(-3, 2), frac(27, 2)),
        (frac(-1, 2), frac(7, 2)),
    ];
    let poly = interpolate(&points, default_limits()).unwrap();
    assert_eq!(poly.coefficients(), &[frac(3, 2), int(-2), int(4)]);
    assert_eq!(poly.evaluate(frac(-1, 4), default_limits()), Ok(frac(9, 4)));
}

#[test]
fn duplicate_x_is_rejected_and_reports_smallest() {
    // Same x, same y.
    assert_eq!(
        interpolate(&[(int(2), int(5)), (int(2), int(5))], default_limits()),
        Err(Error::DuplicateX { x: int(2) })
    );

    // Same x, different y.
    assert_eq!(
        interpolate(&[(int(2), int(5)), (int(2), int(9))], default_limits()),
        Err(Error::DuplicateX { x: int(2) })
    );

    // Equivalent fractions: 1/2 and 2/4.
    assert_eq!(
        interpolate(
            &[(frac(1, 2), int(1)), (frac(2, 4), int(3))],
            default_limits()
        ),
        Err(Error::DuplicateX { x: frac(1, 2) })
    );

    // Unsorted with two duplicate pairs: must report the smallest duplicate (-1/2, not 3).
    let unsorted = [
        (int(3), int(1)),
        (frac(2, 4), int(2)),
        (int(3), int(4)),
        (frac(-1, 2), int(5)),
        (frac(-2, 4), int(6)),
    ];
    assert_eq!(
        interpolate(&unsorted, default_limits()),
        Err(Error::DuplicateX { x: frac(-1, 2) })
    );
}

#[test]
fn exact_work_budget_boundaries() {
    // Literal expected totals: n=1 -> 0, n=2 -> 9, n=3 -> 27, n=4 -> 54.
    let p1 = [(int(1), int(7))];
    let mut lim = default_limits();
    lim.max_work = 0;
    assert!(interpolate(&p1, lim).is_ok());

    let p2 = [(int(0), int(1)), (int(1), int(3))];
    lim.max_work = 9;
    assert!(interpolate(&p2, lim).is_ok());
    lim.max_work = 8;
    assert_eq!(
        interpolate(&p2, lim),
        Err(Error::WorkLimit {
            needed: 9,
            allowed: 8
        })
    );

    let p3 = [(int(0), int(1)), (int(1), int(2)), (int(2), int(5))];
    lim.max_work = 27;
    let quad = interpolate(&p3, lim).unwrap();
    lim.max_work = 26;
    assert_eq!(
        interpolate(&p3, lim),
        Err(Error::WorkLimit {
            needed: 27,
            allowed: 26
        })
    );

    let p4 = [
        (int(0), int(1)),
        (int(1), int(2)),
        (int(2), int(9)),
        (int(3), int(28)),
    ];
    lim.max_work = 54;
    let cubic = interpolate(&p4, lim).unwrap();
    lim.max_work = 53;
    assert_eq!(
        interpolate(&p4, lim),
        Err(Error::WorkLimit {
            needed: 54,
            allowed: 53
        })
    );

    // evaluate work = 2 * degree: degree 0 -> 0, degree 2 -> 4, degree 3 -> 6.
    let constant = interpolate(&p1, default_limits()).unwrap();
    lim.max_work = 0;
    assert_eq!(constant.evaluate(int(5), lim), Ok(int(7)));

    lim.max_work = 4;
    assert_eq!(quad.evaluate(int(3), lim), Ok(int(10)));
    lim.max_work = 3;
    assert_eq!(
        quad.evaluate(int(3), lim),
        Err(Error::WorkLimit {
            needed: 4,
            allowed: 3
        })
    );

    lim.max_work = 6;
    assert_eq!(cubic.evaluate(int(4), lim), Ok(int(65)));
    lim.max_work = 5;
    assert_eq!(
        cubic.evaluate(int(4), lim),
        Err(Error::WorkLimit {
            needed: 6,
            allowed: 5
        })
    );
}

#[test]
fn point_limit_and_hard_cap() {
    let three = [(int(0), int(0)), (int(1), int(1)), (int(2), int(4))];
    let mut lim = default_limits();
    lim.max_points = 3;
    assert!(interpolate(&three, lim).is_ok());

    lim.max_points = 2;
    assert_eq!(
        interpolate(&three, lim),
        Err(Error::TooManyPoints { count: 3, limit: 2 })
    );

    // Hard cap of 64 cannot be raised by caller.
    let sixty_four: Vec<(Fraction, Fraction)> = (0..64).map(|i| (int(i), int(i))).collect();
    let sixty_five: Vec<(Fraction, Fraction)> = (0..65).map(|i| (int(i), int(i))).collect();
    lim.max_points = 100;
    lim.max_work = 20_000;
    assert!(interpolate(&sixty_four, lim).is_ok());
    assert_eq!(
        interpolate(&sixty_five, lim),
        Err(Error::TooManyPoints {
            count: 65,
            limit: 64
        })
    );
}

#[test]
fn magnitude_limits_and_near_i64_max_overflow() {
    // Single point at exact magnitude limit passes; one above fails (even with 0 arithmetic).
    let mut lim = default_limits();
    lim.fraction.magnitude = 5;
    assert!(interpolate(&[(int(5), frac(-5, 1))], lim).is_ok());
    assert_eq!(
        interpolate(&[(int(6), int(0))], lim),
        Err(Error::Arithmetic(FractionError::Limit))
    );
    assert_eq!(
        interpolate(&[(int(0), frac(1, 6))], lim),
        Err(Error::Arithmetic(FractionError::Limit))
    );

    // evaluate enforces magnitude limit on both x and stored coefficients, even at degree 0.
    let const_six = interpolate(&[(int(0), int(6))], default_limits()).unwrap();
    assert_eq!(
        const_six.evaluate(int(0), lim),
        Err(Error::Arithmetic(FractionError::Limit))
    );
    let const_five = interpolate(&[(int(0), int(5))], default_limits()).unwrap();
    assert_eq!(
        const_five.evaluate(int(6), lim),
        Err(Error::Arithmetic(FractionError::Limit))
    );
    assert_eq!(const_five.evaluate(int(5), lim), Ok(int(5)));

    // Small limit rejects intermediate growth even when inputs fit.
    // y = 5x - 5 from (1, 0) and (2, 5): x_0=1, d_0=0, d_1=5, expansion computes 0 - 1*5 = -5 (fits),
    // and verification at x=2 computes 5*2 = 10 (exceeds limit 5).
    let intermediate = [(int(1), int(0)), (int(2), int(5))];
    assert_eq!(
        interpolate(&intermediate, lim),
        Err(Error::Arithmetic(FractionError::Limit))
    );

    // Near i64::MAX: arithmetic error, never panic, independent of input order.
    let big_a = (int(0), int(i64::MAX));
    let big_b = (int(1), int(-i64::MAX));
    let err_ab = interpolate(&[big_a, big_b], default_limits());
    let err_ba = interpolate(&[big_b, big_a], default_limits());
    assert_eq!(err_ab, Err(Error::Arithmetic(FractionError::Range)));
    assert_eq!(err_ab, err_ba);
}

#[test]
fn deterministic_round_trip_degrees_zero_through_five() {
    let polynomials: &[&[i64]] = &[
        &[4],
        &[-3, 2],
        &[1, -2, 3],
        &[2, 0, -1, 1],
        &[-1, 3, -2, 1, 2],
        &[5, -1, 2, 0, -3, 1],
    ];

    for (degree, raw_coeffs) in polynomials.iter().enumerate() {
        let expected_coeffs: Vec<Fraction> = raw_coeffs.iter().map(|&c| int(c)).collect();
        let mut points = Vec::with_capacity(degree + 1);
        for k in 0..=degree {
            let x = int(k as i64 - (degree as i64 / 2));
            let mut y = int(0);
            for &coeff in expected_coeffs.iter().rev() {
                y = y.mul(x, wide_fraction_limits()).unwrap();
                y = y.add(coeff, wide_fraction_limits()).unwrap();
            }
            points.push((x, y));
        }
        // Reverse order to confirm sorting restores the exact same coefficients.
        points.reverse();
        let recovered = interpolate(&points, default_limits()).unwrap();
        assert_eq!(recovered.degree(), degree);
        assert_eq!(recovered.coefficients(), expected_coeffs.as_slice());
    }
}

#[test]
fn plain_english_error_messages() {
    assert_eq!(
        interpolate(&[], default_limits()).unwrap_err().to_string(),
        "at least one sample point is required"
    );

    let mut lim = default_limits();
    lim.max_points = 1;
    assert_eq!(
        interpolate(&[(int(0), int(0)), (int(1), int(1))], lim)
            .unwrap_err()
            .to_string(),
        "got 2 sample points, exceeding the limit of 1"
    );

    assert_eq!(
        interpolate(
            &[(frac(1, 2), int(0)), (frac(2, 4), int(1))],
            default_limits()
        )
        .unwrap_err()
        .to_string(),
        "duplicate x coordinate 1/2"
    );
    assert_eq!(
        interpolate(&[(int(3), int(0)), (int(3), int(1))], default_limits())
            .unwrap_err()
            .to_string(),
        "duplicate x coordinate 3"
    );

    let mut work_lim = default_limits();
    work_lim.max_work = 8;
    assert_eq!(
        interpolate(&[(int(0), int(0)), (int(1), int(1))], work_lim)
            .unwrap_err()
            .to_string(),
        "operation needs 9 arithmetic steps, exceeding the work limit of 8"
    );

    let mut mag_lim = default_limits();
    mag_lim.fraction.magnitude = 5;
    assert_eq!(
        interpolate(&[(int(6), int(0))], mag_lim)
            .unwrap_err()
            .to_string(),
        "exact arithmetic failed because a fraction exceeded the configured magnitude limit"
    );

    assert_eq!(
        interpolate(
            &[(int(0), int(i64::MAX)), (int(1), int(-i64::MAX))],
            default_limits()
        )
        .unwrap_err()
        .to_string(),
        "exact arithmetic failed because a numerator or denominator did not fit in a signed 64-bit integer"
    );
}
