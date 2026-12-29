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
//! - **Exact numeric (`ExactDecimal`)**: Base-10 exact comparison after scale
//!   alignment (e.g., `1.5` equals `1.50`, and `-0` equals `0`). Scale alignment
//!   uses checked `i128` multiplication and reports `ArithmeticOverflow` on overflow.
//! - **Text (`String` / `str`)**: Exact, case-sensitive Unicode scalar / UTF-8
//!   lexicographical order (`str::cmp`), with no implicit Unicode normalization.
//! - **Explicit sortedness contract**: Inputs must be sorted in non-decreasing
//!   (ascending) order (`item[i - 1] <= item[i]`). Sortedness is validated upfront
//!   under the shared step budget so unsorted inputs always fail deterministically
//!   with `SearchErrorKind::UnsortedInput` and the 1-based offending index.
//! - **Duplicate & absent semantics**: Matches return 1-based `first_position`,
//!   `last_position`, and `count`. Absent values return `NotFound` with the 1-based
//!   `insertion_position` in `1..=(len + 1)`.

use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactDecimal {
    pub unscaled: i128,
    pub scale: u32,
}

impl ExactDecimal {
    pub const fn new(unscaled: i128, scale: u32) -> Self {
        Self { unscaled, scale }
    }

    pub fn normalize(mut self) -> Self {
        if self.unscaled == 0 {
            self.scale = 0;
            return self;
        }
        while self.scale > 0 && self.unscaled % 10 == 0 {
            self.unscaled /= 10;
            self.scale -= 1;
        }
        self
    }

    pub fn cmp_exact(self, other: Self) -> Result<Ordering, SearchError> {
        let a = self.normalize();
        let b = other.normalize();
        let (mut x, mut sx) = (a.unscaled, a.scale);
        let (mut y, mut sy) = (b.unscaled, b.scale);
        while sx < sy {
            x = x.checked_mul(10).ok_or_else(|| {
                SearchError::new(
                    SearchErrorKind::ArithmeticOverflow,
                    "decimal alignment overflow",
                    None,
                )
            })?;
            sx += 1;
        }
        while sy < sx {
            y = y.checked_mul(10).ok_or_else(|| {
                SearchError::new(
                    SearchErrorKind::ArithmeticOverflow,
                    "decimal alignment overflow",
                    None,
                )
            })?;
            sy += 1;
        }
        Ok(x.cmp(&y))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Number,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedSortedList {
    Numbers(Vec<ExactDecimal>),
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
    Number(ExactDecimal),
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

fn tick_step(steps: &mut usize, max_steps: usize) -> Result<(), SearchError> {
    *steps = steps.checked_add(1).ok_or_else(|| {
        SearchError::new(
            SearchErrorKind::StepLimitExceeded,
            "search step counter overflow",
            None,
        )
    })?;
    if *steps > max_steps {
        return Err(SearchError::new(
            SearchErrorKind::StepLimitExceeded,
            format!("search exceeded max_steps ({max_steps})"),
            None,
        ));
    }
    Ok(())
}

fn search_slice<T, F>(
    items: &[T],
    limits: SearchLimits,
    mut cmp_items: F,
    mut cmp_target: impl FnMut(&T) -> Result<Ordering, SearchError>,
) -> Result<SearchOutcome, SearchError>
where
    F: FnMut(&T, &T) -> Result<Ordering, SearchError>,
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
        tick_step(&mut steps, limits.max_steps)?;
        if cmp_items(&items[idx - 1], &items[idx])? == Ordering::Greater {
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
        return Ok(SearchOutcome::NotFound {
            insertion_position: 1,
        });
    }

    // Lower bound: first index where items[idx] >= target.
    let mut low = 0usize;
    let mut high = items.len();
    while low < high {
        tick_step(&mut steps, limits.max_steps)?;
        let mid = low + (high - low) / 2;
        if cmp_target(&items[mid])? == Ordering::Less {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    let lower = low;

    if lower == items.len() || cmp_target(&items[lower])? != Ordering::Equal {
        if lower < items.len() {
            tick_step(&mut steps, limits.max_steps)?;
        }
        let insertion_position = lower.checked_add(1).ok_or_else(|| {
            SearchError::new(
                SearchErrorKind::ArithmeticOverflow,
                "insertion position overflow",
                None,
            )
        })?;
        return Ok(SearchOutcome::NotFound { insertion_position });
    }
    tick_step(&mut steps, limits.max_steps)?;

    // Upper bound: first index where items[idx] > target.
    let mut u_low = lower + 1;
    let mut u_high = items.len();
    while u_low < u_high {
        tick_step(&mut steps, limits.max_steps)?;
        let mid = u_low + (u_high - u_low) / 2;
        if cmp_target(&items[mid])? != Ordering::Greater {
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

    Ok(SearchOutcome::Found(SearchMatch {
        first_position,
        last_position,
        count,
    }))
}

pub fn search_sorted(
    list: &TypedSortedList,
    target: SearchTarget<'_>,
    limits: SearchLimits,
) -> Result<SearchOutcome, SearchError> {
    match (list, target) {
        (TypedSortedList::Numbers(items), SearchTarget::Number(needle)) => search_slice(
            items,
            limits,
            |a, b| a.cmp_exact(*b),
            |item| item.cmp_exact(needle),
        ),
        (TypedSortedList::Texts(items), SearchTarget::Text(needle)) => search_slice(
            items,
            limits,
            |a, b| Ok(a.as_str().cmp(b.as_str())),
            |item| Ok(item.as_str().cmp(needle)),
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
