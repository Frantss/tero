mod dependencies;
pub(crate) use dependencies::Dependencies;
mod failure;
mod form;
mod keys;
mod library;
mod machine;
mod ops;
mod patterns;
mod time;
mod zones;
mod zones_data;

use tero_base::{Diagnostic, Diagnostics};
use tero_resolve::DefKind;
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) fn evaluate(
    input: &CheckInput,
    typed: &mut TypedProgram,
    diagnostics: &mut Diagnostics,
    dependencies: Dependencies,
) {
    if dependencies.order.is_empty() {
        return;
    }
    let outcome = machine::run(input, typed, dependencies);
    let evaluated: std::collections::HashSet<_> =
        outcome.values.iter().map(|(def, _)| *def).collect();
    let mut silent = Vec::new();
    if diagnostics.is_empty() && outcome.diagnostics.is_empty() {
        silent = input
            .resolved
            .defs
            .iter()
            .filter(|def| {
                def.kind == DefKind::Constant
                    && input.is_user_file(def.file)
                    && !evaluated.contains(&def.id)
            })
            .map(|def| (def.span, def.name.clone()))
            .collect();
    }
    for diagnostic in outcome.diagnostics {
        diagnostics.push(diagnostic);
    }
    for (span, name) in silent {
        diagnostics.push(Diagnostic::unsupported(
            tero_rules::bindings::constant::COMPILE_TIME,
            span,
            &format!("the constant `{name}` could not be evaluated and no earlier check said why"),
        ));
    }
    typed.constants.extend(outcome.values);
}

#[cfg(test)]
mod tests;
