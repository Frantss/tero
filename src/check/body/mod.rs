use crate::check::program::{BodyResults, Environment};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub fn check_bodies(program: &ResolvedProgram, environment: &mut Environment) -> Result<BodyResults, Vec<Diagnostic>> {
    let _ = (program, environment);
    todo!("type every body: handlers first (abort types), then machines and functions; lambdas, effects through check::effects::EffectScope")
}
