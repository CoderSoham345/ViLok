#![forbid(unsafe_code)]

//! Pure, bounded, in-memory XML-like structured markup parser for simple data records.
//!
//! Supported well-formed subset:
//! - Exactly one root element with optional nested elements and self-closing tags (`<tag/>`).
//! - ASCII element/attribute names matching `[A-Za-z_][A-Za-z0-9_.-]*`.
//! - Quoted attributes (`name="value"` or `name='value'`) with no duplicates per element.
//! - Predefined XML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) and
//!   bounded decimal numeric character references (`&#N;`).
//!
//! Explicitly refused (with readable errors):
//! - DTDs (`<!DOCTYPE ...>`) and entity/schema declarations (`<!ENTITY ...>`, etc.)
//! - Processing instructions (`<?...?>`, including `<?xml ...?>`)
//! - Comments (`<!-- ... -->`) and CDATA (`<![CDATA[ ... ]]>`)
//! - Custom entities, external resources, network calls, or exponential expansion
//! - Mismatched tags, duplicate attributes, stray `<` or `&`, and control chars
//!   other than `\n`, `\r`, `\t`.

/// Hard limits enforced during markup parsing and extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkupLimits {
    pub max_bytes: usize,
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_attrs_per_node: usize,
    pub max_name_bytes: usize,
    pub max_text_bytes: usize,
    pub max_output_bytes: usize,
    pub max_steps: usize,
}

impl Default for MarkupLimits {
    fn default() -> Self {
        Self {
            max_bytes: 65_536,
            max_depth: 16,
            max_nodes: 1_000,
            max_attrs_per_node: 16,
            max_name_bytes: 64,
            max_text_bytes: 4_096,
            max_output_bytes: 65_536,
            max_steps: 250_000,
        }
    }
}

/// Categories of markup parsing and resource-limit failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupErrorKind {
    UnsupportedConstruct,
    MalformedMarkup,
    InvalidName,
    InvalidEntity,
    DuplicateAttribute,
    MismatchedTag,
    ControlCharacter,
    LimitExceeded,
}

/// Structured error returned by the bounded markup parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupError {
    pub kind: MarkupErrorKind,
    pub message: String,
}

impl MarkupError {
    fn new(kind: MarkupErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn is_uncatchable(&self) -> bool {
        self.kind == MarkupErrorKind::LimitExceeded
    }
}

/// Parsed element node in an in-memory markup document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupNode {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<MarkupNode>,
}

/// Parsed single-root markup document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupDocument {
    pub root: MarkupNode,
}

