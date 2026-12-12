use crate::check::program::BodyResults;
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_must_use(program: &ResolvedProgram, results: &BodyResults) -> Vec<Diagnostic> {
    let _ = (program, results);
    todo!("expression statements must be Unit or Never")
}
