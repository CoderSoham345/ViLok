#![forbid(unsafe_code)]
use vilok::engine::{
    self,
    symbols::{
        AnalysisError, Index, Limits, Reference, RenameEdit, RenameError, Resolution, Role,
        SymbolId, SymbolKind,
    },
};

fn analyze(source: &str) -> Index<'_> {
    Index::analyze(source, Limits::default()).unwrap()
}

fn refs(index: &Index<'_>, id: SymbolId) -> Vec<(usize, usize, Role)> {
    index
        .references()
        .iter()
        .filter(|r| r.resolution == Resolution::Unique(id))
        .map(|r| (r.span.line, r.span.start_col, r.role))
        .collect()
}

fn apply_preview(source: &str, edits: &[RenameEdit]) -> String {
    let mut preview = source.to_owned();
    for edit in edits.iter().rev() {
        preview.replace_range(edit.span.byte_start..edit.span.byte_end, &edit.replacement);
    }
    preview
}

fn run(source: &str) -> String {
    let mut output = Vec::new();
    engine::check(source)
        .unwrap()
        .run(&mut &b""[..], &mut output)
        .unwrap();
    String::from_utf8(output).unwrap()
}

const SCOPES: &str = "\u{feff}set total to 10\r\nset items to list of 1, 2\r\nfor each item in items\r\n    set total to total + item\r\n    show \"😀\" with item\r\nend for\r\nshow total\r\nset quoted to price using total\r\ntask price using total as number\r\n    show total\r\n    give back total * 2\r\nend task\r\n";

#[test]
fn exact_checked_spans_scope_identity_and_deterministic_order() {
    let index = analyze(SCOPES);
    let again = analyze(SCOPES);
    assert_eq!(index.symbols(), again.symbols());
    assert_eq!(index.references(), again.references());
    assert_eq!(
        index
            .symbols()
            .iter()
            .map(|s| (s.id.0, s.name, s.kind))
            .collect::<Vec<_>>(),
        [
            (1, "total", SymbolKind::Variable),
            (2, "items", SymbolKind::Variable),
            (3, "item", SymbolKind::LoopBinding),
            (4, "quoted", SymbolKind::Variable),
            (5, "price", SymbolKind::Task),
            (6, "total", SymbolKind::TaskParam),
        ]
    );
    assert_eq!(
        refs(&index, SymbolId(1)),
        [
            (1, 6, Role::Declaration),
            (4, 9, Role::Write),
            (4, 18, Role::Read),
            (7, 6, Role::Read),
            (8, 27, Role::Read),
        ]
    );
    assert_eq!(
        refs(&index, SymbolId(3)),
        [
            (3, 10, Role::Declaration),
            (4, 26, Role::Read),
            (5, 19, Role::Read),
        ]
    );
    assert_eq!(
        refs(&index, SymbolId(6)),
        [
            (9, 18, Role::Declaration),
            (10, 10, Role::Read),
            (11, 15, Role::Read),
        ]
    );
    assert_eq!(
        index.reference_at(5, 19).unwrap().resolution,
        Resolution::Unique(SymbolId(3))
    );
    assert_eq!(index.reference_at(8, 15).unwrap().role, Role::Call);
    assert!(index.reference_at(5, 11).is_none());
    assert!(
        index
            .references()
            .windows(2)
            .all(|pair| pair[0].span.byte_end <= pair[1].span.byte_start)
    );
    for reference in index.references() {
        assert!(matches!(
            reference,
            Reference {
                resolution: Resolution::Unique(_),
                ..
            }
        ));
        let Resolution::Unique(id) = reference.resolution else {
            unreachable!()
        };
        let name = index.symbols()[id.0 - 1].name;
        assert_eq!(
            &SCOPES[reference.span.byte_start..reference.span.byte_end],
            name
        );
    }
}

#[test]
fn rename_is_read_only_conflict_checked_and_preserves_program_output() {
    let index = analyze(SCOPES);
    let plan = index.rename_symbol(SymbolId(1), "sum_value").unwrap();
    assert_eq!(plan.len(), 5);
    let preview = apply_preview(SCOPES, &plan);
    assert!(preview.contains("task price using total as number"));
    assert_eq!(run(&preview), run(SCOPES));
    assert!(SCOPES.contains("set total to 10"));
    assert!(
        index
            .rename_symbol(SymbolId(1), "total")
            .unwrap()
            .is_empty()
    );
    let param = index.rename_at(9, 18, "cost").unwrap();
    assert_eq!(param.len(), 3);
    assert_eq!(run(&apply_preview(SCOPES, &param)), run(SCOPES));
    let task = index.rename_at(8, 15, "calculate").unwrap();
    assert_eq!(task.len(), 2);
    assert_eq!(run(&apply_preview(SCOPES, &task)), run(SCOPES));
    for bad in [
        "",
        "Price",
        "bad__name",
        "_hidden",
        "name9",
        "show",
        "task",
        "😀",
    ] {
        assert_eq!(
            index.rename_symbol(SymbolId(1), bad),
            Err(RenameError::InvalidIdentifier),
            "{bad}"
        );
    }
    for (target, name) in [
        (SymbolId(1), "item"),
        (SymbolId(3), "items"),
        (SymbolId(5), "total"),
    ] {
        assert!(matches!(
            index.rename_symbol(target, name),
            Err(RenameError::Capture | RenameError::RejectedByChecker(_))
        ));
    }
    assert_eq!(
        index.rename_at(5, 11, "valid"),
        Err(RenameError::UnknownSymbol)
    );
    assert_eq!(
        index.rename_symbol(SymbolId(999), "valid"),
        Err(RenameError::UnknownSymbol)
    );
}

