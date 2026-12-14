use tero_ast::{Block, Body, Expr, ExprKind, FieldInit, HandlerCall, WithClause};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Position {
    Arm,
    FunctionValue,
    WithBody,
    CatchBlock,
}

pub(crate) enum Child<'a> {
    Expr(&'a Expr),
    Body(&'a Body, Position),
    Block(&'a Block, Position),
}

fn field_values<'a>(fields: &'a [FieldInit], out: &mut Vec<Child<'a>>) {
    for field in fields {
        match field {
            FieldInit::Field {
                value: Some(value), ..
            }
            | FieldInit::Spread { value, .. } => out.push(Child::Expr(value)),
            FieldInit::Field { value: None, .. } => {}
        }
    }
}

pub(crate) fn clause_arguments(clause: &WithClause) -> impl Iterator<Item = &Expr> {
    let arguments: &[Expr] = match &clause.call {
        HandlerCall::Handler { args, .. } => args,
        HandlerCall::MachineRun { .. } => &[],
    };
    arguments.iter()
}

pub(crate) fn children(expr: &Expr) -> Vec<Child<'_>> {
    let mut out = Vec::new();
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Name(_)
        | ExprKind::Placeholder
        | ExprKind::Transition(_) => {}
        ExprKind::Paren(inner)
        | ExprKind::Fail(inner)
        | ExprKind::Reject(inner)
        | ExprKind::Unary { operand: inner, .. }
        | ExprKind::Field { base: inner, .. }
        | ExprKind::Catch { call: inner, .. } => out.push(Child::Expr(inner)),
        ExprKind::Binary { left, right, .. } => {
            out.push(Child::Expr(left));
            out.push(Child::Expr(right));
        }
        ExprKind::Pipe { head, steps } => {
            out.push(Child::Expr(head));
            out.extend(steps.iter().map(Child::Expr));
        }
        ExprKind::Call(call) => out.extend(call.args.iter().map(Child::Expr)),
        ExprKind::Record { fields, .. } => field_values(fields, &mut out),
        ExprKind::Variant { fields, .. } => {
            if let Some(fields) = fields {
                field_values(fields, &mut out);
            }
        }
        ExprKind::Array(items) => {
            for item in items {
                match item {
                    tero_ast::ArrayItem::Item(value)
                    | tero_ast::ArrayItem::Spread { value, .. } => out.push(Child::Expr(value)),
                }
            }
        }
        ExprKind::Map(entries) => {
            for entry in entries {
                out.push(Child::Expr(&entry.key));
                out.push(Child::Expr(&entry.value));
            }
        }
        ExprKind::Set(items) => out.extend(items.iter().map(Child::Expr)),
        ExprKind::Function { body, .. } => out.push(Child::Body(body, Position::FunctionValue)),
        ExprKind::Match(matched) => {
            out.extend(matched.scrutinees.iter().map(Child::Expr));
            for arm in &matched.arms {
                if let Some(guard) = &arm.guard {
                    out.push(Child::Expr(guard));
                }
                out.push(Child::Body(&arm.body, Position::Arm));
            }
        }
        ExprKind::With { clause, body } => {
            out.extend(clause_arguments(clause).map(Child::Expr));
            out.push(Child::Block(body, Position::WithBody));
        }
        ExprKind::Try { call, otherwise } => {
            out.push(Child::Expr(call));
            if let Some(otherwise) = otherwise {
                out.push(Child::Expr(otherwise));
            }
        }
        ExprKind::CatchBlock(block) => out.push(Child::Block(block, Position::CatchBlock)),
    }
    out
}
