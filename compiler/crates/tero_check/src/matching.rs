use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    input.not_implemented(Pass::Matching, diagnostics);
}
