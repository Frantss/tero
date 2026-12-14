use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::{CheckInput, Construct};

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    if input.user_program_has(|construct| {
        matches!(construct, Construct::Item(tero_ast::Item::Machine(_)))
    }) {
        input.not_implemented(Pass::Machines, diagnostics);
    }
}
