use tero_ast::visit::{Visit, walk_item};
use tero_ast::{
    Binder, CapabilityRef, Expr, ExprKind, HandlerDecl, Item, Stmt, TypeExpr, TypeExprKind,
    WithClause,
};
use tero_base::Diagnostics;
use tero_resolve::DefKind;
use tero_types::{TypeDefKind, WithSource};

use super::index::Ctx;
use tero_base::Diagnostic;

pub(super) fn check(ctx: &Ctx, diagnostics: &mut Diagnostics) {
    for site in ctx.sites() {
        match site.item {
            Item::Function(function) => check_tags(ctx, &function.lines.needs, diagnostics),
            Item::Handler(handler) => {
                check_tags(ctx, &handler.lines.needs, diagnostics);
                check_handler(ctx, handler, diagnostics);
            }
            Item::HandlerGroup(group) => check_tags(ctx, &group.lines.needs, diagnostics),
            _ => {}
        }
        let mut install = InstallChecker { ctx, diagnostics };
        if let Item::HandlerGroup(group) = site.item {
            for clause in &group.installs {
                install.clause(clause);
            }
        }
        walk_item(&mut install, site.item);
    }
}

fn check_tags(ctx: &Ctx, needs: &Option<Vec<CapabilityRef>>, diagnostics: &mut Diagnostics) {
    for reference in needs.as_deref().unwrap_or_default() {
        check_tag(ctx, reference, diagnostics);
    }
}

fn check_tag(ctx: &Ctx, reference: &CapabilityRef, diagnostics: &mut Diagnostics) {
    let Some(tag) = &reference.tag else { return };
    let Some(def) = ctx.resolved_def(tag.id) else {
        return;
    };
    let Some(info) = ctx.typed.type_defs.get(&def) else {
        return;
    };
    let empty_record = matches!(&info.kind, TypeDefKind::Record(fields) if fields.is_empty());
    if !empty_record {
        diagnostics.push(Diagnostic::rule(
            tero_rules::capabilities::tag::DECLARE,
            tag.span,
            format!("the tag `{}` isn't an empty record type", tag.text),
        ));
    }
}

fn is_unit(ctx: &Ctx, ty: &TypeExpr) -> bool {
    let TypeExprKind::Named { name, args } = &ty.kind else {
        return false;
    };
    if !args.is_empty() {
        return false;
    }
    match (ctx.resolved_def(name.id), ctx.typed.builtins) {
        (Some(def), Some(builtins)) => def == builtins.unit,
        _ => name.text == "Unit",
    }
}

fn check_handler(ctx: &Ctx, handler: &HandlerDecl, diagnostics: &mut Diagnostics) {
    let Some(body) = &handler.body else { return };
    if let Some(cleanup) = &body.cleanup
        && let Some(Stmt::Return { span, .. }) = cleanup.statements.last()
    {
        diagnostics.push(Diagnostic::rule(
            tero_rules::capabilities::cleanup::UNIT,
            *span,
            "a cleanup block gives Unit, so it ends without `return`",
        ));
    }
    let Some(effect) = ctx.resolved_def(handler.capability.id) else {
        return;
    };
    let effect_def = ctx.def(effect);
    if effect_def.kind != DefKind::Effect {
        return;
    }
    let Some(Item::Effect(declaration)) = ctx.item_of(effect_def) else {
        return;
    };
    let mut implemented = vec![false; declaration.operations.len()];
    for operation in &body.operations {
        let declared = ctx
            .input
            .resolved
            .member(effect, &operation.name.text)
            .map(|def| ctx.def(def).kind);
        let Some(DefKind::Operation { index, .. }) = declared else {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::COMPLETE,
                operation.name.span,
                format!(
                    "`{}` declares no operation `{}`",
                    effect_def.name, operation.name.text
                ),
            ));
            continue;
        };
        let index = index as usize;
        let operation_declaration = &declaration.operations[index];
        if implemented[index] {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::COMPLETE,
                operation.name.span,
                format!(
                    "the operation `{}` is implemented twice",
                    operation.name.text
                ),
            ));
            continue;
        }
        implemented[index] = true;
        if operation.params.len() != operation_declaration.params.len() {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::OPERATION_ARITY,
                operation.name.span,
                format!(
                    "`{}` takes {} parameters but this operation names {}",
                    operation.name.text,
                    operation_declaration.params.len(),
                    operation.params.len()
                ),
            ));
        }
        for (written, declared) in operation.params.iter().zip(&operation_declaration.params) {
            if let (Binder::Name(written), Binder::Name(declared)) = (written, &declared.binder)
                && written.text != declared.text
            {
                diagnostics.push(Diagnostic::rule(
                    tero_rules::capabilities::handler::PARAMETER_NAMES,
                    written.span,
                    format!(
                        "the parameter `{}` is named `{}` in the declaration of `{}`",
                        written.text, declared.text, operation.name.text
                    ),
                ));
            }
        }
        let last = operation.body.statements.last();
        let returns_value = matches!(last, Some(Stmt::Return { .. }));
        let ends_in_fail = matches!(last, Some(Stmt::Fail { .. }))
            || matches!(
                last,
                Some(Stmt::Expr(Expr {
                    kind: ExprKind::Fail(_),
                    ..
                }))
            );
        if is_unit(ctx, &operation_declaration.result) {
            if let Some(Stmt::Return { span, .. }) = last {
                diagnostics.push(Diagnostic::rule(
                    tero_rules::capabilities::handler::OPERATION_BODY,
                    *span,
                    format!(
                        "`{}` gives Unit, so its body ends without `return`",
                        operation.name.text
                    ),
                ));
            }
        } else if !returns_value && !ends_in_fail {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::OPERATION_BODY,
                operation.body.span,
                format!(
                    "`{}` gives a value, so its body ends with `return`",
                    operation.name.text
                ),
            ));
        }
    }
    for (index, done) in implemented.iter().enumerate() {
        if !done {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::COMPLETE,
                handler.name.span,
                format!(
                    "handler `{}` doesn't implement the operation `{}` of `{}`",
                    handler.name.text, declaration.operations[index].name.text, effect_def.name
                ),
            ));
        }
    }
}

struct InstallChecker<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
}

impl InstallChecker<'_, '_> {
    fn clause(&mut self, clause: &WithClause) {
        let Some(reference) = &clause.for_capability else {
            return;
        };
        check_tag(self.ctx, reference, self.diagnostics);
        let Some(info) = self.ctx.typed.withs.get(&clause.id) else {
            return;
        };
        let WithSource::Handler(handler) = info.source else {
            return;
        };
        let Some(Item::Handler(declaration)) = self.ctx.item_of(self.ctx.def(handler)) else {
            return;
        };
        let implemented = self.ctx.resolved_def(declaration.capability.id);
        let named = self.ctx.resolved_def(reference.name.id);
        if let (Some(implemented), Some(named)) = (implemented, named)
            && implemented != named
        {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::tag::INSTALL,
                reference.span,
                format!(
                    "`{}` implements `{}`, not `{}`",
                    declaration.name.text,
                    self.ctx.def(implemented).name,
                    reference.name.text
                ),
            ));
        }
    }
}

impl Visit for InstallChecker<'_, '_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::With(clause) = stmt {
            self.clause(clause);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if let ExprKind::With { clause, .. } = &expr.kind {
            self.clause(clause);
        }
    }
}
