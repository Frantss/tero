use crate::check::program::{BodyResults, Environment};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_matches(program: &ResolvedProgram, environment: &Environment, results: &BodyResults) -> Vec<Diagnostic> {
    let _ = (program, environment, results);
    todo!("exhaustive matches and arms that can never match")
}
