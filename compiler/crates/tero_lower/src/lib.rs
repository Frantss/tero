mod builder;
mod calls;
mod closures;
mod decision;
mod exprs;
mod finish;
mod function;
mod handlers;
mod machines;
mod program;
mod roots;
mod state;
mod suspension;
mod tasks;
mod withs;

pub use builder::{BlockBuilder, FunctionBuilder, TypeMap};
pub use state::LowerError;

use tero_ast::Program;
use tero_base::{BuildMode, Diagnostic, Diagnostics, Pass, Roots, SourceMap, Span};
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
    pub roots: Roots,
}

pub fn lower(input: &LowerInput, diagnostics: &mut Diagnostics) -> Option<tero_core::Program> {
    let _ = (machines::lower_machine, tasks::lower_tasks_call);
    match program::lower_program(input) {
        Ok(program) => Some(program),
        Err(error) => {
            let anchor = Span::start_of(input.sources.project_file().id);
            diagnostics.push(failure_diagnostic(error, anchor));
            None
        }
    }
}

fn failure_diagnostic(error: LowerError, anchor: Span) -> Diagnostic {
    let span = error.span.unwrap_or(anchor);
    let message = if error.unsupported {
        format!("{} is not implemented yet", error.message)
    } else {
        format!("internal compiler error in lowering: {}", error.message)
    };
    Diagnostic {
        message,
        ..Diagnostic::not_implemented(Pass::Lower, span).with_label(span, error.message)
    }
}

pub fn lower_to_core(input: &LowerInput) -> Result<tero_core::Program, LowerError> {
    program::lower_program(input)
}

#[cfg(test)]
mod tests {
    use tero_base::FileId;

    use super::*;

    fn error(unsupported: bool, span: Option<Span>) -> LowerError {
        LowerError {
            message: "a call has no information".to_string(),
            span,
            unsupported,
        }
    }

    #[test]
    fn an_internal_failure_is_reported_as_one_at_the_construct() {
        let anchor = Span::new(FileId(0), 0, 0);
        let construct = Span::new(FileId(1), 10, 20);
        let diagnostic = failure_diagnostic(error(false, Some(construct)), anchor);
        assert_eq!(diagnostic.span, construct);
        assert!(diagnostic.message.starts_with("internal compiler error"));
        assert!(!diagnostic.message.contains("pass is not implemented"));
    }

    #[test]
    fn an_unsupported_construct_is_reported_as_not_implemented_at_the_construct() {
        let anchor = Span::new(FileId(0), 0, 0);
        let construct = Span::new(FileId(1), 10, 20);
        let diagnostic = failure_diagnostic(error(true, Some(construct)), anchor);
        assert_eq!(diagnostic.span, construct);
        assert!(diagnostic.message.ends_with("is not implemented yet"));
    }

    #[test]
    fn a_failure_without_a_construct_falls_back_to_the_anchor() {
        let anchor = Span::new(FileId(0), 0, 0);
        assert_eq!(failure_diagnostic(error(false, None), anchor).span, anchor);
    }

    #[test]
    fn the_innermost_construct_keeps_the_failure() {
        let inner = Span::new(FileId(1), 12, 14);
        let outer = Span::new(FileId(1), 10, 20);
        let failure = error(false, None).at(inner).at(outer);
        assert_eq!(failure.span, Some(inner));
    }
}
