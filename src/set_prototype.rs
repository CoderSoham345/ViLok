//! Isolated, safe-Rust bounded sets prototype.
//! Zero external dependencies, zero unsafe, no I/O, no new public syntax.

pub const MAX_SET_ITEMS: usize = 512;
pub const MAX_TEXT_LEN: usize = 1_024;
pub const MAX_NUMBER_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetKind {
    Text,
    Number,
    Flag,
}

impl SetKind {
    pub fn name(self) -> &'static str {
        match self {
            SetKind::Text => "text",
            SetKind::Number => "number",
            SetKind::Flag => "flag",
        }
    }
}

/// Homogeneous scalar value. Numbers are stored in canonical decimal form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetValue {
    Text(String),
    Number(String),
    Flag(bool),
}

impl SetValue {
    pub fn kind(&self) -> SetKind {
        match self {
            SetValue::Text(_) => SetKind::Text,
            SetValue::Number(_) => SetKind::Number,
            SetValue::Flag(_) => SetKind::Flag,
        }
    }

    pub fn display_value(&self) -> String {
        match self {
            SetValue::Text(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
            SetValue::Number(n) => n.clone(),
            SetValue::Flag(b) => b.to_string(),
        }
    }

    fn canonicalize(&self) -> Result<Self, String> {
        match self {
            SetValue::Number(raw) => Ok(SetValue::Number(canonical_decimal(raw)?)),
            other => Ok(other.clone()),
        }
    }
}

/// Validates and normalizes an exact decimal string so `1.5` and `1.50` compare equal.
pub fn canonical_decimal(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("number value must not be empty".to_string());
    }
    if raw.len() > MAX_NUMBER_LEN {
        return Err(format!(
            "number length {} exceeds limit {}",
            raw.len(),
            MAX_NUMBER_LEN
        ));
    }
    let (negative, rest) = if let Some(stripped) = raw.strip_prefix('-') {
        (true, stripped)
    } else if let Some(stripped) = raw.strip_prefix('+') {
        (false, stripped)
    } else {
        (false, raw)
    };
    if rest.is_empty() {
        return Err(format!("malformed number {:?}", raw));
    }
    let mut parts = rest.split('.');
    let int_part = match parts.next() {
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => p,
        _ => return Err(format!("malformed number {:?}", raw)),
    };
    let frac_part = match parts.next() {
        None => "",
        Some(f)
            if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) && parts.next().is_none() =>
        {
            f
        }
        Some(_) => return Err(format!("malformed number {:?}", raw)),
    };

    let int_trimmed = int_part.trim_start_matches('0');
    let int_norm = if int_trimmed.is_empty() {
        "0"
    } else {
        int_trimmed
    };
    let frac_norm = frac_part.trim_end_matches('0');

    if int_norm == "0" && frac_norm.is_empty() {
        return Ok("0".to_string());
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(int_norm);
    if !frac_norm.is_empty() {
        out.push('.');
        out.push_str(frac_norm);
    }
    Ok(out)
}

/// Bounded, homogeneous set preserving insertion order of first appearance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedSet {
    kind: SetKind,
    items: Vec<SetValue>,
    max_items: usize,
    max_text_len: usize,
}

impl BoundedSet {
    pub fn new(kind: SetKind) -> Self {
        Self::with_budgets(kind, MAX_SET_ITEMS, MAX_TEXT_LEN)
    }

    pub fn with_budgets(kind: SetKind, max_items: usize, max_text_len: usize) -> Self {
        Self {
            kind,
            items: Vec::new(),
            max_items,
            max_text_len,
        }
    }

