#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternToken {
    AnySeq,
    AnyChar,
    Literal(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchErrorKind {
    TrailingEscape,
    UnknownEscape,
    PatternLimitExceeded,
    TextLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchError {
    pub kind: MatchErrorKind,
    pub message: String,
}

impl MatchError {
    fn new(kind: MatchErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            MatchErrorKind::PatternLimitExceeded
                | MatchErrorKind::TextLimitExceeded
                | MatchErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchLimits {
    pub max_pattern_chars: usize,
    pub max_text_chars: usize,
    pub max_steps: usize,
}

pub fn compile_pattern(
    pattern: &str,
    limits: MatchLimits,
) -> Result<Vec<PatternToken>, MatchError> {
    let mut tokens = Vec::new();
    let mut chars = pattern.chars();
    let mut count = 0usize;
    while let Some(ch) = chars.next() {
        count = count.checked_add(1).ok_or_else(|| {
            MatchError::new(
                MatchErrorKind::PatternLimitExceeded,
                "pattern length overflow",
            )
        })?;
        if count > limits.max_pattern_chars {
            return Err(MatchError::new(
                MatchErrorKind::PatternLimitExceeded,
                format!(
                    "pattern exceeds max_pattern_chars ({})",
                    limits.max_pattern_chars
                ),
            ));
        }
        if ch == '\\' {
            let Some(next) = chars.next() else {
                return Err(MatchError::new(
                    MatchErrorKind::TrailingEscape,
                    "trailing backslash escape in pattern",
                ));
            };
            count = count.checked_add(1).ok_or_else(|| {
                MatchError::new(
                    MatchErrorKind::PatternLimitExceeded,
                    "pattern length overflow",
                )
            })?;
            if count > limits.max_pattern_chars {
                return Err(MatchError::new(
                    MatchErrorKind::PatternLimitExceeded,
                    format!(
                        "pattern exceeds max_pattern_chars ({})",
                        limits.max_pattern_chars
                    ),
                ));
            }
            match next {
                '*' | '?' | '\\' => tokens.push(PatternToken::Literal(next)),
                other => {
                    return Err(MatchError::new(
                        MatchErrorKind::UnknownEscape,
                        format!("unknown escape sequence '\\{other}'"),
                    ));
                }
            }
        } else if ch == '*' {
            if tokens.last() != Some(&PatternToken::AnySeq) {
                tokens.push(PatternToken::AnySeq);
            }
        } else if ch == '?' {
            tokens.push(PatternToken::AnyChar);
        } else {
            tokens.push(PatternToken::Literal(ch));
        }
    }
    Ok(tokens)
}

pub fn matches_pattern(text: &str, pattern: &str, limits: MatchLimits) -> Result<bool, MatchError> {
    let pat = compile_pattern(pattern, limits)?;
    let txt: Vec<char> = text.chars().collect();
    if txt.len() > limits.max_text_chars {
        return Err(MatchError::new(
            MatchErrorKind::TextLimitExceeded,
            format!(
                "text length {} exceeds max_text_chars ({})",
                txt.len(),
                limits.max_text_chars
            ),
        ));
    }
    let (mut ti, mut pi, mut steps) = (0usize, 0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut match_ti = 0usize;
    while ti < txt.len() {
        steps = steps.checked_add(1).ok_or_else(|| {
            MatchError::new(
                MatchErrorKind::StepLimitExceeded,
                "match step counter overflow",
            )
        })?;
        if steps > limits.max_steps {
            return Err(MatchError::new(
                MatchErrorKind::StepLimitExceeded,
                format!("match steps exceeded max_steps ({})", limits.max_steps),
            ));
        }
        if pi < pat.len()
            && (pat[pi] == PatternToken::AnyChar || pat[pi] == PatternToken::Literal(txt[ti]))
        {
            ti += 1;
            pi += 1;
        } else if pi < pat.len() && pat[pi] == PatternToken::AnySeq {
            star_pi = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            match_ti += 1;
            ti = match_ti;
            pi = sp + 1;
        } else {
            return Ok(false);
        }
    }
    while pi < pat.len() && pat[pi] == PatternToken::AnySeq {
        steps = steps.checked_add(1).ok_or_else(|| {
            MatchError::new(
                MatchErrorKind::StepLimitExceeded,
                "match step counter overflow",
            )
        })?;
        if steps > limits.max_steps {
            return Err(MatchError::new(
                MatchErrorKind::StepLimitExceeded,
                format!("match steps exceeded max_steps ({})", limits.max_steps),
            ));
        }
        pi += 1;
    }
    Ok(pi == pat.len())
}

/// Limits for candidate extended pattern operations (character classes, find,
/// count, extract, and replace). All bounds are checked before allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedMatchLimits {
    pub max_pattern_chars: usize,
    pub max_text_chars: usize,
    pub max_class_items: usize,
    pub max_matches: usize,
    pub max_output_bytes: usize,
    pub max_steps: usize,
}

impl Default for ExtendedMatchLimits {
    fn default() -> Self {
        Self {
            max_pattern_chars: 4096,
            max_text_chars: 65_536,
            max_class_items: 64,
            max_matches: 10_000,
            max_output_bytes: 65_536,
            max_steps: 250_000,
        }
    }
}

/// Extended error kinds for bounded character classes and match output limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendedMatchErrorKind {
    TrailingEscape,
    UnknownEscape,
    UnclosedClass,
    EmptyClass,
    InvalidClassRange,
    NestedClass,
    ClassLimitExceeded,
    PatternLimitExceeded,
    TextLimitExceeded,
    MatchLimitExceeded,
    OutputLimitExceeded,
    StepLimitExceeded,
}

/// Error returned by extended bounded pattern operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtendedMatchError {
    pub kind: ExtendedMatchErrorKind,
    pub message: String,
}

impl ExtendedMatchError {
    fn new(kind: ExtendedMatchErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            ExtendedMatchErrorKind::ClassLimitExceeded
                | ExtendedMatchErrorKind::PatternLimitExceeded
                | ExtendedMatchErrorKind::TextLimitExceeded
                | ExtendedMatchErrorKind::MatchLimitExceeded
                | ExtendedMatchErrorKind::OutputLimitExceeded
                | ExtendedMatchErrorKind::StepLimitExceeded
        )
    }
}

/// One element inside a bounded character class (`[abc]`, `[a-z]`, `[^0-9]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassItem {
    Single(char),
    Range(char, char),
}

