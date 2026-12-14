use tero_base::Diagnostics;
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = (input, typed, diagnostics);
}
