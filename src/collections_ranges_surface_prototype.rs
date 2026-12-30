#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "list_pair_prototype.rs"]
pub mod list_pair_proto;
#[allow(dead_code)]
#[path = "range_prototype.rs"]
pub mod range_proto;

pub use list_pair_proto::{PairLimits, TypedList, ValueKind, enumerate_list, zip_lists};
pub use range_proto::{BoundKind, BoundedRange, RangeLimits};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceErrorKind {
    ItemLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceError {
    pub kind: SurfaceErrorKind,
    pub message: String,
}

impl SurfaceError {
    fn new(kind: SurfaceErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedBudget {
    pub max_items: usize,
    pub max_steps: usize,
    pub used_items: usize,
    pub used_steps: usize,
}

impl SharedBudget {
    pub fn new(max_items: usize, max_steps: usize) -> Self {
        Self {
            max_items,
            max_steps,
            used_items: 0,
            used_steps: 0,
        }
    }
    pub fn charge(&mut self, items: usize, steps: usize) -> Result<(), SurfaceError> {
        let ni = self.used_items.checked_add(items).ok_or_else(|| {
            SurfaceError::new(SurfaceErrorKind::ItemLimitExceeded, "item budget overflow")
        })?;
        if ni > self.max_items {
            return Err(SurfaceError::new(
                SurfaceErrorKind::ItemLimitExceeded,
                format!("exceeded max_items ({})", self.max_items),
            ));
        }
        let ns = self.used_steps.checked_add(steps).ok_or_else(|| {
            SurfaceError::new(SurfaceErrorKind::StepLimitExceeded, "step budget overflow")
        })?;
        if ns > self.max_steps {
            return Err(SurfaceError::new(
                SurfaceErrorKind::StepLimitExceeded,
                format!("exceeded max_steps ({})", self.max_steps),
            ));
        }
        self.used_items = ni;
        self.used_steps = ns;
        Ok(())
    }
    pub fn remaining_items(&self) -> usize {
        self.max_items.saturating_sub(self.used_items)
    }
    pub fn remaining_steps(&self) -> usize {
        self.max_steps.saturating_sub(self.used_steps)
    }
}

pub fn range_descriptor_len(
    r: &BoundedRange,
    budget: &mut SharedBudget,
) -> Result<u128, SurfaceError> {
    budget.charge(0, 1)?;
    Ok(r.len())
}

/// Charges both item allocations and step work atomically against the shared budget.
pub fn charge_operation(
    items: usize,
    steps: usize,
    budget: &mut SharedBudget,
) -> Result<(), SurfaceError> {
    budget.charge(items, steps)
}
