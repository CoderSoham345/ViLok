//! Proposal-only, headless model of derived GUI properties.
//!
//! This isolated prototype is not linked by the ViLok runtime. It opens no
//! window, calls no native platform API, reads and writes no files, uses no
//! network and adds no ViLok syntax. A host supplies input values and pure
//! dependency definitions explicitly; this module derives the rest.
//!
//! # Model
//!
//! A binding set has *inputs* (values a host may edit) and *derived*
//! properties (values computed by a fixed [`Rule`] from named dependencies).
//! Dependencies may name inputs or other derived properties, so chains and
//! diamonds are both expressible. The dependency graph must be acyclic and
//! every reference must resolve; both are checked once, at construction.
//!
//! # Deterministic behaviour
//!
//! Derived properties are evaluated in one topological order computed at
//! construction. Ties are broken by declaration order, so the same
//! definitions always produce the same order, the same values and the same
//! work count. An update re-evaluates only the derived properties that
//! transitively depend on an edited input, still in that fixed order.
//!
//! # Atomic publish and failure semantics
//!
//! An update is computed into a proposed copy of the state. The proposed
//! state replaces the published state only after every edited input and
//! every recomputed derived value has passed its validator and the work
//! budget has covered the whole update. Every `Err` therefore leaves the
//! published state exactly as it was: no partial edits, no half-updated
//! derived values. Construction follows the same rule — either a complete,
//! validated initial state exists or no binding set is returned.
//!
//! Updates cannot re-enter. While an update is being computed (including
//! while its observer runs, see [`Bindings::apply_with_observer`]) a nested
//! update is refused with [`Error::ReentrantUpdate`] and changes nothing.
//!
//! # Resource limits
//!
//! Hard caps bound the shape of a binding set: at most [`MAX_PROPERTIES`]
//! properties, [`MAX_DEPENDENCIES`] dependencies on one derived property,
//! [`MAX_TOTAL_DEPENDENCIES`] dependency edges in total and
//! [`MAX_TEXT_BYTES`] bytes in any text value. A host may ask for tighter
//! limits through [`Limits`], including a per-update work budget.
//!
//! Work is counted in units so a host can budget an update exactly:
//! one unit per edited input validated, plus `1 + dependencies` units per
//! derived property evaluated. Construction is charged the same way for
//! every input and every derived property. An update whose cost is exactly
//! the budget succeeds; one unit over fails with [`Error::WorkBudgetExceeded`]
//! and publishes nothing.
//!
//! # Complexity
//!
//! Construction is `O(P + D)` for `P` properties and `D` dependency edges
//! (Kahn's algorithm over declaration-ordered queues), plus the cost of the
//! initial evaluation. An update editing `E` inputs and affecting `A`
//! derived properties with `D_a` edges among them costs `O(E + A + D_a)`
//! plus one `O(P)` copy of the state for the atomic publish. Memory is
//! `O(P + D)` plus the text values themselves, each bounded by
//! [`MAX_TEXT_BYTES`].
//!
//! # Duplication note
//!
//! `form_validation_prototype` validates individual form fields and owns
//! drafts, errors and focus; it has no dependency graph, so it cannot
//! express derived properties. This module therefore defines its own small
//! [`Value`] and [`Validator`] types rather than reusing the form types,
//! whose field/draft semantics do not fit a pure derived value. No other
//! prototype models dependency propagation.
//!
//! # Remaining limitations
//!
//! Rules are a fixed, closed set — there are no host callbacks, no string
//! expressions and no new syntax, by design. Values are integers, booleans
//! and bounded text only. Definitions are immutable after construction:
//! adding or removing a property means building a new binding set. This is
//! a proposal for the propagation semantics only; how a real backend would
//! render, schedule or coalesce updates is out of scope (event timing is
//! covered separately).

use std::collections::BTreeMap;

