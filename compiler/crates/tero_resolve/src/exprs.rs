use std::collections::HashSet;

use tero_ast::{
    Arm, ArrayItem, Binder, Block, Body, Call, Expr, ExprKind, FieldInit, HandlerCall, Literal,
    Name, Namespace, Stmt, TextPart, Transition, TransitionTarget, WithClause,
};
use tero_rules::{expressions, names};

use crate::names::{is_keyword, is_pascal, machine_operation};
use crate::patterns::binder_names;
use crate::walker::{BindKinds, FrameKind, Usage, Walker};
use crate::{DefKind, LocalKind, Res};

impl Walker<'_, '_> {
    pub(crate) fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.value_name(root);
                    }
                }
            }
            ExprKind::Literal(_) | ExprKind::Placeholder => {}
            ExprKind::Name(name) => self.value_name(name),
            ExprKind::Paren(inner)
            | ExprKind::Fail(inner)
            | ExprKind::Reject(inner)
            | ExprKind::Unary { operand: inner, .. } => self.expr(inner),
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
            ExprKind::Call(call) => self.call(call),
            ExprKind::Field { base, field } => self.field(base, field),
            ExprKind::Record {
                type_name,
                type_args,
                fields,
            } => {
                self.record_type(type_name);
                self.type_exprs(type_args);
                self.field_inits(fields);
            }
            ExprKind::Variant {
                type_name,
                type_args,
                variant,
                fields,
            } => {
                self.variant_reference(type_name, variant);
                self.type_exprs(type_args);
                if let Some(fields) = fields {
                    self.field_inits(fields);
                }
            }
            ExprKind::Array(items) => {
                for item in items {
                    match item {
                        ArrayItem::Item(value) | ArrayItem::Spread { value, .. } => {
                            self.expr(value)
                        }
                    }
                }
            }
            ExprKind::Map(entries) => {
                for entry in entries {
                    self.expr(&entry.key);
                    self.expr(&entry.value);
                }
            }
            ExprKind::Set(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            ExprKind::Function { params, body } => self.function_value(params, body),
            ExprKind::Match(matched) => {
                for scrutinee in &matched.scrutinees {
                    self.expr(scrutinee);
                }
                for arm in &matched.arms {
                    self.arm(arm);
                }
            }
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body);
            }
            ExprKind::Try { call, otherwise } => {
                self.expr(call);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise);
                }
            }
            ExprKind::Catch { failures, call } => {
                self.type_exprs(failures);
                self.expr(call);
            }
            ExprKind::CatchBlock(block) => self.block(block),
            ExprKind::Transition(transition) => self.transition(transition),
        }
    }

    fn field(&mut self, base: &Expr, field: &Name) {
        if let ExprKind::Name(owner) = &base.kind
            && is_pascal(&owner.text)
        {
            if let Some(def) = self.top_name(owner, Usage::Value) {
                let kind = self.r.def(def).kind;
                let what = if matches!(kind, DefKind::Type | DefKind::Effect | DefKind::Machine) {
                    "a declaration"
                } else {
                    "a name"
                };
                self.report(
                    expressions::call::FUNCTION_VALUE,
                    owner.span.to(field.span),
                    format!(
                        "`{}.{}` names {what}, not a value; where a function value is expected, write one",
                        owner.text, field.text
                    ),
                );
            }
            return;
        }
        self.expr(base);
    }

    fn field_inits(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field {
                    value: Some(value), ..
                } => self.expr(value),
                FieldInit::Field { name, value: None } => self.value_name(name),
                FieldInit::Spread { value, .. } => self.expr(value),
            }
        }
    }

    fn call(&mut self, call: &Call) {
        self.type_exprs(&call.type_args);
        match &call.namespace {
            None => self.bare_callee(&call.name),
            Some(namespace) => self.qualified_callee(namespace, &call.name),
        }
        for argument in &call.args {
            self.expr(argument);
        }
    }

    fn bare_callee(&mut self, name: &Name) {
        if let Some(local) = self.lookup_local(&name.text) {
            self.r.out.names.insert(name.id, Res::Local(local));
            return;
        }
        if let Some(def) = self.r.lookup_top(self.file, self.module, &name.text) {
            self.r.out.names.insert(name.id, Res::Def(def));
            return;
        }
        if self
            .r
            .qualified_function_exists(self.file, self.module, &name.text)
        {
            self.report(
                expressions::call::QUALIFIED,
                name.span,
                format!(
                    "`{}` belongs to a type, a capability or a machine, so the call must name it",
                    name.text
                ),
            );
            return;
        }
        self.unresolved(name, Usage::Callee);
    }

    fn qualified_callee(&mut self, namespace: &Namespace, name: &Name) {
        self.type_exprs(&namespace.type_args);
        let Some(owner) = self.top_name(&namespace.name, Usage::Qualifier) else {
            return;
        };
        let owner_kind = self.r.def(owner).kind;
        let member = self.r.out.members.get(&(owner, name.text.clone())).copied();
        match (owner_kind, member) {
            (DefKind::Machine, _) => match machine_operation(&name.text) {
                Some(operation) => {
                    self.r.out.names.insert(name.id, Res::MachineOp(operation));
                }
                None => self.no_such_function(namespace, name),
            },
            (DefKind::Effect, Some(operation)) => {
                self.r.out.names.insert(name.id, Res::Def(operation));
                if is_keyword(&name.text, self.file_kind) {
                    self.r.diagnostics.push(tero_base::Diagnostic::undecided(
                        names::keyword::AFTER_DOT,
                        name.span,
                        "a keyword as an operation name",
                    ));
                }
            }
            (DefKind::Type, Some(function)) => {
                self.r.out.names.insert(name.id, Res::Def(function));
            }
            _ => self.no_such_function(namespace, name),
        }
    }

    fn no_such_function(&mut self, namespace: &Namespace, name: &Name) {
        self.report(
            expressions::call::QUALIFIED,
            name.span,
            format!(
                "`{}` has no function named `{}`",
                namespace.name.text, name.text
            ),
        );
    }

    fn function_value(&mut self, params: &[Binder], body: &Body) {
        self.push(FrameKind::FunctionValue);
        for param in params {
            if let Binder::Name(name) = param {
                self.declare(name, LocalKind::FunctionValueParameter);
            }
        }
        self.body(body);
        self.pop();
    }

    pub(crate) fn arm(&mut self, arm: &Arm) {
        self.push(FrameKind::Arm);
        for pattern in &arm.patterns {
            self.pattern_top(pattern, BindKinds::PATTERN);
        }
        if let Some(guard) = &arm.guard {
            self.expr(guard);
        }
        self.body(&arm.body);
        self.pop();
    }

    pub(crate) fn body(&mut self, body: &Body) {
        match body {
            Body::Expr(expr) => self.expr(expr),
            Body::Block(block) => self.block(block),
        }
    }

    pub(crate) fn block(&mut self, block: &Block) {
        self.push(FrameKind::Block);
        self.statements(&block.statements);
        self.pop();
    }

    pub(crate) fn statements(&mut self, statements: &[Stmt]) {
        let mut upcoming = HashSet::new();
        for statement in statements {
            if let Stmt::Let(binding) = statement {
                binder_names(&binding.pattern, &mut upcoming);
            }
        }
        self.set_pending(upcoming);
        for statement in statements {
            self.statement(statement);
        }
    }

    pub(crate) fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let(binding) => self.let_statement(binding, BindKinds::LET),
            Stmt::With(clause) => self.with_clause(clause),
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
                self.expr(value)
            }
        }
    }

    pub(crate) fn let_statement(&mut self, binding: &tero_ast::LetStmt, kinds: BindKinds) {
        self.body(&binding.value);
        self.pattern_top(&binding.pattern, kinds);
        let mut bound = HashSet::new();
        binder_names(&binding.pattern, &mut bound);
        self.settle(&bound);
    }

    pub(crate) fn with_clause(&mut self, clause: &WithClause) {
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                self.top_name(name, Usage::Handler);
                for argument in args {
                    self.expr(argument);
                }
            }
            HandlerCall::MachineRun { machine } => {
                self.top_name(machine, Usage::Qualifier);
            }
        }
        if let Some(capability) = &clause.for_capability {
            self.capability_ref(capability);
        }
    }

    fn transition(&mut self, transition: &Transition) {
        if let TransitionTarget::State { name, fields } = &transition.target {
            let state = self
                .machine
                .as_ref()
                .and_then(|machine| self.r.out.members.get(&(machine.def, name.text.clone())))
                .copied();
            match state {
                Some(state) => {
                    self.r.out.names.insert(name.id, Res::Def(state));
                }
                None => self.unresolved(name, Usage::StateTarget),
            }
            if let Some(fields) = fields {
                self.field_inits(fields);
            }
        }
        if let Some(set) = &transition.set {
            self.field_inits(set);
        }
    }
}
