#![forbid(unsafe_code)]

//! Pure, offline, bounded URI component and query-text utilities.
//!
//! Supports a strict, unambiguous subset of ordinary hierarchical URIs:
//! `[scheme:][//authority][path][?query][#fragment]`
//!
//! Security & clarity rules:
//! - Pure string transformations only: no HTTP, DNS, filesystem, or credentials.
//! - Rejects embedded userinfo (`@` in authority, such as `user:pass@host`).
//! - Rejects ASCII control characters, whitespace, and backslashes `\`.
//! - Percent encoding uses RFC 3986 unreserved characters (`A-Za-z0-9-._~`);
//!   all other UTF-8 bytes are encoded as uppercase `%XX`.
//! - Percent decoding accepts uppercase/lowercase hex, validates UTF-8, and
//!   rejects malformed `%` escapes and ASCII control characters.
//! - Query `+` is treated literally (NOT decoded as space) for lossless RFC 3986
//!   round-tripping. Query pairs preserve exact order and repeated keys.

/// Bounds enforced before allocating output buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UriLimits {
    pub max_bytes: usize,
    pub max_query_pairs: usize,
}

impl Default for UriLimits {
    fn default() -> Self {
        Self {
            max_bytes: 16_384,
            max_query_pairs: 256,
        }
    }
}

/// Categories of URI validation and resource-bound failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UriErrorKind {
    InvalidEncoding,
    InvalidUtf8,
    ControlCharacter,
    InvalidScheme,
    CredentialsDisallowed,
    InvalidAuthority,
    InvalidComponent,
    AmbiguousQuery,
    LimitExceeded,
}

/// Structured error returned by pure URI helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UriError {
    pub kind: UriErrorKind,
    pub message: String,
}

impl UriError {
    fn new(kind: UriErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn is_uncatchable(&self) -> bool {
        self.kind == UriErrorKind::LimitExceeded
    }
}

/// Parsed hierarchical URI components. Absent optional components are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UriComponents {
    pub scheme: String,
    pub authority: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => unreachable!("nibble is always 0..=15"),
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn check_len(len: usize, max_bytes: usize, what: &str) -> Result<(), UriError> {
    if len > max_bytes {
        return Err(UriError::new(
            UriErrorKind::LimitExceeded,
            format!("{what} exceeds max_bytes ({max_bytes})"),
        ));
    }
    Ok(())
}

fn reject_controls_or_ws(input: &str, what: &str, allow_space: bool) -> Result<(), UriError> {
    for ch in input.chars() {
        if ch.is_control() {
            return Err(UriError::new(
                UriErrorKind::ControlCharacter,
                format!("{what} must not contain control characters"),
            ));
        }
        if !allow_space && ch.is_whitespace() {
            return Err(UriError::new(
                UriErrorKind::InvalidComponent,
                format!("{what} must not contain whitespace"),
            ));
        }
    }
    Ok(())
}

fn validate_percent_escapes(input: &str, what: &str) -> Result<(), UriError> {
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(UriError::new(
                    UriErrorKind::InvalidEncoding,
                    format!("truncated percent-encoding in {what}"),
                ));
            }
            if hex_value(bytes[i + 1]).is_none() || hex_value(bytes[i + 2]).is_none() {
                return Err(UriError::new(
                    UriErrorKind::InvalidEncoding,
                    format!("invalid percent-encoding hex digits in {what}"),
                ));
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    Ok(())
}

/// Percent-encode arbitrary valid UTF-8 text using RFC 3986 unreserved bytes.
pub fn percent_encode(input: &str, limits: UriLimits) -> Result<String, UriError> {
    check_len(input.len(), limits.max_bytes, "input")?;
    let mut out_len = 0usize;
    for &byte in input.as_bytes() {
        let add = if is_unreserved(byte) { 1usize } else { 3usize };
        out_len = out_len
            .checked_add(add)
            .filter(|&n| n <= limits.max_bytes)
            .ok_or_else(|| {
                UriError::new(
                    UriErrorKind::LimitExceeded,
                    format!(
                        "percent-encoded output exceeds max_bytes ({})",
                        limits.max_bytes
                    ),
                )
            })?;
    }
    let mut out = String::new();
    out.try_reserve_exact(out_len).map_err(|_| {
        UriError::new(
            UriErrorKind::LimitExceeded,
            "could not reserve percent-encoded output",
        )
    })?;
    for &byte in input.as_bytes() {
        if is_unreserved(byte) {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(hex_upper(byte >> 4));
            out.push(hex_upper(byte & 0x0f));
        }
    }
    Ok(out)
}

/// Percent-decode UTF-8 text. `+` stays literal `+`. Rejects truncated or
/// non-hex escapes, invalid UTF-8 sequences, and control characters.
pub fn percent_decode(input: &str, limits: UriLimits) -> Result<String, UriError> {
    check_len(input.len(), limits.max_bytes, "input")?;
    let bytes = input.as_bytes();
    let mut raw = Vec::new();
    raw.try_reserve_exact(bytes.len()).map_err(|_| {
        UriError::new(
            UriErrorKind::LimitExceeded,
            "could not reserve decoded byte buffer",
        )
    })?;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(UriError::new(
                    UriErrorKind::InvalidEncoding,
                    "truncated percent-encoding sequence",
                ));
            }
            let hi = hex_value(bytes[i + 1]).ok_or_else(|| {
                UriError::new(
                    UriErrorKind::InvalidEncoding,
                    "invalid hex digit in percent-encoding",
                )
            })?;
            let lo = hex_value(bytes[i + 2]).ok_or_else(|| {
                UriError::new(
                    UriErrorKind::InvalidEncoding,
                    "invalid hex digit in percent-encoding",
                )
            })?;
            raw.push((hi << 4) | lo);
            i += 3;
        } else {
            raw.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(raw).map_err(|_| {
        UriError::new(
            UriErrorKind::InvalidUtf8,
            "percent-decoded bytes are not valid UTF-8",
        )
    })?;
    if decoded.chars().any(char::is_control) {
        return Err(UriError::new(
            UriErrorKind::ControlCharacter,
            "percent-decoded text contains a disallowed control character",
        ));
    }
    check_len(decoded.len(), limits.max_bytes, "decoded output")?;
    Ok(decoded)
}