/// Maximum number of properties (inputs plus derived) in one binding set.
pub const MAX_PROPERTIES: usize = 64;
/// Maximum dependencies declared by a single derived property.
pub const MAX_DEPENDENCIES: usize = 16;
/// Maximum dependency edges across the whole binding set.
pub const MAX_TOTAL_DEPENDENCIES: usize = 256;
/// Maximum size, in bytes, of any text value.
pub const MAX_TEXT_BYTES: usize = 256;
/// Largest work budget a host may ask for, per construction or update.
pub const MAX_WORK_UNITS: usize = 4096;

/// Identifier of one property, chosen by the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u16);

/// A property value. Text is bounded by [`MAX_TEXT_BYTES`] wherever it
/// enters the model (initial values, edits and derived results alike).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Text(String),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Bool(_) => "bool",
            Value::Text(_) => "text",
        }
    }
}

/// A check a value must pass before it may be published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Validator {
    Any,
    /// Integer within the inclusive range. A non-integer fails.
    IntInRange {
        min: i64,
        max: i64,
    },
    /// Text that is not empty after trimming. A non-text fails.
    TextNonEmpty,
    /// Text of at most this many bytes. A non-text fails.
    TextMaxBytes(usize),
}

impl Validator {
    fn accepts(&self, value: &Value) -> bool {
        match (self, value) {
            (Validator::Any, _) => true,
            (Validator::IntInRange { min, max }, Value::Int(n)) => min <= n && n <= max,
            (Validator::TextNonEmpty, Value::Text(text)) => !text.trim().is_empty(),
            (Validator::TextMaxBytes(limit), Value::Text(text)) => text.len() <= *limit,
            _ => false,
        }
    }
}

/// The pure computation behind one derived property.
///
/// Each variant reads its dependencies in declaration order and is strict
/// about their kinds: a dependency of the wrong kind is
/// [`Error::TypeMismatch`], never a silent coercion. Integer arithmetic is
/// checked; overflow is [`Error::Overflow`], not wrapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Sum of one or more integer dependencies.
    SumInts,
    /// Product of one or more integer dependencies.
    ProductInts,
    /// Negation of a single integer dependency.
    NegateInt,
    /// Logical negation of a single boolean dependency.
    NotBool,
    /// Conjunction of one or more boolean dependencies.
    AndBools,
    /// Disjunction of one or more boolean dependencies.
    OrBools,
    /// Whether a single integer dependency is greater than zero.
    IntIsPositive,
    /// Whether a single integer dependency equals the given value.
    IntEquals(i64),
    /// Text dependencies joined with this separator.
    ConcatText { separator: String },
    /// Decimal text of a single integer dependency.
    IntToText,
    /// Byte length of a single text dependency, as an integer.
    TextLength,
    /// Three dependencies — bool, text, text: the second when the first is
    /// true, otherwise the third.
    ChooseText,
}

impl Rule {
    /// `(min, max)` dependency counts this rule accepts.
    fn arity(&self) -> (usize, usize) {
        match self {
            Rule::SumInts | Rule::ProductInts | Rule::AndBools | Rule::OrBools => {
                (1, MAX_DEPENDENCIES)
            }
            Rule::ConcatText { .. } => (1, MAX_DEPENDENCIES),
            Rule::ChooseText => (3, 3),
            _ => (1, 1),
        }
    }

