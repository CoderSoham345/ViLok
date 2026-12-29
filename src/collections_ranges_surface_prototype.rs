#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeDesc {
    pub start: i128,
    pub end_exclusive: i128,
    pub step: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionErrorKind {
    LengthMismatch,
    InvalidStep,
    InvalidBounds,
    UnsortedInput,
    ItemLimitExceeded,
    StepLimitExceeded,
    AllocLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionError {
    pub kind: CollectionErrorKind,
    pub message: String,
}

impl CollectionError {
    fn new(kind: CollectionErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            CollectionErrorKind::ItemLimitExceeded
                | CollectionErrorKind::StepLimitExceeded
                | CollectionErrorKind::AllocLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub max_items: usize,
    pub max_steps: usize,
    pub max_alloc_bytes: usize,
    pub used_items: usize,
    pub used_steps: usize,
    pub used_alloc_bytes: usize,
}

impl Budget {
    pub fn new(max_items: usize, max_steps: usize, max_alloc_bytes: usize) -> Self {
        Self {
            max_items,
            max_steps,
            max_alloc_bytes,
            used_items: 0,
            used_steps: 0,
            used_alloc_bytes: 0,
        }
    }
    fn charge_step(&mut self, n: usize) -> Result<(), CollectionError> {
        let next = self.used_steps.checked_add(n).ok_or_else(|| {
            CollectionError::new(
                CollectionErrorKind::StepLimitExceeded,
                "step budget overflow",
            )
        })?;
        if next > self.max_steps {
            return Err(CollectionError::new(
                CollectionErrorKind::StepLimitExceeded,
                format!("exceeded max_steps ({})", self.max_steps),
            ));
        }
        self.used_steps = next;
        Ok(())
    }
    fn charge_items(&mut self, n: usize, elem_bytes: usize) -> Result<(), CollectionError> {
        let next_i = self.used_items.checked_add(n).ok_or_else(|| {
            CollectionError::new(
                CollectionErrorKind::ItemLimitExceeded,
                "item budget overflow",
            )
        })?;
        if next_i > self.max_items {
            return Err(CollectionError::new(
                CollectionErrorKind::ItemLimitExceeded,
                format!("exceeded max_items ({})", self.max_items),
            ));
        }
        let add_b = n.checked_mul(elem_bytes).ok_or_else(|| {
            CollectionError::new(
                CollectionErrorKind::AllocLimitExceeded,
                "alloc budget overflow",
            )
        })?;
        let next_b = self.used_alloc_bytes.checked_add(add_b).ok_or_else(|| {
            CollectionError::new(
                CollectionErrorKind::AllocLimitExceeded,
                "alloc budget overflow",
            )
        })?;
        if next_b > self.max_alloc_bytes {
            return Err(CollectionError::new(
                CollectionErrorKind::AllocLimitExceeded,
                format!("exceeded max_alloc_bytes ({})", self.max_alloc_bytes),
            ));
        }
        self.used_items = next_i;
        self.used_alloc_bytes = next_b;
        Ok(())
    }
}

pub fn range_len(r: RangeDesc) -> Result<u128, CollectionError> {
    if r.step == 0 {
        return Err(CollectionError::new(
            CollectionErrorKind::InvalidStep,
            "range step cannot be zero",
        ));
    }
    if r.step > 0 {
        if r.start >= r.end_exclusive {
            return Ok(0);
        }
        let span = (r.end_exclusive as i128)
            .checked_sub(r.start)
            .ok_or_else(|| {
                CollectionError::new(CollectionErrorKind::InvalidBounds, "range span overflow")
            })?;
        let s = r.step as u128;
        Ok((span as u128).div_ceil(s))
    } else {
        if r.start <= r.end_exclusive {
            return Ok(0);
        }
        let span = r.start.checked_sub(r.end_exclusive).ok_or_else(|| {
            CollectionError::new(CollectionErrorKind::InvalidBounds, "range span overflow")
        })?;
        let s = r.step.unsigned_abs();
        Ok((span as u128).div_ceil(s))
    }
}

pub fn slice_range(
    r: RangeDesc,
    offset: usize,
    count: usize,
) -> Result<RangeDesc, CollectionError> {
    let total = range_len(r)?;
    if (offset as u128) > total {
        return Err(CollectionError::new(
            CollectionErrorKind::InvalidBounds,
            "slice offset out of bounds",
        ));
    }
    let avail = total - (offset as u128);
    let take = (count as u128).min(avail);
    let start = r
        .start
        .checked_add((offset as i128).checked_mul(r.step).ok_or_else(|| {
            CollectionError::new(CollectionErrorKind::InvalidBounds, "slice start overflow")
        })?)
        .ok_or_else(|| {
            CollectionError::new(CollectionErrorKind::InvalidBounds, "slice start overflow")
        })?;
    let end_exclusive = start
        .checked_add((take as i128).checked_mul(r.step).ok_or_else(|| {
            CollectionError::new(CollectionErrorKind::InvalidBounds, "slice end overflow")
        })?)
        .ok_or_else(|| {
            CollectionError::new(CollectionErrorKind::InvalidBounds, "slice end overflow")
        })?;
    Ok(RangeDesc {
        start,
        end_exclusive,
        step: r.step,
    })
}

pub fn traverse_range(r: RangeDesc, budget: &mut Budget) -> Result<Vec<i128>, CollectionError> {
    let len_u128 = range_len(r)?;
    let len = usize::try_from(len_u128).map_err(|_| {
        CollectionError::new(
            CollectionErrorKind::ItemLimitExceeded,
            "range too large to materialize",
        )
    })?;
    budget.charge_items(len, std::mem::size_of::<i128>())?;
    let mut out = Vec::new();
    out.try_reserve_exact(len).map_err(|_| {
        CollectionError::new(CollectionErrorKind::AllocLimitExceeded, "allocation failed")
    })?;
    let mut cur = r.start;
    for _ in 0..len {
        budget.charge_step(1)?;
        out.push(cur);
        cur = cur.saturating_add(r.step);
    }
    Ok(out)
}

pub fn zip_exact<A: Clone, B: Clone>(
    a: &[A],
    b: &[B],
    budget: &mut Budget,
) -> Result<Vec<(A, B)>, CollectionError> {
    if a.len() != b.len() {
        return Err(CollectionError::new(
            CollectionErrorKind::LengthMismatch,
            format!("zip length mismatch: {} vs {}", a.len(), b.len()),
        ));
    }
    budget.charge_items(a.len(), std::mem::size_of::<(A, B)>())?;
    let mut out = Vec::new();
    out.try_reserve_exact(a.len()).map_err(|_| {
        CollectionError::new(CollectionErrorKind::AllocLimitExceeded, "allocation failed")
    })?;
    for (x, y) in a.iter().zip(b.iter()) {
        budget.charge_step(1)?;
        out.push((x.clone(), y.clone()));
    }
    Ok(out)
}

pub fn enumerate_one_based<T: Clone>(
    items: &[T],
    budget: &mut Budget,
) -> Result<Vec<(i128, T)>, CollectionError> {
    budget.charge_items(items.len(), std::mem::size_of::<(i128, T)>())?;
    let mut out = Vec::new();
    out.try_reserve_exact(items.len()).map_err(|_| {
        CollectionError::new(CollectionErrorKind::AllocLimitExceeded, "allocation failed")
    })?;
    for (idx, item) in items.iter().enumerate() {
        budget.charge_step(1)?;
        out.push(((idx as i128) + 1, item.clone()));
    }
    Ok(out)
}

pub fn stable_partition<T: Clone, F: Fn(&T) -> bool>(
    items: &[T],
    pred: F,
    budget: &mut Budget,
) -> Result<(Vec<T>, Vec<T>), CollectionError> {
    budget.charge_items(items.len(), std::mem::size_of::<T>())?;
    let mut yes = Vec::new();
    let mut no = Vec::new();
    for item in items {
        budget.charge_step(1)?;
        if pred(item) {
            yes.push(item.clone());
        } else {
            no.push(item.clone());
        }
    }
    Ok((yes, no))
}

pub fn sorted_binary_search<T: Ord>(
    items: &[T],
    target: &T,
    budget: &mut Budget,
) -> Result<Option<usize>, CollectionError> {
    for pair in items.windows(2) {
        budget.charge_step(1)?;
        if pair[0] > pair[1] {
            return Err(CollectionError::new(
                CollectionErrorKind::UnsortedInput,
                "input list must be sorted in non-decreasing order",
            ));
        }
    }
    let mut lo = 0usize;
    let mut hi = items.len();
    while lo < hi {
        budget.charge_step(1)?;
        let mid = lo + (hi - lo) / 2;
        match items[mid].cmp(target) {
            std::cmp::Ordering::Equal => return Ok(Some(mid)),
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    Ok(None)
}
