mod capabilities;
mod collect;
mod constants;
mod entry;
mod failures;
mod infer;
mod machines;
mod matching;
mod whole_program;

use tero_ast::Program;
use tero_base::{Diagnostic, Diagnostics, Pass, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub use failures::catch_result;

pub struct CheckInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
}

impl CheckInput<'_> {
    pub fn anchor(&self) -> Span {
        Span::start_of(self.sources.project_file().id)
    }

    fn not_implemented(&self, pass: Pass, diagnostics: &mut Diagnostics) {
        diagnostics.push(Diagnostic::not_implemented(pass, self.anchor()));
    }
}

pub fn check(input: &CheckInput, diagnostics: &mut Diagnostics) -> TypedProgram {
    let mut typed = TypedProgram::default();
    collect::collect(input, &mut typed, diagnostics);
    infer::infer(input, &mut typed, diagnostics);
    matching::check(input, &typed, diagnostics);
    capabilities::check(input, &mut typed, diagnostics);
    failures::check(input, &typed, diagnostics);
    constants::evaluate(input, &mut typed, diagnostics);
    entry::check(input, &typed, diagnostics);
    whole_program::check(input, &mut typed, diagnostics);
    machines::check(input, &typed, diagnostics);
    typed
}
