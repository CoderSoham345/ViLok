//! Proposal only: bounded deterministic natural-order text sorting.
#![forbid(unsafe_code)]

use std::cmp::Ordering;

/// Resource limits enforced while validating and sorting text lists.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_items: usize,
    pub max_bytes: usize,
    pub work: usize,
}

/// Errors produced by [`natural_sort`].
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Limit,
}

type Result<T> = std::result::Result<T, Error>;

fn tick(left: &mut usize) -> Result<()> {
    *left = left.checked_sub(1).ok_or(Error::Limit)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'a> {
    Digits(&'a str),
    Text(char),
}

fn next_token<'a>(input: &'a str, pos: &mut usize, left: &mut usize) -> Result<Option<Token<'a>>> {
    if *pos >= input.len() {
        return Ok(None);
    }
    let rest = &input[*pos..];
    let mut chars = rest.char_indices();
    let Some((_, first)) = chars.next() else {
        return Ok(None);
    };
    tick(left)?;
    if !first.is_ascii_digit() {
        *pos += first.len_utf8();
        return Ok(Some(Token::Text(first)));
    }
    let start = *pos;
    let mut end = start + first.len_utf8();
    for (offset, ch) in chars {
        if !ch.is_ascii_digit() {
            break;
        }
        tick(left)?;
        end = start + offset + ch.len_utf8();
    }
    *pos = end;
    Ok(Some(Token::Digits(&input[start..end])))
}

fn strip_leading_zeros(digits: &str) -> &str {
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() { "0" } else { trimmed }
}

/// Compare two strings in deterministic natural order.
///
/// Primary comparison uses Unicode scalar values for non-digit characters and
/// exact arbitrary-length base-10 numeric value for ASCII digit runs. When all
/// primary tokens are equal (e.g. `"item02"` vs `"item2"`), the secondary rule
/// places the shorter raw digit run first (`"item2"` before `"item02"`).
/// Uses no locale data, no unchecked integer parsing, and no hidden normalization.
pub fn compare_natural(a: &str, b: &str, left: &mut usize) -> Result<Ordering> {
    let mut pos_a = 0;
    let mut pos_b = 0;
    let mut first_len_tie = Ordering::Equal;

    loop {
        let tok_a = next_token(a, &mut pos_a, left)?;
        let tok_b = next_token(b, &mut pos_b, left)?;
        match (tok_a, tok_b) {
            (None, None) => return Ok(first_len_tie),
            (None, Some(_)) => return Ok(Ordering::Less),
            (Some(_), None) => return Ok(Ordering::Greater),
            (Some(Token::Text(ca)), Some(Token::Text(cb))) => {
                if ca != cb {
                    return Ok(ca.cmp(&cb));
                }
            }
            (Some(Token::Digits(da)), Some(Token::Digits(db))) => {
                let sa = strip_leading_zeros(da);
                let sb = strip_leading_zeros(db);
                let by_len = sa.len().cmp(&sb.len());
                if by_len != Ordering::Equal {
                    return Ok(by_len);
                }
                let by_val = sa.cmp(sb);
                if by_val != Ordering::Equal {
                    return Ok(by_val);
                }
                if first_len_tie == Ordering::Equal {
                    first_len_tie = da.len().cmp(&db.len());
                }
            }
            (Some(Token::Digits(_)), Some(Token::Text(_))) => return Ok(Ordering::Less),
            (Some(Token::Text(_)), Some(Token::Digits(_))) => return Ok(Ordering::Greater),
        }
    }
}

/// Sort `items` stably in deterministic natural order within `limits`.
///
/// Equal keys preserve their original relative order from `items`.
pub fn natural_sort<'a>(items: &[&'a str], limits: Limits) -> Result<Vec<&'a str>> {
    if items.len() > limits.max_items {
        return Err(Error::Limit);
    }

    let mut left = limits.work;
    let mut total_bytes = 0usize;
    let mut out = Vec::new();
    out.try_reserve_exact(items.len())
        .map_err(|_| Error::Limit)?;

    for &item in items {
        tick(&mut left)?;
        total_bytes = total_bytes.checked_add(item.len()).ok_or(Error::Limit)?;
        if total_bytes > limits.max_bytes {
            return Err(Error::Limit);
        }
        out.push(item);
    }

    // Iterative bottom-up stable merge sort with checked work budget.
    let n = out.len();
    if n <= 1 {
        return Ok(out);
    }
    let mut scratch = Vec::new();
    scratch.try_reserve_exact(n).map_err(|_| Error::Limit)?;
    scratch.resize(n, "");

    let mut width = 1usize;
    while width < n {
        let mut start = 0usize;
        while start < n {
            let mid = start.saturating_add(width).min(n);
            let end = mid.saturating_add(width).min(n);
            let mut i = start;
            let mut j = mid;
            let mut k = start;

            while i < mid && j < end {
                let ord = compare_natural(out[i], out[j], &mut left)?;
                if ord != Ordering::Greater {
                    scratch[k] = out[i];
                    i += 1;
                } else {
                    scratch[k] = out[j];
                    j += 1;
                }
                k += 1;
            }
            while i < mid {
                tick(&mut left)?;
                scratch[k] = out[i];
                i += 1;
                k += 1;
            }
            while j < end {
                tick(&mut left)?;
                scratch[k] = out[j];
                j += 1;
                k += 1;
            }
            out[start..end].copy_from_slice(&scratch[start..end]);
            start = end;
        }
        width = width.checked_mul(2).ok_or(Error::Limit)?;
    }

    Ok(out)
}
