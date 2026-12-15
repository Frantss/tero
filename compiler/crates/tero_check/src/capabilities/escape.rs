use std::collections::{BTreeSet, HashMap};

use tero_ast::{
    Block, Body, Expr, ExprKind, FieldInit, FieldPatterns, Item, LetStmt, MatchExpr, Name, NodeId,
    Pattern, PatternKind, Stmt, TemplatePart, TransitionTarget,
};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::{DefId, LocalId, Res};
use tero_types::{CallTarget, CapRef, Ty, TyId};

use super::index::Ctx;
use super::shape::{Child, Node, children, visit_expr};

pub(super) fn check(ctx: &Ctx, diagnostics: &mut Diagnostics) {
    for site in ctx.sites() {
        let mut walker = Walker {
            ctx,
            diagnostics,
            locals: HashMap::new(),
            callbacks: HashMap::new(),
        };
        match site.item {
            Item::Function(function) => {
                if let Some(body) = &function.body {
                    walker.block(body, Flow::Escapes);
                }
            }
            Item::Handler(handler) => {
                if let Some(body) = &handler.body {
                    for setup in &body.setup {
                        walker.body(&setup.value, Flow::Discarded);
                    }
                    for operation in &body.operations {
                        walker.block(&operation.body, Flow::Escapes);
                    }
                    if let Some(cleanup) = &body.cleanup {
                        walker.block(cleanup, Flow::Discarded);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
enum Flow {
    Discarded,
    Escapes,
    Local {
        region: BTreeSet<CapRef>,
        callback: Option<NodeId>,
    },
}

impl Flow {
    fn leaving(self, provided: BTreeSet<CapRef>) -> Self {
        match self {
            Self::Discarded if !provided.is_empty() => Self::Local {
                region: provided,
                callback: None,
            },
            Self::Local {
                mut region,
                callback,
            } => {
                region.extend(provided);
                Self::Local { region, callback }
            }
            other => other,
        }
    }
}

#[derive(Clone, Default)]
struct Reach {
    capabilities: BTreeSet<CapRef>,
    parameter: bool,
    captures_parameter: bool,
    callbacks: BTreeSet<NodeId>,
}

impl Reach {
    fn merge(&mut self, other: Reach) {
        self.callbacks.extend(other.callbacks);
        self.capabilities.extend(other.capabilities);
        self.parameter |= other.parameter;
        self.captures_parameter |= other.captures_parameter;
    }

    fn may_use_capabilities(&self) -> bool {
        !self.capabilities.is_empty() || self.parameter || self.captures_parameter
    }
}

#[derive(Default)]
struct Callback<'a> {
    results: Vec<&'a Expr>,
    returned: Reach,
}

struct Walker<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
    locals: HashMap<LocalId, Reach>,
    callbacks: HashMap<NodeId, Callback<'a>>,
}

impl<'a> Walker<'_, 'a> {
    fn block(&mut self, block: &'a Block, flow: Flow) {
        let flow = self.flow_out_of(block, flow);
        for stmt in &block.statements {
            match stmt {
                Stmt::Let(binding) => {
                    self.body(&binding.value, Flow::Discarded);
                    self.remember(binding);
                }
                Stmt::Return { value, .. } => self.expr(value, flow.clone()),
                Stmt::With(clause) => {
                    for argument in super::shape::clause_arguments(clause) {
                        self.expr(argument, Flow::Discarded);
                    }
                }
                Stmt::Fail { value, .. } | Stmt::Expr(value) => self.expr(value, Flow::Discarded),
            }
        }
    }

    fn flow_out_of(&self, block: &Block, flow: Flow) -> Flow {
        let mut provided = BTreeSet::new();
        for stmt in &block.statements {
            if let Stmt::With(clause) = stmt {
                provided.extend(self.provided_by(clause.id));
            }
        }
        flow.leaving(provided)
    }

    fn provided_by(&self, clause: NodeId) -> BTreeSet<CapRef> {
        self.ctx
            .typed
            .withs
            .get(&clause)
            .map(|info| info.provides.iter().copied().collect())
            .unwrap_or_default()
    }

    fn remember(&mut self, binding: &LetStmt) {
        let reach = self.reach_body(&binding.value);
        self.bind_reach(std::slice::from_ref(&binding.pattern), &reach);
    }

    fn bind_reach(&mut self, patterns: &[Pattern], reach: &Reach) {
        if !reach.may_use_capabilities() && reach.callbacks.is_empty() {
            return;
        }
        for pattern in patterns {
            let mut names = Vec::new();
            binder_names(pattern, &mut names);
            for name in names {
                if let Some(local) = self.ctx.input.resolved.binders.get(&name.id).copied() {
                    self.locals.insert(local, reach.clone());
                }
            }
        }
    }

    fn check_guard(&mut self, guard: &Expr) {
        let mut found = None;
        visit_expr(guard, &mut |node| {
            if found.is_some() {
                return;
            }
            crate::work::work!(GUARDS);
            let Node::Expr(expr) = node else { return };
            let carries = match &expr.kind {
                ExprKind::Name(_) => self.reach(expr).may_use_capabilities(),
                ExprKind::Function { .. } => self
                    .captures(expr)
                    .iter()
                    .any(|capture| self.local_reach(capture.local).may_use_capabilities()),
                ExprKind::Call(_) => match self.ctx.call(expr.id).map(|info| &info.target) {
                    Some(CallTarget::Value(local)) => {
                        self.local_reach(*local).may_use_capabilities()
                    }
                    _ => false,
                },
                _ => false,
            };
            if carries {
                found = Some(expr.span);
            }
        });
        if let Some(span) = found {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::matching::guard::EFFECTS,
                span,
                "a guard cannot use a function value that may use capabilities",
            ));
        }
    }

    fn body(&mut self, body: &'a Body, flow: Flow) {
        match body {
            Body::Expr(expr) => self.expr(expr, flow),
            Body::Block(block) => self.block(block, flow),
        }
    }

    fn expr(&mut self, expr: &'a Expr, flow: Flow) {
        crate::work::work!(ESCAPE);
        match &expr.kind {
            ExprKind::Paren(inner) => self.expr(inner, flow),
            ExprKind::Match(matched) => self.match_expr(matched, flow),
            ExprKind::With { clause, body } => {
                for argument in super::shape::clause_arguments(clause) {
                    self.expr(argument, Flow::Discarded);
                }
                let flow = flow.leaving(self.provided_by(clause.id));
                self.block(body, flow);
            }
            ExprKind::CatchBlock(block) => self.block(block, flow),
            ExprKind::Catch { call, .. } => self.expr(call, flow),
            ExprKind::Try { call, otherwise } => {
                self.expr(call, Flow::Discarded);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise, Flow::Discarded);
                }
                self.value_position(expr, &flow);
            }
            ExprKind::Name(_) => self.value_position(expr, &flow),
            ExprKind::Function { body, .. } => {
                let result_flow = if self.returns_function(expr) {
                    Flow::Local {
                        region: BTreeSet::new(),
                        callback: Some(expr.id),
                    }
                } else {
                    Flow::Discarded
                };
                self.body(body, result_flow);
                self.value_position(expr, &flow);
            }
            ExprKind::Record { fields, .. } => self.stored_fields(fields),
            ExprKind::Variant { fields, .. } => {
                if let Some(fields) = fields {
                    self.stored_fields(fields);
                }
            }
            ExprKind::Array(items) => {
                for item in items {
                    match item {
                        tero_ast::ArrayItem::Item(value) => self.expr(value, Flow::Escapes),
                        tero_ast::ArrayItem::Spread { value, .. } => {
                            self.expr(value, Flow::Discarded)
                        }
                    }
                }
            }
            ExprKind::Map(entries) => {
                for entry in entries {
                    self.expr(&entry.key, Flow::Escapes);
                    self.expr(&entry.value, Flow::Escapes);
                }
            }
            ExprKind::Set(items) => {
                for item in items {
                    self.expr(item, Flow::Escapes);
                }
            }
            ExprKind::Transition(transition) => {
                if let TransitionTarget::State {
                    fields: Some(fields),
                    ..
                } = &transition.target
                {
                    self.stored_fields(fields);
                }
                if let Some(set) = &transition.set {
                    self.stored_fields(set);
                }
            }
            ExprKind::Pipe { .. } | ExprKind::Call(_) => {
                self.computed(expr);
                self.value_position(expr, &flow);
            }
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Field { .. }
            | ExprKind::Fail(_)
            | ExprKind::Reject(_) => self.computed(expr),
            ExprKind::Literal(_) | ExprKind::Placeholder => {}
        }
    }

    fn computed(&mut self, expr: &'a Expr) {
        for child in children(expr) {
            match child {
                Child::Expr(inner) => self.expr(inner, Flow::Discarded),
                Child::Body(body, _) => self.body(body, Flow::Discarded),
                Child::Block(block, _) => self.block(block, Flow::Discarded),
            }
        }
        self.argument_flows(expr);
    }

    fn match_expr(&mut self, matched: &'a MatchExpr, flow: Flow) {
        for scrutinee in &matched.scrutinees {
            self.expr(scrutinee, Flow::Discarded);
        }
        let scrutinee_reach =
            matched
                .scrutinees
                .iter()
                .fold(Reach::default(), |mut all, scrutinee| {
                    all.merge(self.reach(scrutinee));
                    all
                });
        for arm in &matched.arms {
            self.bind_reach(&arm.patterns, &scrutinee_reach);
            if let Some(guard) = &arm.guard {
                self.check_guard(guard);
                self.expr(guard, Flow::Discarded);
            }
            self.body(&arm.body, flow.clone());
        }
    }

    fn value_position(&mut self, expr: &'a Expr, flow: &Flow) {
        match flow {
            Flow::Escapes => self.escaping_position(expr),
            Flow::Local { region, callback } => {
                if !region.is_empty() {
                    self.region_exit(expr, region);
                }
                if let Some(id) = callback {
                    let returned = self.reach(expr);
                    let callback = self.callbacks.entry(*id).or_default();
                    callback.results.push(expr);
                    callback.returned.merge(returned);
                }
            }
            Flow::Discarded => {}
        }
    }

    fn returns_function(&self, function: &Expr) -> bool {
        self.ctx
            .typed
            .expr_types
            .get(&function.id)
            .and_then(|ty| self.ctx.function_result(*ty))
            .is_some_and(|ty| self.ctx.is_function_type(ty))
    }

    fn reach_body(&self, body: &Body) -> Reach {
        match body {
            Body::Expr(expr) => self.reach(expr),
            Body::Block(block) => self.reach_block(block),
        }
    }

    fn reach_block(&self, block: &Block) -> Reach {
        let mut reach = Reach::default();
        for stmt in &block.statements {
            if let Stmt::Return { value, .. } = stmt {
                reach.merge(self.reach(value));
            }
        }
        reach
    }

    fn reach(&self, expr: &Expr) -> Reach {
        crate::work::work!(ESCAPE);
        match &expr.kind {
            ExprKind::Paren(inner) => self.reach(inner),
            ExprKind::Name(name) => match self.ctx.input.resolved.res(name.id) {
                Some(Res::Local(local)) => self.local_reach(local),
                _ => Reach::default(),
            },
            ExprKind::Function { .. } => self.function_reach(expr),
            ExprKind::Match(matched) => {
                let mut reach = Reach::default();
                for arm in &matched.arms {
                    reach.merge(self.reach_body(&arm.body));
                }
                reach
            }
            ExprKind::With { body, .. } | ExprKind::CatchBlock(body) => self.reach_block(body),
            ExprKind::Literal(_)
            | ExprKind::Placeholder
            | ExprKind::Transition(_)
            | ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Field { .. }
            | ExprKind::Record { .. }
            | ExprKind::Variant { .. }
            | ExprKind::Array(_)
            | ExprKind::Map(_)
            | ExprKind::Set(_)
            | ExprKind::Fail(_)
            | ExprKind::Reject(_) => Reach::default(),
            ExprKind::Try { call, .. } | ExprKind::Catch { call, .. } => self.reach(call),
            ExprKind::Call(call) => self.call_reach(expr, call, &Reach::default()),
            ExprKind::Pipe { head, steps } => {
                let mut current = self.reach(head);
                for step in steps {
                    current = match piped_call(step) {
                        Some((inner, call)) => self.call_reach(inner, call, &current),
                        None => Reach::default(),
                    };
                }
                current
            }
        }
    }

    fn call_reach(&self, expr: &Expr, call: &tero_ast::Call, placeholder: &Reach) -> Reach {
        let Some(info) = self.ctx.call(expr.id) else {
            return Reach::default();
        };
        let def = match info.target {
            CallTarget::Value(local) => {
                let result = self
                    .ctx
                    .typed
                    .local_types
                    .get(&local)
                    .and_then(|ty| self.ctx.function_result(*ty));
                if !result.is_some_and(|ty| self.ctx.is_function_type(ty)) {
                    return Reach::default();
                }
                return self.callback_result(self.local_reach(local));
            }
            CallTarget::Function(def) => def,
            CallTarget::Operation { operation, .. } => operation,
            CallTarget::Machine { .. } => return Reach::default(),
        };
        let Some(signature) = self.ctx.signature(def) else {
            return Reach::default();
        };
        if !self.function_type_argument(signature.result, &info.type_args) {
            return Reach::default();
        }
        let mut reach = Reach::default();
        for (parameter, argument) in signature.params.iter().zip(&call.args) {
            let source = || {
                if matches!(argument.kind, ExprKind::Placeholder) {
                    placeholder.clone()
                } else {
                    self.reach(argument)
                }
            };
            match self.ctx.function_result(*parameter) {
                Some(output) if output == signature.result => {
                    if let Some(callback) = self.callbacks.get(&argument.id) {
                        reach.merge(callback.returned.clone());
                    } else {
                        reach.merge(self.callback_result(source()));
                    }
                }
                None if self.comes_back(*parameter, signature.result) => reach.merge(source()),
                _ => {}
            }
        }
        reach
    }

    fn callback_result(&self, callback: Reach) -> Reach {
        let mut returned = Reach {
            parameter: callback.parameter,
            ..Reach::default()
        };
        for id in callback.callbacks {
            returned.merge(self.callbacks[&id].returned.clone());
        }
        returned
    }

    fn local_reach(&self, local: LocalId) -> Reach {
        if let Some(reach) = self.locals.get(&local) {
            return reach.clone();
        }
        let info = self.ctx.input.resolved.local(local);
        let parameter = matches!(
            info.kind,
            tero_resolve::LocalKind::Parameter
                | tero_resolve::LocalKind::FunctionValueParameter
                | tero_resolve::LocalKind::OperationParameter
        );
        let function_typed = self
            .ctx
            .typed
            .local_types
            .get(&local)
            .is_some_and(|ty| self.ctx.is_function_type(*ty));
        Reach {
            parameter: parameter && function_typed,
            ..Reach::default()
        }
    }

    fn function_reach(&self, function: &Expr) -> Reach {
        let mut reach = Reach::default();
        if let Some(facts) = self.ctx.typed.function_values.get(&function.id) {
            reach.capabilities.extend(facts.uses.iter().copied());
        }
        for capture in self.captures(function) {
            let captured = self.local_reach(capture.local);
            reach.capabilities.extend(captured.capabilities);
            reach.captures_parameter |= captured.parameter || captured.captures_parameter;
        }
        if self.callbacks.contains_key(&function.id) {
            reach.callbacks.insert(function.id);
        }
        reach
    }

    fn captures(&self, function: &Expr) -> Vec<Capture> {
        let ctx = self.ctx;
        let mut captured = Vec::new();
        visit_expr(function, &mut |node| {
            crate::work::work!(ESCAPE);
            let (id, name, span) = match node {
                Node::Expr(Expr {
                    kind: ExprKind::Name(name),
                    span,
                    ..
                }) => (name.id, name, *span),
                Node::Expr(Expr {
                    kind: ExprKind::Call(call),
                    ..
                }) if call.namespace.is_none() => (call.name.id, &call.name, call.name.span),
                Node::Shorthand(name) => (name.id, name, name.span),
                Node::Expr(_) => return,
            };
            let Some(Res::Local(local)) = ctx.input.resolved.res(id) else {
                return;
            };
            let info = ctx.input.resolved.local(local);
            let outside = info.span.file != function.span.file
                || info.span.start < function.span.start
                || info.span.end > function.span.end;
            if outside {
                captured.push(Capture {
                    local,
                    span,
                    name: name.text.clone(),
                });
            }
        });
        captured
    }

    fn stored_fields(&mut self, fields: &'a [FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field {
                    value: Some(value), ..
                } => self.expr(value, Flow::Escapes),
                FieldInit::Field { name, value: None } => self.stored_name(name, name.span),
                FieldInit::Spread { value, .. } => self.expr(value, Flow::Discarded),
            }
        }
    }

    fn stored_name(&mut self, name: &Name, span: Span) {
        if let Some(Res::Local(local)) = self.ctx.input.resolved.res(name.id)
            && self
                .ctx
                .typed
                .local_types
                .get(&local)
                .is_some_and(|ty| self.ctx.is_function_type(*ty))
        {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::lambda::ESCAPE_CHECK,
                span,
                format!(
                    "`{}` is a function value that wasn't written here, so it can't be stored or returned",
                    name.text
                ),
            ));
        }
    }

    fn escaping_position(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => self.stored_name(name, expr.span),
            ExprKind::Function { .. } => self.escaping_function(expr),
            ExprKind::Call(_) | ExprKind::Pipe { .. } | ExprKind::Try { .. } => {
                self.escaping_value(expr)
            }
            _ => {}
        }
    }

    fn escaping_value(&mut self, expr: &Expr) {
        let reach = self.reach(expr);
        if !reach.capabilities.is_empty() {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::lambda::ESCAPE,
                expr.span,
                "a function value that uses capabilities, handed back by this call, is stored or returned",
            ));
        } else if reach.parameter || reach.captures_parameter {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::lambda::ESCAPE_CHECK,
                expr.span,
                "a function parameter, handed back by this call, is stored or returned",
            ));
        }
    }

    fn escaping_function(&mut self, function: &Expr) {
        let uses_capability = self
            .ctx
            .typed
            .function_values
            .get(&function.id)
            .is_some_and(|facts| !facts.uses.is_empty());
        if uses_capability {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::lambda::ESCAPE,
                function.span,
                "a function value that is stored or returned must use no capabilities",
            ));
            return;
        }
        let captures = self.captures(function);
        let captured_parameter = captures.iter().find(|capture| {
            self.ctx.input.resolved.local(capture.local).kind != tero_resolve::LocalKind::Let
                && self.local_reach(capture.local).parameter
        });
        if let Some(capture) = captured_parameter {
            self.diagnostics.push(
                Diagnostic::rule(
                    tero_rules::capabilities::lambda::ESCAPE_CHECK,
                    capture.span,
                    format!("`{}` is a function parameter, and a stored or returned function value can't capture it", capture.name),
                )
                .with_label(function.span, "this function value is stored or returned"),
            );
            return;
        }
        let carried = captures
            .iter()
            .find(|capture| self.local_reach(capture.local).may_use_capabilities());
        if let Some(capture) = carried {
            self.diagnostics.push(
                Diagnostic::rule(
                    tero_rules::capabilities::lambda::ESCAPE,
                    capture.span,
                    format!("a stored or returned function value that calls `{}`, a function value that uses capabilities", capture.name),
                )
                .with_label(function.span, "this function value is stored or returned"),
            );
        }
    }

    fn region_exit(&mut self, expr: &Expr, region: &BTreeSet<CapRef>) {
        let reach = self.reach(expr);
        if reach.capabilities.intersection(region).next().is_some() {
            self.diagnostics.push(Diagnostic::unsupported(
                tero_rules::capabilities::with::REGION,
                expr.span,
                "a function value that uses a handler, leaving the `with` region of that handler",
            ));
        }
    }

    fn argument_flows(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call(call) => {
                for (index, argument) in call.args.iter().enumerate() {
                    if !matches!(argument.kind, ExprKind::Placeholder) {
                        self.generic_argument(expr, index, argument.span, |walker| {
                            walker.reach(argument)
                        });
                    }
                }
            }
            ExprKind::Pipe { head, steps } => {
                let mut current = self.reach(head);
                let mut span = head.span;
                for step in steps {
                    let Some((inner, call)) = piped_call(step) else {
                        break;
                    };
                    for (index, argument) in call.args.iter().enumerate() {
                        if matches!(argument.kind, ExprKind::Placeholder) {
                            self.generic_argument(inner, index, span, |_| current.clone());
                        }
                    }
                    current = self.call_reach(inner, call, &current);
                    span = step.span;
                }
            }
            _ => {}
        }
    }

    fn generic_argument(
        &mut self,
        call: &Expr,
        index: usize,
        span: Span,
        source: impl FnOnce(&Self) -> Reach,
    ) {
        let Some(info) = self.ctx.call(call.id) else {
            return;
        };
        let def = match info.target {
            CallTarget::Function(def) => def,
            CallTarget::Operation { operation, .. } => operation,
            _ => return,
        };
        let Some(signature) = self.ctx.signature(def) else {
            return;
        };
        let Some(parameter) = signature.params.get(index) else {
            return;
        };
        if let Some(output) = self.ctx.function_result(*parameter) {
            if self.function_type_argument(output, &info.type_args)
                && self.stores_output(def, signature.result, output)
            {
                let reach = source(self);
                if reach.parameter {
                    self.diagnostics.push(Diagnostic::rule(
                        tero_rules::capabilities::lambda::ESCAPE_CHECK,
                        span,
                        "this call stores a function value returned by a function parameter",
                    ));
                }
                self.stored_results(&reach.callbacks);
            }
            return;
        }
        if matches!(self.ctx.typed.types.get(signature.result), Ty::Param { .. })
            || !self.comes_back(*parameter, signature.result)
            || !source(self).may_use_capabilities()
        {
            return;
        }
        self.diagnostics.push(Diagnostic::unsupported(
            tero_rules::capabilities::lambda::ESCAPE,
            span,
            "a function value that uses capabilities, or that was passed in, given where a type parameter takes its type",
        ));
    }
}

