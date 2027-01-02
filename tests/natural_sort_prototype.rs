#![forbid(unsafe_code)]

#[path = "../src/natural_sort_prototype.rs"]
mod natural_sort_prototype;

use natural_sort_prototype::{Error, Limits, natural_sort};

fn limits() -> Limits {
    Limits {
        max_items: 64,
        max_bytes: 4096,
        work: 100_000,
    }
}

#[test]
fn sorts_numeric_runs_and_breaks_leading_zero_ties() {
    let input = ["item10", "item2", "item02", "item1", "item00", "item0"];
    let got = natural_sort(&input, limits()).unwrap();
    assert_eq!(
        got,
        vec!["item0", "item00", "item1", "item2", "item02", "item10"]
    );
}

#[test]
fn handles_long_digit_runs_without_integer_overflow() {
    let big_a = "999999999999999999999999999999999999999";
    let big_b = "1000000000000000000000000000000000000000";
    let big_c = "00999999999999999999999999999999999999999";
    let got = natural_sort(&[big_b, big_c, big_a], limits()).unwrap();
    assert_eq!(got, vec![big_a, big_c, big_b]);
}

#[test]
fn compares_unicode_scalars_stably_with_empty_and_duplicates() {
    let input = ["", "café2", "cafe10", "café10", "a", "a", ""];
    // ASCII 'e' (U+0065) precedes 'é' (U+00E9) in Unicode scalar order.
    let got = natural_sort(&input, limits()).unwrap();
    assert_eq!(got, vec!["", "", "a", "a", "cafe10", "café2", "café10"]);
}

#[test]
fn enforces_item_byte_and_work_limits() {
    let items = ["item2", "item1"];
    assert_eq!(
        natural_sort(
            &items,
            Limits {
                max_items: 1,
                ..limits()
            }
        ),
        Err(Error::Limit)
    );
    assert_eq!(
        natural_sort(
            &items,
            Limits {
                max_bytes: 5,
                ..limits()
            }
        ),
        Err(Error::Limit)
    );
    assert_eq!(
        natural_sort(
            &items,
            Limits {
                work: 3,
                ..limits()
            }
        ),
        Err(Error::Limit)
    );
}
