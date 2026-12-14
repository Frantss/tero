use tero_ast::visit::{Visit, walk_expr};
use tero_ast::{ArrayItem, Expr, ExprKind, FieldInit, Literal, Name, TextPart};
use tero_base::Span;
use tero_resolve::{DefKind, Res};
use tero_types::CallTarget;

use super::machine::Machine;

pub(super) struct Violations {
    pub(super) broken: Vec<(Span, String)>,
    pub(super) unlisted: Vec<(Span, String)>,
}

pub(super) fn check(machine: &Machine, expr: &Expr) -> Violations {
    let mut found = Vec::new();
    visit(machine, expr, &mut found);
    let mut unlisted = Vec::new();
    unlisted_forms(expr, &mut unlisted);
    Violations {
        broken: found,
        unlisted,
    }
}

fn unlisted_forms(expr: &Expr, found: &mut Vec<(Span, String)>) {
    let mut finder = UnlistedFinder { found };
    walk_expr(&mut finder, expr);
}

struct UnlistedFinder<'f> {
    found: &'f mut Vec<(Span, String)>,
}

impl Visit for UnlistedFinder<'_> {
    fn expr(&mut self, expr: &Expr) {
        let what = match &expr.kind {
            ExprKind::Unary { .. } | ExprKind::Binary { .. } => "an operator",
            ExprKind::Pipe { .. } => "a pipe",
            ExprKind::Field { .. } => "a field read",
            ExprKind::Literal(Literal::String(text))
                if text
                    .parts
                    .iter()
                    .any(|part| matches!(part, TextPart::Interpolation { .. })) =>
            {
                "an interpolation"
            }
            _ => return,
        };
        if self
            .found
            .iter()
            .any(|(span, _)| span.start <= expr.span.start && expr.span.end <= span.end)
        {
            return;
        }
        self.found.push((
            expr.span,
            format!(
                "{what} in a constant: the Reference lists literals, constructors, other constants and pure prelude functions and doesn't say whether this form is allowed"
            ),
        ));
    }
}

fn constant_name(machine: &Machine, name: &Name, found: &mut Vec<(Span, String)>) {
    match machine.resolved.res(name.id) {
        Some(Res::Def(def)) if machine.resolved.def(def).kind == DefKind::Constant => {}
        Some(Res::Def(def)) if machine.resolved.def(def).kind == DefKind::Function => {}
        Some(_) => found.push((
            name.span,
            format!(
                "`{}` is not a constant: a constant's value uses only literals, constructors, other constants and pure prelude functions",
                name.text
            ),
        )),
        None => {}
    }
}

fn fields(machine: &Machine, inits: &[FieldInit], found: &mut Vec<(Span, String)>) {
    for init in inits {
        match init {
            FieldInit::Field {
                value: Some(value), ..
            }
            | FieldInit::Spread { value, .. } => visit(machine, value, found),
            FieldInit::Field { name, value: None } => constant_name(machine, name, found),
        }
    }
}

fn forbidden(expr: &Expr, what: &str, found: &mut Vec<(Span, String)>) {
    found.push((
        expr.span,
        format!(
            "{what} is not allowed in a constant: its value uses only literals, constructors, other constants and pure prelude functions"
        ),
    ));
}

fn visit(machine: &Machine, expr: &Expr, found: &mut Vec<(Span, String)>) {
    match &expr.kind {
        ExprKind::Literal(Literal::String(text)) => {
            for part in &text.parts {
                if let TextPart::Interpolation { root, .. } = part {
                    constant_name(machine, root, found);
                }
            }
        }
        ExprKind::Literal(_) | ExprKind::Placeholder => {}
        ExprKind::Name(name) => constant_name(machine, name, found),
        ExprKind::Paren(inner) => visit(machine, inner, found),
        ExprKind::Unary { operand, .. } => visit(machine, operand, found),
        ExprKind::Binary { left, right, .. } => {
            visit(machine, left, found);
            visit(machine, right, found);
        }
        ExprKind::Pipe { head, steps } => {
            visit(machine, head, found);
            for step in steps {
                visit(machine, step, found);
            }
        }
        ExprKind::Call(call) => {
            if let Some(info) = machine.typed.calls.get(&expr.id) {
                let callee = match &call.namespace {
                    Some(namespace) => format!("{}.{}", namespace.name.text, call.name.text),
                    None => call.name.text.clone(),
                };
                match info.target {
                    CallTarget::Function(def) => {
                        let pure = machine.is_prelude(def)
                            && machine
                                .typed
                                .signatures
                                .get(&def)
                                .is_none_or(|signature| signature.needs.is_empty());
                        if !pure {
                            found.push((
                                expr.span,
                                format!("`{callee}` is not a pure prelude function: a constant can't call a user function"),
                            ));
                        }
                    }
                    CallTarget::Operation { .. } => found.push((
                        expr.span,
                        format!("`{callee}` is a capability operation: a constant can't use one"),
                    )),
                    CallTarget::Value(_) | CallTarget::Machine { .. } => {
                        forbidden(expr, &format!("the call `{callee}`"), found)
                    }
                }
            }
            for arg in &call.args {
                visit(machine, arg, found);
            }
        }
        ExprKind::Field { base, .. } => visit(machine, base, found),
        ExprKind::Record { fields: inits, .. } => fields(machine, inits, found),
        ExprKind::Variant {
            fields: Some(inits),
            ..
        } => fields(machine, inits, found),
        ExprKind::Variant { fields: None, .. } => {}
        ExprKind::Array(items) => {
            for item in items {
                match item {
                    ArrayItem::Item(item) => visit(machine, item, found),
                    ArrayItem::Spread { value, .. } => visit(machine, value, found),
                }
            }
        }
        ExprKind::Map(entries) => {
            for entry in entries {
                visit(machine, &entry.key, found);
                visit(machine, &entry.value, found);
            }
        }
        ExprKind::Set(items) => {
            for item in items {
                visit(machine, item, found);
            }
        }
        ExprKind::Function { .. } => forbidden(expr, "a function value", found),
        ExprKind::Match(_) => forbidden(expr, "`match`", found),
        ExprKind::With { .. } => forbidden(expr, "`with`", found),
        ExprKind::Fail(_) => forbidden(expr, "`fail`", found),
        ExprKind::Try { .. } => forbidden(expr, "`try`", found),
        ExprKind::Catch { .. } | ExprKind::CatchBlock(_) => forbidden(expr, "`catch`", found),
        ExprKind::Transition(_) | ExprKind::Reject(_) => {
            forbidden(expr, "a machine transition", found);
        }
    }
}
