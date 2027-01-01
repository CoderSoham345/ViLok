#![forbid(unsafe_code)]

pub const MAX_FORMAT_BYTES: usize = 64 * 1024;
pub const MAX_FORMAT_DEPTH: usize = 32;
const INDENT_WIDTH: usize = 2;

/// Format approved ViLok source deterministically without mutating literals or comments.
/// Returns an error if the input exceeds bounds, fails `vilok::engine::check`, or fails round-trip checking.
pub fn format_source(input: &str) -> Result<String, String> {
    if input.len() > MAX_FORMAT_BYTES {
        return Err(format!(
            "source size {} exceeds limit {MAX_FORMAT_BYTES}",
            input.len()
        ));
    }
    vilok::engine::check(input).map_err(|e| format!("invalid source: {e}"))?;

    let mut out = String::with_capacity(input.len());
    let mut depth: usize = 0;
    for line in input.lines() {
        let raw = line.strip_suffix('\r').unwrap_or(line);
        let lead = raw.trim_start();
        let normalized = if lead.starts_with("note") {
            lead.to_string()
        } else {
            normalize_outside_literals(lead.trim_end())
        };
        let trimmed = normalized.as_str();
        if trimmed.trim_end().is_empty() {
            if out.len() + 1 > MAX_FORMAT_BYTES {
                return Err(format!("formatted output exceeds limit {MAX_FORMAT_BYTES}"));
            }
            out.push('\n');
            continue;
        }
        let first = trimmed.split_whitespace().next().unwrap_or("");
        let dedent_before = matches!(first, "end" | "else" | "catch" | "otherwise");
        if dedent_before {
            depth = depth.saturating_sub(1);
        }
        let indent_len = depth * INDENT_WIDTH;
        if out.len() + indent_len + trimmed.len() + 1 > MAX_FORMAT_BYTES {
            return Err(format!("formatted output exceeds limit {MAX_FORMAT_BYTES}"));
        }
        for _ in 0..indent_len {
            out.push(' ');
        }
        out.push_str(trimmed);
        out.push('\n');

        let indent_after = matches!(
            first,
            "if" | "else"
                | "otherwise"
                | "repeat"
                | "while"
                | "for"
                | "try"
                | "catch"
                | "task"
                | "count"
        );
        if indent_after {
            depth = depth
                .checked_add(1)
                .ok_or_else(|| "nesting overflow".to_string())?;
            if depth > MAX_FORMAT_DEPTH {
                return Err(format!(
                    "nesting depth {depth} exceeds limit {MAX_FORMAT_DEPTH}"
                ));
            }
        }
    }
    if !input.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    vilok::engine::check(&out).map_err(|e| format!("round-trip check failed: {e}"))?;
    Ok(out)
}

/// Collapses redundant ASCII spaces/tabs outside double-quoted strings and `note` comments.
fn normalize_outside_literals(line: &str) -> String {
    if line.starts_with("note ") || line == "note" {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut pending_space = false;
    for ch in line.chars() {
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            in_string = true;
            out.push(ch);
        } else if ch == ' ' || ch == '\t' {
            pending_space = true;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        }
    }
    out
}
