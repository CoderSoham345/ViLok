//! Literal, case-insensitive text search with UTF-16 browser selection offsets.

/// The direction of a Find bar navigation step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

/// A literal match in editor text. Offsets use UTF-16 code units for browser
/// textarea selections; `line` is one-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: u32,
    pub end: u32,
    pub line: usize,
}

/// The selected match and its position among all matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub index: usize,
    pub total: usize,
    pub start: u32,
    pub end: u32,
    pub line: usize,
}

impl Selection {
    /// Compact status text suitable for the Find bar live region.
    pub fn label(&self) -> String {
        format!("{} of {} · Line {}", self.index + 1, self.total, self.line)
    }
}

/// Status text when a non-empty query has no matches.
pub const NO_MATCHES: &str = "No matches";

fn match_end_units(text: &str, start: usize, needle: &str) -> Option<u32> {
    let mut compared = 0usize;
    let mut end_units = 0u32;
    for ch in text[start..].chars() {
        for lower in ch.to_lowercase() {
            let mut encoded = [0u8; 4];
            let bytes = lower.encode_utf8(&mut encoded).as_bytes();
            if compared + bytes.len() > needle.len()
                || &needle.as_bytes()[compared..compared + bytes.len()] != bytes
            {
                return None;
            }
            compared += bytes.len();
        }
        end_units += ch.len_utf16() as u32;
        if compared == needle.len() {
            return Some(end_units);
        }
    }
    None
}

/// Find every overlapping literal match of `query` in `text`.
///
/// Matching mirrors the playground's existing semantics: each candidate start
/// is at a character boundary and is lowercased character by character until
/// its lowercased byte length reaches the lowercased query length, then the
/// lowercased strings must be equal. Matches may overlap because every
/// character boundary is tested as a candidate start.
pub fn matches(text: &str, query: &str) -> Vec<Match> {
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let needle = query.to_lowercase();
    let mut found = Vec::new();
    let mut units = 0u32;
    let mut line = 1usize;
    for (byte, ch) in text.char_indices() {
        if let Some(end) = match_end_units(text, byte, &needle) {
            found.push(Match {
                start: units,
                end: units + end,
                line,
            });
        }
        units += ch.len_utf16() as u32;
        if ch == '\n' {
            line += 1;
        }
    }
    found
}

/// Choose the next or previous match relative to the active match start.
///
/// A missing or stale active offset is treated as no active match: `Next`
/// selects the first match and `Previous` selects the last.
pub fn navigate(
    matches: &[Match],
    current: Option<u32>,
    direction: Direction,
) -> Option<Selection> {
    if matches.is_empty() {
        return None;
    }
    let total = matches.len();
    let index =
        match current.and_then(|start| matches.binary_search_by_key(&start, |m| m.start).ok()) {
            Some(index) => match direction {
                Direction::Next => (index + 1) % total,
                Direction::Previous => (index + total - 1) % total,
            },
            None => match direction {
                Direction::Next => 0,
                Direction::Previous => total - 1,
            },
        };
    let found = matches[index];
    Some(Selection {
        index,
        total,
        start: found.start,
        end: found.end,
        line: found.line,
    })
}