    fn evaluate(&self, id: Id, deps: &[Value]) -> Result<Value, Error> {
        fn ints(id: Id, deps: &[Value]) -> Result<Vec<i64>, Error> {
            deps.iter()
                .map(|value| match value {
                    Value::Int(n) => Ok(*n),
                    other => Err(Error::TypeMismatch {
                        property: id,
                        expected: "int",
                        found: other.kind(),
                    }),
                })
                .collect()
        }
        fn bools(id: Id, deps: &[Value]) -> Result<Vec<bool>, Error> {
            deps.iter()
                .map(|value| match value {
                    Value::Bool(b) => Ok(*b),
                    other => Err(Error::TypeMismatch {
                        property: id,
                        expected: "bool",
                        found: other.kind(),
                    }),
                })
                .collect()
        }
        fn texts(id: Id, deps: &[Value]) -> Result<Vec<&str>, Error> {
            deps.iter()
                .map(|value| match value {
                    Value::Text(text) => Ok(text.as_str()),
                    other => Err(Error::TypeMismatch {
                        property: id,
                        expected: "text",
                        found: other.kind(),
                    }),
                })
                .collect()
        }
        match self {
            Rule::SumInts => ints(id, deps)?
                .into_iter()
                .try_fold(0i64, |acc, n| acc.checked_add(n))
                .map(Value::Int)
                .ok_or(Error::Overflow(id)),
            Rule::ProductInts => ints(id, deps)?
                .into_iter()
                .try_fold(1i64, |acc, n| acc.checked_mul(n))
                .map(Value::Int)
                .ok_or(Error::Overflow(id)),
            Rule::NegateInt => ints(id, deps)?[0]
                .checked_neg()
                .map(Value::Int)
                .ok_or(Error::Overflow(id)),
            Rule::NotBool => Ok(Value::Bool(!bools(id, deps)?[0])),
            Rule::AndBools => Ok(Value::Bool(bools(id, deps)?.into_iter().all(|b| b))),
            Rule::OrBools => Ok(Value::Bool(bools(id, deps)?.into_iter().any(|b| b))),
            Rule::IntIsPositive => Ok(Value::Bool(ints(id, deps)?[0] > 0)),
            Rule::IntEquals(target) => Ok(Value::Bool(ints(id, deps)?[0] == *target)),
            Rule::ConcatText { separator } => Ok(Value::Text(texts(id, deps)?.join(separator))),
            Rule::IntToText => Ok(Value::Text(ints(id, deps)?[0].to_string())),
            Rule::TextLength => Ok(Value::Int(texts(id, deps)?[0].len() as i64)),
            Rule::ChooseText => {
                let condition = bools(id, &deps[..1])?[0];
                let options = texts(id, &deps[1..])?;
                Ok(Value::Text(options[usize::from(!condition)].to_string()))
            }
        }
    }
}

/// Declaration of one editable input property.
#[derive(Clone, Debug)]
pub struct InputSpec {
    pub id: Id,
    pub initial: Value,
    pub validator: Validator,
}

/// Declaration of one derived property.
#[derive(Clone, Debug)]
pub struct DerivedSpec {
    pub id: Id,
    pub dependencies: Vec<Id>,
    pub rule: Rule,
    pub validator: Validator,
}

/// Host-chosen limits, each at most the corresponding hard cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_properties: usize,
    pub max_total_dependencies: usize,
    pub max_text_bytes: usize,
    /// Work units allowed for construction and for each single update.
    pub max_work_units: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_properties: MAX_PROPERTIES,
            max_total_dependencies: MAX_TOTAL_DEPENDENCIES,
            max_text_bytes: MAX_TEXT_BYTES,
            max_work_units: MAX_WORK_UNITS,
        }
    }
}

/// Why a construction or an update was refused. The published state is
/// unchanged in every case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A limit is zero or above its hard cap.
    InvalidLimits,
    NoProperties,
    TooManyProperties,
    DuplicateProperty(Id),
    /// A dependency, or an edit, names a property that does not exist.
    UnknownProperty(Id),
    /// A derived property depends on a property that does not exist.
    UnknownDependency {
        property: Id,
        dependency: Id,
    },
    TooManyDependencies(Id),
    TooManyTotalDependencies,
    /// The same dependency listed twice for one derived property.
    DuplicateDependency {
        property: Id,
        dependency: Id,
    },
    /// Dependency count outside the rule's arity.
    InvalidArity(Id),
    /// The dependency graph has a cycle; carries one property on the cycle.
    Cycle(Id),
    /// An edit tried to set a derived property directly.
    EditDerived(Id),
    /// One update edited the same input twice.
    DuplicateEdit(Id),
    /// A value failed its property's validator.
    ValidationFailed(Id),
    /// A text value exceeds the text cap.
    TextTooLarge(Id),
    TypeMismatch {
        property: Id,
        expected: &'static str,
        found: &'static str,
    },
    Overflow(Id),
    /// The update (or construction) needs more work than the budget allows.
    WorkBudgetExceeded {
        needed: usize,
        budget: usize,
    },
    /// An update was attempted from inside another update.
    ReentrantUpdate,
}