impl ClassItem {
    fn matches(self, ch: char) -> bool {
        match self {
            Self::Single(target) => ch == target,
            Self::Range(start, end) => start <= ch && ch <= end,
        }
    }
}

/// Compiled token for the candidate extended wildcard pattern syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtendedPatternToken {
    AnySeq,
    AnyChar,
    Literal(char),
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
}

impl ExtendedPatternToken {
    fn matches_char(
        &self,
        ch: char,
        steps: &mut usize,
        limit: usize,
    ) -> Result<bool, ExtendedMatchError> {
        Ok(match self {
            Self::AnySeq => false,
            Self::AnyChar => true,
            Self::Literal(target) => *target == ch,
            Self::Class { negated, items } => {
                let mut found = false;
                for item in items {
                    bump_step(steps, limit)?;
                    if item.matches(ch) {
                        found = true;
                        break;
                    }
                }
                if *negated { !found } else { found }
            }
        })
    }
}

/// A matched span in both one-based Unicode scalar indices and UTF-8 byte offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchSpan {
    /// Zero-based scalar start index (inclusive).
    pub start_char: usize,
    /// Zero-based scalar end index (exclusive).
    pub end_char: usize,
    /// UTF-8 byte start offset (inclusive).
    pub start_byte: usize,
    /// UTF-8 byte end offset (exclusive).
    pub end_byte: usize,
}

fn bump_step(steps: &mut usize, max_steps: usize) -> Result<(), ExtendedMatchError> {
    charge_steps(steps, max_steps, 1)
}

fn charge_steps(
    steps: &mut usize,
    max_steps: usize,
    amount: usize,
) -> Result<(), ExtendedMatchError> {
    *steps = steps.checked_add(amount).ok_or_else(|| {
        ExtendedMatchError::new(
            ExtendedMatchErrorKind::StepLimitExceeded,
            "pattern step counter overflow",
        )
    })?;
    if *steps > max_steps {
        return Err(ExtendedMatchError::new(
            ExtendedMatchErrorKind::StepLimitExceeded,
            format!("pattern steps exceeded max_steps ({max_steps})"),
        ));
    }
    Ok(())
}

