#![forbid(unsafe_code)]

#[path = "../src/nested_value_patch_prototype.rs"]
mod nested_value_patch_prototype;

use nested_value_patch_prototype::{PatchErrorKind, PatchLimits, PatchOp, apply_patch};
use vilok::json_prototype::{JsonVal, parse_json};

fn form_config() -> JsonVal {
    parse_json(
        r#"{
            "title": "Signup",
            "version": 1,
            "enabled": true,
            "a/b": "slash",
            "m~n": "tilde",
            "~1": "literal",
            "fields": [
                { "name": "email", "required": true },
                { "name": "age", "required": false }
            ],
            "meta": {
                "owner": "ops"
            }
        }"#,
    )
    .unwrap()
}

#[test]
fn applies_form_config_edits_with_escaped_paths_and_overlapping_ops() {
    let original = form_config();
    let snapshot = original.clone();

    let new_field = parse_json(r#"{ "name": "username", "required": true }"#).unwrap();
    let ops = vec![
        // Escaped keys aligned with #432 (~1 -> /, ~0 -> ~, ~01 -> ~1).
        PatchOp::Replace {
            pointer: "/a~1b".into(),
            value: JsonVal::Text("updated-slash".into()),
        },
        PatchOp::Replace {
            pointer: "/m~0n".into(),
            value: JsonVal::Text("updated-tilde".into()),
        },
        PatchOp::Replace {
            pointer: "/~01".into(),
            value: JsonVal::Text("updated-literal".into()),
        },
        // Overlapping list operations: insert at 0 shifts "email" from 0 to 1.
        PatchOp::Insert {
            pointer: "/fields/0".into(),
            value: new_field,
        },
        PatchOp::Replace {
            pointer: "/fields/1/required".into(),
            value: JsonVal::Flag(false),
        },
        // Append via '-' and then remove the old last item ("age" at index 2).
        PatchOp::Insert {
            pointer: "/fields/-".into(),
            value: parse_json(r#"{ "name": "country", "required": false }"#).unwrap(),
        },
        PatchOp::Remove {
            pointer: "/fields/2".into(),
        },
        // Overlapping record replacement followed by nested insert.
        PatchOp::Replace {
            pointer: "/meta".into(),
            value: parse_json(r#"{ "owner": "core" }"#).unwrap(),
        },
        PatchOp::Insert {
            pointer: "/meta/reviewed".into(),
            value: JsonVal::Flag(true),
        },
    ];

    let patched = apply_patch(&original, &ops, PatchLimits::default()).unwrap();
    assert_eq!(original, snapshot, "original value must remain unchanged");

    let expected = parse_json(
        r#"{
            "title": "Signup",
            "version": 1,
            "enabled": true,
            "a/b": "updated-slash",
            "m~n": "updated-tilde",
            "~1": "updated-literal",
            "fields": [
                { "name": "username", "required": true },
                { "name": "email", "required": false },
                { "name": "country", "required": false }
            ],
            "meta": {
                "owner": "core",
                "reviewed": true
            }
        }"#,
    )
    .unwrap();
    assert_eq!(patched, expected);
}

#[test]
fn preserves_noop_equality_for_empty_and_canceling_patches() {
    let original = form_config();

    let empty = apply_patch(&original, &[], PatchLimits::default()).unwrap();
    assert_eq!(empty, original);

    let same_value = apply_patch(
        &original,
        &[PatchOp::Replace {
            pointer: "/title".into(),
            value: JsonVal::Text("Signup".into()),
        }],
        PatchLimits::default(),
    )
    .unwrap();
    assert_eq!(same_value, original);

    let insert_then_remove = apply_patch(
        &original,
        &[
            PatchOp::Insert {
                pointer: "/fields/0".into(),
                value: JsonVal::Text("temp".into()),
            },
            PatchOp::Remove {
                pointer: "/fields/0".into(),
            },
        ],
        PatchLimits::default(),
    )
    .unwrap();
    assert_eq!(insert_then_remove, original);
}

#[test]
fn enforces_array_index_boundaries_and_rfc6901_rules() {
    let original = form_config();
    let limits = PatchLimits::default();

    // Insert at len (2) succeeds; insert at len + 1 (3) fails with 1-based position 4.
    let at_end = apply_patch(
        &original,
        &[PatchOp::Insert {
            pointer: "/fields/2".into(),
            value: JsonVal::Flag(true),
        }],
        limits,
    );
    assert!(at_end.is_ok());

    let past_end = apply_patch(
        &original,
        &[PatchOp::Insert {
            pointer: "/fields/3".into(),
            value: JsonVal::Flag(true),
        }],
        limits,
    )
    .unwrap_err();
    assert_eq!(past_end.op_index, 0);
    assert_eq!(
        past_end.kind,
        PatchErrorKind::IndexOutOfRange {
            segment_index: 1,
            one_based_position: 4,
            len: 2,
        }
    );

    // Replace and Remove at len (2) fail with 1-based position 3.
    for op in [
        PatchOp::Replace {
            pointer: "/fields/2".into(),
            value: JsonVal::Flag(false),
        },
        PatchOp::Remove {
            pointer: "/fields/2".into(),
        },
    ] {
        let err = apply_patch(&original, &[op], limits).unwrap_err();
        assert_eq!(
            err.kind,
            PatchErrorKind::IndexOutOfRange {
                segment_index: 1,
                one_based_position: 3,
                len: 2,
            }
        );
    }

    // '-' is rejected for Replace, Remove, and intermediate traversal, matching #432.
    for bad in [
        PatchOp::Replace {
            pointer: "/fields/-".into(),
            value: JsonVal::Flag(false),
        },
        PatchOp::Remove {
            pointer: "/fields/-".into(),
        },
        PatchOp::Insert {
            pointer: "/fields/-/extra".into(),
            value: JsonVal::Flag(false),
        },
    ] {
        let err = apply_patch(&original, &[bad], limits).unwrap_err();
        assert!(matches!(
            err.kind,
            PatchErrorKind::InvalidArrayIndex {
                segment_index: 1,
                ..
            }
        ));
    }

    // Leading zeros, negative numbers, and non-digits are rejected.
    for bad_idx in ["/fields/01", "/fields/-1", "/fields/abc"] {
        let err = apply_patch(
            &original,
            &[PatchOp::Remove {
                pointer: bad_idx.into(),
            }],
            limits,
        )
        .unwrap_err();
        assert!(matches!(
            err.kind,
            PatchErrorKind::InvalidArrayIndex {
                segment_index: 1,
                ..
            }
        ));
    }
}

#[test]
fn rejects_malformed_paths_and_invalid_root_operations() {
    let original = form_config();
    let limits = PatchLimits::default();

    let bad_start = apply_patch(
        &original,
        &[PatchOp::Remove {
            pointer: "title".into(),
        }],
        limits,
    )
    .unwrap_err();
    assert_eq!(bad_start.kind, PatchErrorKind::InvalidPointerStart);

    for bad_escape in ["/m~2n", "/m~"] {
        let err = apply_patch(
            &original,
            &[PatchOp::Remove {
                pointer: bad_escape.into(),
            }],
            limits,
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            PatchErrorKind::MalformedEscape { segment_index: 0 }
        );
    }

    let root_insert = apply_patch(
        &original,
        &[PatchOp::Insert {
            pointer: "".into(),
            value: JsonVal::Flag(false),
        }],
        limits,
    )
    .unwrap_err();
    assert_eq!(
        root_insert.kind,
        PatchErrorKind::InvalidRootOperation { op: "insert" }
    );

    let root_remove =
        apply_patch(&original, &[PatchOp::Remove { pointer: "".into() }], limits).unwrap_err();
    assert_eq!(
        root_remove.kind,
        PatchErrorKind::InvalidRootOperation { op: "remove" }
    );

    // Root replace succeeds.
    let replaced_root = apply_patch(
        &original,
        &[PatchOp::Replace {
            pointer: "".into(),
            value: JsonVal::Text("replaced".into()),
        }],
        limits,
    )
    .unwrap();
    assert_eq!(replaced_root, JsonVal::Text("replaced".into()));
}

#[test]
fn failed_final_operation_rolls_back_atomically_and_preserves_original() {
    let original = form_config();
    let snapshot = original.clone();

    let ops = vec![
        PatchOp::Replace {
            pointer: "/title".into(),
            value: JsonVal::Text("Changed".into()),
        },
        PatchOp::Insert {
            pointer: "/meta/stage".into(),
            value: JsonVal::Text("draft".into()),
        },
        PatchOp::Remove {
            pointer: "/fields/1".into(),
        },
        // Final op fails: key "title" already exists for Insert.
        PatchOp::Insert {
            pointer: "/title".into(),
            value: JsonVal::Text("Conflict".into()),
        },
    ];

    let err = apply_patch(&original, &ops, PatchLimits::default()).unwrap_err();
    assert_eq!(err.op_index, 3);
    assert_eq!(
        err.kind,
        PatchErrorKind::KeyAlreadyExists {
            segment_index: 0,
            key: "title".into(),
        }
    );
    assert!(!err.is_resource_limit());
    assert_eq!(original, snapshot);

    // Also verify KindMismatch and MissingKey on final operation.
    let kind_err = apply_patch(
        &original,
        &[
            PatchOp::Replace {
                pointer: "/version".into(),
                value: JsonVal::Decimal("2".into()),
            },
            PatchOp::Replace {
                pointer: "/version/sub".into(),
                value: JsonVal::Flag(true),
            },
        ],
        PatchLimits::default(),
    )
    .unwrap_err();
    assert_eq!(kind_err.op_index, 1);
    assert_eq!(
        kind_err.kind,
        PatchErrorKind::KindMismatch {
            segment_index: 1,
            expected: "record or list",
            actual: "number",
        }
    );
    assert_eq!(original, snapshot);
}

#[test]
fn enforces_exact_resource_budget_boundaries() {
    let doc = parse_json(r#"{"a": {"b": "hi"}}"#).unwrap();
    let ops = [PatchOp::Replace {
        pointer: "/a/b".into(),
        value: JsonVal::Text("yo".into()),
    }];

    // Exact node copies for `doc` (3 nodes: root, "a", "hi") + value (1) +
    // traversal along "/a/b" (1 for "a", 1 for parent "a" leaf container) = 6.
    let exact_node_limits = PatchLimits {
        max_node_copies: 6,
        ..PatchLimits::default()
    };
    assert!(apply_patch(&doc, &ops, exact_node_limits).is_ok());

    let tight_node_limits = PatchLimits {
        max_node_copies: 5,
        ..PatchLimits::default()
    };
    let node_err = apply_patch(&doc, &ops, tight_node_limits).unwrap_err();
    assert!(node_err.is_resource_limit());
    assert_eq!(
        node_err.kind,
        PatchErrorKind::NodeCopyLimitExceeded { copies: 6, max: 5 }
    );

    // Exact text bytes for `doc` ("a"=1 + "b"=1 + "hi"=2 = 4) + value ("yo"=2) = 6.
    let exact_text_limits = PatchLimits {
        max_text_bytes: 6,
        ..PatchLimits::default()
    };
    assert!(apply_patch(&doc, &ops, exact_text_limits).is_ok());

    let tight_text_limits = PatchLimits {
        max_text_bytes: 5,
        ..PatchLimits::default()
    };
    let text_err = apply_patch(&doc, &ops, tight_text_limits).unwrap_err();
    assert!(text_err.is_resource_limit());
    assert_eq!(
        text_err.kind,
        PatchErrorKind::TextByteLimitExceeded { bytes: 6, max: 5 }
    );

    // Depth limit enforced for both pointer segments and inserted subtrees.
    let exact_depth = PatchLimits {
        max_depth: 2,
        ..PatchLimits::default()
    };
    assert!(apply_patch(&doc, &ops, exact_depth).is_ok());

    let shallow_depth = PatchLimits {
        max_depth: 1,
        ..PatchLimits::default()
    };
    let depth_err = apply_patch(&doc, &ops, shallow_depth).unwrap_err();
    assert!(depth_err.is_resource_limit());
    assert_eq!(
        depth_err.kind,
        PatchErrorKind::DepthLimitExceeded { depth: 2, max: 1 }
    );

    let deep_insert_err = apply_patch(
        &doc,
        &[PatchOp::Insert {
            pointer: "/a/c".into(),
            value: parse_json(r#"{"nested": 1}"#).unwrap(),
        }],
        exact_depth,
    )
    .unwrap_err();
    assert_eq!(
        deep_insert_err.kind,
        PatchErrorKind::DepthLimitExceeded { depth: 3, max: 2 }
    );

    // Pointer byte limit.
    let ptr_err = apply_patch(
        &doc,
        &ops,
        PatchLimits {
            max_pointer_bytes: 3,
            ..PatchLimits::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        ptr_err.kind,
        PatchErrorKind::PointerTooLong { len: 4, max: 3 }
    );

    // Operation count limit.
    let ops_err = apply_patch(
        &doc,
        &ops,
        PatchLimits {
            max_ops: 0,
            ..PatchLimits::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        ops_err.kind,
        PatchErrorKind::TooManyOperations { count: 1, max: 0 }
    );

    // Exact work limit boundary:
    // 1 (entry) + 3 (root subtree) + 1 (op) + 2 (segments) + 2 (unescape chars)
    // + 1 (value subtree) + 1 (descend "a") + 1 (leaf parent) = 12.
    let exact_work = PatchLimits {
        max_work: 12,
        ..PatchLimits::default()
    };
    assert!(apply_patch(&doc, &ops, exact_work).is_ok());

    let tight_work = PatchLimits {
        max_work: 11,
        ..PatchLimits::default()
    };
    let work_err = apply_patch(&doc, &ops, tight_work).unwrap_err();
    assert!(work_err.is_resource_limit());
    assert_eq!(work_err.kind, PatchErrorKind::WorkLimitExceeded { max: 11 });
}
