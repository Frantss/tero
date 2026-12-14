use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::{CheckInput, Construct};

pub(crate) fn evaluate(
    input: &CheckInput,
    typed: &mut TypedProgram,
    diagnostics: &mut Diagnostics,
) {
    let _ = typed;
    if input.user_program_has(|construct| {
        matches!(construct, Construct::Item(tero_ast::Item::Constant(_)))
    }) {
        input.not_implemented(Pass::Constants, diagnostics);
    }
}