/// What a successful update did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Work units charged, by the formula in the module docs.
    pub work_units: usize,
    /// Derived properties recomputed, in evaluation order.
    pub recomputed: Vec<Id>,
    /// Properties whose published value actually changed, in declaration
    /// order (edited inputs first as declared, then derived as declared).
    pub changed: Vec<Id>,
}

struct Derived {
    spec: DerivedSpec,
    /// Indices into `values` for each dependency, in declaration order.
    dep_indices: Vec<usize>,
}

/// A validated set of input and derived properties with a published state.
pub struct Bindings {
    limits: Limits,
    /// Property ids in declaration order: inputs first, then derived.
    order: Vec<Id>,
    index: BTreeMap<Id, usize>,
    input_validators: BTreeMap<Id, Validator>,
    derived: Vec<Derived>,
    /// Derived indices in deterministic topological evaluation order.
    evaluation_order: Vec<usize>,
    /// Published values, aligned with `order`.
    values: Vec<Value>,
    updating: bool,
}

impl Bindings {
    /// Validate the definitions, compute the initial derived values and
    /// publish them atomically, or refuse and return nothing.
    pub fn new(
        inputs: Vec<InputSpec>,
        derived_specs: Vec<DerivedSpec>,
        limits: Limits,
    ) -> Result<Bindings, Error> {
        if limits.max_properties == 0
            || limits.max_properties > MAX_PROPERTIES
            || limits.max_total_dependencies == 0
            || limits.max_total_dependencies > MAX_TOTAL_DEPENDENCIES
            || limits.max_text_bytes == 0
            || limits.max_text_bytes > MAX_TEXT_BYTES
            || limits.max_work_units == 0
            || limits.max_work_units > MAX_WORK_UNITS
        {
            return Err(Error::InvalidLimits);
        }
        let total = inputs.len() + derived_specs.len();
        if total == 0 {
            return Err(Error::NoProperties);
        }
        if total > limits.max_properties {
            return Err(Error::TooManyProperties);
        }

        let mut order: Vec<Id> = Vec::with_capacity(total);
        let mut index: BTreeMap<Id, usize> = BTreeMap::new();
        for id in inputs
            .iter()
            .map(|spec| spec.id)
            .chain(derived_specs.iter().map(|spec| spec.id))
        {
            if index.insert(id, order.len()).is_some() {
                return Err(Error::DuplicateProperty(id));
            }
            order.push(id);
        }

        let total_dependencies: usize = derived_specs
            .iter()
            .map(|spec| spec.dependencies.len())
            .sum();
        if total_dependencies > limits.max_total_dependencies {
            return Err(Error::TooManyTotalDependencies);
        }

        let mut derived: Vec<Derived> = Vec::with_capacity(derived_specs.len());
        for spec in derived_specs {
            if spec.dependencies.len() > MAX_DEPENDENCIES {
                return Err(Error::TooManyDependencies(spec.id));
            }
            let (min, max) = spec.rule.arity();
            if spec.dependencies.len() < min || spec.dependencies.len() > max {
                return Err(Error::InvalidArity(spec.id));
            }
            let mut seen: Vec<Id> = Vec::new();
            let mut dep_indices: Vec<usize> = Vec::with_capacity(spec.dependencies.len());
            for dependency in &spec.dependencies {
                if seen.contains(dependency) {
                    return Err(Error::DuplicateDependency {
                        property: spec.id,
                        dependency: *dependency,
                    });
                }
                seen.push(*dependency);
                match index.get(dependency) {
                    Some(&i) => dep_indices.push(i),
                    None => {
                        return Err(Error::UnknownDependency {
                            property: spec.id,
                            dependency: *dependency,
                        });
                    }
                }
            }
            derived.push(Derived { spec, dep_indices });
        }

        // Kahn's algorithm. Derived properties become ready when every
        // derived dependency has been placed; among ready properties the
        // earliest declared is always taken next, so the order is fixed.
        let derived_position: BTreeMap<Id, usize> = derived
            .iter()
            .enumerate()
            .map(|(position, entry)| (entry.spec.id, position))
            .collect();
        let mut pending: Vec<usize> = derived
            .iter()
            .map(|entry| {
                entry
                    .spec
                    .dependencies
                    .iter()
                    .filter(|dep| derived_position.contains_key(dep))
                    .count()
            })
            .collect();
        let mut evaluation_order: Vec<usize> = Vec::with_capacity(derived.len());
        let mut placed = vec![false; derived.len()];
        while evaluation_order.len() < derived.len() {
            let next =
                (0..derived.len()).find(|&position| !placed[position] && pending[position] == 0);
            let Some(position) = next else {
                let on_cycle = (0..derived.len())
                    .find(|&position| !placed[position])
                    .expect("unplaced derived property exists");
                return Err(Error::Cycle(derived[on_cycle].spec.id));
            };
            placed[position] = true;
            evaluation_order.push(position);
            let placed_id = derived[position].spec.id;
            for (other, entry) in derived.iter().enumerate() {
                if entry.spec.dependencies.contains(&placed_id) {
                    pending[other] -= 1;
                }
            }
        }

        // Charge construction before computing anything, so a budget that
        // cannot cover the initial state refuses up front.
        let work = inputs.len()
            + derived
                .iter()
                .map(|entry| 1 + entry.spec.dependencies.len())
                .sum::<usize>();
        if work > limits.max_work_units {
            return Err(Error::WorkBudgetExceeded {
                needed: work,
                budget: limits.max_work_units,
            });
        }

        let mut values: Vec<Value> = vec![Value::Bool(false); total];
        let mut input_validators: BTreeMap<Id, Validator> = BTreeMap::new();
        for spec in inputs {
            check_value(spec.id, &spec.initial, &spec.validator, &limits)?;
            values[index[&spec.id]] = spec.initial;
            input_validators.insert(spec.id, spec.validator);
        }
        for &position in &evaluation_order {
            let entry = &derived[position];
            let deps: Vec<Value> = entry
                .dep_indices
                .iter()
                .map(|&i| values[i].clone())
                .collect();
            let value = entry.spec.rule.evaluate(entry.spec.id, &deps)?;
            check_value(entry.spec.id, &value, &entry.spec.validator, &limits)?;
            values[index[&entry.spec.id]] = value;
        }

        Ok(Bindings {
            limits,
            order,
            index,
            input_validators,
            derived,
            evaluation_order,
            values,
            updating: false,
        })
    }