impl Walker<'_, '_> {
    fn stored_results(&mut self, callbacks: &BTreeSet<NodeId>) {
        for id in callbacks {
            let Some(callback) = self.callbacks.get_mut(id) else {
                continue;
            };
            for result in std::mem::take(&mut callback.results) {
                crate::work::work!(ESCAPE);
                self.escaping_position(result);
            }
        }
    }

    fn function_type_argument(&self, ty: TyId, arguments: &[TyId]) -> bool {
        let Ty::Param { index, .. } = self.ctx.typed.types.get(ty) else {
            return false;
        };
        arguments
            .get(*index as usize)
            .is_some_and(|ty| self.ctx.is_function_type(*ty))
    }

    fn stores_output(&self, callee: DefId, result: TyId, output: TyId) -> bool {
        let Some(builtins) = self.ctx.typed.builtins else {
            return false;
        };
        let Ty::Named { def, args } = self.ctx.typed.types.get(result) else {
            return false;
        };
        [
            builtins.array,
            builtins.map,
            builtins.set,
            builtins.option,
            builtins.result,
        ]
        .contains(def)
            && self.ctx.def(callee).module == self.ctx.def(*def).module
            && args.contains(&output)
    }

    fn comes_back(&self, parameter: TyId, result: TyId) -> bool {
        let mut given = Vec::new();
        self.type_parameters(parameter, &mut given);
        let mut returned = Vec::new();
        self.type_parameters(result, &mut returned);
        given.iter().any(|param| returned.contains(param))
    }

