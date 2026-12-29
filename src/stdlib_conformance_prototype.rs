#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConformanceErrorKind {
    InvalidInput,
    InvalidDate,
    DivisionByZero,
    Overflow,
    ItemLimitExceeded,
    StepLimitExceeded,
    AllocLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConformanceError {
    pub kind: ConformanceErrorKind,
    pub message: String,
}

impl ConformanceError {
    fn new(kind: ConformanceErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            ConformanceErrorKind::Overflow
                | ConformanceErrorKind::ItemLimitExceeded
                | ConformanceErrorKind::StepLimitExceeded
                | ConformanceErrorKind::AllocLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedBudget {
    pub max_items: usize,
    pub max_steps: usize,
    pub max_alloc_bytes: usize,
    pub used_items: usize,
    pub used_steps: usize,
    pub used_alloc_bytes: usize,
}

impl SharedBudget {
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
    pub fn charge(
        &mut self,
        items: usize,
        steps: usize,
        bytes: usize,
    ) -> Result<(), ConformanceError> {
        let ni = self.used_items.checked_add(items).ok_or_else(|| {
            ConformanceError::new(
                ConformanceErrorKind::ItemLimitExceeded,
                "item budget overflow",
            )
        })?;
        if ni > self.max_items {
            return Err(ConformanceError::new(
                ConformanceErrorKind::ItemLimitExceeded,
                format!("exceeded max_items ({})", self.max_items),
            ));
        }
        let ns = self.used_steps.checked_add(steps).ok_or_else(|| {
            ConformanceError::new(
                ConformanceErrorKind::StepLimitExceeded,
                "step budget overflow",
            )
        })?;
        if ns > self.max_steps {
            return Err(ConformanceError::new(
                ConformanceErrorKind::StepLimitExceeded,
                format!("exceeded max_steps ({})", self.max_steps),
            ));
        }
        let nb = self.used_alloc_bytes.checked_add(bytes).ok_or_else(|| {
            ConformanceError::new(
                ConformanceErrorKind::AllocLimitExceeded,
                "alloc budget overflow",
            )
        })?;
        if nb > self.max_alloc_bytes {
            return Err(ConformanceError::new(
                ConformanceErrorKind::AllocLimitExceeded,
                format!("exceeded max_alloc_bytes ({})", self.max_alloc_bytes),
            ));
        }
        self.used_items = ni;
        self.used_steps = ns;
        self.used_alloc_bytes = nb;
        Ok(())
    }
}

pub fn csv_roundtrip_row(
    fields: &[&str],
    budget: &mut SharedBudget,
) -> Result<String, ConformanceError> {
    budget.charge(fields.len(), fields.len().max(1), 0)?;
    let mut out = String::new();
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let needs_quote = f.contains(',') || f.contains('"') || f.contains('\n');
        let add = f.len() + usize::from(needs_quote) * 2;
        budget.charge(0, 1, add)?;
        if needs_quote {
            out.push('"');
            for ch in f.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        } else {
            out.push_str(f);
        }
    }
    Ok(out)
}

pub fn exact_div_scaled(
    num: i128,
    den: i128,
    budget: &mut SharedBudget,
) -> Result<i128, ConformanceError> {
    budget.charge(0, 1, 0)?;
    if den == 0 {
        return Err(ConformanceError::new(
            ConformanceErrorKind::DivisionByZero,
            "division by zero",
        ));
    }
    num.checked_div(den)
        .ok_or_else(|| ConformanceError::new(ConformanceErrorKind::Overflow, "division overflow"))
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn validate_date(
    year: i32,
    month: u8,
    day: u8,
    budget: &mut SharedBudget,
) -> Result<(i32, u8, u8), ConformanceError> {
    budget.charge(0, 1, 0)?;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => {
            return Err(ConformanceError::new(
                ConformanceErrorKind::InvalidDate,
                format!("invalid month {month}"),
            ));
        }
    };
    if day == 0 || day > max_day {
        return Err(ConformanceError::new(
            ConformanceErrorKind::InvalidDate,
            format!("invalid date {year}-{month:02}-{day:02}"),
        ));
    }
    Ok((year, month, day))
}

pub fn check_unicode_nonempty(
    s: &str,
    budget: &mut SharedBudget,
) -> Result<usize, ConformanceError> {
    budget.charge(0, 1, s.len())?;
    let chars = s.chars().count();
    if chars == 0 {
        return Err(ConformanceError::new(
            ConformanceErrorKind::InvalidInput,
            "empty string not allowed",
        ));
    }
    Ok(chars)
}
