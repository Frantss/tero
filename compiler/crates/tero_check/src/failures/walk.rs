use tero_ast::{
    Block, Body, CheckArg, CheckStmt, Expr, ExprKind, LetStmt, Stmt, TestBody, TestStmt, WithClause,
};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::DefId;
use tero_types::{CallInfo, CallTarget, Ty, TyId};

use crate::capabilities::{Child, Ctx, FailureKind, Position, children, clause_arguments};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boundary {
    Body,
    CatchBlock,
    FunctionValue,
    Cleanup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    None,
    Try,
    Catch,
}

#[derive(Clone, Copy, Debug, Default)]
struct Flow {
    pipe_step: bool,
    marked_args: Option<Span>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Site {
    pub ty: TyId,
    pub span: Span,
    pub reported: bool,
    pub rule: Option<tero_rules::RuleId>,
}

pub(super) struct Walker<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
    boundary: Boundary,
    sink: Vec<Site>,
    counted: Vec<Span>,
    poisoned: bool,
    owner: DefId,
}

pub(super) struct Outcome {
    pub sites: Vec<Site>,
    pub exact: bool,
}

impl<'c, 'a> Walker<'c, 'a> {
    pub fn new(
        ctx: &'c Ctx<'a>,
        diagnostics: &'c mut Diagnostics,
        boundary: Boundary,
        owner: DefId,
    ) -> Walker<'c, 'a> {
        Walker {
            ctx,
            diagnostics,
            boundary,
            sink: Vec::new(),
            counted: Vec::new(),
            poisoned: false,
            owner,
        }
    }

    pub fn take_outcome(&mut self) -> Outcome {
        Outcome {
            sites: std::mem::take(&mut self.sink),
            exact: !std::mem::take(&mut self.poisoned),
        }
    }

    pub fn block(&mut self, block: &Block) {
        for stmt in &block.statements {
            self.statement(stmt);
        }
    }

    pub fn test_body(&mut self, body: &TestBody) {
        for statement in &body.statements {
            match statement {
                TestStmt::Stmt(stmt) => self.statement(stmt),
                TestStmt::Check(check) => self.check_statement(check),
            }
        }
    }

    fn check_statement(&mut self, check: &CheckStmt) {
        let saved = std::mem::take(&mut self.counted);
        for argument in &check.args {
            if let CheckArg::Value(value) = argument {
                self.expr(value, Flow::default());
            }
        }
        self.finish_statement();
        self.counted = saved;
    }

    pub fn let_statement(&mut self, binding: &LetStmt) {
        let saved = std::mem::take(&mut self.counted);
        self.body(&binding.value);
        self.finish_statement();
        self.counted = saved;
    }

    pub fn clause_statement(&mut self, clause: &WithClause) {
        let saved = std::mem::take(&mut self.counted);
        self.with_clause(clause);
        self.finish_statement();
        self.counted = saved;
    }

    fn statement(&mut self, stmt: &Stmt) {
        let saved = std::mem::take(&mut self.counted);
        match stmt {
            Stmt::Let(binding) => self.body(&binding.value),
            Stmt::With(clause) => self.with_clause(clause),
            Stmt::Return { value, .. } | Stmt::Expr(value) => self.statement_expr(value),
            Stmt::Fail { value, span } => {
                self.fail(Span::new(span.file, span.start, value.span.end), value)
            }
        }
        self.finish_statement();
        self.counted = saved;
    }