fn validate_scheme(scheme: &str) -> Result<(), UriError> {
    if scheme.is_empty() {
        return Ok(());
    }
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return Ok(());
    };
    if !first.is_ascii_alphabetic() {
        return Err(UriError::new(
            UriErrorKind::InvalidScheme,
            "URI scheme must start with an ASCII letter",
        ));
    }
    for byte in bytes {
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')) {
            return Err(UriError::new(
                UriErrorKind::InvalidScheme,
                "URI scheme contains an unsupported character",
            ));
        }
    }
    Ok(())
}

fn validate_authority(authority: &str) -> Result<(), UriError> {
    if authority.is_empty() {
        return Ok(());
    }
    if authority.contains('@') {
        return Err(UriError::new(
            UriErrorKind::CredentialsDisallowed,
            "URI authority must not contain userinfo or credentials ('@')",
        ));
    }
    if authority.contains(['/', '?', '#', '\\']) {
        return Err(UriError::new(
            UriErrorKind::InvalidAuthority,
            "URI authority contains an unexpected delimiter",
        ));
    }
    if !authority.is_ascii() {
        return Err(UriError::new(
            UriErrorKind::InvalidAuthority,
            "URI authority must contain ASCII characters only",
        ));
    }
    reject_controls_or_ws(authority, "authority", false)?;
    validate_percent_escapes(authority, "authority")?;

    // Minimal host/port syntax check supporting optional bracketed IPv6 literal.
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((addr, after)) = rest.split_once(']') else {
            return Err(UriError::new(
                UriErrorKind::InvalidAuthority,
                "unclosed '[' in IPv6 authority host",
            ));
        };
        if addr.is_empty()
            || !addr
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.'))
        {
            return Err(UriError::new(
                UriErrorKind::InvalidAuthority,
                "invalid bracketed IPv6 host in URI authority",
            ));
        }
        if let Some(port) = after.strip_prefix(':') {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(UriError::new(
                    UriErrorKind::InvalidAuthority,
                    "invalid port number in URI authority",
                ));
            }
        } else if !after.is_empty() {
            return Err(UriError::new(
                UriErrorKind::InvalidAuthority,
                "unexpected characters after IPv6 authority host",
            ));
        }
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return Err(UriError::new(
                UriErrorKind::InvalidAuthority,
                "invalid host or unbracketed colon in URI authority",
            ));
        }
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err(UriError::new(
                UriErrorKind::InvalidAuthority,
                "invalid port number in URI authority",
            ));
        }
    }
    Ok(())
}

