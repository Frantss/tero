use tero_ast::Item;
use tero_base::{Diagnostic, Diagnostics};
use tero_resolve::{DefId, Resolved};
use tero_types::{CallTarget, TypedProgram};

use crate::CheckInput;

pub(crate) fn is_tasks_operation(
    typed: &TypedProgram,
    resolved: &Resolved,
    target: &CallTarget,
    name: &str,
) -> bool {
    let (
        Some(builtins),
        CallTarget::Operation {
            operation,
            capability,
        },
    ) = (typed.builtins, target)
    else {
        return false;
    };
    capability.capability == builtins.tasks && resolved.defs[operation.0 as usize].name == name
}

pub(crate) fn is_tasks(typed: &TypedProgram, effect: DefId) -> bool {
    typed
        .builtins
        .is_some_and(|builtins| builtins.tasks == effect)
}

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    for file in input
        .program
        .files
        .iter()
        .filter(|file| input.is_user_file(file.file))
    {
        for item in &file.items {
            let Item::Handler(handler) = item else {
                continue;
            };
            if handler.body.is_none() {
                continue;
            }
            let implemented = match input.resolved.res(handler.capability.id) {
                Some(tero_resolve::Res::Def(effect)) => effect,
                _ => continue,
            };
            if is_tasks(typed, implemented) {
                diagnostics.push(Diagnostic::undecided(
                    tero_rules::tasks::capability::HANDLER_FORM,
                    handler.capability.span,
                    "a handler for Tasks",
                ));
            }
        }
    }
}