    fn statement_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Fail(value) => self.fail(expr.span, value),
            _ => self.expr(expr, Flow::default()),
        }
    }

    fn finish_statement(&mut self) {
        if let [first, second, ..] = self.counted.as_slice() {
            self.diagnostics.push(
                Diagnostic::rule(
                    tero_rules::failures::r#try::ONE_PER_STATEMENT,
                    *second,
                    "a statement holds more than one call that can fail",
                )
                .with_label(*first, "the first call that can fail is here"),
            );
        }
        self.counted.clear();
    }

    fn body(&mut self, body: &Body) {
        match body {
            Body::Expr(expr) => self.expr(expr, Flow::default()),
            Body::Block(block) => self.block(block),
        }
    }

    fn arm_body(&mut self, body: &Body) {
        match body {
            Body::Expr(expr) => self.statement_expr(expr),
            Body::Block(block) => self.block(block),
        }
    }

    fn enter(&mut self, boundary: Boundary) -> (Boundary, Vec<Site>, Vec<Span>) {
        (
            std::mem::replace(&mut self.boundary, boundary),
            std::mem::take(&mut self.sink),
            std::mem::take(&mut self.counted),
        )
    }

    fn leave(&mut self, saved: (Boundary, Vec<Site>, Vec<Span>)) {
        self.finish_statement();
        self.boundary = saved.0;
        self.sink = saved.1;
        self.counted = saved.2;
    }

    fn passes_failure_on(&mut self, span: Span, what: &str) -> bool {
        match self.boundary {
            Boundary::FunctionValue => {
                self.poisoned = true;
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::failures::lambda::NO_FAIL,
                    span,
                    format!("a function value can't fail, so {what} is not allowed in it: handle the failure with `catch`"),
                ));
                false
            }
            Boundary::Cleanup => {
                self.poisoned = true;
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::capabilities::cleanup::NO_FAIL,
                    span,
                    format!("a cleanup block can't fail, so {what} is not allowed in it: handle the failure with `catch`"),
                ));
                false
            }
            Boundary::Body | Boundary::CatchBlock => true,
        }
    }

    fn add(&mut self, ty: TyId, span: Span) {
        if let Ty::Param { owner, .. } = self.ctx.typed.types.get(ty)
            && *owner != self.owner
        {
            self.poisoned = true;
            return;
        }
        self.sink.push(Site {
            ty,
            span,
            reported: false,
            rule: None,
        });
    }

    fn add_reported(&mut self, ty: TyId, span: Span) {
        self.add(ty, span);
        if let Some(site) = self.sink.last_mut() {
            site.reported = true;
        }
    }

    fn override_rule(&self, target: &CallTarget, failure: TyId) -> Option<tero_rules::RuleId> {
        if crate::tasks::is_tasks_operation(
            self.ctx.typed,
            self.ctx.input.resolved,
            target,
            "within",
        ) {
            return Some(tero_rules::tasks::within::CALLER);
        }
        let CallTarget::Machine { machine, op } = target else {
            return None;
        };
        let info = self.ctx.typed.machines.get(machine)?;
        (failure == info.rejection && *op == tero_resolve::MachineOp::Wait)
            .then_some(tero_rules::machines::wait_event::REJECTION)
    }

    fn is_within(&self, info: &CallInfo) -> bool {
        crate::tasks::is_tasks_operation(
            self.ctx.typed,
            self.ctx.input.resolved,
            &info.target,
            "within",
        )
    }

    fn callee_name(&self, info: &CallInfo) -> String {
        match info.target {
            CallTarget::Function(def) => self.ctx.def(def).name.clone(),
            CallTarget::Operation {
                operation,
                capability,
            } => format!(
                "{}.{}",
                self.ctx.display(capability),
                self.ctx.def(operation).name
            ),
            CallTarget::Value(local) => self.ctx.input.resolved.local(local).name.clone(),
            CallTarget::Machine { machine, .. } => self.ctx.def(machine).name.clone(),
        }
    }

    fn expr(&mut self, expr: &Expr, flow: Flow) {
        match &expr.kind {
            ExprKind::Try { call, otherwise } => {
                self.try_expr(expr, call, otherwise.as_deref(), flow)
            }
            ExprKind::Catch { call, .. } => self.catch_call(expr, call, flow, false),
            ExprKind::CatchBlock(block) => {
                let saved = self.enter(Boundary::CatchBlock);
                self.block(block);
                self.leave(saved);
            }
            ExprKind::Fail(value) => {
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::failures::fail::FORM,
                    expr.span,
                    "`fail` is a statement or a match arm's value",
                ));
                self.fail(expr.span, value);
            }
            ExprKind::Call(_) => self.call_node(expr, Mark::None, flow),
            ExprKind::Function { body, .. } => {
                let saved = self.enter(Boundary::FunctionValue);
                match body {
                    Body::Expr(value) => self.statement_expr(value),
                    Body::Block(block) => self.block(block),
                }
                self.leave(saved);
            }
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body);
            }
            ExprKind::Pipe { head, steps } => {
                self.expr(
                    head,
                    Flow {
                        pipe_step: false,
                        ..flow
                    },
                );
                for step in steps {
                    self.expr(
                        step,
                        Flow {
                            pipe_step: true,
                            ..flow
                        },
                    );
                }
            }
            _ => self.children(expr, flow),
        }
    }

    fn children(&mut self, expr: &Expr, flow: Flow) {
        let inner = Flow {
            pipe_step: false,
            ..flow
        };
        for child in children(expr) {
            match child {
                Child::Expr(inner_expr) => self.expr(inner_expr, inner),
                Child::Body(body, Position::Arm) => self.arm_body(body),
                Child::Body(body, _) => self.body(body),
                Child::Block(block, _) => self.block(block),
            }
        }
    }

    fn call_node(&mut self, call: &Expr, mark: Mark, flow: Flow) {
        let ExprKind::Call(call_expr) = &call.kind else {
            self.expr(call, flow);
            return;
        };
        let info = self.ctx.call(call.id);
        if info.is_none() {
            self.poisoned = true;
        }
        let can_fail = info.is_some_and(|info| !info.fails.is_empty());
        if can_fail {
            self.counted.push(call.span);
            if mark == Mark::None {
                let name = info.map(|info| self.callee_name(info)).unwrap_or_default();
                let diagnostic = if flow.pipe_step {
                    Diagnostic::rule(
                        tero_rules::failures::r#try::PIPE,
                        call.span,
                        format!(
                            "the pipe step `{name}` can fail, so it carries its own `try` or `catch`"
                        ),
                    )
                } else if let Some(outer) = flow.marked_args {
                    Diagnostic::rule(
                        tero_rules::failures::r#try::ONE_CALL,
                        call.span,
                        format!(
                            "`{name}` can fail, and the mark before the outer call doesn't cover it"
                        ),
                    )
                    .with_label(outer, "this mark covers only its own call")
                } else if info.is_some_and(|info| matches!(info.target, CallTarget::Machine { .. }))
                {
                    Diagnostic::rule(
                        tero_rules::machines::ops::ENDED,
                        call.span,
                        format!(
                            "`{name}` can fail with `MachineEnded`, so the call is marked with `try` or `catch`"
                        ),
                    )
                } else if info.is_some_and(|info| self.is_within(info)) {
                    Diagnostic::rule(
                        tero_rules::tasks::within::CALLER,
                        call.span,
                        "`Tasks.within` fails with `TimedOut`, so the call is marked with `try` or `catch`",
                    )
                } else {
                    Diagnostic::rule(
                        tero_rules::failures::r#try::MARKED,
                        call.span,
                        format!("`{name}` can fail, so the call is marked with `try` or `catch`"),
                    )
                };
                self.diagnostics.push(diagnostic);
                for fail in info.map(|info| info.fails.clone()).unwrap_or_default() {
                    self.add_reported(fail, call.span);
                }
            }
        }
        let args = Flow {
            pipe_step: false,
            marked_args: match mark {
                Mark::None => flow.marked_args,
                Mark::Try | Mark::Catch => Some(call.span),
            },
        };
        for argument in &call_expr.args {
            self.expr(argument, args);
        }
    }

    fn try_expr(&mut self, expr: &Expr, call: &Expr, otherwise: Option<&Expr>, flow: Flow) {
        if matches!(call.kind, ExprKind::Catch { .. }) {
            let ExprKind::Catch { call: inner, .. } = &call.kind else {
                return;
            };
            self.catch_call(call, inner, flow, true);
            self.pass_on_catch_rest(expr, call);
        } else {
            self.call_node(call, Mark::Try, flow);
            let failures: Vec<TyId> = self
                .ctx
                .call(call.id)
                .map(|info| info.fails.clone())
                .unwrap_or_default();
            if !failures.is_empty() && self.passes_failure_on(expr.span, "`try`") {
                match otherwise {
                    Some(mapper) => self.mapped_failure(mapper, call.span),
                    None => {
                        let target = self.ctx.call(call.id).map(|info| info.target);
                        for failure in failures {
                            self.add(failure, call.span);
                            let rule =
                                target.and_then(|target| self.override_rule(&target, failure));
                            if let Some(site) = self.sink.last_mut() {
                                site.rule = rule;
                            }
                        }
                    }
                }
            }
        }
        if let Some(mapper) = otherwise {
            self.expr(mapper, Flow::default());
        }
    }

    fn mapped_failure(&mut self, mapper: &Expr, span: Span) {
        let result = self
            .ctx
            .typed
            .expr_types
            .get(&mapper.id)
            .and_then(|ty| self.ctx.function_result(*ty));
        let Some(result) = result else {
            self.poisoned = true;
            return;
        };
        self.add_failure_value(result, mapper.span, span);
    }

    fn catch_call(&mut self, catch: &Expr, call: &Expr, flow: Flow, marked: bool) {
        self.call_node(call, Mark::Catch, flow);
        let Some(info) = self.ctx.typed.catches.get(&catch.id) else {
            return;
        };
        if info.rest.is_empty() {
            return;
        }
        if !marked {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::failures::catch::REST,
                catch.span,
                "this `catch` leaves failures unhandled, so the call is also marked `try`: `try catch<...> call(...)`",
            ));
            for failure in info.rest.clone() {
                self.add_reported(failure, call.span);
            }
        }
    }

    fn pass_on_catch_rest(&mut self, try_expr: &Expr, catch: &Expr) {
        let Some(info) = self.ctx.typed.catches.get(&catch.id) else {
            return;
        };
        if info.rest.is_empty() || !self.passes_failure_on(try_expr.span, "`try`") {
            return;
        }
        for failure in info.rest.clone() {
            self.add(failure, catch.span);
        }
    }

    fn fail(&mut self, span: Span, value: &Expr) {
        self.expr(value, Flow::default());
        if !self.passes_failure_on(span, "`fail`") {
            return;
        }
        let Some(ty) = self.ctx.typed.expr_types.get(&value.id).copied() else {
            self.poisoned = true;
            return;
        };
        self.add_failure_value(ty, value.span, span);
    }

    fn add_failure_value(&mut self, ty: TyId, value_span: Span, site: Span) {
        match self.ctx.failure_kind(ty) {
            FailureKind::Sum | FailureKind::Param => self.add(ty, site),
            FailureKind::Union => {
                for member in self.ctx.union_members(ty) {
                    self.add(member, site);
                }
            }
            FailureKind::NotSum => {
                self.poisoned = true;
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::failures::r#type::ONLY_SUM,
                    value_span,
                    format!(
                        "`{}` is not a sum type, and only a sum type can be failed with",
                        self.ctx.type_name(ty)
                    ),
                ));
            }
            FailureKind::Unknown => self.poisoned = true,
        }
    }

    fn with_clause(&mut self, clause: &WithClause) {
        for argument in clause_arguments(clause) {
            self.expr(argument, Flow::default());
        }
        let Some(info) = self.ctx.typed.withs.get(&clause.id) else {
            self.poisoned = true;
            return;
        };
        if info.setup_fails.is_empty() {
            return;
        }
        if !clause.marked_try {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::with::FAILS,
                clause.span,
                "the setup of this handler can fail, so the `with` is written `with try`",
            ));
        }
        if self.boundary == Boundary::FunctionValue || self.boundary == Boundary::Cleanup {
            if clause.marked_try {
                self.passes_failure_on(clause.span, "`with try`");
            }
            return;
        }
        for failure in info.setup_fails.clone() {
            if clause.marked_try {
                self.add(failure, clause.span);
            } else {
                self.add_reported(failure, clause.span);
            }
        }
    }
}
