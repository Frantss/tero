use std::collections::HashSet;

use crate::syntax::ast::{Declaration, FunctionDeclaration, HandlerDeclaration, Program};

use super::body::{BodyChecker, State};
use super::declarations::{Declarations, HandlerSignature};
use super::inference::free_variables;
use super::naming::{Case, violation};
use super::types::Type;

pub fn check_all(program: &Program, declarations: &Declarations, state: &mut State) {
    let mut checked_functions = HashSet::new();
    for declaration in &program.declarations {
        match declaration {
            Declaration::Handler(handler)
                if !state.handler_abort_types.contains_key(&handler.name.name) =>
            {
                check_handler(program, declarations, state, handler);
            }
            Declaration::Function(function)
                if checked_functions.insert(function.name.name.clone()) =>
            {
                check_function(program, declarations, state, function);
            }
            _ => {}
        }
    }
}

fn check_function(
    program: &Program,
    declarations: &Declarations,
    state: &mut State,
    function: &FunctionDeclaration,
) {
    let Some(signature) = declarations.functions.get(&function.name.name) else {
        return;
    };
    let mut body = BodyChecker::new(program, declarations, state);
    body.push_needs(&signature.needs);
    body.declare_parameters(&function.parameters, &signature.parameters);
    let block_type = body.infer_block(&function.body);
    body.coerce(
        &signature.return_type,
        &block_type,
        function.body.result.span,
    );
    body.finish(&HashSet::new());
}

pub fn check_handler(
    program: &Program,
    declarations: &Declarations,
    state: &mut State,
    handler: &HandlerDeclaration,
) {
    let name = handler.name.name.clone();
    state.handlers_in_progress.insert(name.clone());
    let abort_type = declarations
        .handlers
        .get(&name)
        .and_then(|signature| check_handler_body(program, declarations, state, handler, signature));
    state.handlers_in_progress.remove(&name);
    state.handler_abort_types.insert(name, abort_type);
}

fn check_handler_body(
    program: &Program,
    declarations: &Declarations,
    state: &mut State,
    handler: &HandlerDeclaration,
    signature: &HandlerSignature,
) -> Option<Type> {
    let mut body = BodyChecker::new(program, declarations, state);
    body.handler_abort = Some(None);
    body.push_needs(&signature.needs);
    body.declare_parameters(&handler.parameters, &signature.parameters);
    body.check_operation_handlers(handler, &signature.effect);
    let abort_type = body
        .handler_abort
        .take()
        .flatten()
        .map(|abort_type| body.resolve(&abort_type));
    let generalized: HashSet<u32> = abort_type.iter().flat_map(free_variables).collect();
    body.finish(&generalized);
    abort_type
}

impl BodyChecker<'_, '_> {
    fn check_operation_handlers(
        &mut self,
        handler: &HandlerDeclaration,
        effect: &super::types::EffectKey,
    ) {
        let declarations = self.declarations;
        let mut handled: Vec<&str> = Vec::new();
        for operation in &handler.operations {
            let name = operation.name.name.as_str();
            if let Some(message) = violation("operation", name, Case::Snake) {
                self.error(message, operation.name.span);
            }
            let Some(signature) = declarations.operation_signature(effect, name) else {
                self.error(
                    format!("effect `{}` has no operation `{name}`", effect.effect),
                    operation.name.span,
                );
                continue;
            };
            if handled.contains(&name) {
                self.error(format!("`{name}` is declared twice"), operation.name.span);
                continue;
            }
            handled.push(name);
            if signature.parameters.len() != operation.parameters.len() {
                self.error(
                    format!(
                        "`{name}` expects {} arguments, found {}",
                        signature.parameters.len(),
                        operation.parameters.len()
                    ),
                    operation.name.span,
                );
                continue;
            }
            let mark = self.locals_mark();
            for (binder, parameter_type) in operation.parameters.iter().zip(&signature.parameters) {
                self.record_type(binder.id, binder.name.span, parameter_type.clone());
                self.declare_local(
                    &binder.name.name,
                    binder.name.span,
                    binder.id,
                    parameter_type.clone(),
                    "parameter",
                );
            }
            let block_type = self.infer_block(&operation.body);
            self.coerce(
                &signature.return_type,
                &block_type,
                operation.body.result.span,
            );
            self.release_locals(mark);
        }
        for name in declarations.operation_names(effect) {
            if !handled.contains(&name.as_str()) {
                self.error(
                    format!(
                        "handler `{}` does not handle operation `{name}`",
                        handler.name.name
                    ),
                    handler.name.span,
                );
            }
        }
    }
}
