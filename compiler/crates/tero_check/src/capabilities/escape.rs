use tero_ast::{Block, Body, Expr, ExprKind, FieldInit, Item, Name, Stmt};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::Res;

use super::index::Ctx;
use super::shape::{Child, Node, children, visit_expr};

pub(super) fn check(ctx: &Ctx, diagnostics: &mut Diagnostics) {
    for site in ctx.sites() {
        let mut walker = Walker { ctx, diagnostics };
        match site.item {
            Item::Function(function) => {
                if let Some(body) = &function.body {
                    walker.block(body, true);
                }
            }
            Item::Handler(handler) => {
                if let Some(body) = &handler.body {
                    for setup in &body.setup {
                        walker.body(&setup.value, false);
                    }
                    for operation in &body.operations {
                        walker.block(&operation.body, true);
                    }
                    if let Some(cleanup) = &body.cleanup {
                        walker.block(cleanup, false);
                    }
                }
            }
            _ => {}
        }
    }
}

struct Walker<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
}

impl Walker<'_, '_> {
    fn block(&mut self, block: &Block, returns: bool) {
        for stmt in &block.statements {
            match stmt {
                Stmt::Let(binding) => self.body(&binding.value, false),
                Stmt::Return { value, .. } => self.expr(value, returns),
                Stmt::With(clause) => {
                    for argument in super::shape::clause_arguments(clause) {
                        self.expr(argument, false);
                    }
                }
                Stmt::Fail { value, .. } | Stmt::Expr(value) => self.expr(value, false),
            }
        }
    }

    fn body(&mut self, body: &Body, escaping: bool) {
        match body {
            Body::Expr(expr) => self.expr(expr, escaping),
            Body::Block(block) => self.block(block, escaping),
        }
    }

    fn expr(&mut self, expr: &Expr, escaping: bool) {
        if escaping {
            self.escaping_position(expr);
        }
        match &expr.kind {
            ExprKind::Paren(inner) => self.expr(inner, escaping),
            ExprKind::Match(matched) => {
                for scrutinee in &matched.scrutinees {
                    self.expr(scrutinee, false);
                }
                for arm in &matched.arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, false);
                    }
                    self.body(&arm.body, escaping);
                }
            }
            ExprKind::With { clause, body } => {
                for argument in super::shape::clause_arguments(clause) {
                    self.expr(argument, false);
                }
                self.block(body, escaping);
            }
            ExprKind::Record { fields, .. } => self.stored_fields(fields),
            ExprKind::Variant {
                fields: Some(fields),
                ..
            } => self.stored_fields(fields),
            ExprKind::Array(items) => {
                for item in items {
                    match item {
                        tero_ast::ArrayItem::Item(value) => self.expr(value, true),
                        tero_ast::ArrayItem::Spread { value, .. } => self.expr(value, false),
                    }
                }
            }
            ExprKind::Map(entries) => {
                for entry in entries {
                    self.expr(&entry.key, true);
                    self.expr(&entry.value, true);
                }
            }
            ExprKind::Set(items) => {
                for item in items {
                    self.expr(item, true);
                }
            }
            ExprKind::Function { body, .. } => self.body(body, false),
            _ => {
                for child in children(expr) {
                    match child {
                        Child::Expr(inner) => self.expr(inner, false),
                        Child::Body(body, _) => self.body(body, false),
                        Child::Block(block, _) => self.block(block, false),
                    }
                }
            }
        }
    }

    fn stored_fields(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field {
                    value: Some(value), ..
                } => self.expr(value, true),
                FieldInit::Field { name, value: None } => self.stored_name(name, name.span),
                FieldInit::Spread { value, .. } => self.expr(value, false),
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
            _ => {}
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
        let ctx = self.ctx;
        let mut captured: Option<(Span, String)> = None;
        visit_expr(function, &mut |node| {
            if captured.is_some() {
                return;
            }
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
            let parameter = matches!(
                info.kind,
                tero_resolve::LocalKind::Parameter
                    | tero_resolve::LocalKind::FunctionValueParameter
            );
            let function_typed = ctx
                .typed
                .local_types
                .get(&local)
                .is_some_and(|ty| ctx.is_function_type(*ty));
            if outside && parameter && function_typed {
                captured = Some((span, name.text.clone()));
            }
        });
        if let Some((span, name)) = captured {
            self.diagnostics.push(
                Diagnostic::rule(
                    tero_rules::capabilities::lambda::ESCAPE_CHECK,
                    span,
                    format!("`{name}` is a function parameter, and a stored or returned function value can't capture it"),
                )
                .with_label(function.span, "this function value is stored or returned"),
            );
        }
    }
}
