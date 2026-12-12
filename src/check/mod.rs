pub mod body;
pub mod effects;
pub mod environment;
pub mod infer;
pub mod patterns;
pub mod program;
pub mod rules;
pub mod types;

use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use program::CheckedProgram;

pub fn check(program: ResolvedProgram) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let syntax_problems = rules::check_syntax_rules(&program);
    if !syntax_problems.is_empty() {
        return Err(sorted(syntax_problems));
    }
    let mut environment = environment::collect(&program).map_err(sorted)?;
    let declaration_problems = effects::check_declarations(&program, &environment);
    if !declaration_problems.is_empty() {
        return Err(sorted(declaration_problems));
    }
    let results = body::check_bodies(&program, &mut environment).map_err(sorted)?;
    let mut problems = Vec::new();
    problems.extend(patterns::check_patterns(&program, &environment, &results));
    problems.extend(rules::check_must_use(&program, &results));
    problems.extend(effects::check_with_groups(&program, &environment, &results));
    problems.extend(effects::check_instantiations(
        &program,
        &environment,
        &results,
    ));
    if !problems.is_empty() {
        return Err(sorted(problems));
    }
    Ok(CheckedProgram {
        program,
        environment,
        types: results.types,
        references: results.references,
        instantiations: results.instantiations,
        operations: results.operations,
        lambda_effects: results.lambda_effects,
        provides: results.provides,
        key_relevant: results.key_relevant,
    })
}

fn sorted(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.map(|span| (span.file, span.start)));
    diagnostics.dedup();
    diagnostics
}
