use tero_ast::Program;
use tero_base::{Diagnostic, Diagnostics, Pass, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub struct LowerInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
    pub typed: &'a TypedProgram,
}

pub fn lower(input: &LowerInput, diagnostics: &mut Diagnostics) -> Option<tero_core::Program> {
    let _ = (input.program, input.graph, input.resolved, input.typed);
    diagnostics.push(Diagnostic::not_implemented(
        Pass::Lower,
        Span::start_of(input.sources.project_file().id),
    ));
    None
}
