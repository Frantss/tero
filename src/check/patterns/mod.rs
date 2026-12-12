mod exhaustiveness;
mod refutable;

use crate::check::program::{BodyResults, Environment};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_patterns(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Diagnostic> {
    let mut diagnostics = exhaustiveness::check_matches(program, environment, results);
    diagnostics.extend(refutable::check_irrefutable_bindings(
        program,
        environment,
        results,
    ));
    diagnostics
}
