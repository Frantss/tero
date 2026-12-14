use tero_base::{Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    input.not_implemented(Pass::Failures, diagnostics);
}

pub fn catch_result(
    typed: &mut TypedProgram,
    value: tero_types::TyId,
    call_fails: &[tero_types::TyId],
    handled: Option<&[tero_types::TyId]>,
) -> Option<tero_types::CatchInfo> {
    let _ = (typed, value, call_fails, handled);
    None
}