fn charge_steps(steps: &mut usize, amount: usize, limit: usize) -> Result<(), MarkupError> {
    *steps = steps.checked_add(amount).ok_or_else(|| {
        MarkupError::new(
            MarkupErrorKind::LimitExceeded,
            "markup step counter overflow",
        )
    })?;
    if *steps > limit {
        return Err(MarkupError::new(
            MarkupErrorKind::LimitExceeded,
            format!("markup work exceeded max_steps ({limit})"),
        ));
    }
    Ok(())
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    nodes: usize,
    steps: usize,
    limits: MarkupLimits,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str, limits: MarkupLimits) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
            nodes: 0,
            steps: 0,
            limits,
        }
    }

    fn step(&mut self, amount: usize) -> Result<(), MarkupError> {
        charge_steps(&mut self.steps, amount, self.limits.max_steps)
    }

    fn remaining(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) -> Result<(), MarkupError> {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.step(1)?;
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_name(&mut self) -> Result<String, MarkupError> {
        let start = self.pos;
        let Some(first) = self.peek() else {
            return Err(MarkupError::new(
                MarkupErrorKind::InvalidName,
                "expected element or attribute name",
            ));
        };
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return Err(MarkupError::new(
                MarkupErrorKind::InvalidName,
                "markup name must start with an ASCII letter or '_'",
            ));
        }
        self.pos += 1;
        self.step(1)?;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') {
                if self.pos - start >= self.limits.max_name_bytes {
                    return Err(MarkupError::new(
                        MarkupErrorKind::LimitExceeded,
                        format!(
                            "markup name exceeds max_name_bytes ({})",
                            self.limits.max_name_bytes
                        ),
                    ));
                }
                self.pos += 1;
                self.step(1)?;
            } else {
                break;
            }
        }
        let name = &self.input[start..self.pos];
        let mut owned = String::new();
        owned.try_reserve_exact(name.len()).map_err(|_| {
            MarkupError::new(
                MarkupErrorKind::LimitExceeded,
                "could not reserve markup name",
            )
        })?;
        owned.push_str(name);
        Ok(owned)
    }

    fn reject_special_tag(&self) -> Result<(), MarkupError> {
        let rest = self.remaining();
        if rest.starts_with("<?") {
            return Err(MarkupError::new(
                MarkupErrorKind::UnsupportedConstruct,
                "processing instructions ('<?...?>') are not allowed",
            ));
        }
        if rest.starts_with("<!--") {
            return Err(MarkupError::new(
                MarkupErrorKind::UnsupportedConstruct,
                "markup comments ('<!--...-->') are not allowed",
            ));
        }
        if rest.starts_with("<![CDATA[") {
            return Err(MarkupError::new(
                MarkupErrorKind::UnsupportedConstruct,
                "CDATA sections are not allowed",
            ));
        }
        if rest.starts_with("<!") {
            return Err(MarkupError::new(
                MarkupErrorKind::UnsupportedConstruct,
                "DTD, entity, and schema declarations ('<!...>') are not allowed",
            ));
        }
        Ok(())
    }

    fn decode_entity(&mut self) -> Result<char, MarkupError> {
        // Current byte is '&'.
        self.pos += 1;
        let start = self.pos;
        let scan = self.remaining().len().min(13);
        self.step(scan.saturating_add(1))?;
        let Some(semi_rel) = self
            .remaining()
            .as_bytes()
            .iter()
            .take(13)
            .position(|&b| b == b';')
        else {
            return Err(MarkupError::new(
                MarkupErrorKind::InvalidEntity,
                "unterminated entity reference",
            ));
        };
        if semi_rel == 0 || semi_rel > 12 {
            return Err(MarkupError::new(
                MarkupErrorKind::InvalidEntity,
                "invalid or overly long entity reference",
            ));
        }
        let entity = &self.input[start..start + semi_rel];
        self.pos = start + semi_rel + 1;
        self.step(semi_rel + 2)?;

        let ch = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            num if num.starts_with('#') => {
                let digits = &num[1..];
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(MarkupError::new(
                        MarkupErrorKind::InvalidEntity,
                        format!("unsupported numeric entity '&{entity};'"),
                    ));
                }
                let code: u32 = digits.parse().map_err(|_| {
                    MarkupError::new(
                        MarkupErrorKind::InvalidEntity,
                        format!("numeric entity '&{entity};' out of range"),
                    )
                })?;
                let c = char::from_u32(code).ok_or_else(|| {
                    MarkupError::new(
                        MarkupErrorKind::InvalidEntity,
                        format!("numeric entity '&{entity};' is not a valid Unicode scalar"),
                    )
                })?;
                if c.is_control() && !matches!(c, '\n' | '\r' | '\t') {
                    return Err(MarkupError::new(
                        MarkupErrorKind::ControlCharacter,
                        "entity expands to a disallowed control character",
                    ));
                }
                c
            }
            _ => {
                return Err(MarkupError::new(
                    MarkupErrorKind::InvalidEntity,
                    format!("unknown or unsupported entity '&{entity};'"),
                ));
            }
        };
        Ok(ch)
    }

    fn push_bounded_char(buf: &mut String, ch: char, max_bytes: usize) -> Result<(), MarkupError> {
        let next = buf
            .len()
            .checked_add(ch.len_utf8())
            .filter(|&n| n <= max_bytes)
            .ok_or_else(|| {
                MarkupError::new(
                    MarkupErrorKind::LimitExceeded,
                    format!("markup text exceeds max_text_bytes ({max_bytes})"),
                )
            })?;
        let _ = next;
        buf.push(ch);
        Ok(())
    }

    fn parse_attr_value(&mut self) -> Result<String, MarkupError> {
        let Some(quote) = self.peek() else {
            return Err(MarkupError::new(
                MarkupErrorKind::MalformedMarkup,
                "expected quoted attribute value",
            ));
        };
        if !matches!(quote, b'"' | b'\'') {
            return Err(MarkupError::new(
                MarkupErrorKind::MalformedMarkup,
                "attribute values must be enclosed in single or double quotes",
            ));
        }
        self.pos += 1;
        self.step(1)?;
        let mut value = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == quote {
                self.pos += 1;
                self.step(1)?;
                return Ok(value);
            }
            if b == b'<' {
                return Err(MarkupError::new(
                    MarkupErrorKind::MalformedMarkup,
                    "raw '<' is not allowed inside attribute values",
                ));
            }
            if b == b'&' {
                let ch = self.decode_entity()?;
                Self::push_bounded_char(&mut value, ch, self.limits.max_text_bytes)?;
            } else {
                let ch = self.remaining().chars().next().ok_or_else(|| {
                    MarkupError::new(MarkupErrorKind::MalformedMarkup, "unexpected end of input")
                })?;
                if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
                    return Err(MarkupError::new(
                        MarkupErrorKind::ControlCharacter,
                        "attribute value contains a disallowed control character",
                    ));
                }
                self.pos += ch.len_utf8();
                self.step(1)?;
                Self::push_bounded_char(&mut value, ch, self.limits.max_text_bytes)?;
            }
        }
        Err(MarkupError::new(
            MarkupErrorKind::MalformedMarkup,
            "unclosed attribute value",
        ))
    }

    fn parse_element(&mut self, depth: usize) -> Result<MarkupNode, MarkupError> {
        if depth > self.limits.max_depth {
            return Err(MarkupError::new(
                MarkupErrorKind::LimitExceeded,
                format!(
                    "markup nesting exceeds max_depth ({})",
                    self.limits.max_depth
                ),
            ));
        }
        self.nodes = self.nodes.checked_add(1).ok_or_else(|| {
            MarkupError::new(
                MarkupErrorKind::LimitExceeded,
                "markup node counter overflow",
            )
        })?;
        if self.nodes > self.limits.max_nodes {
            return Err(MarkupError::new(
                MarkupErrorKind::LimitExceeded,
                format!(
                    "markup node count exceeds max_nodes ({})",
                    self.limits.max_nodes
                ),
            ));
        }
        self.reject_special_tag()?;
        if !self.remaining().starts_with('<') {
            return Err(MarkupError::new(
                MarkupErrorKind::MalformedMarkup,
                "expected '<' to start an element",
            ));
        }
        self.pos += 1;
        self.step(1)?;
        let name = self.parse_name()?;
        let mut attributes: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;

        loop {
            self.skip_ws()?;
            if self.remaining().starts_with("/>") {
                self.pos += 2;
                self.step(2)?;
                self_closing = true;
                break;
            }
            if self.remaining().starts_with('>') {
                self.pos += 1;
                self.step(1)?;
                break;
            }
            if self.pos >= self.bytes.len() {
                return Err(MarkupError::new(
                    MarkupErrorKind::MalformedMarkup,
                    format!("unclosed start tag '<{name}'"),
                ));
            }
            if attributes.len() >= self.limits.max_attrs_per_node {
                return Err(MarkupError::new(
                    MarkupErrorKind::LimitExceeded,
                    format!(
                        "element '<{name}>' exceeds max_attrs_per_node ({})",
                        self.limits.max_attrs_per_node
                    ),
                ));
            }
            let attr_name = self.parse_name()?;
            if attributes
                .iter()
                .any(|(existing, _)| existing == &attr_name)
            {
                return Err(MarkupError::new(
                    MarkupErrorKind::DuplicateAttribute,
                    format!("duplicate attribute '{attr_name}' on element '<{name}>'"),
                ));
            }
            self.skip_ws()?;
            if self.peek() != Some(b'=') {
                return Err(MarkupError::new(
                    MarkupErrorKind::MalformedMarkup,
                    format!("expected '=' after attribute '{attr_name}'"),
                ));
            }
            self.pos += 1;
            self.step(1)?;
            self.skip_ws()?;
            let attr_value = self.parse_attr_value()?;
            attributes.push((attr_name, attr_value));
        }

        let mut text = String::new();
        let mut children = Vec::new();

        if !self_closing {
            loop {
                if self.pos >= self.bytes.len() {
                    return Err(MarkupError::new(
                        MarkupErrorKind::MismatchedTag,
                        format!("unclosed element '<{name}>'"),
                    ));
                }
                if self.remaining().starts_with("</") {
                    self.pos += 2;
                    self.step(2)?;
                    let close_name = self.parse_name()?;
                    self.skip_ws()?;
                    if self.peek() != Some(b'>') {
                        return Err(MarkupError::new(
                            MarkupErrorKind::MalformedMarkup,
                            format!("expected '>' after closing tag '</{close_name}'"),
                        ));
                    }
                    self.pos += 1;
                    self.step(1)?;
                    if close_name != name {
                        return Err(MarkupError::new(
                            MarkupErrorKind::MismatchedTag,
                            format!("mismatched closing tag '</{close_name}>' for '<{name}>'"),
                        ));
                    }
                    break;
                }
                if self.peek() == Some(b'<') {
                    self.reject_special_tag()?;
                    let child = self.parse_element(depth + 1)?;
                    children.push(child);
                } else if self.peek() == Some(b'&') {
                    let ch = self.decode_entity()?;
                    Self::push_bounded_char(&mut text, ch, self.limits.max_text_bytes)?;
                } else {
                    let ch = self.remaining().chars().next().ok_or_else(|| {
                        MarkupError::new(
                            MarkupErrorKind::MalformedMarkup,
                            "unexpected end of input",
                        )
                    })?;
                    if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
                        return Err(MarkupError::new(
                            MarkupErrorKind::ControlCharacter,
                            "element text contains a disallowed control character",
                        ));
                    }
                    self.pos += ch.len_utf8();
                    self.step(1)?;
                    Self::push_bounded_char(&mut text, ch, self.limits.max_text_bytes)?;
                }
            }
        }

        Ok(MarkupNode {
            name,
            attributes,
            text,
            children,
        })
    }
}