/// Parse an ordinary hierarchical URI string into validated components.
pub fn parse_uri(input: &str, limits: UriLimits) -> Result<UriComponents, UriError> {
    check_len(input.len(), limits.max_bytes, "URI input")?;
    if input.contains('\\') {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI must not contain backslashes ('\\')",
        ));
    }
    reject_controls_or_ws(input, "URI", false)?;

    let (before_frag, fragment) = match input.split_once('#') {
        Some((head, frag)) => {
            if frag.contains('#') {
                return Err(UriError::new(
                    UriErrorKind::InvalidComponent,
                    "URI fragment must not contain '#'",
                ));
            }
            validate_percent_escapes(frag, "fragment")?;
            (head, frag)
        }
        None => (input, ""),
    };

    let (before_query, query) = match before_frag.split_once('?') {
        Some((head, q)) => {
            validate_percent_escapes(q, "query")?;
            (head, q)
        }
        None => (before_frag, ""),
    };

    // Detect scheme only when ':' appears before any '/', '?', or '#'.
    let (scheme, rest) = if let Some(colon) = before_query.find(':') {
        let slash = before_query.find('/').unwrap_or(before_query.len());
        if colon < slash {
            let s = &before_query[..colon];
            validate_scheme(s)?;
            (s.to_ascii_lowercase(), &before_query[colon + 1..])
        } else {
            (String::new(), before_query)
        }
    } else {
        (String::new(), before_query)
    };

    let (authority, path) = if let Some(after_slashes) = rest.strip_prefix("//") {
        let (auth, p) = match after_slashes.find('/') {
            Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
            None => (after_slashes, ""),
        };
        validate_authority(auth)?;
        (auth, p)
    } else {
        ("", rest)
    };

    validate_percent_escapes(path, "path")?;

    Ok(UriComponents {
        scheme,
        authority: authority.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        fragment: fragment.to_owned(),
    })
}

/// Build and validate a hierarchical URI string from explicit components.
pub fn build_uri(components: &UriComponents, limits: UriLimits) -> Result<String, UriError> {
    validate_scheme(&components.scheme)?;
    validate_authority(&components.authority)?;
    reject_controls_or_ws(&components.path, "path", false)?;
    reject_controls_or_ws(&components.query, "query", false)?;
    reject_controls_or_ws(&components.fragment, "fragment", false)?;

    if components.path.contains(['?', '#', '\\']) {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI path must not contain '?', '#', or '\\'",
        ));
    }
    if components.query.contains(['#', '\\']) {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI query must not contain '#' or '\\'",
        ));
    }
    if components.fragment.contains(['#', '\\']) {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI fragment must not contain '#' or '\\'",
        ));
    }
    validate_percent_escapes(&components.path, "path")?;
    validate_percent_escapes(&components.query, "query")?;
    validate_percent_escapes(&components.fragment, "fragment")?;

    if !components.authority.is_empty()
        && !components.path.is_empty()
        && !components.path.starts_with('/')
    {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI path must start with '/' when authority is present",
        ));
    }
    if components.authority.is_empty() && components.path.starts_with("//") {
        return Err(UriError::new(
            UriErrorKind::InvalidComponent,
            "URI path must not start with '//' when authority is absent",
        ));
    }

    let mut total = components.path.len();
    if !components.scheme.is_empty() {
        total = total
            .checked_add(components.scheme.len())
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| UriError::new(UriErrorKind::LimitExceeded, "URI size overflow"))?;
    }
    if !components.authority.is_empty() {
        total = total
            .checked_add(components.authority.len())
            .and_then(|n| n.checked_add(2))
            .ok_or_else(|| UriError::new(UriErrorKind::LimitExceeded, "URI size overflow"))?;
    }
    if !components.query.is_empty() {
        total = total
            .checked_add(components.query.len())
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| UriError::new(UriErrorKind::LimitExceeded, "URI size overflow"))?;
    }
    if !components.fragment.is_empty() {
        total = total
            .checked_add(components.fragment.len())
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| UriError::new(UriErrorKind::LimitExceeded, "URI size overflow"))?;
    }
    check_len(total, limits.max_bytes, "built URI")?;

    let mut out = String::new();
    out.try_reserve_exact(total)
        .map_err(|_| UriError::new(UriErrorKind::LimitExceeded, "could not reserve built URI"))?;
    if !components.scheme.is_empty() {
        out.push_str(&components.scheme.to_ascii_lowercase());
        out.push(':');
    }
    if !components.authority.is_empty() {
        out.push_str("//");
        out.push_str(&components.authority);
    }
    out.push_str(&components.path);
    if !components.query.is_empty() {
        out.push('?');
        out.push_str(&components.query);
    }
    if !components.fragment.is_empty() {
        out.push('#');
        out.push_str(&components.fragment);
    }
    Ok(out)
}

