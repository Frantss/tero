use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_naming(program: &ResolvedProgram) -> Vec<Diagnostic> {
    let _ = program;
    todo!("snake_case and PascalCase rules")
}
