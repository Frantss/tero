use std::collections::{BTreeMap, BTreeSet};

use tero_ast::*;
use tero_base::{Diagnostic, Diagnostics, FileKind, SourceMap};
use tero_library::StdModule;
use tero_rules::modules as rules;

use crate::build::item_name;
use crate::{ModuleId, ProjectGraph};

struct References<'a> {
    scopes: Vec<BTreeSet<String>>,
    shared: [&'a BTreeSet<String>; 2],
    external: &'a BTreeMap<String, bool>,
    build_only: &'a BTreeSet<String>,
    diagnostics: &'a mut Diagnostics,
}

impl References<'_> {
    fn name(&mut self, name: &Name) {
        if self
            .scopes
            .iter()
            .rev()
            .any(|scope| scope.contains(&name.text))
            || self.shared.iter().any(|scope| scope.contains(&name.text))
        {
            return;
        }
        if self.build_only.contains(&name.text) {
            self.diagnostics.push(Diagnostic::rule(
                rules::build::APART,
                name.span,
                "This name is declared only in a build file, outside the source module",
            ));
        } else if let Some(ty) = self.external.get(&name.text) {
            let rule = if *ty {
                rules::import::BY_NAME
            } else {
                rules::import::FREE
            };
            self.diagnostics.push(Diagnostic::rule(
                rule,
                name.span,
                "A name from another module must be explicitly imported in this file",
            ));
        }
    }

    fn bind(&mut self, name: &Name) {
        self.scopes.last_mut().unwrap().insert(name.text.clone());
    }

    fn binder(&mut self, binder: &Binder) {
        if let Binder::Name(name) = binder {
            self.bind(name);
        }
    }

    fn ty(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeExprKind::Named { name, args } => {
                self.name(name);
                for arg in args {
                    self.ty(arg);
                }
            }
            TypeExprKind::Function { params, result } => {
                for param in params {
                    self.ty(param);
                }
                self.ty(result);
            }
            TypeExprKind::Union(items) => {
                for item in items {
                    self.ty(item);
                }
            }
        }
    }

    fn params(&mut self, params: &[Param]) {
        for param in params {
            self.ty(&param.ty);
        }
        for param in params {
            self.binder(&param.binder);
        }
    }

    fn lines(&mut self, lines: &SignatureLines) {
        for cap in lines.needs.iter().flatten() {
            self.name(&cap.name);
        }
        for ty in lines.fails.iter().flatten() {
            self.ty(ty);
        }
    }

    fn fields(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field { name, value: None } => self.name(name),
                FieldInit::Field {
                    value: Some(value), ..
                }
                | FieldInit::Spread { value, .. } => self.expr(value),
            }
        }
    }

    fn item(&mut self, item: &Item) {
        self.scopes.push(BTreeSet::new());
        match item {
            Item::Type(value) => {
                for param in &value.params {
                    self.bind(param);
                }
                if let Some(body) = &value.body {
                    match body {
                        TypeBody::Record(fields) => {
                            for field in fields {
                                self.ty(&field.ty);
                            }
                        }
                        TypeBody::Sum(variants) => {
                            for variant in variants {
                                for field in variant.fields.iter().flatten() {
                                    self.ty(&field.ty);
                                }
                            }
                        }
                        TypeBody::Brand(ty) => self.ty(ty),
                    }
                }
            }
            Item::Function(value) => {
                for param in &value.type_params {
                    self.bind(param);
                }
                self.params(&value.params);
                self.ty(&value.result);
                self.lines(&value.lines);
                if let Some(body) = &value.body {
                    self.block(body);
                }
            }
            Item::Constant(value) => self.expr(&value.value),
            Item::Handler(value) => {
                self.name(&value.capability);
                self.params(&value.params);
                self.lines(&value.lines);
                if let Some(body) = &value.body {
                    for setup in &body.setup {
                        self.let_stmt(setup);
                    }
                    for operation in &body.operations {
                        self.scopes.push(BTreeSet::new());
                        for param in &operation.params {
                            self.binder(param);
                        }
                        self.block(&operation.body);
                        self.scopes.pop();
                    }
                    if let Some(cleanup) = &body.cleanup {
                        self.block(cleanup);
                    }
                }
            }
            Item::HandlerGroup(value) => {
                self.params(&value.params);
                self.lines(&value.lines);
                for clause in &value.installs {
                    self.with(clause);
                }
            }
            Item::Effect(value) => {
                for operation in &value.operations {
                    self.scopes.push(BTreeSet::new());
                    for param in &operation.type_params {
                        self.bind(param);
                    }
                    self.params(&operation.params);
                    self.ty(&operation.result);
                    for ty in operation.fails.iter().flatten() {
                        self.ty(ty);
                    }
                    self.scopes.pop();
                }
            }
            Item::Machine(value) => {
                self.params(&value.params);
                self.ty(&value.context);
                self.ty(&value.event);
                self.ty(&value.rejection);
                for cap in value.needs.iter().flatten() {
                    self.name(&cap.name);
                }
                for state in &value.states {
                    self.bind(&state.name);
                }
                if let Some(initial) = &value.initial {
                    self.block(initial);
                }
                self.scopes
                    .last_mut()
                    .unwrap()
                    .extend(["context".to_owned(), "event".to_owned()]);
                for state in &value.states {
                    self.scopes.push(BTreeSet::new());
                    for field in &state.fields {
                        self.ty(&field.ty);
                        self.bind(&field.name);
                    }
                    for item in &state.items {
                        match item {
                            StateItem::On(on) => {
                                self.scopes.push(BTreeSet::new());
                                self.pattern(&on.pattern);
                                if let Some(guard) = &on.guard {
                                    self.expr(guard);
                                }
                                self.expr(&on.outcome);
                                self.scopes.pop();
                            }
                            StateItem::After(after) => {
                                self.expr(&after.duration);
                                self.expr(&after.outcome);
                            }
                            StateItem::Work(work) => {
                                self.expr(&work.call);
                                for arm in &work.arms {
                                    self.arm(arm);
                                }
                            }
                        }
                    }
                    self.scopes.pop();
                }
            }
            Item::Suite(value) => {
                self.params(&value.params);
                for cap in value.needs.iter().flatten() {
                    self.name(&cap.name);
                }
                for case in &value.cases {
                    self.test(&case.body);
                }
            }
            Item::Test(value) => self.test(&value.body),
        }
        self.scopes.pop();
    }

    fn test(&mut self, body: &TestBody) {
        self.scopes.push(BTreeSet::new());
        for stmt in &body.statements {
            match stmt {
                TestStmt::Stmt(stmt) => self.stmt(stmt),
                TestStmt::Check(check) => {
                    self.name(&check.suite);
                    for arg in &check.args {
                        match arg {
                            CheckArg::Value(expr) => self.expr(expr),
                            CheckArg::GeneratedType(ty) => self.ty(ty),
                            CheckArg::GeneratedRange { pattern } => self.pattern(pattern),
                        }
                    }
                }
            }
        }
        self.scopes.pop();
    }

    fn block(&mut self, block: &Block) {
        self.scopes.push(BTreeSet::new());
        for stmt in &block.statements {
            self.stmt(stmt);
        }
        self.scopes.pop();
    }

    fn body(&mut self, body: &Body) {
        match body {
            Body::Expr(expr) => self.expr(expr),
            Body::Block(block) => self.block(block),
        }
    }

    fn let_stmt(&mut self, stmt: &LetStmt) {
        self.body(&stmt.value);
        self.pattern(&stmt.pattern);
    }

    fn with(&mut self, clause: &WithClause) {
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                self.name(name);
                for arg in args {
                    self.expr(arg);
                }
            }
            HandlerCall::MachineRun { machine } => self.name(machine),
        }
        if let Some(cap) = &clause.for_capability {
            self.name(&cap.name);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(stmt) => self.let_stmt(stmt),
            Stmt::With(clause) => self.with(clause),
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
                self.expr(value)
            }
        }
    }

    fn arm(&mut self, arm: &Arm) {
        self.scopes.push(BTreeSet::new());
        for pattern in &arm.patterns {
            self.pattern(pattern);
        }
        if let Some(guard) = &arm.guard {
            self.expr(guard);
        }
        self.body(&arm.body);
        self.scopes.pop();
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => self.name(name),
            ExprKind::Call(call) => {
                self.name(
                    call.namespace
                        .as_ref()
                        .map(|ns| &ns.name)
                        .unwrap_or(&call.name),
                );
                for ty in &call.type_args {
                    self.ty(ty);
                }
                if let Some(namespace) = &call.namespace {
                    for ty in &namespace.type_args {
                        self.ty(ty);
                    }
                }
                for arg in &call.args {
                    self.expr(arg);
                }
            }
            ExprKind::Record {
                type_name,
                type_args,
                fields,
            } => {
                self.name(type_name);
                for ty in type_args {
                    self.ty(ty);
                }
                self.fields(fields);
            }
            ExprKind::Variant {
                type_name,
                type_args,
                fields,
                ..
            } => {
                self.name(type_name);
                for ty in type_args {
                    self.ty(ty);
                }
                if let Some(fields) = fields {
                    self.fields(fields);
                }
            }
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.name(root);
                    }
                }
            }
            ExprKind::Catch { failures, call } => {
                for ty in failures {
                    self.ty(ty);
                }
                self.expr(call);
            }
            ExprKind::Paren(value)
            | ExprKind::Unary { operand: value, .. }
            | ExprKind::Fail(value)
            | ExprKind::Reject(value) => self.expr(value),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Pipe { head, steps } => {
                self.expr(head);
                for step in steps {
                    self.expr(step);
                }
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Array(items) => {
                for item in items {
                    match item {
                        ArrayItem::Item(value) | ArrayItem::Spread { value, .. } => {
                            self.expr(value)
                        }
                    }
                }
            }
            ExprKind::Map(items) => {
                for item in items {
                    self.expr(&item.key);
                    self.expr(&item.value);
                }
            }
            ExprKind::Set(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            ExprKind::Function { params, body } => {
                self.scopes.push(BTreeSet::new());
                for param in params {
                    self.binder(param);
                }
                self.body(body);
                self.scopes.pop();
            }
            ExprKind::Match(value) => {
                for scrutinee in &value.scrutinees {
                    self.expr(scrutinee);
                }
                for arm in &value.arms {
                    self.arm(arm);
                }
            }
            ExprKind::With { clause, body } => {
                self.with(clause);
                self.block(body);
            }
            ExprKind::Try { call, otherwise } => {
                self.expr(call);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise);
                }
            }
            ExprKind::CatchBlock(block) => self.block(block),
            ExprKind::Transition(value) => {
                if let TransitionTarget::State { name, fields } = &value.target {
                    self.name(name);
                    if let Some(fields) = fields {
                        self.fields(fields);
                    }
                }
                if let Some(fields) = &value.set {
                    self.fields(fields);
                }
            }
            ExprKind::Literal(_) | ExprKind::Placeholder => {}
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match &pattern.kind {
            PatternKind::Variant {
                type_name, fields, ..
            } => {
                self.name(type_name);
                if let Some(fields) = fields {
                    self.field_patterns(fields);
                }
            }
            PatternKind::Record { type_name, fields } => {
                self.name(type_name);
                self.field_patterns(fields);
            }
            PatternKind::Type(type_name) => self.name(type_name),
            PatternKind::Bind(name) => self.bind(name),
            PatternKind::As { name, pattern } => {
                self.pattern(pattern);
                self.bind(name);
            }
            PatternKind::Array { items, rest } => {
                let split = rest.as_ref().map_or(items.len(), |rest| rest.position);
                for item in &items[..split] {
                    self.pattern(item);
                }
                if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                    self.bind(name);
                }
                for item in &items[split..] {
                    self.pattern(item);
                }
            }
            PatternKind::Or(items) => {
                for item in items {
                    self.pattern(item);
                }
            }
            PatternKind::Template(template) => {
                for part in &template.parts {
                    if let TemplatePart::Placeholder(name) = part {
                        self.bind(name);
                    }
                }
            }
            PatternKind::Wildcard | PatternKind::Literal { .. } | PatternKind::Range { .. } => {}
        }
    }

    fn field_patterns(&mut self, fields: &FieldPatterns) {
        for field in &fields.fields {
            if let Some(pattern) = &field.pattern {
                self.pattern(pattern);
            } else {
                self.bind(&field.name);
            }
        }
    }
}

