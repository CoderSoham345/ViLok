//! Isolated, safe-Rust bounded algebra for ordered scalar sets (#269).
//! Zero external dependencies, zero unsafe, no I/O, no new public syntax.

use crate::set_prototype::BoundedSet;

fn check_compatible(lhs: &BoundedSet, rhs: &BoundedSet) -> Result<(), String> {
    if lhs.kind() != rhs.kind() {
        return Err(format!(
            "cannot combine set of {} with set of {}",
            lhs.kind().name(),
            rhs.kind().name()
        ));
    }
    Ok(())
}

/// Return a new ordered set containing all unique elements from `lhs` followed by `rhs`.
/// Preserves `lhs` insertion order, then `rhs` insertion order, and enforces `lhs.limits()`.
pub fn union(lhs: &BoundedSet, rhs: &BoundedSet) -> Result<BoundedSet, String> {
    check_compatible(lhs, rhs)?;
    let mut out = BoundedSet::new(lhs.kind());
    for item in lhs.items() {
        out.add(item.clone())?;
    }
    for item in rhs.items() {
        out.add(item.clone())?;
    }
    Ok(out)
}

/// Return a new ordered set containing elements present in both `lhs` and `rhs`,
/// preserving `lhs` insertion order.
pub fn intersection(lhs: &BoundedSet, rhs: &BoundedSet) -> Result<BoundedSet, String> {
    check_compatible(lhs, rhs)?;
    let mut out = BoundedSet::new(lhs.kind());
    for item in lhs.items() {
        if rhs.contains(item)? {
            out.add(item.clone())?;
        }
    }
    Ok(out)
}

/// Return a new ordered set containing elements in `lhs` that are not in `rhs`,
/// preserving `lhs` insertion order.
pub fn difference(lhs: &BoundedSet, rhs: &BoundedSet) -> Result<BoundedSet, String> {
    check_compatible(lhs, rhs)?;
    let mut out = BoundedSet::new(lhs.kind());
    for item in lhs.items() {
        if !rhs.contains(item)? {
            out.add(item.clone())?;
        }
    }
    Ok(out)
}
