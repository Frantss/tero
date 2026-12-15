mod capabilities;
mod collect;
mod constants;
mod entry;
mod failures;
mod infer;
mod machines;
mod matching;
mod tasks;
mod tests;
mod whole_program;
mod work;

#[cfg(any(test, feature = "test-support"))]
pub use work::counters as work_counters;

use tero_ast::Program;
use tero_base::{BuildMode, Diagnostics, FileId, Origin, Roots, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub use failures::catch_result;

pub struct CheckInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
    pub mode: BuildMode,
    pub roots: Roots,
}

impl CheckInput<'_> {
    pub fn anchor(&self) -> Span {
        Span::start_of(self.sources.project_file().id)
    }

    pub fn is_user_file(&self, file: FileId) -> bool {
        self.sources.get(file).origin == Origin::User
    }
}

pub fn check(input: &CheckInput, diagnostics: &mut Diagnostics) -> TypedProgram {
    let mut typed = TypedProgram::default();
    collect::collect(input, &mut typed, diagnostics);
    let dependencies = constants::Dependencies::new(input);
    infer::infer(input, &mut typed, diagnostics, &dependencies.order);
    matching::check(input, &mut typed, diagnostics);
    capabilities::check(input, &mut typed, diagnostics);
    failures::check(input, &mut typed, diagnostics);
    constants::evaluate(input, &mut typed, diagnostics, dependencies);
    entry::check(input, &mut typed, diagnostics);
    tests::check(input, &mut typed, diagnostics);
    tasks::check(input, &mut typed, diagnostics);
    machines::check(input, &mut typed, diagnostics);
    whole_program::check(input, &mut typed, diagnostics);
    typed
}
