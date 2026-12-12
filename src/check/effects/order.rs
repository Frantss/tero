use crate::check::program::{BodyResults, Environment};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_with_groups(program: &ResolvedProgram, environment: &Environment, results: &BodyResults) -> Vec<Diagnostic> {
    let _ = (program, environment, results);
    todo!("handler order in with groups and lists, group placement")
}
