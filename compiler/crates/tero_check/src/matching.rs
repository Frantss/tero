use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    if input.user_program_has(crate::is_match) {
        input.not_implemented(Pass::Matching, diagnostics);
    }
}
