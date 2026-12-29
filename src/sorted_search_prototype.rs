#![forbid(unsafe_code)]

//! Isolated safe-Rust prototype for bounded checked search over sorted typed lists.
//!
//! # Proposal-Only Candidate Language Surface (Not Approved Syntax)
//!
//! This prototype explores semantics for issue #198 without altering approved ViLok
//! list commands (`list of`, `length of`, `item N of`, `add`, `remove item N`,
//! `replace item N`). Candidate wording below is proposal-only:
//!
//! - `find first position of <target> in sorted <list>`
//! - `find last position of <target> in sorted <list>`
//! - `find range of <target> in sorted <list>`
//!
//! # Comparison & Sortedness Semantics
//!
//! - **Exact numeric (`vilok::decimal::Decimal`)**: Reuses ViLok's canonical
//!   exact base-10 representation and `Ord` comparison (`Decimal::cmp`), enforcing
//!   ViLok's supported scale (`<= 18` decimal places, `MAX_SCALE`) and magnitude
//!   bounds (`[-9223372036854775808, 9223372036854775808)`).
//! - **Text (`String` / `str`)**: Exact, case-sensitive Unicode scalar / UTF-8
//!   lexicographical order (`str::cmp`), with no implicit Unicode normalization.
//! - **Work-budget accounting**: Work is charged *before* every comparison
//!   (sortedness checks, lower-bound search, final equality check, and
//!   upper-bound search). Numeric comparisons charge `1 + |a.scale - b.scale|`
//!   for decimal scale alignment; text comparisons charge `1 + min(a.len, b.len)`
//!   for byte comparison work.
//! - **Explicit sortedness contract**: Inputs must be sorted in non-decreasing
//!   (ascending) order (`item[i - 1] <= item[i]`). Sortedness is validated upfront
//!   under the shared step budget so unsorted inputs always fail deterministically
//!   with `SearchErrorKind::UnsortedInput` and the 1-based offending index.
//! - **Duplicate & absent semantics**: Matches return 1-based `first_position`,
//!   `last_position`, and `count`. Absent values return `NotFound` with the 1-based
//!   `insertion_position` in `1..=(len + 1)`.

use std::cmp::Ordering;

