//! Proposal-only reference/rename analysis over the production checked AST.
//! No program execution, files, LSP requests, syntax or new dependencies.
#![forbid(unsafe_code)]
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScopeId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SymbolKind {
    Variable,
    LoopBinding,
    TaskParam,
    Task,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Declaration,
    Read,
    Write,
    Call,
}
/// One-based, inclusive Unicode scalar columns; UTF-8 byte offsets are half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceSpan {
    pub line: usize,
    pub start_col: usize,
    pub end_col: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol<'a> {
    pub id: SymbolId,
    pub name: &'a str,
    pub kind: SymbolKind,
    pub scope_id: ScopeId,
    pub declaration: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Unique(SymbolId),
    /// Separate branch definitions which are visible after a checked join.
    Ambiguous(Vec<SymbolId>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub resolution: Resolution,
    pub role: Role,
    pub scope_id: ScopeId,
    pub span: SourceSpan,
}

/// Callers may lower the independent prototype limits, never raise the defaults.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub source_bytes: usize,
    pub symbols: usize,
    pub references: usize,
    pub scopes: usize,
    pub work: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 64 * 1024,
            symbols: 2048,
            references: 8192,
            scopes: 2048,
            work: 1_000_000,
        }
    }
}
impl Limits {
    fn clamped(self) -> Self {
        let max = Self::default();
        Self {
            source_bytes: self.source_bytes.min(max.source_bytes),
            symbols: self.symbols.min(max.symbols),
            references: self.references.min(max.references),
            scopes: self.scopes.min(max.scopes),
            work: self.work.min(max.work),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    InvalidSource(String),
    Limit(&'static str),
    InconsistentCheckedSource,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameError {
    UnknownSymbol,
    InvalidIdentifier,
    Ambiguous,
    Capture,
    Limit(&'static str),
    RejectedByChecker(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameEdit {
    pub span: SourceSpan,
    pub replacement: String,
}

/// IDs follow one-based textual declaration order, stable for this snapshot.
#[derive(Debug)]
pub struct Index<'a> {
    source: &'a str,
    limits: Limits,
    symbols: Vec<Symbol<'a>>,
    references: Vec<Reference>,
}
impl<'a> Index<'a> {
    pub fn analyze(source: &'a str, limits: Limits) -> Result<Self, AnalysisError> {
        let limits = limits.clamped();
        if source.len() > limits.source_bytes {
            return Err(AnalysisError::Limit("source bytes"));
        }
        if source.len() > limits.work {
            return Err(AnalysisError::Limit("work"));
        }
        if limits.scopes == 0 {
            return Err(AnalysisError::Limit("scopes"));
        }
        let budgets = Budgets {
            source_bytes: limits.source_bytes,
            ..Budgets::default()
        };
        let program = check_with_budgets(source, &budgets).map_err(AnalysisError::InvalidSource)?;
        Builder::new(source, limits)?.analyze(&program)
    }
    pub fn symbols(&self) -> &[Symbol<'a>] {
        &self.symbols
    }
    pub fn references(&self) -> &[Reference] {
        &self.references
    }
    pub fn reference_at(&self, line: usize, column: usize) -> Option<&Reference> {
        let start = self.references.partition_point(|r| r.span.line < line);
        self.references[start..]
            .iter()
            .take_while(|r| r.span.line == line)
            .find(|r| (r.span.start_col..=r.span.end_col).contains(&column))
    }
    pub fn rename_at(
        &self,
        line: usize,
        column: usize,
        new_name: &str,
    ) -> Result<Vec<RenameEdit>, RenameError> {
        match &self
            .reference_at(line, column)
            .ok_or(RenameError::UnknownSymbol)?
            .resolution
        {
            Resolution::Unique(id) => self.rename_symbol(*id, new_name),
            Resolution::Ambiguous(_) => Err(RenameError::Ambiguous),
        }
    }
    /// Recheck an in-memory preview, compare all semantic identities, and return
    /// an ordered plan only if every reference still points to its original binding.
    pub fn rename_symbol(
        &self,
        target: SymbolId,
        new_name: &str,
    ) -> Result<Vec<RenameEdit>, RenameError> {
        let symbol = target
            .0
            .checked_sub(1)
            .and_then(|i| self.symbols.get(i))
            .ok_or(RenameError::UnknownSymbol)?;
        if symbol.name == new_name {
            return Ok(Vec::new());
        }
        // Contextual command names are conservatively disallowed as rename
        // suggestions even when a particular parser context accepts them.
        if new_name.len() > 64
            || !parser::is_valid_name(new_name)
            || matches!(new_name, "task" | "do" | "give")
        {
            return Err(RenameError::InvalidIdentifier);
        }
        let mut edits = Vec::new();
        let mut length = self.source.len();
        for reference in &self.references {
            match &reference.resolution {
                Resolution::Ambiguous(ids) if ids.contains(&target) => {
                    return Err(RenameError::Ambiguous);
                }
                Resolution::Unique(id) if *id == target => {
                    length = length
                        .checked_sub(reference.span.byte_end - reference.span.byte_start)
                        .and_then(|n| n.checked_add(new_name.len()))
                        .ok_or(RenameError::Limit("renamed source bytes"))?;
                    edits.push(RenameEdit {
                        span: reference.span,
                        replacement: new_name.into(),
                    });
                }
                _ => {}
            }
        }
        if length > self.limits.source_bytes {
            return Err(RenameError::Limit("renamed source bytes"));
        }
        let mut preview = String::with_capacity(length);
        let mut cursor = 0;
        for edit in &edits {
            preview.push_str(&self.source[cursor..edit.span.byte_start]);
            preview.push_str(&edit.replacement);
            cursor = edit.span.byte_end;
        }
        preview.push_str(&self.source[cursor..]);
        let revised = Index::analyze(&preview, self.limits).map_err(|error| match error {
            AnalysisError::Limit(which) => RenameError::Limit(which),
            AnalysisError::InvalidSource(message) => RenameError::RejectedByChecker(message),
            AnalysisError::InconsistentCheckedSource => RenameError::Capture,
        })?;
        if revised.symbols.len() != self.symbols.len()
            || revised.references.len() != self.references.len()
        {
            return Err(RenameError::Capture);
        }
        for (before, after) in self.symbols.iter().zip(&revised.symbols) {
            let expected_name = if before.id == target {
                new_name
            } else {
                before.name
            };
            if before.id != after.id
                || before.kind != after.kind
                || before.scope_id != after.scope_id
                || after.name != expected_name
            {
                return Err(RenameError::Capture);
            }
        }
        let mut old_cursor = 0;
        let mut new_cursor = 0;
        for (before, after) in self.references.iter().zip(&revised.references) {
            let expected_start = new_cursor + (before.span.byte_start - old_cursor);
            let changed = before.resolution == Resolution::Unique(target);
            let expected_end = expected_start
                + if changed {
                    new_name.len()
                } else {
                    before.span.byte_end - before.span.byte_start
                };
            if before.resolution != after.resolution
                || before.role != after.role
                || before.scope_id != after.scope_id
                || after.span.byte_start != expected_start
                || after.span.byte_end != expected_end
            {
                return Err(RenameError::Capture);
            }
            if changed {
                old_cursor = before.span.byte_end;
                new_cursor = expected_end;
            }
        }
        Ok(edits)
    }
}

type Bindings<'a> = BTreeMap<&'a str, Vec<SymbolId>>;
type ResultOf<T = ()> = Result<T, AnalysisError>;
struct Builder<'a> {
    source: &'a str,
    limits: Limits,
    work: usize,
    scopes: usize,
    columns: Vec<usize>,
    line_starts: Vec<usize>,
    symbols: Vec<Symbol<'a>>,
    references: Vec<Reference>,
    task_names: Bindings<'a>,
}

impl<'a> Builder<'a> {
    fn new(source: &'a str, limits: Limits) -> ResultOf<Self> {
        if source.len() > limits.work {
            return Err(AnalysisError::Limit("work"));
        }
        // One scalar scan, rather than rescanning a long line for every token.
        let mut columns = vec![0; source.len() + 1];
        let mut line_starts = vec![0];
        let mut col = 1;
        for (offset, c) in source.char_indices() {
            columns[offset] = col;
            if c == '\n' {
                line_starts.push(offset + 1);
                col = 1;
            } else {
                col += 1;
            }
        }
        columns[source.len()] = col;
        Ok(Self {
            source,
            limits,
            work: source.len(),
            scopes: 1,
            columns,
            line_starts,
            symbols: Vec::new(),
            references: Vec::new(),
            task_names: BTreeMap::new(),
        })
    }
    fn charge(&mut self, amount: usize) -> ResultOf {
        self.work = self
            .work
            .checked_add(amount)
            .filter(|n| *n <= self.limits.work)
            .ok_or(AnalysisError::Limit("work"))?;
        Ok(())
    }
    fn scope(&mut self) -> ResultOf<ScopeId> {
        if self.scopes == self.limits.scopes {
            return Err(AnalysisError::Limit("scopes"));
        }
        let scope = ScopeId(self.scopes);
        self.scopes += 1;
        Ok(scope)
    }
    fn clone_bindings(&mut self, bindings: &Bindings<'a>) -> ResultOf<Bindings<'a>> {
        self.charge(bindings.values().map(|ids| 1 + ids.len()).sum())?;
        Ok(bindings.clone())
    }
    fn span(&self, name: &'a str) -> ResultOf<SourceSpan> {
        // Checked parser names are borrowed substrings of this source. Never
        // dereference a pointer, or guess from an equal-looking token.
        let start = (name.as_ptr() as usize)
            .checked_sub(self.source.as_ptr() as usize)
            .ok_or(AnalysisError::InconsistentCheckedSource)?;
        let end = start
            .checked_add(name.len())
            .filter(|n| *n <= self.source.len())
            .ok_or(AnalysisError::InconsistentCheckedSource)?;
        if name.is_empty() || self.source.get(start..end) != Some(name) || name.contains('\n') {
            return Err(AnalysisError::InconsistentCheckedSource);
        }
        Ok(SourceSpan {
            line: self.line_starts.partition_point(|offset| *offset <= start),
            start_col: self.columns[start],
            end_col: self.columns[end] - 1,
            byte_start: start,
            byte_end: end,
        })
    }
    fn add_reference(
        &mut self,
        name: &'a str,
        scope_id: ScopeId,
        role: Role,
        ids: &[SymbolId],
    ) -> ResultOf {
        if self.references.len() >= self.limits.references {
            return Err(AnalysisError::Limit("references"));
        }
        self.charge(ids.len() + 1)?;
        let resolution = match ids {
            [] => return Err(AnalysisError::InconsistentCheckedSource),
            [id] => Resolution::Unique(*id),
            more => Resolution::Ambiguous(more.to_vec()),
        };
        self.references.push(Reference {
            resolution,
            role,
            scope_id,
            span: self.span(name)?,
        });
        Ok(())
    }
    fn declare(&mut self, name: &'a str, kind: SymbolKind, scope: ScopeId) -> ResultOf<SymbolId> {
        if self.symbols.len() >= self.limits.symbols {
            return Err(AnalysisError::Limit("symbols"));
        }
        let id = SymbolId(self.symbols.len() + 1);
        self.symbols.push(Symbol {
            id,
            name,
            kind,
            scope_id: scope,
            declaration: self.span(name)?,
        });
        self.add_reference(name, scope, Role::Declaration, &[id])?;
        Ok(id)
    }
    fn assign(&mut self, name: &'a str, scope: ScopeId, env: &mut Bindings<'a>) -> ResultOf {
        if let Some(ids) = env.get(name) {
            self.add_reference(name, scope, Role::Write, ids)
        } else {
            let id = self.declare(name, SymbolKind::Variable, scope)?;
            env.insert(name, vec![id]);
            Ok(())
        }
    }
    fn use_name(
        &mut self,
        name: &'a str,
        role: Role,
        scope: ScopeId,
        env: &Bindings<'a>,
    ) -> ResultOf {
        let ids = env
            .get(name)
            .ok_or(AnalysisError::InconsistentCheckedSource)?;
        self.add_reference(name, scope, role, ids)
    }
    fn read(&mut self, name: &'a str, scope: ScopeId, env: &Bindings<'a>) -> ResultOf {
        self.use_name(name, Role::Read, scope, env)
    }
    fn write(&mut self, name: &'a str, scope: ScopeId, env: &Bindings<'a>) -> ResultOf {
        self.use_name(name, Role::Write, scope, env)
    }
    fn call(&mut self, task: &'a str, scope: ScopeId) -> ResultOf {
        // Task IDs resolve uniquely in checked source.
        let id = self
            .task_names
            .get(task)
            .and_then(|ids| ids.first())
            .copied()
            .ok_or(AnalysisError::InconsistentCheckedSource)?;
        self.add_reference(task, scope, Role::Call, &[id])
    }
    fn term(&mut self, term: &Term<'a>, scope: ScopeId, env: &Bindings<'a>) -> ResultOf {
        if let Term::Name(name) = term {
            self.read(name, scope, env)?;
        }
        Ok(())
    }
    fn terms(&mut self, terms: &[Term<'a>], scope: ScopeId, env: &Bindings<'a>) -> ResultOf {
        for term in terms {
            self.term(term, scope, env)?;
        }
        Ok(())
    }
    fn expressions(
        &mut self,
        expressions: &[Expression<'a>],
        scope: ScopeId,
        env: &Bindings<'a>,
    ) -> ResultOf {
        for expression in expressions {
            self.expression(expression, scope, env)?;
        }
        Ok(())
    }
    fn position(
        &mut self,
        position: &FixedPosition<'a>,
        scope: ScopeId,
        env: &Bindings<'a>,
    ) -> ResultOf {
        self.term(&position.0, scope, env)?;
        if let Some(second) = &position.1 {
            self.term(second, scope, env)?;
        }
        Ok(())
    }
    fn tree(&mut self, tree: &nested::Tree<'a>, scope: ScopeId, env: &Bindings<'a>) -> ResultOf {
        self.charge(1)?;
        match tree {
            nested::Tree::Leaf(term) => self.term(term, scope, env)?,
            nested::Tree::Branch(children) => {
                for child in children {
                    self.tree(child, scope, env)?;
                }
            }
        }
        Ok(())
    }
    // Exhaustive: new AST variants must explicitly account for references.
    fn expression(
        &mut self,
        expression: &Expression<'a>,
        scope: ScopeId,
        env: &Bindings<'a>,
    ) -> ResultOf {
        use Expression::*;
        self.charge(1)?;
        match expression {
            Single(term) => self.term(term, scope, env)?,
            LibraryCall(_, terms) | List(terms, _) | TupleMake(terms, _) => {
                self.terms(terms, scope, env)?
            }
            TypeOf(_, name) => {
                if let Some(name) = name {
                    self.read(name, scope, env)?;
                }
            }
            Chain(_, values) | BigChain(_, values) => self.expressions(values, scope, env)?,
            BigFromText(value)
            | Round(value, _)
            | Absolute(value)
            | SquareRoot(value)
            | RoundUp(value)
            | RoundDown(value)
            | NumberFromText(value)
            | TextFromNumber(value)
            | TextFromBoolean(value)
            | BooleanFromText(value)
            | TextLength(value)
            | Uppercase(value)
            | Lowercase(value)
            | Trimmed(value)
            | FirstLetter(value)
            | LastLetter(value) => self.expression(value, scope, env)?,
            BigDivide(a, b, _)
            | Remainder(a, b)
            | Power(a, b)
            | Percent(a, b)
            | Smaller(a, b)
            | Larger(a, b)
            | TextPad(a, b, _)
            | TextRepeat(a, b)
            | TextRemove(a, b)
            | TextBefore(a, b)
            | TextAfter(a, b)
            | Letter(a, b) => {
                self.expression(a, scope, env)?;
                self.expression(b, scope, env)?;
            }
            Letters(a, b, c) => {
                self.expression(a, scope, env)?;
                self.expression(b, scope, env)?;
                self.expression(c, scope, env)?;
            }
            Split(a, b) => {
                self.expression(a, scope, env)?;
                if let Some(b) = b {
                    self.expression(b, scope, env)?;
                }
            }
            Boolean(condition) => self.condition(condition, scope, env)?,
            ListEmpty(_) | ErrorMessage => {}
            TupleGet(name, _)
            | NestedLength(name)
            | FixedExtent(name, _)
            | TableRows(name)
            | SetSize(name)
            | SetDisplay(name)
            | ListLength(name)
            | ListEnd(name, _)
            | ListCopy(name)
            | ListReverse(name)
            | ListSort(name)
            | ListUnique(name)
            | ListSum(name)
            | ListMinimum(name)
            | ListMaximum(name)
            | ListAverage(name)
            | ListModes(name)
            | RecordField(name, _)
            | RecordFields(name) => self.read(name, scope, env)?,
            FixedFill(fill) => {
                self.term(&fill.first, scope, env)?;
                if let Some(second) = &fill.second {
                    self.term(second, scope, env)?;
                }
                self.term(&fill.fill, scope, env)?;
            }
            MatrixOperation(op) => match op.as_ref() {
                fixed::MatrixOperation::Transpose(name) => self.read(name, scope, env)?,
                fixed::MatrixOperation::Add(a, b) | fixed::MatrixOperation::Multiply(a, b) => {
                    self.read(a, scope, env)?;
                    self.read(b, scope, env)?;
                }
                fixed::MatrixOperation::Scale(name, term) => {
                    self.read(name, scope, env)?;
                    self.term(term, scope, env)?;
                }
            },
            NestedMake(spec) => self.tree(&spec.tree, scope, env)?,
            NestedLeaf(name, terms) => {
                self.read(name, scope, env)?;
                self.terms(terms, scope, env)?;
            }
            FixedGet(name, position) => {
                self.read(name, scope, env)?;
                self.position(position, scope, env)?;
            }
            TableCell(name, _, row) => {
                self.read(name, scope, env)?;
                self.term(row, scope, env)?;
            }
            ListItem(name, index) => {
                self.read(name, scope, env)?;
                self.term(index, scope, env)?;
            }
            ListCombine(a, b) => {
                self.read(a, scope, env)?;
                self.read(b, scope, env)?;
            }
            ListRange(name, a, b) => {
                self.read(name, scope, env)?;
                self.term(a, scope, env)?;
                self.term(b, scope, env)?;
            }
            ListPosition(value, name)
            | ListCount(value, name)
            | TextPosition(value, name)
            | TextCount(value, name)
            | Joined(name, value) => {
                self.expression(value, scope, env)?;
                self.read(name, scope, env)?;
            }
            ListStatistic(name, statistic) => {
                self.read(name, scope, env)?;
                if let statistics::Statistic::Percentile(term) = statistic {
                    self.term(term, scope, env)?;
                }
            }
        }
        Ok(())
    }

    fn condition(
        &mut self,
        condition: &Condition<'a>,
        scope: ScopeId,
        env: &Bindings<'a>,
    ) -> ResultOf {
        self.charge(1)?;
        match condition {
            Condition::Static(_, name) => {
                if let Some(name) = name {
                    self.read(name, scope, env)?;
                }
            }
            Condition::Check(comparison) => {
                self.expression(&comparison.left, scope, env)?;
                self.expression(&comparison.right, scope, env)?;
            }
            Condition::Value(term) => self.term(term, scope, env)?,
            Condition::In(value, name) => {
                self.expression(value, scope, env)?;
                self.read(name, scope, env)?;
            }
            Condition::Between(a, b, c, _) => {
                self.expression(a, scope, env)?;
                self.expression(b, scope, env)?;
                self.expression(c, scope, env)?;
            }
            Condition::Empty(value, _) => self.expression(value, scope, env)?,
            Condition::Not(value) => self.condition(value, scope, env)?,
            Condition::All(values) | Condition::Any(values) => {
                for value in values {
                    self.condition(value, scope, env)?;
                }
            }
        }
        Ok(())
    }
    fn child(
        &mut self,
        program: &Program<'a>,
        env: &Bindings<'a>,
        loop_binding: Option<&'a str>,
    ) -> ResultOf<Bindings<'a>> {
        let scope = self.scope()?;
        let mut child = self.clone_bindings(env)?;
        if let Some(name) = loop_binding {
            let id = self.declare(name, SymbolKind::LoopBinding, scope)?;
            child.insert(name, vec![id]);
        }
        self.block(program, scope, &mut child)?;
        Ok(child)
    }
    /// Use the checked parser's newly visible names; in particular, do not
    /// guess that independent definitions agree in type or table schema.
    fn join(
        &mut self,
        yes: &Program<'a>,
        no: &Program<'a>,
        joined: &[&'a str],
        env: &mut Bindings<'a>,
    ) -> ResultOf {
        let first = self.child(yes, env, None)?;
        let second = self.child(no, env, None)?;
        for &name in joined {
            let a = first
                .get(name)
                .ok_or(AnalysisError::InconsistentCheckedSource)?;
            let b = second
                .get(name)
                .ok_or(AnalysisError::InconsistentCheckedSource)?;
            self.charge(a.len() + b.len())?;
            let mut alternatives = a.clone();
            alternatives.extend_from_slice(b);
            alternatives.sort_unstable();
            alternatives.dedup();
            env.insert(name, alternatives);
        }
        Ok(())
    }
    fn action(&mut self, action: &Action<'a>, scope: ScopeId, env: &mut Bindings<'a>) -> ResultOf {
        use Action::*;
        self.charge(1)?;
        match action {
            Set(name, value) | Keep(name, value) => {
                self.expression(value, scope, env)?;
                self.assign(name, scope, env)?;
            }
            QueueCreate(name, _)
            | DictionaryCreate(name, _)
            | TableCreate(name, _)
            | SetCreate(name, _)
            | Ask(name, _) => self.assign(name, scope, env)?,
            QueueEnqueue(name, value, priority) => {
                self.term(value, scope, env)?;
                if let Some(priority) = priority {
                    self.term(priority, scope, env)?;
                }
                self.write(name, scope, env)?;
            }
            QueueDequeue(target, name) => {
                self.write(name, scope, env)?;
                self.assign(target, scope, env)?;
            }
            DictionarySet(name, key, value) => {
                self.term(key, scope, env)?;
                self.expression(value, scope, env)?;
                self.write(name, scope, env)?;
            }
            DictionaryGet(target, name, key) => {
                self.read(name, scope, env)?;
                self.term(key, scope, env)?;
                self.assign(target, scope, env)?;
            }
            DictionaryRemove(name, key) => {
                self.term(key, scope, env)?;
                self.write(name, scope, env)?;
            }
            DictionaryKeys(target, name)
            | DictionaryCount(target, name)
            | RecordCopy(target, name) => {
                self.read(name, scope, env)?;
                self.assign(target, scope, env)?;
            }
            TableAdd(name, values) => {
                self.expressions(values, scope, env)?;
                self.write(name, scope, env)?;
            }
            TableUpdate(name, _, parts) => {
                self.term(&parts.0, scope, env)?;
                self.expression(&parts.1, scope, env)?;
                self.write(name, scope, env)?;
            }
            TableRemove(name, row) | ListRemove(name, row) => {
                self.term(row, scope, env)?;
                self.write(name, scope, env)?;
            }
            TupleUnpack(name, targets) => {
                self.read(name, scope, env)?;
                for target in targets {
                    self.write(target, scope, env)?;
                }
            }
            SetAdd(name, value) | SetRemove(name, value) => {
                self.expression(value, scope, env)?;
                self.write(name, scope, env)?;
            }
            RecordCreate(name, entries) => {
                for entry in entries {
                    self.expression(&entry.expression, scope, env)?;
                }
                self.assign(name, scope, env)?;
            }
            RecordSet(name, _, value) | ListAdd(name, value) => {
                self.expression(value, scope, env)?;
                self.write(name, scope, env)?;
            }
            RecordClear(name) | ListClear(name) => self.write(name, scope, env)?,
            Show(value) | Fail(value) | GiveBack(value) => self.expression(value, scope, env)?,
            ListInsert(name, index, value) | ListReplace(name, index, value) => {
                self.term(index, scope, env)?;
                self.expression(value, scope, env)?;
                self.write(name, scope, env)?;
            }
            FixedReplace(name, position, value) => {
                self.position(position, scope, env)?;
                self.expression(value, scope, env)?;
                self.write(name, scope, env)?;
            }
            TextReplace(name, old, new) => {
                self.expression(old, scope, env)?;
                self.expression(new, scope, env)?;
                self.write(name, scope, env)?;
            }
            TaskAssign(name, task, args) => {
                self.call(task, scope)?;
                self.expressions(args, scope, env)?;
                self.assign(name, scope, env)?;
            }
            ListMap(name, list, task) | ListFilter(name, list, task) => {
                self.read(list, scope, env)?;
                self.call(task, scope)?;
                self.assign(name, scope, env)?;
            }
            ProcedureCall(task, args) => {
                self.call(task, scope)?;
                self.expressions(args, scope, env)?;
            }
            If(condition, yes, no, joined) => {
                self.condition(condition, scope, env)?;
                self.join(yes, no, joined, env)?;
            }
            Try(yes, no, joined) => self.join(yes, no, joined, env)?,
            Repeat(count, body) => {
                self.expression(count, scope, env)?;
                self.child(body, env, None)?;
            }
            RepeatWhile(condition, body) | RepeatUntil(condition, body) => {
                self.condition(condition, scope, env)?;
                self.child(body, env, None)?;
            }
            ForEach(name, list, body) => {
                self.read(list, scope, env)?;
                self.child(body, env, Some(name))?;
            }
            Range(name, first, last, step, _, body) => {
                self.expression(first, scope, env)?;
                self.expression(last, scope, env)?;
                self.expression(step, scope, env)?;
                self.child(body, env, Some(name))?;
            }
            Break | Continue => {}
        }
        Ok(())
    }
    fn block(&mut self, program: &Program<'a>, scope: ScopeId, env: &mut Bindings<'a>) -> ResultOf {
        for step in &program.steps {
            self.action(&step.action, scope, env)?;
        }
        Ok(())
    }
    fn analyze(mut self, program: &Program<'a>) -> ResultOf<Index<'a>> {
        // The checker can order task definitions by dependencies. Walk their
        // bodies in textual order instead, with one private frame per task.
        let mut tasks: Vec<_> = program
            .tasks
            .iter()
            .map(|t| (t.name, t.parameters.as_slice(), &t.body))
            .chain(
                program
                    .procedures
                    .iter()
                    .map(|t| (t.name, t.parameters.as_slice(), &t.body)),
            )
            .collect();
        tasks.sort_by_key(|(name, _, _)| name.as_ptr() as usize);
        for (name, _, _) in &tasks {
            let id = self.declare(name, SymbolKind::Task, ScopeId(0))?;
            self.task_names.insert(name, vec![id]);
        }
        self.block(program, ScopeId(0), &mut BTreeMap::new())?;
        for (_, parameters, body) in tasks {
            let scope = self.scope()?;
            let mut env = BTreeMap::new();
            for parameter in parameters {
                let id = self.declare(parameter.name, SymbolKind::TaskParam, scope)?;
                env.insert(parameter.name, vec![id]);
            }
            self.block(body, scope, &mut env)?;
        }
        // Renumber declarations by exact source order, including forward calls.
        self.symbols.sort_by_key(|s| s.declaration);
        let mut remap = vec![SymbolId(0); self.symbols.len() + 1];
        for (index, symbol) in self.symbols.iter_mut().enumerate() {
            remap[symbol.id.0] = SymbolId(index + 1);
            symbol.id = SymbolId(index + 1);
        }
        for reference in &mut self.references {
            match &mut reference.resolution {
                Resolution::Unique(id) => *id = remap[id.0],
                Resolution::Ambiguous(ids) => {
                    for id in ids.iter_mut() {
                        *id = remap[id.0];
                    }
                    ids.sort_unstable();
                }
            }
        }
        self.references.sort_by_key(|r| (r.span, r.role));
        // A source token has one reference role/resolution. Fail closed rather
        // than returning overlapping or partial rename edits.
        if self
            .references
            .windows(2)
            .any(|pair| pair[0].span.byte_end > pair[1].span.byte_start)
        {
            return Err(AnalysisError::InconsistentCheckedSource);
        }
        Ok(Index {
            source: self.source,
            limits: self.limits,
            symbols: self.symbols,
            references: self.references,
        })
    }
}
