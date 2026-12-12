use crate::diagnostic::Diagnostic;
use crate::project::SourceSet;
use crate::resolve::ModuleInfo;
use crate::syntax::ast;

pub fn build(sources: &SourceSet, files: &[ast::File]) -> Result<Vec<ModuleInfo>, Vec<Diagnostic>> {
    let _ = (sources, files);
    todo!("module table: one ModuleInfo per SourceModule, layer from mod.tero, layers from project.tero")
}
