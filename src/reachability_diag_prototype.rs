//! Isolated, safe-Rust advisory control-flow reachability and redundant-branch prototype (#423).
//! Zero external dependencies, zero unsafe, no I/O, no changes to execution semantics.
//!
//! Uses `#274`-compatible half-open UTF-8 byte spans, deterministic ordering, bounded
//! work limits, and conservative analysis to avoid false positives on loops, `try`,
//! short-circuit conditions, and uncertain inputs.

#![forbid(unsafe_code)]

pub const DEFAULT_MAX_NODES: usize = 4_096;
/// Hard ceiling on recursive nesting depth, independent of caller-supplied `max_nodes`.
pub const MAX_NESTING_DEPTH: usize = 64;

/// Half-open UTF-8 byte range `start..end` matching `source_span_prototype::SourceSpan` (#274).
/// Callers should supply prevalidated spans where `start <= end`; reversed spans are rejected
/// conservatively and counted in `AnalysisReport::invalid_spans`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

impl ByteSpan {
    pub fn is_valid(self) -> bool {
        self.start <= self.end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondKind {
    AlwaysTrue,
    AlwaysFalse,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Normal {
        span: ByteSpan,
    },
    Return {
        span: ByteSpan,
    },
    Break {
        span: ByteSpan,
    },
    Continue {
        span: ByteSpan,
    },
    Branch {
        span: ByteSpan,
        cond: CondKind,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    Loop {
        span: ByteSpan,
        body: Vec<Stmt>,
    },
    Try {
        span: ByteSpan,
        body: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
}

impl Stmt {
    fn span(&self) -> ByteSpan {
        match self {
            Stmt::Normal { span }
            | Stmt::Return { span }
            | Stmt::Break { span }
            | Stmt::Continue { span }
            | Stmt::Branch { span, .. }
            | Stmt::Loop { span, .. }
            | Stmt::Try { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticKind {
    UnreachableStatement,
    RedundantConditionTrue,
    RedundantConditionFalse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachabilityDiagnostic {
    pub span: ByteSpan,
    pub kind: DiagnosticKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisReport {
    pub diagnostics: Vec<ReachabilityDiagnostic>,
    pub nodes_visited: usize,
    pub invalid_spans: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continues,
    Terminates,
}

/// Run a conservative, read-only reachability pass over a checked statement block.
pub fn analyze_block(stmts: &[Stmt], max_nodes: usize) -> AnalysisReport {
    let mut analyzer = Analyzer {
        diagnostics: Vec::new(),
        nodes_visited: 0,
        invalid_spans: 0,
        max_nodes: max_nodes.min(DEFAULT_MAX_NODES),
        truncated: false,
    };
    let _ = analyzer.visit_block(stmts, 0);
    analyzer
        .diagnostics
        .sort_by_key(|d| (d.span.start, d.span.end, d.kind));
    AnalysisReport {
        diagnostics: analyzer.diagnostics,
        nodes_visited: analyzer.nodes_visited,
        invalid_spans: analyzer.invalid_spans,
        truncated: analyzer.truncated,
    }
}

struct Analyzer {
    diagnostics: Vec<ReachabilityDiagnostic>,
    nodes_visited: usize,
    invalid_spans: usize,
    max_nodes: usize,
    truncated: bool,
}

impl Analyzer {
    fn visit_node(&mut self) -> bool {
        if self.nodes_visited >= self.max_nodes {
            self.truncated = true;
            return false;
        }
        self.nodes_visited += 1;
        true
    }

    fn push_diagnostic(&mut self, span: ByteSpan, kind: DiagnosticKind, message: &str) {
        if !span.is_valid() {
            self.invalid_spans += 1;
            return;
        }
        self.diagnostics.push(ReachabilityDiagnostic {
            span,
            kind,
            message: message.to_string(),
        });
    }

    fn visit_block(&mut self, stmts: &[Stmt], depth: usize) -> Flow {
        if depth >= MAX_NESTING_DEPTH {
            self.truncated = true;
            return Flow::Continues;
        }
        let mut terminated = false;
        for stmt in stmts {
            if !self.visit_node() {
                return Flow::Continues;
            }
            if !stmt.span().is_valid() {
                self.invalid_spans += 1;
                continue;
            }
            if terminated {
                self.push_diagnostic(
                    stmt.span(),
                    DiagnosticKind::UnreachableStatement,
                    "statement is unreachable after an earlier exit path",
                );
                // Continue counting nodes only via loop; do not cascade nested diagnostics.
                continue;
            }
            let flow = self.visit_stmt(stmt, depth);
            if flow == Flow::Terminates {
                terminated = true;
            }
        }
        if terminated {
            Flow::Terminates
        } else {
            Flow::Continues
        }
    }

    fn visit_stmt(&mut self, stmt: &Stmt, depth: usize) -> Flow {
        match stmt {
            Stmt::Normal { .. } => Flow::Continues,
            Stmt::Return { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => Flow::Terminates,
            Stmt::Branch {
                span,
                cond,
                then_body,
                else_body,
            } => match cond {
                CondKind::AlwaysTrue => {
                    self.push_diagnostic(
                        *span,
                        DiagnosticKind::RedundantConditionTrue,
                        "condition is always true",
                    );
                    let then_flow = self.visit_block(then_body, depth + 1);
                    // Dead else arm statements are skipped conservatively without false cascade.
                    then_flow
                }
                CondKind::AlwaysFalse => {
                    self.push_diagnostic(
                        *span,
                        DiagnosticKind::RedundantConditionFalse,
                        "condition is always false",
                    );
                    if else_body.is_empty() {
                        Flow::Continues
                    } else {
                        self.visit_block(else_body, depth + 1)
                    }
                }
                CondKind::Uncertain => {
                    let then_flow = self.visit_block(then_body, depth + 1);
                    let else_flow = if else_body.is_empty() {
                        Flow::Continues
                    } else {
                        self.visit_block(else_body, depth + 1)
                    };
                    if then_flow == Flow::Terminates && else_flow == Flow::Terminates {
                        Flow::Terminates
                    } else {
                        Flow::Continues
                    }
                }
            },
            Stmt::Loop { body, .. } => {
                // Analyze body for internal unreachable statements, but conservatively assume
                // a loop may finish or exit unless proven otherwise.
                let _ = self.visit_block(body, depth + 1);
                Flow::Continues
            }
            Stmt::Try {
                body, otherwise, ..
            } => {
                // Body may raise a catchable error at any point and jump to `otherwise`.
                let body_flow = self.visit_block(body, depth + 1);
                let other_flow = if otherwise.is_empty() {
                    Flow::Continues
                } else {
                    self.visit_block(otherwise, depth + 1)
                };
                if body_flow == Flow::Terminates && other_flow == Flow::Terminates {
                    Flow::Terminates
                } else {
                    Flow::Continues
                }
            }
        }
    }
}
