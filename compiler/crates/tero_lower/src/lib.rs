mod builder;
mod calls;
mod closures;
mod decision;
mod exprs;
mod finish;
mod function;
mod handlers;
mod machines;
mod plans;
mod program;
mod state;
mod suspension;
mod tasks;
mod withs;

#[cfg(test)]
mod fixture;
#[cfg(test)]
mod tests;

pub use builder::{BlockBuilder, FunctionBuilder, TypeMap};
pub use state::LowerError;

use tero_ast::Program;
use tero_base::{BuildMode, Diagnostic, Diagnostics, Pass, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub struct LowerInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
    pub typed: &'a TypedProgram,
    pub mode: BuildMode,
}

pub fn lower(input: &LowerInput, diagnostics: &mut Diagnostics) -> Option<tero_core::Program> {
    let _ = (
        decision::lower_plan,
        machines::lower_machine,
        tasks::lower_tasks_call,
    );
    match program::lower_program(input) {
        Ok(program) => Some(program),
        Err(error) => {
            let span = error
                .span
                .unwrap_or_else(|| Span::start_of(input.sources.project_file().id));
            diagnostics.push(
                Diagnostic::not_implemented(Pass::Lower, span).with_label(span, error.message),
            );
            None
        }
    }
}

pub fn lower_to_core(input: &LowerInput) -> Result<tero_core::Program, LowerError> {
    program::lower_program(input)
}