fn bump_pattern_count(
    count: &mut usize,
    max_pattern_chars: usize,
) -> Result<(), ExtendedMatchError> {
    *count = count.checked_add(1).ok_or_else(|| {
        ExtendedMatchError::new(
            ExtendedMatchErrorKind::PatternLimitExceeded,
            "pattern length overflow",
        )
    })?;
    if *count > max_pattern_chars {
        return Err(ExtendedMatchError::new(
            ExtendedMatchErrorKind::PatternLimitExceeded,
            format!("pattern exceeds max_pattern_chars ({max_pattern_chars})"),
        ));
    }
    Ok(())
}

fn parse_class_escape(
    chars: &mut std::str::Chars<'_>,
    count: &mut usize,
    limits: ExtendedMatchLimits,
) -> Result<char, ExtendedMatchError> {
    let Some(next) = chars.next() else {
        return Err(ExtendedMatchError::new(
            ExtendedMatchErrorKind::TrailingEscape,
            "trailing backslash escape inside character class",
        ));
    };
    bump_pattern_count(count, limits.max_pattern_chars)?;
    match next {
        '*' | '?' | '\\' | '[' | ']' | '-' | '^' => Ok(next),
        other => Err(ExtendedMatchError::new(
            ExtendedMatchErrorKind::UnknownEscape,
            format!("unknown escape sequence '\\{other}' in character class"),
        )),
    }
}

