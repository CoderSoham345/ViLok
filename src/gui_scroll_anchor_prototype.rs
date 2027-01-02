//! Proposal only: bounded, headless variable-height scroll anchoring.
use std::collections::BTreeMap;

pub const MAX_ITEMS: usize = 4096;
pub const MAX_VIEWPORT: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measurement {
    pub key: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub key: u32,
    pub offset: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    pub top: u32,
    pub content_height: u32,
    pub anchor: Option<Anchor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooManyItems,
    ViewportTooLarge,
    DuplicateKey(u32),
    HeightOverflow,
}

struct Layout {
    by_key: BTreeMap<u32, (u32, u32)>,
    total: u32,
}

impl Layout {
    fn new(items: &[Measurement], viewport: u32) -> Result<Self, Error> {
        if items.len() > MAX_ITEMS {
            return Err(Error::TooManyItems);
        }
        if viewport > MAX_VIEWPORT {
            return Err(Error::ViewportTooLarge);
        }
        let mut by_key = BTreeMap::new();
        let mut total = 0_u32;
        for item in items {
            if by_key.insert(item.key, (total, item.height)).is_some() {
                return Err(Error::DuplicateKey(item.key));
            }
            total = total
                .checked_add(item.height)
                .ok_or(Error::HeightOverflow)?;
        }
        Ok(Self { by_key, total })
    }

    fn state(&self, items: &[Measurement], viewport: u32, requested: u32) -> Scroll {
        let top = if viewport == 0 {
            0
        } else {
            requested.min(self.total.saturating_sub(viewport))
        };
        let anchor = if viewport == 0 {
            None
        } else {
            items.iter().find_map(|item| {
                let &(start, height) = self.by_key.get(&item.key)?;
                if height != 0 && top >= start && top - start < height {
                    Some(Anchor {
                        key: item.key,
                        offset: top - start,
                    })
                } else {
                    None
                }
            })
        };
        Scroll {
            top,
            content_height: self.total,
            anchor,
        }
    }

    fn position(&self, key: u32, offset: u32) -> Option<u32> {
        let &(start, height) = self.by_key.get(&key)?;
        if height == 0 {
            return None;
        }
        // The checked layout sum guarantees this addition cannot overflow.
        start.checked_add(offset.min(height - 1))
    }
}

/// Construct a clamped scroll state from measured items and a requested top.
pub fn scroll(items: &[Measurement], viewport: u32, requested: u32) -> Result<Scroll, Error> {
    let layout = Layout::new(items, viewport)?;
    Ok(layout.state(items, viewport, requested))
}

/// Keep the first visible nonempty item and its within-item offset following a
/// layout change. If it disappears, align the nearest surviving old successor
/// (then predecessor) to the viewport top; otherwise preserve the old top.
pub fn reanchor(
    before: &[Measurement],
    before_viewport: u32,
    before_top: u32,
    after: &[Measurement],
    after_viewport: u32,
) -> Result<Scroll, Error> {
    let old = Layout::new(before, before_viewport)?;
    let new = Layout::new(after, after_viewport)?;
    let previous = old.state(before, before_viewport, before_top);
    let desired = previous
        .anchor
        .and_then(|anchor| {
            new.position(anchor.key, anchor.offset).or_else(|| {
                let index = before.iter().position(|item| item.key == anchor.key)?;
                before[index + 1..]
                    .iter()
                    .chain(before[..index].iter().rev())
                    .find_map(|item| new.position(item.key, 0))
            })
        })
        .unwrap_or(previous.top);
    Ok(new.state(after, after_viewport, desired))
}
