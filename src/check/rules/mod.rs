mod leaves;
mod must_use;
mod naming;
mod placement;
mod shadowing;

use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;

pub use must_use::check_must_use;

pub fn check_syntax_rules(program: &ResolvedProgram) -> Vec<Diagnostic> {
    let mut diagnostics = naming::check_naming(program);
    diagnostics.extend(leaves::check_leaves_and_pipes(program));
    diagnostics.extend(placement::check_placement(program));
    diagnostics.extend(shadowing::check_shadowing(program));
    diagnostics
}
