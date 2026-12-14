use tero_ast::{Block, Body, Expr, ExprKind, FieldInit, HandlerCall, Name, Stmt, WithClause};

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

pub(crate) enum Node<'a> {
    Expr(&'a Expr),
    Shorthand(&'a Name),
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
        ExprKind::Literal(_) | ExprKind::Name(_) | ExprKind::Placeholder => {}
        ExprKind::Transition(transition) => {
            if let tero_ast::TransitionTarget::State {
                fields: Some(fields),
                ..
            } = &transition.target
            {
                field_values(fields, &mut out);
            }
            if let Some(set) = &transition.set {
                field_values(set, &mut out);
            }
        }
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

pub(crate) fn visit_expr(expr: &Expr, visit: &mut impl FnMut(Node)) {
    visit(Node::Expr(expr));
    shorthand_names(expr, visit);
    for child in children(expr) {
        match child {
            Child::Expr(inner) => visit_expr(inner, visit),
            Child::Body(body, _) => visit_body(body, visit),
            Child::Block(block, _) => visit_block(block, visit),
        }
    }
}

fn shorthand_names(expr: &Expr, visit: &mut impl FnMut(Node)) {
    let fields = match &expr.kind {
        ExprKind::Record { fields, .. } => fields,
        ExprKind::Variant {
            fields: Some(fields),
            ..
        } => fields,
        _ => return,
    };
    for field in fields {
        if let FieldInit::Field { name, value: None } = field {
            visit(Node::Shorthand(name));
        }
    }
}

pub(crate) fn visit_body(body: &Body, visit: &mut impl FnMut(Node)) {
    match body {
        Body::Expr(expr) => visit_expr(expr, visit),
        Body::Block(block) => visit_block(block, visit),
    }
}

pub(crate) fn visit_block(block: &Block, visit: &mut impl FnMut(Node)) {
    for stmt in &block.statements {
        match stmt {
            Stmt::Let(binding) => visit_body(&binding.value, visit),
            Stmt::With(clause) => {
                for argument in clause_arguments(clause) {
                    visit_expr(argument, visit);
                }
            }
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
                visit_expr(value, visit)
            }
        }
    }
}
