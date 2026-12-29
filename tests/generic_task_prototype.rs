#![forbid(unsafe_code)]

#[path = "../src/generic_task_prototype.rs"]
mod generic_task_prototype;

use generic_task_prototype::{
    GenericErrorKind, GenericLimits, GenericTaskSig, TypeExpr, check_acyclic,
    check_homogeneous_list, instantiate_call, validate_task,
};
use std::collections::BTreeMap;

fn lim() -> GenericLimits {
    GenericLimits {
        max_type_params: 4,
        max_instantiations: 8,
        max_collection_depth: 3,
        max_steps: 64,
    }
}

#[test]
fn infers_and_substitutes_across_base_types() {
    let first_task = GenericTaskSig {
        name: "first".into(),
        type_params: vec!["T".into()],
        params: vec![TypeExpr::List(Box::new(TypeExpr::Var("T".into())))],
        ret: TypeExpr::Var("T".into()),
        calls: vec![],
    };
    let empty = BTreeMap::new();
    assert_eq!(
        instantiate_call(
            &first_task,
            &[TypeExpr::List(Box::new(TypeExpr::Int))],
            &empty,
            0,
            lim()
        )
        .unwrap(),
        TypeExpr::Int
    );
    assert_eq!(
        instantiate_call(
            &first_task,
            &[TypeExpr::List(Box::new(TypeExpr::Decimal))],
            &empty,
            1,
            lim()
        )
        .unwrap(),
        TypeExpr::Decimal
    );
    assert_eq!(
        instantiate_call(
            &first_task,
            &[TypeExpr::List(Box::new(TypeExpr::Text))],
            &empty,
            2,
            lim()
        )
        .unwrap(),
        TypeExpr::Text
    );
    assert_eq!(
        instantiate_call(
            &first_task,
            &[TypeExpr::List(Box::new(TypeExpr::Bool))],
            &empty,
            3,
            lim()
        )
        .unwrap(),
        TypeExpr::Bool
    );
}

#[test]
fn rejects_conflicts_heterogeneous_lists_and_bad_signatures() {
    let pair_same = GenericTaskSig {
        name: "same".into(),
        type_params: vec!["T".into()],
        params: vec![
            TypeExpr::List(Box::new(TypeExpr::Var("T".into()))),
            TypeExpr::List(Box::new(TypeExpr::Var("T".into()))),
        ],
        ret: TypeExpr::Var("T".into()),
        calls: vec![],
    };
    let c = instantiate_call(
        &pair_same,
        &[
            TypeExpr::List(Box::new(TypeExpr::Int)),
            TypeExpr::List(Box::new(TypeExpr::Text)),
        ],
        &BTreeMap::new(),
        0,
        lim(),
    )
    .unwrap_err();
    assert_eq!(c.kind, GenericErrorKind::ConflictingBinding);
    assert!(!c.is_uncatchable());
    assert_eq!(
        check_homogeneous_list(&[TypeExpr::Int, TypeExpr::Decimal])
            .unwrap_err()
            .kind,
        GenericErrorKind::HeterogeneousCollection
    );
    assert_eq!(
        check_homogeneous_list(&[]).unwrap_err().kind,
        GenericErrorKind::UnresolvedTypeVar
    );
    let dup = GenericTaskSig {
        name: "dup".into(),
        type_params: vec!["T".into(), "T".into()],
        params: vec![],
        ret: TypeExpr::Int,
        calls: vec![],
    };
    assert_eq!(
        validate_task(&dup, lim()).unwrap_err().kind,
        GenericErrorKind::DuplicateTypeParam
    );
    let undef = GenericTaskSig {
        name: "undef".into(),
        type_params: vec![],
        params: vec![TypeExpr::Var("U".into())],
        ret: TypeExpr::Int,
        calls: vec![],
    };
    assert_eq!(
        validate_task(&undef, lim()).unwrap_err().kind,
        GenericErrorKind::UndeclaredTypeVar
    );
    let arity =
        instantiate_call(&pair_same, &[TypeExpr::Int], &BTreeMap::new(), 0, lim()).unwrap_err();
    assert_eq!(arity.kind, GenericErrorKind::ArityMismatch);
    let tm = instantiate_call(
        &pair_same,
        &[TypeExpr::Int, TypeExpr::Int],
        &BTreeMap::new(),
        0,
        lim(),
    )
    .unwrap_err();
    assert_eq!(tm.kind, GenericErrorKind::TypeMismatch);
}

#[test]
fn preserves_acyclic_rules_and_enforces_limits_atomically() {
    let a = GenericTaskSig {
        name: "a".into(),
        type_params: vec!["T".into()],
        params: vec![TypeExpr::Var("T".into())],
        ret: TypeExpr::Var("T".into()),
        calls: vec!["b".into()],
    };
    let b = GenericTaskSig {
        name: "b".into(),
        type_params: vec!["T".into()],
        params: vec![TypeExpr::Var("T".into())],
        ret: TypeExpr::Var("T".into()),
        calls: vec!["a".into()],
    };
    assert_eq!(
        check_acyclic(&[a, b], lim()).unwrap_err().kind,
        GenericErrorKind::CyclicTask
    );
    let ok_task = GenericTaskSig {
        name: "id".into(),
        type_params: vec!["T".into()],
        params: vec![TypeExpr::Var("T".into())],
        ret: TypeExpr::Var("T".into()),
        calls: vec![],
    };
    let e_tp = validate_task(
        &ok_task,
        GenericLimits {
            max_type_params: 0,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_tp.kind, GenericErrorKind::TypeParamLimitExceeded);
    assert!(e_tp.is_uncatchable());
    let e_inst =
        instantiate_call(&ok_task, &[TypeExpr::Int], &BTreeMap::new(), 8, lim()).unwrap_err();
    assert_eq!(e_inst.kind, GenericErrorKind::InstantiationLimitExceeded);
    assert!(e_inst.is_uncatchable());
    let deep = GenericTaskSig {
        name: "deep".into(),
        type_params: vec![],
        params: vec![TypeExpr::List(Box::new(TypeExpr::List(Box::new(
            TypeExpr::Int,
        ))))],
        ret: TypeExpr::Int,
        calls: vec![],
    };
    let e_depth = validate_task(
        &deep,
        GenericLimits {
            max_collection_depth: 1,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_depth.kind, GenericErrorKind::DepthLimitExceeded);
    assert!(e_depth.is_uncatchable());
    let e_step = validate_task(
        &ok_task,
        GenericLimits {
            max_steps: 0,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_step.kind, GenericErrorKind::StepLimitExceeded);
    assert!(e_step.is_uncatchable());
}