pub use vilok::decimal::{Decimal, DecimalError, MAX_SCALE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Number,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedSortedList {
    Numbers(Vec<Decimal>),
    Texts(Vec<String>),
}

impl TypedSortedList {
    pub fn kind(&self) -> ValueKind {
        match self {
            Self::Numbers(_) => ValueKind::Number,
            Self::Texts(_) => ValueKind::Text,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Numbers(items) => items.len(),
            Self::Texts(items) => items.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchTarget<'a> {
    Number(Decimal),
    Text(&'a str),
}

impl SearchTarget<'_> {
    pub fn kind(&self) -> ValueKind {
        match self {
            Self::Number(_) => ValueKind::Number,
            Self::Text(_) => ValueKind::Text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchLimits {
    pub max_items: usize,
    pub max_steps: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchErrorKind {
    UnsortedInput,
    TypeMismatch,
    ItemLimitExceeded,
    StepLimitExceeded,
    ArithmeticOverflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchError {
    pub kind: SearchErrorKind,
    pub message: String,
    pub offending_index: Option<usize>,
}

impl SearchError {
    fn new(
        kind: SearchErrorKind,
        message: impl Into<String>,
        offending_index: Option<usize>,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            offending_index,
        }
    }

    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            SearchErrorKind::ItemLimitExceeded
                | SearchErrorKind::StepLimitExceeded
                | SearchErrorKind::ArithmeticOverflow
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    /// One-based index of the first matching element.
    pub first_position: usize,
    /// One-based index of the last matching element.
    pub last_position: usize,
    /// Total number of matching elements (`last_position - first_position + 1`).
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOutcome {
    Found(SearchMatch),
    NotFound {
        /// One-based insertion position in `1..=(len + 1)` that preserves sorted order.
        insertion_position: usize,
    },
}

fn decimal_cmp_work(a: Decimal, b: Decimal) -> usize {
    1usize.saturating_add(usize::from(a.scale().abs_diff(b.scale())))
}

fn text_cmp_work(a: &str, b: &str) -> usize {
    1usize.saturating_add(a.len().min(b.len()))
}

fn charge_work(steps: &mut usize, max_steps: usize, work: usize) -> Result<(), SearchError> {
    let next = steps.checked_add(work).ok_or_else(|| {
        SearchError::new(
            SearchErrorKind::StepLimitExceeded,
            "search work counter overflow",
            None,
        )
    })?;
    if next > max_steps {
        return Err(SearchError::new(
            SearchErrorKind::StepLimitExceeded,
            format!("search exceeded max_steps ({max_steps})"),
            None,
        ));
    }
    *steps = next;
    Ok(())
}

fn search_slice<T, FI, FT, WI, WT>(
    items: &[T],
    limits: SearchLimits,
    mut cmp_items: FI,
    mut item_work: WI,
    mut cmp_target: FT,
    mut target_work: WT,
) -> Result<(SearchOutcome, usize), SearchError>
where
    FI: FnMut(&T, &T) -> Ordering,
    FT: FnMut(&T) -> Ordering,
    WI: FnMut(&T, &T) -> usize,
    WT: FnMut(&T) -> usize,
{
    if items.len() > limits.max_items {
        return Err(SearchError::new(
            SearchErrorKind::ItemLimitExceeded,
            format!(
                "list length {} exceeds max_items ({})",
                items.len(),
                limits.max_items
            ),
            None,
        ));
    }

    let mut steps = 0usize;

    // Validate the explicit sortedness contract upfront (non-decreasing order).
    for idx in 1..items.len() {
        charge_work(
            &mut steps,
            limits.max_steps,
            item_work(&items[idx - 1], &items[idx]),
        )?;
        if cmp_items(&items[idx - 1], &items[idx]) == Ordering::Greater {
            let one_based = idx.checked_add(1).ok_or_else(|| {
                SearchError::new(
                    SearchErrorKind::ArithmeticOverflow,
                    "one-based index overflow",
                    None,
                )
            })?;
            return Err(SearchError::new(
                SearchErrorKind::UnsortedInput,
                format!(
                    "list is not sorted in ascending order at position {one_based} (after position {idx})"
                ),
                Some(one_based),
            ));
        }
    }

    if items.is_empty() {
        return Ok((
            SearchOutcome::NotFound {
                insertion_position: 1,
            },
            steps,
        ));
    }

    // Lower bound: first index where items[idx] >= target.
    let mut low = 0usize;
    let mut high = items.len();
    while low < high {
        let mid = low + (high - low) / 2;
        charge_work(&mut steps, limits.max_steps, target_work(&items[mid]))?;
        if cmp_target(&items[mid]) == Ordering::Less {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    let lower = low;

    if lower == items.len() {
        let insertion_position = lower.checked_add(1).ok_or_else(|| {
            SearchError::new(
                SearchErrorKind::ArithmeticOverflow,
                "insertion position overflow",
                None,
            )
        })?;
        return Ok((SearchOutcome::NotFound { insertion_position }, steps));
    }

    // Charge work before the final equality check at `lower`.
    charge_work(&mut steps, limits.max_steps, target_work(&items[lower]))?;
    if cmp_target(&items[lower]) != Ordering::Equal {
        let insertion_position = lower.checked_add(1).ok_or_else(|| {
            SearchError::new(
                SearchErrorKind::ArithmeticOverflow,
                "insertion position overflow",
                None,
            )
        })?;
        return Ok((SearchOutcome::NotFound { insertion_position }, steps));
    }

    // Upper bound: first index where items[idx] > target.
    let mut u_low = lower + 1;
    let mut u_high = items.len();
    while u_low < u_high {
        let mid = u_low + (u_high - u_low) / 2;
        charge_work(&mut steps, limits.max_steps, target_work(&items[mid]))?;
        if cmp_target(&items[mid]) != Ordering::Greater {
            u_low = mid + 1;
        } else {
            u_high = mid;
        }
    }
    let upper_exclusive = u_low;

    let first_position = lower.checked_add(1).ok_or_else(|| {
        SearchError::new(
            SearchErrorKind::ArithmeticOverflow,
            "first position overflow",
            None,
        )
    })?;
    let last_position = upper_exclusive;
    let count = upper_exclusive - lower;

    Ok((
        SearchOutcome::Found(SearchMatch {
            first_position,
            last_position,
            count,
        }),
        steps,
    ))
}

pub fn search_sorted_with_work(
    list: &TypedSortedList,
    target: SearchTarget<'_>,
    limits: SearchLimits,
) -> Result<(SearchOutcome, usize), SearchError> {
    match (list, target) {
        (TypedSortedList::Numbers(items), SearchTarget::Number(needle)) => search_slice(
            items,
            limits,
            |a, b| a.cmp(b),
            |a, b| decimal_cmp_work(*a, *b),
            |item| item.cmp(&needle),
            |item| decimal_cmp_work(*item, needle),
        ),
        (TypedSortedList::Texts(items), SearchTarget::Text(needle)) => search_slice(
            items,
            limits,
            |a, b| a.as_str().cmp(b.as_str()),
            |a, b| text_cmp_work(a.as_str(), b.as_str()),
            |item| item.as_str().cmp(needle),
            |item| text_cmp_work(item.as_str(), needle),
        ),
        (list, target) => Err(SearchError::new(
            SearchErrorKind::TypeMismatch,
            format!(
                "cannot search {:?} list with {:?} target",
                list.kind(),
                target.kind()
            ),
            None,
        )),
    }
}

pub fn search_sorted(
    list: &TypedSortedList,
    target: SearchTarget<'_>,
    limits: SearchLimits,
) -> Result<SearchOutcome, SearchError> {
    search_sorted_with_work(list, target, limits).map(|(outcome, _)| outcome)
}