/// Parse a bounded, well-formed single-root markup document.
pub fn parse_markup(input: &str, limits: MarkupLimits) -> Result<MarkupDocument, MarkupError> {
    parse_markup_metered(input, limits, &mut 0)
}

/// Record the parser counter on both success and failure.
pub fn parse_markup_metered(
    input: &str,
    limits: MarkupLimits,
    steps: &mut usize,
) -> Result<MarkupDocument, MarkupError> {
    if input.len() > limits.max_bytes {
        return Err(MarkupError::new(
            MarkupErrorKind::LimitExceeded,
            format!("markup input exceeds max_bytes ({})", limits.max_bytes),
        ));
    }
    let mut parser = Parser::new(input, limits);
    parser.steps = *steps;
    let result = (|| {
        parser.skip_ws()?;
        if parser.pos >= parser.bytes.len() {
            return Err(MarkupError::new(
                MarkupErrorKind::MalformedMarkup,
                "markup document is empty",
            ));
        }
        parser.reject_special_tag()?;
        let root = parser.parse_element(1)?;
        parser.skip_ws()?;
        if parser.pos < parser.bytes.len() {
            parser.reject_special_tag()?;
            return Err(MarkupError::new(
                MarkupErrorKind::MalformedMarkup,
                "markup document must contain exactly one root element",
            ));
        }
        Ok(MarkupDocument { root })
    })();
    *steps = parser.steps;
    result
}

