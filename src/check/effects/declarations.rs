use crate::check::program::Environment;
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_declarations(program: &ResolvedProgram, environment: &Environment) -> Vec<Diagnostic> {
    let _ = (program, environment);
    todo!("declaration-level effect rules: machines, handlers, spawn, operations, natives")
}
