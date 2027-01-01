//! Isolated, safe-Rust bounded streaming CSV validation-report prototype (#427).
//! Zero external dependencies, zero unsafe, no I/O, no unapproved syntax.
//!
//! Collects a bounded list of row/column diagnostics over caller-supplied CSV text
//! and an explicit [`csv::CsvSchema`], without publishing partial tables.

#![forbid(unsafe_code)]

#[path = "csv_prototype.rs"]
pub mod csv;

use csv::{CsvColumnKind, CsvLimits, CsvSchema, CsvTable, CsvValue};

pub const DEFAULT_MAX_DIAGNOSTICS: usize = 32;

#[derive(Debug, Clone, Copy)]
pub struct ValidationLimits {
    pub csv: CsvLimits,
    pub max_diagnostics: usize,
}

impl Default for ValidationLimits {
    fn default() -> Self {
        Self {
            csv: CsvLimits::default(),
            max_diagnostics: DEFAULT_MAX_DIAGNOSTICS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationErrorKind {
    InputTooLarge,
    InvalidSchema,
    MissingHeader,
    HeaderMismatch,
    ColumnCountMismatch,
    CellTooLong,
    UnterminatedQuote,
    UnexpectedQuote,
    RowLimitExceeded,
    InvalidDecimal,
    InvalidFlag,
    WorkBudgetExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationDiagnostic {
    /// 1-based CSV record number (header is row 1), when tied to a record.
    pub row: Option<usize>,
    /// 1-based column number, when tied to a column.
    pub column: Option<usize>,
    pub kind: ValidationErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvValidationReport {
    /// Present only when validation succeeded with zero diagnostics and no truncation.
    pub valid_table: Option<CsvTable>,
    pub diagnostics: Vec<ValidationDiagnostic>,
    /// True when more diagnostics existed beyond `max_diagnostics` or scanning stopped early.
    pub truncated: bool,
    pub rows_scanned: usize,
    pub work_used: usize,
}

impl CsvValidationReport {
    pub fn is_valid(&self) -> bool {
        self.valid_table.is_some() && self.diagnostics.is_empty() && !self.truncated
    }
}

/// Validate CSV text against an explicit schema using bounded diagnostics and work budget.
pub fn validate_csv(
    input: &str,
    schema: &CsvSchema,
    limits: ValidationLimits,
) -> CsvValidationReport {
    let mut work = 0usize;
    let mut diagnostics = Vec::new();
    let mut truncated = false;

    let push_diag = |diags: &mut Vec<ValidationDiagnostic>,
                     trunc: &mut bool,
                     row: Option<usize>,
                     column: Option<usize>,
                     kind: ValidationErrorKind,
                     message: String|
     -> bool {
        if diags.len() >= limits.max_diagnostics {
            *trunc = true;
            return false;
        }
        diags.push(ValidationDiagnostic {
            row,
            column,
            kind,
            message,
        });
        true
    };

    if input.len() > limits.csv.max_bytes {
        push_diag(
            &mut diagnostics,
            &mut truncated,
            None,
            None,
            ValidationErrorKind::InputTooLarge,
            format!(
                "csv input exceeds max bytes limit ({} > {})",
                input.len(),
                limits.csv.max_bytes
            ),
        );
        return CsvValidationReport {
            valid_table: None,
            diagnostics,
            truncated,
            rows_scanned: 0,
            work_used: work,
        };
    }

    if schema.columns.is_empty() || schema.columns.len() > limits.csv.max_columns {
        push_diag(
            &mut diagnostics,
            &mut truncated,
            None,
            None,
            ValidationErrorKind::InvalidSchema,
            format!(
                "schema column count {} is outside 1..={}",
                schema.columns.len(),
                limits.csv.max_columns
            ),
        );
        return CsvValidationReport {
            valid_table: None,
            diagnostics,
            truncated,
            rows_scanned: 0,
            work_used: work,
        };
    }

    let mut scanner = RowScanner::new(input, limits.csv, &mut work);
    let mut rows_scanned = 0usize;
    let mut parsed_rows: Vec<Vec<CsvValue>> = Vec::new();

    // Header row (record 1).
    let header = match scanner.next_row() {
        ScanResult::Eof => {
            push_diag(
                &mut diagnostics,
                &mut truncated,
                Some(1),
                None,
                ValidationErrorKind::MissingHeader,
                "csv input is missing required header row".to_string(),
            );
            return CsvValidationReport {
                valid_table: None,
                diagnostics,
                truncated,
                rows_scanned: 0,
                work_used: *scanner.work,
            };
        }
        ScanResult::Error(kind, msg, col) => {
            if kind == ValidationErrorKind::WorkBudgetExceeded {
                truncated = true;
            }
            push_diag(&mut diagnostics, &mut truncated, Some(1), col, kind, msg);
            return CsvValidationReport {
                valid_table: None,
                diagnostics,
                truncated,
                rows_scanned: 1,
                work_used: *scanner.work,
            };
        }
        ScanResult::Row(cells) => cells,
    };
    rows_scanned += 1;

    if header.len() != schema.columns.len() {
        push_diag(
            &mut diagnostics,
            &mut truncated,
            Some(1),
            None,
            ValidationErrorKind::ColumnCountMismatch,
            format!(
                "row 1: header has {} columns, expected {}",
                header.len(),
                schema.columns.len()
            ),
        );
    } else {
        for (idx, (got, spec)) in header.iter().zip(schema.columns.iter()).enumerate() {
            if !spend_work(
                scanner.work,
                limits.csv.max_work,
                got.len().saturating_add(spec.name.len()),
            ) {
                push_diag(
                    &mut diagnostics,
                    &mut truncated,
                    Some(1),
                    Some(idx + 1),
                    ValidationErrorKind::WorkBudgetExceeded,
                    format!("csv work budget exceeded ({})", limits.csv.max_work),
                );
                return CsvValidationReport {
                    valid_table: None,
                    diagnostics,
                    truncated: true,
                    rows_scanned,
                    work_used: *scanner.work,
                };
            }
            if got != &spec.name {
                push_diag(
                    &mut diagnostics,
                    &mut truncated,
                    Some(1),
                    Some(idx + 1),
                    ValidationErrorKind::HeaderMismatch,
                    format!(
                        "row 1, col {}: header mismatch, expected {:?}, got {:?}",
                        idx + 1,
                        spec.name,
                        got
                    ),
                );
            }
        }
    }

    // Stream data rows.
    let mut data_row_count = 0usize;
    loop {
        if truncated {
            break;
        }
        let next = scanner.next_row();
        match next {
            ScanResult::Eof => break,
            ScanResult::Error(kind, msg, col) => {
                rows_scanned += 1;
                data_row_count += 1;
                if data_row_count > limits.csv.max_rows {
                    push_diag(
                        &mut diagnostics,
                        &mut truncated,
                        Some(rows_scanned),
                        None,
                        ValidationErrorKind::RowLimitExceeded,
                        format!(
                            "csv row count {} exceeds limit {}",
                            data_row_count, limits.csv.max_rows
                        ),
                    );
                    truncated = true;
                    break;
                }
                let fatal = matches!(
                    kind,
                    ValidationErrorKind::WorkBudgetExceeded
                        | ValidationErrorKind::UnterminatedQuote
                ) || msg.contains("quoted field exceeds max length");
                let pushed = push_diag(
                    &mut diagnostics,
                    &mut truncated,
                    Some(rows_scanned),
                    col,
                    kind,
                    msg,
                );
                if fatal {
                    truncated = true;
                    break;
                }
                if !pushed {
                    break;
                }
            }
            ScanResult::Row(raw_row) => {
                rows_scanned += 1;
                data_row_count += 1;
                if data_row_count > limits.csv.max_rows {
                    push_diag(
                        &mut diagnostics,
                        &mut truncated,
                        Some(rows_scanned),
                        None,
                        ValidationErrorKind::RowLimitExceeded,
                        format!(
                            "csv row count {} exceeds limit {}",
                            data_row_count, limits.csv.max_rows
                        ),
                    );
                    truncated = true;
                    break;
                }

                if raw_row.len() != schema.columns.len() {
                    push_diag(
                        &mut diagnostics,
                        &mut truncated,
                        Some(rows_scanned),
                        None,
                        ValidationErrorKind::ColumnCountMismatch,
                        format!(
                            "row {}: expected {} columns, found {}",
                            rows_scanned,
                            schema.columns.len(),
                            raw_row.len()
                        ),
                    );
                    continue;
                }

                let mut parsed = Vec::with_capacity(schema.columns.len());
                let mut row_ok = true;
                for (c_idx, (cell, spec)) in raw_row.iter().zip(schema.columns.iter()).enumerate() {
                    if !spend_work(scanner.work, limits.csv.max_work, cell.len().max(1)) {
                        push_diag(
                            &mut diagnostics,
                            &mut truncated,
                            Some(rows_scanned),
                            Some(c_idx + 1),
                            ValidationErrorKind::WorkBudgetExceeded,
                            format!("csv work budget exceeded ({})", limits.csv.max_work),
                        );
                        truncated = true;
                        row_ok = false;
                        break;
                    }
                    match convert_cell(cell, spec.kind, rows_scanned, c_idx + 1) {
                        Ok(val) => parsed.push(val),
                        Err((kind, msg)) => {
                            row_ok = false;
                            if !push_diag(
                                &mut diagnostics,
                                &mut truncated,
                                Some(rows_scanned),
                                Some(c_idx + 1),
                                kind,
                                msg,
                            ) {
                                break;
                            }
                        }
                    }
                }
                if diagnostics.is_empty() && row_ok && !truncated {
                    parsed_rows.push(parsed);
                } else {
                    // Never keep partial table rows once any error occurs.
                    parsed_rows.clear();
                }
            }
        }
    }

    let work_used = *scanner.work;
    if diagnostics.is_empty() && !truncated {
        // Account for schema column names, matching csv_prototype::decode_csv_with_work.
        let mut final_work = work_used;
        for column in &schema.columns {
            if !spend_work(
                &mut final_work,
                limits.csv.max_work,
                column.name.len().max(1),
            ) {
                push_diag(
                    &mut diagnostics,
                    &mut truncated,
                    None,
                    None,
                    ValidationErrorKind::WorkBudgetExceeded,
                    format!("csv work budget exceeded ({})", limits.csv.max_work),
                );
                return CsvValidationReport {
                    valid_table: None,
                    diagnostics,
                    truncated: true,
                    rows_scanned,
                    work_used: final_work,
                };
            }
        }
        CsvValidationReport {
            valid_table: Some(CsvTable {
                schema: schema.clone(),
                rows: parsed_rows,
            }),
            diagnostics,
            truncated: false,
            rows_scanned,
            work_used: final_work,
        }
    } else {
        CsvValidationReport {
            valid_table: None,
            diagnostics,
            truncated,
            rows_scanned,
            work_used,
        }
    }
}

enum ScanResult {
    Row(Vec<String>),
    Eof,
    Error(ValidationErrorKind, String, Option<usize>),
}

struct RowScanner<'a, 'w> {
    input: &'a str,
    pos: usize,
    limits: CsvLimits,
    work: &'w mut usize,
}

impl<'a, 'w> RowScanner<'a, 'w> {
    fn new(input: &'a str, limits: CsvLimits, work: &'w mut usize) -> Self {
        Self {
            input,
            pos: 0,
            limits,
            work,
        }
    }

    fn next_row(&mut self) -> ScanResult {
        if self.pos >= self.input.len() {
            return ScanResult::Eof;
        }
        let mut row = Vec::new();
        let bytes = self.input.as_bytes();
        loop {
            let col_num = row.len() + 1;
            let mut field = String::new();
            if self.pos < bytes.len() && bytes[self.pos] == b'"' {
                self.pos += 1;
                if !spend_work(self.work, self.limits.max_work, 1) {
                    return ScanResult::Error(
                        ValidationErrorKind::WorkBudgetExceeded,
                        format!("csv work budget exceeded ({})", self.limits.max_work),
                        Some(col_num),
                    );
                }
                let mut closed = false;
                while self.pos < bytes.len() {
                    if !spend_work(self.work, self.limits.max_work, 1) {
                        return ScanResult::Error(
                            ValidationErrorKind::WorkBudgetExceeded,
                            format!("csv work budget exceeded ({})", self.limits.max_work),
                            Some(col_num),
                        );
                    }
                    if bytes[self.pos] == b'"' {
                        if self.pos + 1 < bytes.len() && bytes[self.pos + 1] == b'"' {
                            field.push('"');
                            self.pos += 2;
                        } else {
                            self.pos += 1;
                            closed = true;
                            break;
                        }
                    } else {
                        let ch = self.input[self.pos..].chars().next().unwrap_or('\0');
                        field.push(ch);
                        self.pos += ch.len_utf8();
                    }
                    if field.len() > self.limits.max_cell_len {
                        // Do not guess line boundaries inside a quoted field that may hold newlines.
                        return ScanResult::Error(
                            ValidationErrorKind::CellTooLong,
                            format!(
                                "col {}: quoted field exceeds max length ({})",
                                col_num, self.limits.max_cell_len
                            ),
                            Some(col_num),
                        );
                    }
                }
                if !closed {
                    return ScanResult::Error(
                        ValidationErrorKind::UnterminatedQuote,
                        format!("col {}: unterminated quoted field", col_num),
                        Some(col_num),
                    );
                }
                if self.pos < bytes.len()
                    && bytes[self.pos] != b','
                    && bytes[self.pos] != b'\n'
                    && bytes[self.pos] != b'\r'
                {
                    if !self.consume_to_eol() {
                        return ScanResult::Error(
                            ValidationErrorKind::WorkBudgetExceeded,
                            format!("csv work budget exceeded ({})", self.limits.max_work),
                            Some(col_num),
                        );
                    }
                    return ScanResult::Error(
                        ValidationErrorKind::UnexpectedQuote,
                        format!("col {}: unexpected character after closing quote", col_num),
                        Some(col_num),
                    );
                }
            } else {
                while self.pos < bytes.len() {
                    let b = bytes[self.pos];
                    if b == b',' || b == b'\n' || b == b'\r' {
                        break;
                    }
                    if b == b'"' {
                        if !self.consume_to_eol() {
                            return ScanResult::Error(
                                ValidationErrorKind::WorkBudgetExceeded,
                                format!("csv work budget exceeded ({})", self.limits.max_work),
                                Some(col_num),
                            );
                        }
                        return ScanResult::Error(
                            ValidationErrorKind::UnexpectedQuote,
                            format!("col {}: unexpected quote inside unquoted field", col_num),
                            Some(col_num),
                        );
                    }
                    if !spend_work(self.work, self.limits.max_work, 1) {
                        return ScanResult::Error(
                            ValidationErrorKind::WorkBudgetExceeded,
                            format!("csv work budget exceeded ({})", self.limits.max_work),
                            Some(col_num),
                        );
                    }
                    let ch = self.input[self.pos..].chars().next().unwrap_or('\0');
                    field.push(ch);
                    self.pos += ch.len_utf8();
                    if field.len() > self.limits.max_cell_len {
                        if !self.consume_to_eol() {
                            return ScanResult::Error(
                                ValidationErrorKind::WorkBudgetExceeded,
                                format!("csv work budget exceeded ({})", self.limits.max_work),
                                Some(col_num),
                            );
                        }
                        return ScanResult::Error(
                            ValidationErrorKind::CellTooLong,
                            format!(
                                "col {}: csv cell exceeds max length ({})",
                                col_num, self.limits.max_cell_len
                            ),
                            Some(col_num),
                        );
                    }
                }
            }

            if row.len() >= self.limits.max_columns {
                if !self.consume_to_eol() {
                    return ScanResult::Error(
                        ValidationErrorKind::WorkBudgetExceeded,
                        format!("csv work budget exceeded ({})", self.limits.max_work),
                        Some(col_num),
                    );
                }
                return ScanResult::Error(
                    ValidationErrorKind::ColumnCountMismatch,
                    format!(
                        "row exceeds max columns limit ({})",
                        self.limits.max_columns
                    ),
                    Some(col_num),
                );
            }
            row.push(field);

            if self.pos >= bytes.len() {
                break;
            }
            if bytes[self.pos] == b',' {
                if !spend_work(self.work, self.limits.max_work, 1) {
                    return ScanResult::Error(
                        ValidationErrorKind::WorkBudgetExceeded,
                        format!("csv work budget exceeded ({})", self.limits.max_work),
                        Some(col_num),
                    );
                }
                self.pos += 1;
                continue;
            }
            if bytes[self.pos] == b'\r' {
                if !spend_work(self.work, self.limits.max_work, 1) {
                    return ScanResult::Error(
                        ValidationErrorKind::WorkBudgetExceeded,
                        format!("csv work budget exceeded ({})", self.limits.max_work),
                        Some(col_num),
                    );
                }
                self.pos += 1;
                if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
                    if !spend_work(self.work, self.limits.max_work, 1) {
                        return ScanResult::Error(
                            ValidationErrorKind::WorkBudgetExceeded,
                            format!("csv work budget exceeded ({})", self.limits.max_work),
                            Some(col_num),
                        );
                    }
                    self.pos += 1;
                }
                break;
            }
            if bytes[self.pos] == b'\n' {
                if !spend_work(self.work, self.limits.max_work, 1) {
                    return ScanResult::Error(
                        ValidationErrorKind::WorkBudgetExceeded,
                        format!("csv work budget exceeded ({})", self.limits.max_work),
                        Some(col_num),
                    );
                }
                self.pos += 1;
                break;
            }
        }
        ScanResult::Row(row)
    }

    fn consume_to_eol(&mut self) -> bool {
        let bytes = self.input.as_bytes();
        while self.pos < bytes.len() {
            if !spend_work(self.work, self.limits.max_work, 1) {
                return false;
            }
            let b = bytes[self.pos];
            self.pos += 1;
            if b == b'\r' {
                if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
                    if !spend_work(self.work, self.limits.max_work, 1) {
                        return false;
                    }
                    self.pos += 1;
                }
                break;
            }
            if b == b'\n' {
                break;
            }
        }
        true
    }
}

fn spend_work(work: &mut usize, max_work: usize, cost: usize) -> bool {
    match work.checked_add(cost) {
        Some(next) if next <= max_work => {
            *work = next;
            true
        }
        _ => false,
    }
}

fn convert_cell(
    cell: &str,
    kind: CsvColumnKind,
    row_num: usize,
    col_num: usize,
) -> Result<CsvValue, (ValidationErrorKind, String)> {
    match kind {
        CsvColumnKind::Text => Ok(CsvValue::Text(cell.to_string())),
        CsvColumnKind::Decimal => {
            if is_valid_exact_decimal(cell) {
                Ok(CsvValue::Decimal(cell.to_string()))
            } else {
                Err((
                    ValidationErrorKind::InvalidDecimal,
                    format!(
                        "row {}, col {}: expected {}, got {:?}",
                        row_num,
                        col_num,
                        kind.name(),
                        cell
                    ),
                ))
            }
        }
        CsvColumnKind::Flag => match cell {
            "true" => Ok(CsvValue::Flag(true)),
            "false" => Ok(CsvValue::Flag(false)),
            _ => Err((
                ValidationErrorKind::InvalidFlag,
                format!(
                    "row {}, col {}: expected {}, got {:?}",
                    row_num,
                    col_num,
                    kind.name(),
                    cell
                ),
            )),
        },
    }
}

fn is_valid_exact_decimal(s: &str) -> bool {
    let body = s.strip_prefix('-').unwrap_or(s);
    if body.is_empty() {
        return false;
    }
    let mut parts = body.split('.');
    match parts.next() {
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {}
        _ => return false,
    }
    match parts.next() {
        None => true,
        Some(frac) => {
            !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit()) && parts.next().is_none()
        }
    }
}
