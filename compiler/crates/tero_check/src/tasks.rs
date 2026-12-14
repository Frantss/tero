use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::{CheckInput, Construct};

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    if input.user_program_has(|construct| match construct {
        Construct::Expr(tero_ast::Expr {
            kind: tero_ast::ExprKind::Call(call),
            ..
        }) => call
            .namespace
            .as_ref()
            .is_some_and(|namespace| namespace.name.text == "Tasks"),
        _ => false,
    }) {
        input.not_implemented(Pass::Tasks, diagnostics);
    }
}