    fn type_parameters(&self, ty: TyId, found: &mut Vec<(DefId, u32)>) {
        match self.ctx.typed.types.get(ty) {
            Ty::Param { owner, index } => found.push((*owner, *index)),
            Ty::Named { args, .. } => {
                for arg in args {
                    self.type_parameters(*arg, found);
                }
            }
            Ty::Function { params, result } => {
                for param in params {
                    self.type_parameters(*param, found);
                }
                self.type_parameters(*result, found);
            }
            Ty::Union(members) => {
                for member in members {
                    self.type_parameters(*member, found);
                }
            }
            Ty::FinalSnapshot { .. } | Ty::Error => {}
        }
    }
}

struct Capture {
    local: LocalId,
    span: Span,
    name: String,
}

fn binder_names<'p>(pattern: &'p Pattern, into: &mut Vec<&'p Name>) {
    match &pattern.kind {
        PatternKind::Wildcard
        | PatternKind::Literal { .. }
        | PatternKind::Range { .. }
        | PatternKind::Type(_) => {}
        PatternKind::Bind(name) => into.push(name),
        PatternKind::Variant { fields, .. } => {
            if let Some(fields) = fields {
                field_binder_names(fields, into);
            }
        }
        PatternKind::Record { fields, .. } => field_binder_names(fields, into),
        PatternKind::Array { items, rest } => {
            for item in items {
                binder_names(item, into);
            }
            into.extend(rest.as_ref().and_then(|rest| rest.name.as_ref()));
        }
        PatternKind::Template(template) => {
            for part in &template.parts {
                if let TemplatePart::Placeholder(name) = part {
                    into.push(name);
                }
            }
        }
        PatternKind::Or(alternatives) => {
            for alternative in alternatives {
                binder_names(alternative, into);
            }
        }
        PatternKind::As { pattern, name } => {
            binder_names(pattern, into);
            into.push(name);
        }
    }
}

fn field_binder_names<'p>(fields: &'p FieldPatterns, into: &mut Vec<&'p Name>) {
    for field in &fields.fields {
        match &field.pattern {
            Some(pattern) => binder_names(pattern, into),
            None => into.push(&field.name),
        }
    }
}

fn piped_call(step: &Expr) -> Option<(&Expr, &tero_ast::Call)> {
    match &step.kind {
        ExprKind::Call(call) => Some((step, call)),
        ExprKind::Paren(inner)
        | ExprKind::Try { call: inner, .. }
        | ExprKind::Catch { call: inner, .. } => piped_call(inner),
        _ => None,
    }
}
