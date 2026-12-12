use crate::diagnostic::Diagnostic;
use crate::project::SourceSet;
use crate::resolve::{ModuleInfo, ResolvedProgram};
use crate::syntax::ast;

pub fn declare(
    sources: SourceSet,
    files: Vec<ast::File>,
    modules: Vec<ModuleInfo>,
    node_count: u32,
) -> Result<ResolvedProgram, Vec<Diagnostic>> {
    let _ = (sources, files, modules, node_count);
    todo!("definitions for every top-level declaration, builtins injected into std/core, namespaces, module-level names")
}