pub(crate) fn check(
    sources: &SourceMap,
    program: &Program,
    graph: &ProjectGraph,
    diagnostics: &mut Diagnostics,
) {
    let mut build_only = BTreeSet::new();
    let mut external = BTreeMap::new();
    let mut prelude_names = BTreeSet::new();
    let mut module_names: BTreeMap<ModuleId, BTreeSet<String>> = BTreeMap::new();
    for candidate in &program.files {
        if matches!(
            sources.get(candidate.file).kind,
            FileKind::Project | FileKind::Module
        ) {
            build_only.extend(
                candidate
                    .items
                    .iter()
                    .filter_map(item_name)
                    .map(|name| name.text.clone()),
            );
            continue;
        }
        let own = graph.module_of_file(candidate.file);
        let prelude = own.is_some_and(|id| {
            graph.module(id).kind == crate::ModuleKind::Standard(StdModule::Prelude)
        });
        for item in &candidate.items {
            let Some(name) = item_name(item) else {
                continue;
            };
            if prelude {
                prelude_names.insert(name.text.clone());
                continue;
            }
            external.insert(name.text.clone(), matches!(item, Item::Type(_)));
            if let Some(module) = own {
                module_names
                    .entry(module)
                    .or_default()
                    .insert(name.text.clone());
            }
        }
    }
    let no_names = BTreeSet::new();
    for file in &program.files {
        if !matches!(
            sources.get(file.file).kind,
            FileKind::Source | FileKind::Test
        ) {
            continue;
        }
        let Some(module) = graph.module_of_file(file.file) else {
            continue;
        };
        let mut imported = BTreeSet::new();
        for import in &file.imports {
            imported.extend(
                import
                    .items
                    .iter()
                    .map(|item| item.alias.as_ref().unwrap_or(&item.name).text.clone()),
            );
        }
        let mut references = References {
            scopes: vec![imported],
            shared: [
                module_names.get(&module).unwrap_or(&no_names),
                &prelude_names,
            ],
            external: &external,
            build_only: &build_only,
            diagnostics,
        };
        for item in &file.items {
            references.item(item);
        }
    }
}