/// Parse an exact query string (`k1=v1&k2=v2`) into ordered decoded `(key, value)` pairs.
/// Preserves repeated keys and insertion order. Rejects empty segments (`a=1&&b=2`).
pub fn parse_query_pairs(
    query: &str,
    limits: UriLimits,
) -> Result<Vec<(String, String)>, UriError> {
    check_len(query.len(), limits.max_bytes, "query string")?;
    let query = query.strip_prefix('?').unwrap_or(query);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut pairs = Vec::new();
    for segment in query.split('&') {
        if segment.is_empty() {
            return Err(UriError::new(
                UriErrorKind::AmbiguousQuery,
                "query string contains an empty '&' segment",
            ));
        }
        if pairs.len() >= limits.max_query_pairs {
            return Err(UriError::new(
                UriErrorKind::LimitExceeded,
                format!("query exceeds max_query_pairs ({})", limits.max_query_pairs),
            ));
        }
        let (raw_key, raw_val) = match segment.split_once('=') {
            Some((k, v)) => (k, v),
            None => (segment, ""),
        };
        let key = percent_decode(raw_key, limits)?;
        let val = percent_decode(raw_val, limits)?;
        pairs.push((key, val));
    }
    Ok(pairs)
}

/// Build a canonical percent-encoded query string from ordered `(key, value)` pairs.
pub fn build_query_pairs(
    keys: &[&str],
    values: &[&str],
    limits: UriLimits,
) -> Result<String, UriError> {
    if keys.len() != values.len() {
        return Err(UriError::new(
            UriErrorKind::AmbiguousQuery,
            "query keys and values lists must have the same length",
        ));
    }
    if keys.len() > limits.max_query_pairs {
        return Err(UriError::new(
            UriErrorKind::LimitExceeded,
            format!("query exceeds max_query_pairs ({})", limits.max_query_pairs),
        ));
    }
    let mut out = String::new();
    for (idx, (&key, &value)) in keys.iter().zip(values.iter()).enumerate() {
        let ek = percent_encode(key, limits)?;
        let ev = percent_encode(value, limits)?;
        let sep = usize::from(idx > 0);
        let next_len = out
            .len()
            .checked_add(sep)
            .and_then(|n| n.checked_add(ek.len()))
            .and_then(|n| n.checked_add(1))
            .and_then(|n| n.checked_add(ev.len()))
            .filter(|&n| n <= limits.max_bytes)
            .ok_or_else(|| {
                UriError::new(
                    UriErrorKind::LimitExceeded,
                    format!(
                        "built query string exceeds max_bytes ({})",
                        limits.max_bytes
                    ),
                )
            })?;
        out.try_reserve(next_len.saturating_sub(out.len()))
            .map_err(|_| {
                UriError::new(
                    UriErrorKind::LimitExceeded,
                    "could not reserve built query string",
                )
            })?;
        if idx > 0 {
            out.push('&');
        }
        out.push_str(&ek);
        out.push('=');
        out.push_str(&ev);
    }
    Ok(out)
}