#[test]
fn checked_branch_joins_are_ambiguous_and_never_independently_renamed() {
    let src = "set ready to yes\nif ready is yes\n    set selected to 5\notherwise\n    set selected to 7\nend if\nshow selected";
    let index = analyze(src);
    let ids: Vec<_> = index
        .symbols()
        .iter()
        .filter(|s| s.name == "selected")
        .map(|s| s.id)
        .collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(
        index.reference_at(7, 6).unwrap().resolution,
        Resolution::Ambiguous(ids.clone())
    );
    assert_eq!(index.rename_at(7, 6, "choice"), Err(RenameError::Ambiguous));
    for id in ids {
        assert_eq!(
            index.rename_symbol(id, "choice"),
            Err(RenameError::Ambiguous)
        );
    }
    // Opposite kinds do NOT join; the subsequent binding is fresh despite the
    // same spelling, exactly as the production checker reports.
    let diff = "set ready to yes\nif ready is yes\nset value to 1\notherwise\nset value to \"x\"\nend if\nset value to 2\nshow value";
    let index = analyze(diff);
    let ids: Vec<_> = index
        .symbols()
        .iter()
        .filter(|s| s.name == "value")
        .map(|s| s.id)
        .collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(
        index.reference_at(8, 6).unwrap().resolution,
        Resolution::Unique(ids[2])
    );
    let recover = "try\nset paid to 3\notherwise\nset paid to 0\nend try\nshow paid";
    assert!(matches!(
        analyze(recover).reference_at(6, 6).unwrap().resolution,
        Resolution::Ambiguous(_)
    ));
}

#[test]
fn nested_for_range_and_private_tasks_resolve_current_grammar() {
    let source = r#"set amount to 1
repeat each place from 1 to 2
    count from 1 to 2 as inner
        set amount to amount + place
        show inner
    end count
end repeat
set result to outer using amount
task outer using amount as number
    set changed to inner_task using amount
    give back changed
end task
task inner_task using amount as number
    give back amount * 2
end task"#;
    let index = analyze(source);
    let locals: Vec<_> = index
        .symbols()
        .iter()
        .filter(|s| s.name == "amount")
        .collect();
    assert_eq!(locals.len(), 3);
    assert_ne!(locals[0].scope_id, locals[1].scope_id);
    assert_ne!(locals[1].scope_id, locals[2].scope_id);
    for name in ["place", "inner"] {
        assert!(
            index
                .symbols()
                .iter()
                .any(|s| s.name == name && s.kind == SymbolKind::LoopBinding)
        );
    }
    let id = index
        .symbols()
        .iter()
        .find(|s| s.name == "inner_task")
        .unwrap()
        .id;
    assert_eq!(
        refs(&index, id),
        [(10, 20, Role::Call), (13, 6, Role::Declaration)]
    );
    for invalid in [
        "set a to 1\nrepeat each a from 1 to 2\nshow a\nend repeat",
        "repeat each item from 1 to 2\nshow item\nend repeat\nshow item",
    ] {
        assert!(matches!(
            Index::analyze(invalid, Limits::default()),
            Err(AnalysisError::InvalidSource(_))
        ));
    }
}

#[test]
fn field_labels_comments_literals_and_static_type_operands_are_not_confused() {
    let source = r#"set cost to 2
set info to record
    cost: cost
end record
note cost is not a reference
show "cost"
show cost of info
show type of cost
if cost is a number
    show cost
end if"#;
    let index = analyze(source);
    let cost = index.symbols()[0].id;
    assert_eq!(
        refs(&index, cost),
        [
            (1, 5, Role::Declaration),
            (3, 11, Role::Read),
            (8, 14, Role::Read),
            (9, 4, Role::Read),
            (10, 10, Role::Read)
        ]
    );
    let preview = apply_preview(source, &index.rename_symbol(cost, "price").unwrap());
    assert!(preview.contains("cost: price"));
    assert!(preview.contains("show cost of info"));
    assert_eq!(run(&preview), run(source));
}

#[test]
fn bounds_fail_without_an_index_or_partial_edit_plan() {
    let source = "set a to 1\nset b to a\nshow b";
    for limits in [
        Limits {
            source_bytes: 1,
            ..Limits::default()
        },
        Limits {
            symbols: 1,
            ..Limits::default()
        },
        Limits {
            references: 1,
            ..Limits::default()
        },
        Limits {
            work: source.len(),
            ..Limits::default()
        },
    ] {
        assert!(matches!(
            Index::analyze(source, limits),
            Err(AnalysisError::Limit(_))
        ));
    }
    assert!(matches!(
        Index::analyze(
            "repeat 1 times\nshow 1\nend repeat",
            Limits {
                scopes: 1,
                ..Limits::default()
            }
        ),
        Err(AnalysisError::Limit("scopes"))
    ));
    let index = Index::analyze(
        source,
        Limits {
            source_bytes: source.len(),
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(
        index.rename_symbol(SymbolId(1), "longer"),
        Err(RenameError::Limit("renamed source bytes"))
    );
}

#[test]
fn all_checked_repository_examples_are_indexable() {
    let mut count = 0;
    for item in std::fs::read_dir("examples").unwrap() {
        let path = item.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("vilok") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        if engine::check(&src).is_err() {
            continue;
        }
        Index::analyze(&src, Limits::default())
            .unwrap_or_else(|err| panic!("{}: {err:?}", path.display()));
        count += 1;
    }
    assert!(count >= 20);
}