    /// The published value of a property, if it exists.
    pub fn get(&self, id: Id) -> Option<&Value> {
        self.index.get(&id).map(|&i| &self.values[i])
    }

    /// The whole published state, in declaration order.
    pub fn snapshot(&self) -> Vec<(Id, Value)> {
        self.order
            .iter()
            .zip(self.values.iter())
            .map(|(&id, value)| (id, value.clone()))
            .collect()
    }

    /// Whether an update is currently being computed.
    pub fn is_updating(&self) -> bool {
        self.updating
    }

    /// Apply edits to inputs and publish the recomputed state atomically.
    pub fn apply(&mut self, edits: &[(Id, Value)]) -> Result<Outcome, Error> {
        self.apply_with_observer(edits, &mut |_| {})
    }

    /// Like [`Bindings::apply`], but `observer` runs once with the proposed
    /// state fully computed and validated, just before it is published.
    /// The observer may read the still-published state; a nested update
    /// attempted from inside it is refused with [`Error::ReentrantUpdate`].
    pub fn apply_with_observer(
        &mut self,
        edits: &[(Id, Value)],
        observer: &mut dyn FnMut(&mut Bindings),
    ) -> Result<Outcome, Error> {
        if self.updating {
            return Err(Error::ReentrantUpdate);
        }
        // Validate the edit list itself before touching any state.
        let mut edited: Vec<Id> = Vec::with_capacity(edits.len());
        for (id, value) in edits {
            if !self.index.contains_key(id) {
                return Err(Error::UnknownProperty(*id));
            }
            let Some(validator) = self.input_validators.get(id) else {
                return Err(Error::EditDerived(*id));
            };
            if edited.contains(id) {
                return Err(Error::DuplicateEdit(*id));
            }
            edited.push(*id);
            check_value(*id, value, validator, &self.limits)?;
        }

        // A derived property is affected when any dependency is edited or
        // is itself an affected derived property. Walking in evaluation
        // order propagates this in one pass.
        let mut affected: Vec<bool> = vec![false; self.derived.len()];
        let mut recomputed: Vec<Id> = Vec::new();
        let mut work = edits.len();
        for &position in &self.evaluation_order {
            let entry = &self.derived[position];
            let hit = entry.spec.dependencies.iter().any(|dep| {
                edited.contains(dep)
                    || self
                        .derived
                        .iter()
                        .position(|other| other.spec.id == *dep)
                        .is_some_and(|other| affected[other])
            });
            if hit {
                affected[position] = true;
                recomputed.push(entry.spec.id);
                work += 1 + entry.spec.dependencies.len();
            }
        }
        if work > self.limits.max_work_units {
            return Err(Error::WorkBudgetExceeded {
                needed: work,
                budget: self.limits.max_work_units,
            });
        }

        // Compute into a proposed copy; publish only on full success.
        self.updating = true;
        let result = self.compute_proposed(edits, &affected);
        let proposed = match result {
            Ok(proposed) => proposed,
            Err(error) => {
                self.updating = false;
                return Err(error);
            }
        };
        observer(self);
        self.updating = false;

        let changed: Vec<Id> = self
            .order
            .iter()
            .zip(self.values.iter().zip(proposed.iter()))
            .filter(|(_, (before, after))| before != after)
            .map(|(&id, _)| id)
            .collect();
        self.values = proposed;
        Ok(Outcome {
            work_units: work,
            recomputed,
            changed,
        })
    }

    fn compute_proposed(
        &self,
        edits: &[(Id, Value)],
        affected: &[bool],
    ) -> Result<Vec<Value>, Error> {
        let mut proposed = self.values.clone();
        for (id, value) in edits {
            proposed[self.index[id]] = value.clone();
        }
        for &position in &self.evaluation_order {
            if !affected[position] {
                continue;
            }
            let entry = &self.derived[position];
            let deps: Vec<Value> = entry
                .dep_indices
                .iter()
                .map(|&i| proposed[i].clone())
                .collect();
            let value = entry.spec.rule.evaluate(entry.spec.id, &deps)?;
            check_value(entry.spec.id, &value, &entry.spec.validator, &self.limits)?;
            proposed[self.index[&entry.spec.id]] = value;
        }
        Ok(proposed)
    }
}

fn check_value(id: Id, value: &Value, validator: &Validator, limits: &Limits) -> Result<(), Error> {
    if let Value::Text(text) = value
        && text.len() > limits.max_text_bytes
    {
        return Err(Error::TextTooLarge(id));
    }
    if !validator.accepts(value) {
        return Err(Error::ValidationFailed(id));
    }
    Ok(())
}