fn collect_elements_by_name<'a>(
    node: &'a MarkupNode,
    tag_name: &str,
    out: &mut Vec<&'a MarkupNode>,
    steps: &mut usize,
    max_steps: usize,
) -> Result<(), MarkupError> {
    charge_steps(steps, 1 + node.name.len().min(tag_name.len()), max_steps)?;
    if node.name == tag_name {
        out.push(node);
    }
    for child in &node.children {
        collect_elements_by_name(child, tag_name, out, steps, max_steps)?;
    }
    Ok(())
}

/// Count all elements with the given tag name in document order.
pub fn count_elements(doc: &MarkupDocument, tag_name: &str) -> usize {
    count_elements_metered(doc, tag_name, &mut 0, usize::MAX)
        .expect("document traversal cannot exceed usize::MAX")
}

pub fn count_elements_metered(
    doc: &MarkupDocument,
    tag_name: &str,
    steps: &mut usize,
    max_steps: usize,
) -> Result<usize, MarkupError> {
    let mut matched = Vec::new();
    collect_elements_by_name(&doc.root, tag_name, &mut matched, steps, max_steps)?;
    Ok(matched.len())
}

/// Extract text content of all elements matching `tag_name` in document order.
pub fn extract_element_texts(
    doc: &MarkupDocument,
    tag_name: &str,
    max_output_bytes: usize,
) -> Result<Vec<String>, MarkupError> {
    extract_element_texts_metered(doc, tag_name, max_output_bytes, &mut 0, usize::MAX)
}

