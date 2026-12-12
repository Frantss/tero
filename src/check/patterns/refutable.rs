use crate::check::program::{BodyResults, Environment};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_irrefutable_bindings(program: &ResolvedProgram, environment: &Environment, results: &BodyResults) -> Vec<Diagnostic> {
    let _ = (program, environment, results);
    todo!("let, parameter and lambda patterns must always match")
}
