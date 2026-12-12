use crate::check::program::Environment;
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn collect(program: &ResolvedProgram) -> Result<Environment, Vec<Diagnostic>> {
    let _ = program;
    todo!("signatures of every definition: types, variants, aliases, effects, functions, handlers, groups, machines, to_string")
}