/// Compile a bounded extended wildcard pattern supporting:
/// - literal Unicode scalars
/// - `*` (zero or more scalars) and `?` (one scalar)
/// - escapes `\*`, `\?`, `\\`, `\[`, `\]`, `\-`, `\^`
/// - bounded character classes `[abc]`, `[a-z]`, `[^0-9]`
///
/// No general backtracking regex, alternation, or backreferences are allowed.
pub fn compile_extended_pattern(
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<Vec<ExtendedPatternToken>, ExtendedMatchError> {
    let mut tokens = Vec::new();
    let mut chars = pattern.chars();
    let mut count = 0usize;

    while let Some(ch) = chars.next() {
        bump_pattern_count(&mut count, limits.max_pattern_chars)?;
        match ch {
            '\\' => {
                let Some(next) = chars.next() else {
                    return Err(ExtendedMatchError::new(
                        ExtendedMatchErrorKind::TrailingEscape,
                        "trailing backslash escape in pattern",
                    ));
                };
                bump_pattern_count(&mut count, limits.max_pattern_chars)?;
                match next {
                    '*' | '?' | '\\' | '[' | ']' | '-' | '^' => {
                        tokens.push(ExtendedPatternToken::Literal(next));
                    }
                    other => {
                        return Err(ExtendedMatchError::new(
                            ExtendedMatchErrorKind::UnknownEscape,
                            format!("unknown escape sequence '\\{other}'"),
                        ));
                    }
                }
            }
            '*' => {
                if tokens.last() != Some(&ExtendedPatternToken::AnySeq) {
                    tokens.push(ExtendedPatternToken::AnySeq);
                }
            }
            '?' => tokens.push(ExtendedPatternToken::AnyChar),
            '[' => {
                let mut negated = false;
                let mut items = Vec::new();
                let mut closed = false;
                let mut first = true;
                let mut pending_start: Option<char> = None;

                while let Some(c) = chars.next() {
                    bump_pattern_count(&mut count, limits.max_pattern_chars)?;
                    if first && c == '^' {
                        negated = true;
                        first = false;
                        continue;
                    }
                    first = false;
                    if c == ']' {
                        if let Some(start) = pending_start.take() {
                            if items.len() >= limits.max_class_items {
                                return Err(ExtendedMatchError::new(
                                    ExtendedMatchErrorKind::ClassLimitExceeded,
                                    format!(
                                        "character class exceeds max_class_items ({})",
                                        limits.max_class_items
                                    ),
                                ));
                            }
                            items.push(ClassItem::Single(start));
                        }
                        closed = true;
                        break;
                    }
                    if c == '[' {
                        return Err(ExtendedMatchError::new(
                            ExtendedMatchErrorKind::NestedClass,
                            "nested '[' inside character class is not allowed (use '\\[')",
                        ));
                    }
                    if c == '-' && pending_start.is_some() {
                        let start = pending_start.take().unwrap_or(c);
                        let Some(end_raw) = chars.next() else {
                            return Err(ExtendedMatchError::new(
                                ExtendedMatchErrorKind::UnclosedClass,
                                "unclosed character class after '-'",
                            ));
                        };
                        bump_pattern_count(&mut count, limits.max_pattern_chars)?;
                        if end_raw == ']' {
                            // Trailing '-' like `[a-]` matches `a` and literal `-`.
                            if items.len().saturating_add(2) > limits.max_class_items {
                                return Err(ExtendedMatchError::new(
                                    ExtendedMatchErrorKind::ClassLimitExceeded,
                                    format!(
                                        "character class exceeds max_class_items ({})",
                                        limits.max_class_items
                                    ),
                                ));
                            }
                            items.push(ClassItem::Single(start));
                            items.push(ClassItem::Single('-'));
                            closed = true;
                            break;
                        }
                        let end = if end_raw == '\\' {
                            parse_class_escape(&mut chars, &mut count, limits)?
                        } else if end_raw == '[' {
                            return Err(ExtendedMatchError::new(
                                ExtendedMatchErrorKind::NestedClass,
                                "nested '[' inside character class is not allowed (use '\\[')",
                            ));
                        } else {
                            end_raw
                        };
                        if end < start {
                            return Err(ExtendedMatchError::new(
                                ExtendedMatchErrorKind::InvalidClassRange,
                                format!("invalid character range '{start}-{end}'"),
                            ));
                        }
                        if items.len() >= limits.max_class_items {
                            return Err(ExtendedMatchError::new(
                                ExtendedMatchErrorKind::ClassLimitExceeded,
                                format!(
                                    "character class exceeds max_class_items ({})",
                                    limits.max_class_items
                                ),
                            ));
                        }
                        items.push(ClassItem::Range(start, end));
                        continue;
                    }
                    let actual = if c == '\\' {
                        parse_class_escape(&mut chars, &mut count, limits)?
                    } else {
                        c
                    };
                    if let Some(prev) = pending_start.replace(actual) {
                        if items.len() >= limits.max_class_items {
                            return Err(ExtendedMatchError::new(
                                ExtendedMatchErrorKind::ClassLimitExceeded,
                                format!(
                                    "character class exceeds max_class_items ({})",
                                    limits.max_class_items
                                ),
                            ));
                        }
                        items.push(ClassItem::Single(prev));
                    }
                }
                if !closed {
                    return Err(ExtendedMatchError::new(
                        ExtendedMatchErrorKind::UnclosedClass,
                        "unclosed '[' character class in pattern",
                    ));
                }
                if items.is_empty() {
                    return Err(ExtendedMatchError::new(
                        ExtendedMatchErrorKind::EmptyClass,
                        "character class '[]' must not be empty",
                    ));
                }
                tokens.push(ExtendedPatternToken::Class { negated, items });
            }
            ']' => {
                return Err(ExtendedMatchError::new(
                    ExtendedMatchErrorKind::UnclosedClass,
                    "unmatched ']' in pattern (use '\\]' for a literal bracket)",
                ));
            }
            other => tokens.push(ExtendedPatternToken::Literal(other)),
        }
    }

    Ok(tokens)
}

fn collect_chars_and_offsets(
    text: &str,
    limits: ExtendedMatchLimits,
) -> Result<(Vec<char>, Vec<usize>), ExtendedMatchError> {
    let mut chars = Vec::new();
    let mut offsets = Vec::new();
    for (byte_idx, ch) in text.char_indices() {
        if chars.len() >= limits.max_text_chars {
            return Err(ExtendedMatchError::new(
                ExtendedMatchErrorKind::TextLimitExceeded,
                format!(
                    "text length exceeds max_text_chars ({})",
                    limits.max_text_chars
                ),
            ));
        }
        chars.push(ch);
        offsets.push(byte_idx);
    }
    offsets.push(text.len());
    Ok((chars, offsets))
}

/// Deterministic whole-text match using the extended pattern syntax.
pub fn matches_extended_pattern(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<bool, ExtendedMatchError> {
    matches_extended_pattern_metered(text, pattern, limits, &mut 0)
}

pub fn matches_extended_pattern_metered(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<bool, ExtendedMatchError> {
    let pat = compile_extended_pattern(pattern, limits)?;
    let (txt, _) = collect_chars_and_offsets(text, limits)?;
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut match_ti = 0usize;

    while ti < txt.len() {
        bump_step(steps, limits.max_steps)?;
        if pi < pat.len() && pat[pi].matches_char(txt[ti], steps, limits.max_steps)? {
            ti += 1;
            pi += 1;
        } else if pi < pat.len() && pat[pi] == ExtendedPatternToken::AnySeq {
            star_pi = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            match_ti += 1;
            ti = match_ti;
            pi = sp + 1;
        } else {
            return Ok(false);
        }
    }
    while pi < pat.len() && pat[pi] == ExtendedPatternToken::AnySeq {
        bump_step(steps, limits.max_steps)?;
        pi += 1;
    }
    Ok(pi == pat.len())
}

/// Matches a prefix starting at `start_ti`, returning the shortest ending
/// scalar index where all tokens are satisfied.
fn match_from(
    txt: &[char],
    pat: &[ExtendedPatternToken],
    start_ti: usize,
    steps: &mut usize,
    max_steps: usize,
) -> Result<Option<usize>, ExtendedMatchError> {
    let mut ti = start_ti;
    let mut pi = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut match_ti = start_ti;

    loop {
        while pi < pat.len() && pat[pi] == ExtendedPatternToken::AnySeq {
            bump_step(steps, max_steps)?;
            star_pi = Some(pi);
            match_ti = ti;
            pi += 1;
        }
        if pi == pat.len() {
            return Ok(Some(ti));
        }
        if ti < txt.len() {
            bump_step(steps, max_steps)?;
            if pat[pi].matches_char(txt[ti], steps, max_steps)? {
                ti += 1;
                pi += 1;
                continue;
            }
        }
        if let Some(sp) = star_pi
            && match_ti < txt.len()
        {
            bump_step(steps, max_steps)?;
            match_ti += 1;
            ti = match_ti;
            pi = sp + 1;
            continue;
        }
        return Ok(None);
    }
}

/// Collect leftmost, shortest non-overlapping match spans.
/// When an empty match occurs at `pos`, the scanner advances by 1 scalar so
/// termination is guaranteed.
pub fn find_all_matches(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<Vec<MatchSpan>, ExtendedMatchError> {
    find_all_matches_metered(text, pattern, limits, &mut 0)
}

pub fn find_all_matches_metered(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<Vec<MatchSpan>, ExtendedMatchError> {
    let pat = compile_extended_pattern(pattern, limits)?;
    let (txt, offsets) = collect_chars_and_offsets(text, limits)?;
    let mut spans = Vec::new();
    let mut pos = 0usize;

    while pos <= txt.len() {
        bump_step(steps, limits.max_steps)?;
        if let Some(end) = match_from(&txt, &pat, pos, steps, limits.max_steps)? {
            if spans.len() >= limits.max_matches {
                return Err(ExtendedMatchError::new(
                    ExtendedMatchErrorKind::MatchLimitExceeded,
                    format!("match count exceeded max_matches ({})", limits.max_matches),
                ));
            }
            spans.push(MatchSpan {
                start_char: pos,
                end_char: end,
                start_byte: offsets[pos],
                end_byte: offsets[end],
            });
            pos = if end == pos { pos + 1 } else { end };
        } else {
            pos += 1;
        }
    }
    Ok(spans)
}

/// Return the one-based Unicode scalar start position of the first match, or 0
/// if the pattern does not match anywhere in `text`.
pub fn find_first_match(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<usize, ExtendedMatchError> {
    find_first_match_metered(text, pattern, limits, &mut 0)
}

pub fn find_first_match_metered(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<usize, ExtendedMatchError> {
    let pat = compile_extended_pattern(pattern, limits)?;
    let (txt, _) = collect_chars_and_offsets(text, limits)?;
    for pos in 0..=txt.len() {
        bump_step(steps, limits.max_steps)?;
        if match_from(&txt, &pat, pos, steps, limits.max_steps)?.is_some() {
            return Ok(pos + 1);
        }
    }
    Ok(0)
}

/// Count leftmost, non-overlapping matches of `pattern` in `text`.
pub fn count_pattern_matches(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<usize, ExtendedMatchError> {
    count_pattern_matches_metered(text, pattern, limits, &mut 0)
}

pub fn count_pattern_matches_metered(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<usize, ExtendedMatchError> {
    let spans = find_all_matches_metered(text, pattern, limits, steps)?;
    Ok(spans.len())
}

/// Extract matched substrings in leftmost, non-overlapping order.
pub fn extract_pattern_matches(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
) -> Result<Vec<String>, ExtendedMatchError> {
    extract_pattern_matches_metered(text, pattern, limits, &mut 0)
}

pub fn extract_pattern_matches_metered(
    text: &str,
    pattern: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<Vec<String>, ExtendedMatchError> {
    let spans = find_all_matches_metered(text, pattern, limits, steps)?;
    let mut total_bytes = 0usize;
    for span in &spans {
        bump_step(steps, limits.max_steps)?;
        total_bytes = total_bytes
            .checked_add(span.end_byte - span.start_byte)
            .filter(|&n| n <= limits.max_output_bytes)
            .ok_or_else(|| {
                ExtendedMatchError::new(
                    ExtendedMatchErrorKind::OutputLimitExceeded,
                    format!(
                        "extracted matches exceed max_output_bytes ({})",
                        limits.max_output_bytes
                    ),
                )
            })?;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(spans.len()).map_err(|_| {
        ExtendedMatchError::new(
            ExtendedMatchErrorKind::OutputLimitExceeded,
            "could not reserve extracted match list",
        )
    })?;
    for span in spans {
        charge_steps(steps, limits.max_steps, 1 + span.end_byte - span.start_byte)?;
        out.push(text[span.start_byte..span.end_byte].to_owned());
    }
    Ok(out)
}

/// Replace every leftmost, non-overlapping match with literal `replacement`.
/// Computes exact output size before allocating.
pub fn replace_pattern_matches(
    text: &str,
    pattern: &str,
    replacement: &str,
    limits: ExtendedMatchLimits,
) -> Result<String, ExtendedMatchError> {
    replace_pattern_matches_metered(text, pattern, replacement, limits, &mut 0)
}

pub fn replace_pattern_matches_metered(
    text: &str,
    pattern: &str,
    replacement: &str,
    limits: ExtendedMatchLimits,
    steps: &mut usize,
) -> Result<String, ExtendedMatchError> {
    let spans = find_all_matches_metered(text, pattern, limits, steps)?;
    let mut out_bytes = 0usize;
    let mut cursor = 0usize;
    for span in &spans {
        bump_step(steps, limits.max_steps)?;
        out_bytes = out_bytes
            .checked_add(span.start_byte - cursor)
            .and_then(|n| n.checked_add(replacement.len()))
            .filter(|&n| n <= limits.max_output_bytes)
            .ok_or_else(|| {
                ExtendedMatchError::new(
                    ExtendedMatchErrorKind::OutputLimitExceeded,
                    format!(
                        "replacement output exceeds max_output_bytes ({})",
                        limits.max_output_bytes
                    ),
                )
            })?;
        cursor = span.end_byte;
    }
    out_bytes = out_bytes
        .checked_add(text.len() - cursor)
        .filter(|&n| n <= limits.max_output_bytes)
        .ok_or_else(|| {
            ExtendedMatchError::new(
                ExtendedMatchErrorKind::OutputLimitExceeded,
                format!(
                    "replacement output exceeds max_output_bytes ({})",
                    limits.max_output_bytes
                ),
            )
        })?;
    charge_steps(
        steps,
        limits.max_steps,
        out_bytes.saturating_add(spans.len()),
    )?;
    let mut out = String::new();
    out.try_reserve_exact(out_bytes).map_err(|_| {
        ExtendedMatchError::new(
            ExtendedMatchErrorKind::OutputLimitExceeded,
            "could not reserve replacement output",
        )
    })?;
    let mut cursor = 0usize;
    for span in spans {
        out.push_str(&text[cursor..span.start_byte]);
        out.push_str(replacement);
        cursor = span.end_byte;
    }
    out.push_str(&text[cursor..]);
    Ok(out)
}
