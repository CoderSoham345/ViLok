#![forbid(unsafe_code)]

#[path = "../src/json_pointer_prototype.rs"]
mod json_pointer_prototype;

use json_pointer_prototype::{PointerError, PointerLimits, lookup_json_pointer};
use vilok::json_prototype::{JsonVal, parse_json};

fn sample_doc() -> JsonVal {
    parse_json(
        r#"{
            "foo": ["bar", "baz"],
            "": 0,
            "a/b": 1,
            "c%d": 2,
            "e^f": 3,
            "g|h": 4,
            "i\\j": 5,
            "k\"l": 6,
            " ": 7,
            "m~n": 8,
            "~1": 9,
            "nested": { "items": [ { "id": 42 }, { "id": 99 } ] }
        }"#,
    )
    .unwrap()
}

#[test]
fn root_path_and_rfc6901_escaped_slash_tilde() {
    let doc = sample_doc();
    let limits = PointerLimits::default();

    // Empty pointer returns root.
    assert_eq!(lookup_json_pointer(&doc, "", limits).unwrap(), &doc);

    // Empty key "/".
    assert_eq!(
        lookup_json_pointer(&doc, "/", limits).unwrap(),
        &JsonVal::Decimal("0".to_string())
    );

    // Array 0-based RFC 6901 index maps to 1st / 2nd element.
    assert_eq!(
        lookup_json_pointer(&doc, "/foo/0", limits).unwrap(),
        &JsonVal::Text("bar".to_string())
    );
    assert_eq!(
        lookup_json_pointer(&doc, "/foo/1", limits).unwrap(),
        &JsonVal::Text("baz".to_string())
    );

    // Escaped slash (~1 -> '/') and tilde (~0 -> '~').
    assert_eq!(
        lookup_json_pointer(&doc, "/a~1b", limits).unwrap(),
        &JsonVal::Decimal("1".to_string())
    );
    assert_eq!(
        lookup_json_pointer(&doc, "/m~0n", limits).unwrap(),
        &JsonVal::Decimal("8".to_string())
    );

    // Single-pass unescaping: ~01 becomes "~1", NOT "/".
    assert_eq!(
        lookup_json_pointer(&doc, "/~01", limits).unwrap(),
        &JsonVal::Decimal("9".to_string())
    );

    // Deep nested traversal.
    assert_eq!(
        lookup_json_pointer(&doc, "/nested/items/1/id", limits).unwrap(),
        &JsonVal::Decimal("99".to_string())
    );
}

#[test]
fn rejects_malformed_starts_and_escapes() {
    let doc = sample_doc();
    let limits = PointerLimits::default();

    assert_eq!(
        lookup_json_pointer(&doc, "foo", limits).unwrap_err(),
        PointerError::InvalidPointerStart
    );
    assert_eq!(
        lookup_json_pointer(&doc, "/m~2n", limits).unwrap_err(),
        PointerError::MalformedEscape { segment_index: 0 }
    );
    assert_eq!(
        lookup_json_pointer(&doc, "/m~", limits).unwrap_err(),
        PointerError::MalformedEscape { segment_index: 0 }
    );
}

#[test]
fn rejects_missing_entries_out_of_range_and_kind_mismatches() {
    let doc = sample_doc();
    let limits = PointerLimits::default();

    assert_eq!(
        lookup_json_pointer(&doc, "/missing", limits).unwrap_err(),
        PointerError::MissingKey {
            segment_index: 0,
            key: "missing".to_string(),
        }
    );

    // Out-of-range index reports 1-based ViLok position in diagnostics.
    assert_eq!(
        lookup_json_pointer(&doc, "/foo/2", limits).unwrap_err(),
        PointerError::IndexOutOfRange {
            segment_index: 1,
            one_based_position: 3,
            len: 2,
        }
    );

    // Leading zeros, negative numbers, and RFC 6902 '-' append token are invalid indices.
    for bad in ["/foo/01", "/foo/-1", "/foo/-", "/foo/abc"] {
        assert!(matches!(
            lookup_json_pointer(&doc, bad, limits).unwrap_err(),
            PointerError::InvalidArrayIndex {
                segment_index: 1,
                ..
            }
        ));
    }

    // Traversing into a scalar fails with KindMismatch.
    assert_eq!(
        lookup_json_pointer(&doc, "/foo/0/sub", limits).unwrap_err(),
        PointerError::KindMismatch {
            segment_index: 2,
            expected: "record or list",
            actual: "text",
        }
    );
}

#[test]
fn enforces_pointer_length_depth_and_work_limits() {
    let doc = sample_doc();

    assert_eq!(
        lookup_json_pointer(
            &doc,
            "/nested/items/0/id",
            PointerLimits {
                max_pointer_bytes: 5,
                ..PointerLimits::default()
            }
        )
        .unwrap_err(),
        PointerError::PointerTooLong { len: 18, max: 5 }
    );

    assert_eq!(
        lookup_json_pointer(
            &doc,
            "/nested/items/0/id",
            PointerLimits {
                max_depth: 3,
                ..PointerLimits::default()
            }
        )
        .unwrap_err(),
        PointerError::DepthLimitExceeded { depth: 4, max: 3 }
    );

    assert_eq!(
        lookup_json_pointer(
            &doc,
            "/nested/items/0/id",
            PointerLimits {
                max_work: 4,
                ..PointerLimits::default()
            }
        )
        .unwrap_err(),
        PointerError::WorkLimitExceeded { max: 4 }
    );
}