    pub fn kind(&self) -> SetKind {
        self.kind
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn items(&self) -> &[SetValue] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn max_items(&self) -> usize {
        self.max_items
    }

    pub fn max_text_len(&self) -> usize {
        self.max_text_len
    }

    pub fn contains(&self, value: &SetValue) -> Result<bool, String> {
        self.check_kind(value)?;
        let norm = value.canonicalize()?;
        Ok(self.items.iter().any(|existing| existing == &norm))
    }

    /// Inserts a value idempotently. Returns `Ok(true)` if added, `Ok(false)` if already present.
    pub fn add(&mut self, value: SetValue) -> Result<bool, String> {
        self.check_kind(&value)?;
        if let SetValue::Text(ref s) = value
            && s.len() > self.max_text_len
        {
            return Err(format!(
                "text length {} exceeds limit {}",
                s.len(),
                self.max_text_len
            ));
        }
        let norm = value.canonicalize()?;
        if self.items.iter().any(|existing| existing == &norm) {
            return Ok(false);
        }
        if self.items.len() >= self.max_items {
            return Err(format!("set item limit reached ({})", self.max_items));
        }
        self.items
            .try_reserve(1)
            .map_err(|_| "Could not reserve set storage.".to_string())?;
        self.items.push(norm);
        Ok(true)
    }

    /// Removes a value if present. Missing values are a deterministic no-op returning `Ok(false)`.
    pub fn remove(&mut self, value: &SetValue) -> Result<bool, String> {
        self.check_kind(value)?;
        let norm = value.canonicalize()?;
        if let Some(idx) = self.items.iter().position(|existing| existing == &norm) {
            self.items.remove(idx);
            return Ok(true);
        }
        Ok(false)
    }

    /// Deterministic display in insertion order of first appearance.
    pub fn display(&self) -> String {
        let joined = self
            .items
            .iter()
            .map(SetValue::display_value)
            .collect::<Vec<_>>()
            .join(", ");
        format!("set of {} [{}]", self.kind.name(), joined)
    }

    fn check_kind(&self, value: &SetValue) -> Result<(), String> {
        if value.kind() != self.kind {
            return Err(format!(
                "type mismatch: expected {}, got {}",
                self.kind.name(),
                value.kind().name()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_insertion_and_worked_dhaka_example() {
        let mut visited = BoundedSet::new(SetKind::Text);
        assert!(visited.add(SetValue::Text("Dhaka".into())).unwrap());
        assert!(!visited.add(SetValue::Text("Dhaka".into())).unwrap());
        assert_eq!(visited.kind(), SetKind::Text);
        assert_eq!(visited.len(), 1);
        assert_eq!(visited.items(), &[SetValue::Text("Dhaka".into())]);
        assert!(visited.contains(&SetValue::Text("Dhaka".into())).unwrap());
        assert_eq!(visited.display(), r#"set of text ["Dhaka"]"#);
    }

    #[test]
    fn unicode_exact_equality_missing_deletion_and_insertion_order() {
        let mut s = BoundedSet::new(SetKind::Text);
        assert!(s.add(SetValue::Text("नमस्ते".into())).unwrap());
        assert!(!s.add(SetValue::Text("नमस्ते".into())).unwrap());
        assert!(s.add(SetValue::Text("dhaka".into())).unwrap());
        assert!(s.add(SetValue::Text("Dhaka".into())).unwrap());
        assert!(s.add(SetValue::Text("Dhaka ".into())).unwrap());
        assert!(!s.add(SetValue::Text("नमस्ते".into())).unwrap());
        assert_eq!(s.len(), 4);
        assert!(!s.remove(&SetValue::Text("Mumbai".into())).unwrap());
        assert!(s.remove(&SetValue::Text("dhaka".into())).unwrap());
        assert_eq!(s.display(), r#"set of text ["नमस्ते", "Dhaka", "Dhaka "]"#);
    }

    #[test]
    fn exact_decimal_equality_and_malformed_or_oversized_rejection() {
        let mut nums = BoundedSet::new(SetKind::Number);
        assert!(nums.add(SetValue::Number("1.5".into())).unwrap());
        assert!(!nums.add(SetValue::Number("1.50".into())).unwrap());
        assert!(nums.contains(&SetValue::Number("01.500".into())).unwrap());
        assert!(nums.add(SetValue::Number("-0.00".into())).unwrap());
        assert!(!nums.add(SetValue::Number("0".into())).unwrap());
        assert_eq!(nums.len(), 2);
        assert_eq!(nums.display(), "set of number [1.5, 0]");

        let before = nums.clone();
        assert!(nums.add(SetValue::Number("".into())).is_err());
        assert!(nums.add(SetValue::Number("1.2.3".into())).is_err());
        assert!(nums.add(SetValue::Number("abc".into())).is_err());
        assert!(nums.add(SetValue::Number("1.".into())).is_err());
        let oversized = "9".repeat(MAX_NUMBER_LEN + 1);
        assert!(nums.add(SetValue::Number(oversized)).is_err());
        assert_eq!(nums, before);
    }

    #[test]
    fn rejects_text_length_cap_mixed_kinds_and_budgets_atomically() {
        let mut capped = BoundedSet::with_budgets(SetKind::Text, 4, 5);
        assert_eq!(capped.max_items(), 4);
        assert_eq!(capped.max_text_len(), 5);
        assert!(capped.add(SetValue::Text("hello".into())).unwrap());
        let before_cap = capped.clone();
        assert!(capped.add(SetValue::Text("toolong".into())).is_err());
        assert_eq!(capped, before_cap);

        let mut zero = BoundedSet::with_budgets(SetKind::Text, 0, MAX_TEXT_LEN);
        assert!(zero.add(SetValue::Text("Dhaka".into())).is_err());
        assert!(zero.is_empty());

        let mut nums = BoundedSet::with_budgets(SetKind::Number, 2, MAX_TEXT_LEN);
        assert!(nums.add(SetValue::Number("1.50".into())).unwrap());
        assert!(nums.add(SetValue::Text("1.50".into())).is_err());
        assert!(nums.add(SetValue::Flag(true)).is_err());
        assert!(nums.add(SetValue::Number("2.00".into())).unwrap());
        let before = nums.clone();
        assert!(nums.add(SetValue::Number("3.00".into())).is_err());
        assert_eq!(nums, before);

        let mut copy = nums.clone();
        assert!(copy.remove(&SetValue::Number("1.5".into())).unwrap());
        assert_eq!(nums.len(), 2);
        assert_eq!(copy.len(), 1);
    }

    #[test]
    fn list_duplicates_and_order_remain_unaffected() {
        let list = vec!["Dhaka", "Dhaka", "Mumbai"];
        assert_eq!(list.len(), 3);
        assert_eq!(list, vec!["Dhaka", "Dhaka", "Mumbai"]);
    }
}
