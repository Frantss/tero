use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn resolve_imports(program: &mut ResolvedProgram) -> Result<(), Vec<Diagnostic>> {
    let _ = program;
    todo!("exports, imports, aliases, layers, cycles, file scopes, entry main")
}