pub fn extract_element_texts_metered(
    doc: &MarkupDocument,
    tag_name: &str,
    max_output_bytes: usize,
    steps: &mut usize,
    max_steps: usize,
) -> Result<Vec<String>, MarkupError> {
    let mut matched = Vec::new();
    collect_elements_by_name(&doc.root, tag_name, &mut matched, steps, max_steps)?;
    let mut total = 0usize;
    let mut out = Vec::new();
    for node in matched {
        total = total
            .checked_add(node.text.len())
            .filter(|&n| n <= max_output_bytes)
            .ok_or_else(|| {
                MarkupError::new(
                    MarkupErrorKind::LimitExceeded,
                    format!("extracted markup text exceeds max_output_bytes ({max_output_bytes})"),
                )
            })?;
        charge_steps(steps, 1 + node.text.len(), max_steps)?;
        out.push(node.text.clone());
    }
    Ok(out)
}

/// Extract values of `attr_name` from matching elements that declare it.
pub fn extract_element_attrs(
    doc: &MarkupDocument,
    tag_name: &str,
    attr_name: &str,
    max_output_bytes: usize,
) -> Result<Vec<String>, MarkupError> {
    extract_element_attrs_metered(
        doc,
        tag_name,
        attr_name,
        max_output_bytes,
        &mut 0,
        usize::MAX,
    )
}

pub fn extract_element_attrs_metered(
    doc: &MarkupDocument,
    tag_name: &str,
    attr_name: &str,
    max_output_bytes: usize,
    steps: &mut usize,
    max_steps: usize,
) -> Result<Vec<String>, MarkupError> {
    let mut matched = Vec::new();
    collect_elements_by_name(&doc.root, tag_name, &mut matched, steps, max_steps)?;
    let mut total = 0usize;
    let mut out = Vec::new();
    for node in matched {
        let mut found = None;
        for (k, value) in &node.attributes {
            charge_steps(steps, 1 + k.len().min(attr_name.len()), max_steps)?;
            if k == attr_name {
                found = Some(value);
                break;
            }
        }
        if let Some(value) = found {
            total = total
                .checked_add(value.len())
                .filter(|&n| n <= max_output_bytes)
                .ok_or_else(|| {
                    MarkupError::new(
                        MarkupErrorKind::LimitExceeded,
                        format!(
                            "extracted markup attributes exceed max_output_bytes ({max_output_bytes})"
                        ),
                    )
                })?;
            charge_steps(steps, 1 + value.len(), max_steps)?;
            out.push(value.clone());
        }
    }
    Ok(out)
}

/// Extract text content of direct `child_tag` children of every `parent_tag` element.
pub fn extract_children_texts(
    doc: &MarkupDocument,
    parent_tag: &str,
    child_tag: &str,
    max_output_bytes: usize,
) -> Result<Vec<String>, MarkupError> {
    extract_children_texts_metered(
        doc,
        parent_tag,
        child_tag,
        max_output_bytes,
        &mut 0,
        usize::MAX,
    )
}

pub fn extract_children_texts_metered(
    doc: &MarkupDocument,
    parent_tag: &str,
    child_tag: &str,
    max_output_bytes: usize,
    steps: &mut usize,
    max_steps: usize,
) -> Result<Vec<String>, MarkupError> {
    let mut parents = Vec::new();
    collect_elements_by_name(&doc.root, parent_tag, &mut parents, steps, max_steps)?;
    let mut total = 0usize;
    let mut out = Vec::new();
    for parent in parents {
        for child in &parent.children {
            charge_steps(steps, 1 + child.name.len().min(child_tag.len()), max_steps)?;
            if child.name == child_tag {
                total = total
                    .checked_add(child.text.len())
                    .filter(|&n| n <= max_output_bytes)
                    .ok_or_else(|| {
                        MarkupError::new(
                            MarkupErrorKind::LimitExceeded,
                            format!(
                                "extracted child markup text exceeds max_output_bytes ({max_output_bytes})"
                            ),
                        )
                    })?;
                charge_steps(steps, 1 + child.text.len(), max_steps)?;
                out.push(child.text.clone());
            }
        }
    }
    Ok(out)
}
