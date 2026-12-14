use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn evaluate(
    input: &CheckInput,
    typed: &mut TypedProgram,
    diagnostics: &mut Diagnostics,
) {
    let _ = typed;
    input.not_implemented(Pass::Constants, diagnostics);
}
