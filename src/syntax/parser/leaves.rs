use super::ParseResult;
use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{Callee, Expression, ExpressionKind};

pub(super) fn is_leaf(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Integer(_)
        | ExpressionKind::Text(_)
        | ExpressionKind::Boolean(_)
        | ExpressionKind::Unit
        | ExpressionKind::Name(_) => true,
        ExpressionKind::Field { record, .. } => is_leaf(record),
        ExpressionKind::Construct { fields, .. } => {
            fields.iter().all(|field| is_leaf(&field.value))
        }
        ExpressionKind::Call {
            callee: Callee::Constructor(_),
            arguments,
        } => arguments.iter().all(is_leaf),
        _ => false,
    }
}

pub(super) fn require_leaf(expression: &Expression, subject: &str) -> ParseResult<()> {
    if is_leaf(expression) {
        Ok(())
    } else {
        Err(Diagnostic::new(
            format!(
                "{subject} must be leaves (names, literals, field accesses, constructors); move this into a `let` or a pipe"
            ),
            expression.span,
        ))
    }
}
