#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeExpr {
    Int,
    Decimal,
    Text,
    Bool,
    Var(String),
    List(Box<TypeExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenericErrorKind {
    DuplicateTypeParam,
    UndeclaredTypeVar,
    ConflictingBinding,
    UnresolvedTypeVar,
    HeterogeneousCollection,
    ArityMismatch,
    TypeMismatch,
    CyclicTask,
    TypeParamLimitExceeded,
    DepthLimitExceeded,
    InstantiationLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericError {
    pub kind: GenericErrorKind,
    pub message: String,
}

impl GenericError {
    fn new(kind: GenericErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            GenericErrorKind::TypeParamLimitExceeded
                | GenericErrorKind::DepthLimitExceeded
                | GenericErrorKind::InstantiationLimitExceeded
                | GenericErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenericLimits {
    pub max_type_params: usize,
    pub max_instantiations: usize,
    pub max_collection_depth: usize,
    pub max_steps: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericTaskSig {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<TypeExpr>,
    pub ret: TypeExpr,
    pub calls: Vec<String>,
}

fn check_type(
    ty: &TypeExpr,
    declared: &BTreeSet<&str>,
    depth: usize,
    limits: GenericLimits,
    steps: &mut usize,
) -> Result<(), GenericError> {
    *steps = steps.saturating_add(1);
    if *steps > limits.max_steps {
        return Err(GenericError::new(
            GenericErrorKind::StepLimitExceeded,
            "validation exceeded max_steps",
        ));
    }
    match ty {
        TypeExpr::Int | TypeExpr::Decimal | TypeExpr::Text | TypeExpr::Bool => Ok(()),
        TypeExpr::Var(v) => {
            if declared.contains(v.as_str()) {
                Ok(())
            } else {
                Err(GenericError::new(
                    GenericErrorKind::UndeclaredTypeVar,
                    format!("undeclared type variable {v}"),
                ))
            }
        }
        TypeExpr::List(inner) => {
            if depth >= limits.max_collection_depth {
                return Err(GenericError::new(
                    GenericErrorKind::DepthLimitExceeded,
                    format!(
                        "collection depth exceeded max_collection_depth ({})",
                        limits.max_collection_depth
                    ),
                ));
            }
            check_type(inner, declared, depth + 1, limits, steps)
        }
    }
}

pub fn validate_task(sig: &GenericTaskSig, limits: GenericLimits) -> Result<(), GenericError> {
    if sig.type_params.len() > limits.max_type_params {
        return Err(GenericError::new(
            GenericErrorKind::TypeParamLimitExceeded,
            format!(
                "task {} exceeds max_type_params ({})",
                sig.name, limits.max_type_params
            ),
        ));
    }
    let mut declared = BTreeSet::new();
    for tp in &sig.type_params {
        if !declared.insert(tp.as_str()) {
            return Err(GenericError::new(
                GenericErrorKind::DuplicateTypeParam,
                format!("duplicate type parameter {tp} in task {}", sig.name),
            ));
        }
    }
    let mut steps = 0usize;
    for p in &sig.params {
        check_type(p, &declared, 0, limits, &mut steps)?;
    }
    check_type(&sig.ret, &declared, 0, limits, &mut steps)
}

pub fn check_acyclic(tasks: &[GenericTaskSig], limits: GenericLimits) -> Result<(), GenericError> {
    let mut graph: BTreeMap<&str, &[String]> = BTreeMap::new();
    for t in tasks {
        graph.insert(t.name.as_str(), t.calls.as_slice());
    }
    let mut steps = 0usize;
    fn dfs<'a>(
        node: &'a str,
        graph: &BTreeMap<&'a str, &'a [String]>,
        visiting: &mut BTreeSet<&'a str>,
        visited: &mut BTreeSet<&'a str>,
        limits: GenericLimits,
        steps: &mut usize,
    ) -> Result<(), GenericError> {
        *steps = steps.saturating_add(1);
        if *steps > limits.max_steps {
            return Err(GenericError::new(
                GenericErrorKind::StepLimitExceeded,
                "acyclicity check exceeded max_steps",
            ));
        }
        if !visiting.insert(node) {
            return Err(GenericError::new(
                GenericErrorKind::CyclicTask,
                format!("cyclic generic task call involving {node}"),
            ));
        }
        if let Some(edges) = graph.get(node) {
            for next in *edges {
                if !visited.contains(next.as_str()) {
                    dfs(next.as_str(), graph, visiting, visited, limits, steps)?;
                }
            }
        }
        visiting.remove(node);
        visited.insert(node);
        Ok(())
    }
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    for t in tasks {
        if !visited.contains(t.name.as_str()) {
            dfs(
                t.name.as_str(),
                &graph,
                &mut visiting,
                &mut visited,
                limits,
                &mut steps,
            )?;
        }
    }
    Ok(())
}

pub fn check_homogeneous_list(elements: &[TypeExpr]) -> Result<TypeExpr, GenericError> {
    let first = elements.first().ok_or_else(|| {
        GenericError::new(
            GenericErrorKind::UnresolvedTypeVar,
            "empty list requires an explicit element type annotation",
        )
    })?;
    for el in &elements[1..] {
        if el != first {
            return Err(GenericError::new(
                GenericErrorKind::HeterogeneousCollection,
                format!("heterogeneous list element: expected {first:?}, found {el:?}"),
            ));
        }
    }
    Ok(TypeExpr::List(Box::new(first.clone())))
}

fn unify(
    expected: &TypeExpr,
    actual: &TypeExpr,
    bindings: &mut BTreeMap<String, TypeExpr>,
    limits: GenericLimits,
    steps: &mut usize,
) -> Result<(), GenericError> {
    *steps = steps.saturating_add(1);
    if *steps > limits.max_steps {
        return Err(GenericError::new(
            GenericErrorKind::StepLimitExceeded,
            "unification exceeded max_steps",
        ));
    }
    match (expected, actual) {
        (TypeExpr::Var(name), concrete) => {
            if let Some(prev) = bindings.get(name) {
                if prev != concrete {
                    return Err(GenericError::new(
                        GenericErrorKind::ConflictingBinding,
                        format!(
                            "conflicting binding for {name}: expected {prev:?}, found {concrete:?}"
                        ),
                    ));
                }
            } else {
                bindings.insert(name.clone(), concrete.clone());
            }
            Ok(())
        }
        (TypeExpr::List(e), TypeExpr::List(a)) => unify(e, a, bindings, limits, steps),
        (e, a) if e == a => Ok(()),
        (e, a) => Err(GenericError::new(
            GenericErrorKind::TypeMismatch,
            format!("expected {e:?}, found {a:?}"),
        )),
    }
}

fn substitute(
    ty: &TypeExpr,
    bindings: &BTreeMap<String, TypeExpr>,
) -> Result<TypeExpr, GenericError> {
    match ty {
        TypeExpr::Var(name) => bindings.get(name).cloned().ok_or_else(|| {
            GenericError::new(
                GenericErrorKind::UnresolvedTypeVar,
                format!("could not infer type parameter {name}"),
            )
        }),
        TypeExpr::List(inner) => Ok(TypeExpr::List(Box::new(substitute(inner, bindings)?))),
        concrete => Ok(concrete.clone()),
    }
}

pub fn instantiate_call(
    sig: &GenericTaskSig,
    args: &[TypeExpr],
    explicit: &BTreeMap<String, TypeExpr>,
    instantiations_so_far: usize,
    limits: GenericLimits,
) -> Result<TypeExpr, GenericError> {
    validate_task(sig, limits)?;
    if instantiations_so_far >= limits.max_instantiations {
        return Err(GenericError::new(
            GenericErrorKind::InstantiationLimitExceeded,
            format!(
                "exceeded max_instantiations ({})",
                limits.max_instantiations
            ),
        ));
    }
    if args.len() != sig.params.len() {
        return Err(GenericError::new(
            GenericErrorKind::ArityMismatch,
            format!(
                "task {} expected {} args, got {}",
                sig.name,
                sig.params.len(),
                args.len()
            ),
        ));
    }
    let declared: BTreeSet<&str> = sig.type_params.iter().map(|s| s.as_str()).collect();
    let empty_vars: BTreeSet<&str> = BTreeSet::new();
    let mut steps = 0usize;
    for (k, v) in explicit {
        if !declared.contains(k.as_str()) {
            return Err(GenericError::new(
                GenericErrorKind::UndeclaredTypeVar,
                format!("explicit binding uses undeclared type parameter {k}"),
            ));
        }
        check_type(v, &empty_vars, 0, limits, &mut steps)?;
    }
    let mut bindings = explicit.clone();
    for (p, a) in sig.params.iter().zip(args.iter()) {
        unify(p, a, &mut bindings, limits, &mut steps)?;
    }
    for p in &sig.params {
        let inst_arg = substitute(p, &bindings)?;
        check_type(&inst_arg, &empty_vars, 0, limits, &mut steps)?;
    }
    let inst_ret = substitute(&sig.ret, &bindings)?;
    check_type(&inst_ret, &empty_vars, 0, limits, &mut steps)?;
    Ok(inst_ret)
}
