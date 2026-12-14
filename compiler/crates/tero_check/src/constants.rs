mod failure;
mod form;
mod library;
mod machine;
mod ops;
mod patterns;
mod time;
mod zones;
mod zones_data;

use tero_base::Diagnostics;
use tero_resolve::DefKind;
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn evaluate(
    input: &CheckInput,
    typed: &mut TypedProgram,
    diagnostics: &mut Diagnostics,
) {
    if !input
        .resolved
        .defs
        .iter()
        .any(|def| def.kind == DefKind::Constant)
    {
        return;
    }
    let outcome = machine::run(input, typed);
    for diagnostic in outcome.diagnostics {
        diagnostics.push(diagnostic);
    }
    typed.constants.extend(outcome.values);
}
