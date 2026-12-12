use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_shadowing(program: &ResolvedProgram) -> Vec<Diagnostic> {
    let _ = program;
    todo!("no name is bound twice in one scope chain")
}
