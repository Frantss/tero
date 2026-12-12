mod calls;
mod checker;
pub mod effects;
mod expressions;
mod keys;
mod patterns;
mod statements;
#[cfg(test)]
pub mod support;
#[cfg(test)]
mod tests;

use crate::check::program::{AbortType, BodyResults, Environment};
use crate::check::types::{Constraint, Type, TypeParameterId, TypeParameterInfo};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionKind, ResolvedProgram};
use crate::syntax::ast::{
    Block, FunctionDeclaration, HandlerBody, HandlerDeclaration, HandlerGroupDeclaration, Item,
    MachineDeclaration,
};

use checker::{BodyChecker, HandlerContext, MachineContext};
use keys::KeyFacts;

use crate::check::effects::ScopeOwner;

pub fn check_bodies(
    program: &ResolvedProgram,
    environment: &mut Environment,
) -> Result<BodyResults, Vec<Diagnostic>> {
    check_bodies_with(program, environment, true)
}

#[cfg(test)]
pub fn check_bodies_without_effects(
    program: &ResolvedProgram,
    environment: &mut Environment,
) -> Result<BodyResults, Vec<Diagnostic>> {
    check_bodies_with(program, environment, false)
}

fn check_bodies_with(
    program: &ResolvedProgram,
    environment: &mut Environment,
    effect_scopes: bool,
) -> Result<BodyResults, Vec<Diagnostic>> {
    let mut results = BodyResults::default();
    let mut diagnostics = Vec::new();
    let mut key_facts = KeyFacts::default();
    let mut discovery = environment.clone();
    let mut discovered_results = BodyResults::default();
    let mut discovered_diagnostics = Vec::new();
    let mut discovered_key_facts = KeyFacts::default();
    check_all_handlers(
        program,
        &mut discovery,
        effect_scopes,
        &mut discovered_results,
        &mut discovered_diagnostics,
        &mut discovered_key_facts,
    );
    environment.type_parameters = discovery.type_parameters.clone();
    for (definition, signature) in environment.handlers.iter_mut() {
        if let Some(discovered) = discovery.handlers.get(definition) {
            signature.abort_type = discovered.abort_type.clone();
        }
    }
    check_all_handlers(
        program,
        environment,
        effect_scopes,
        &mut results,
        &mut diagnostics,
        &mut key_facts,
    );
    for index in 0..program.definitions.len() {
        let definition = program.definitions[index].id;
        let kind = program.definitions[index].kind;
        match kind {
            DefinitionKind::Handler(_) => {}
            DefinitionKind::Effect(_) => {
                keys::mark_signature(&mut key_facts, program, environment, definition);
            }
            DefinitionKind::HandlerGroup(item) => {
                let Item::HandlerGroup(declaration) = program.item(item) else {
                    continue;
                };
                let mut checker =
                    BodyChecker::new_with(program, environment, definition, effect_scopes);
                checker.check_group(declaration);
                let facts = checker.finish(&mut results, &mut diagnostics);
                key_facts.merge(facts);
            }
            DefinitionKind::Machine(item) => {
                let Item::Machine(declaration) = program.item(item) else {
                    continue;
                };
                keys::mark_signature(&mut key_facts, program, environment, definition);
                let mut checker =
                    BodyChecker::new_with(program, environment, definition, effect_scopes);
                checker.check_machine(declaration);
                let facts = checker.finish(&mut results, &mut diagnostics);
                key_facts.merge(facts);
            }
            DefinitionKind::Function { item, .. } => {
                let Item::Function(declaration) = program.item(item) else {
                    continue;
                };
                let parameter_types = environment
                    .functions
                    .get(&definition)
                    .map(|signature| signature.parameters.clone())
                    .unwrap_or_default();
                keys::mark_signature(&mut key_facts, program, environment, definition);
                let mut checker =
                    BodyChecker::new_with(program, environment, definition, effect_scopes);
                match &declaration.body {
                    Some(body) => checker.check_function(declaration, body),
                    None => checker
                        .record_parameter_declarations(&declaration.parameters, &parameter_types),
                }
                let facts = checker.finish(&mut results, &mut diagnostics);
                key_facts.merge(facts);
            }
            _ => {}
        }
    }
    results.key_relevant = keys::compute_key_relevant(key_facts, environment);
    if diagnostics.is_empty() {
        Ok(results)
    } else {
        Err(diagnostics)
    }
}

fn check_all_handlers(
    program: &ResolvedProgram,
    environment: &mut Environment,
    effect_scopes: bool,
    results: &mut BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
    key_facts: &mut KeyFacts,
) {
    for index in 0..program.definitions.len() {
        let definition = program.definitions[index].id;
        let DefinitionKind::Handler(item) = program.definitions[index].kind else {
            continue;
        };
        let Item::Handler(declaration) = program.item(item) else {
            continue;
        };
        let parameter_types = environment
            .handlers
            .get(&definition)
            .map(|signature| signature.parameters.clone())
            .unwrap_or_default();
        keys::mark_signature(key_facts, program, environment, definition);
        let mut checker = BodyChecker::new_with(program, environment, definition, effect_scopes);
        match &declaration.body {
            Some(body) => checker.check_handler(declaration, body),
            None => {
                checker.record_parameter_declarations(&declaration.parameters, &parameter_types)
            }
        }
        let facts = checker.finish(results, diagnostics);
        key_facts.merge(facts);
    }
}

impl BodyChecker<'_> {
    fn check_handler(&mut self, declaration: &HandlerDeclaration, body: &HandlerBody) {
        let Some(signature) = self.environment.handlers.get(&self.owner).cloned() else {
            return;
        };
        self.handler = Some(HandlerContext {
            aborts: Vec::new(),
            span: declaration.span,
        });
        self.effects.add_callable(
            ScopeOwner::HandlerSetup(self.owner),
            signature.effects.clone(),
        );
        self.push_scope();
        self.record_parameter_declarations(&declaration.parameters, &signature.parameters);
        for statement in &body.setup {
            self.check_let(statement);
        }
        let effect = signature.provides.effect;
        let operations = self
            .environment
            .effects
            .get(&effect)
            .map(|info| info.operations.clone())
            .unwrap_or_default();
        let effect_parameters = self
            .environment
            .effects
            .get(&effect)
            .map(|info| info.type_parameters.clone())
            .unwrap_or_default();
        let effect_substitution = crate::check::infer::Substitution::from_pairs(
            effect_parameters
                .into_iter()
                .zip(signature.provides.arguments.iter().cloned())
                .collect(),
        );
        for operation in &body.operations {
            let index = operations
                .iter()
                .position(|candidate| candidate.name == operation.name.name);
            self.effects.add_callable(
                ScopeOwner::HandlerOperation {
                    handler: self.owner,
                    operation: operation.id,
                },
                signature.effects.clone(),
            );
            self.push_scope();
            match index {
                Some(index) => {
                    let declared = &operations[index];
                    let parameters: Vec<Type> = declared
                        .parameters
                        .iter()
                        .map(|parameter| effect_substitution.apply(parameter))
                        .collect();
                    let result = effect_substitution.apply(&declared.result);
                    for (pattern, value) in operation.parameters.iter().zip(&parameters) {
                        self.check_pattern(pattern, value);
                    }
                    self.check_block(&operation.body, Some(&result));
                }
                None => {
                    self.check_block(&operation.body, None);
                }
            }
            self.pop_scope();
        }
        if let Some(finally) = &body.finally {
            self.effects.add_callable(
                ScopeOwner::HandlerFinally(self.owner),
                signature.effects.clone(),
            );
            self.push_scope();
            self.check_block(&finally.body, Some(&Type::Unit));
            self.pop_scope();
        }
        self.pop_scope();
        let abort_type = self.build_abort_type();
        if let Some(signature) = self.environment.handlers.get_mut(&self.owner) {
            signature.abort_type = abort_type;
        }
    }

    fn check_machine(&mut self, declaration: &MachineDeclaration) {
        let Some(signature) = self.environment.machines.get(&self.owner).cloned() else {
            return;
        };
        self.push_scope();
        self.record_parameter_declarations(&declaration.parameters, &signature.parameters);
        self.machine = Some(MachineContext {
            event: signature.event.clone(),
            effects: signature.effects.clone(),
        });
        self.effects.add_callable(
            ScopeOwner::MachineOperation {
                machine: self.owner,
                operation: declaration.initial.id,
            },
            signature.effects.clone(),
        );
        self.push_scope();
        self.check_block(&declaration.initial.body, Some(&signature.state));
        self.pop_scope();
        self.effects.add_callable(
            ScopeOwner::MachineOperation {
                machine: self.owner,
                operation: declaration.transition.id,
            },
            signature.effects.clone(),
        );
        self.push_scope();
        for (index, pattern) in declaration.transition.parameters.iter().enumerate() {
            let value = match index {
                0 => signature.state.clone(),
                1 => signature.event.clone(),
                _ => self.inference.fresh_type(),
            };
            self.check_pattern(pattern, &value);
        }
        self.check_block(&declaration.transition.body, Some(&signature.state));
        self.pop_scope();
        self.pop_scope();
    }

    fn check_function(&mut self, declaration: &FunctionDeclaration, body: &Block) {
        let Some(signature) = self.environment.functions.get(&self.owner).cloned() else {
            return;
        };
        self.effects
            .add_callable(ScopeOwner::Function(self.owner), signature.effects.clone());
        self.push_scope();
        self.record_parameter_declarations(&declaration.parameters, &signature.parameters);
        self.check_block(body, Some(&signature.result));
        self.pop_scope();
    }

    fn check_group(&mut self, declaration: &HandlerGroupDeclaration) {
        let Some(signature) = self.environment.handler_groups.get(&self.owner).cloned() else {
            return;
        };
        self.push_scope();
        self.record_parameter_declarations(&declaration.parameters, &signature.parameters);
        for application in &declaration.handlers {
            self.check_handler_application(application, true);
        }
        self.pop_scope();
    }

    fn record_parameter_declarations(
        &mut self,
        parameters: &[crate::syntax::ast::Parameter],
        types: &[Type],
    ) {
        for (parameter, value) in parameters.iter().zip(types) {
            self.record_type(parameter.id, parameter.span, value.clone());
            self.check_pattern(&parameter.pattern, value);
        }
    }

    fn build_abort_type(&mut self) -> Option<AbortType> {
        let handler = self.handler.take()?;
        if handler.aborts.is_empty() {
            return None;
        }
        let value = handler.aborts[0].clone();
        let span = handler.span;
        for other in &handler.aborts[1..] {
            self.unify_expected(&value, other, span);
        }
        let resolved = self.inference.resolve(&value);
        let mut free = Vec::new();
        let value = self.free_variables_into_parameters(&resolved, &mut free);
        Some(AbortType { free, value })
    }

    fn free_variables_into_parameters(
        &mut self,
        value: &Type,
        free: &mut Vec<TypeParameterId>,
    ) -> Type {
        match value {
            Type::Variable(_) => {
                let resolved = self.inference.resolve(value);
                if resolved != *value {
                    return self.free_variables_into_parameters(&resolved, free);
                }
                let id = TypeParameterId(self.environment.type_parameters.len() as u32);
                self.environment.type_parameters.push(TypeParameterInfo {
                    id,
                    name: "_".to_string(),
                    constraint: Constraint::None,
                    owner: self.owner,
                });
                let _ = self.inference.unify(value, &Type::Parameter(id));
                free.push(id);
                Type::Parameter(id)
            }
            Type::NonZero(inner) => {
                Type::NonZero(Box::new(self.free_variables_into_parameters(inner, free)))
            }
            Type::Array(inner) => {
                Type::Array(Box::new(self.free_variables_into_parameters(inner, free)))
            }
            Type::Set(inner) => {
                Type::Set(Box::new(self.free_variables_into_parameters(inner, free)))
            }
            Type::Map(key, value) => Type::Map(
                Box::new(self.free_variables_into_parameters(key, free)),
                Box::new(self.free_variables_into_parameters(value, free)),
            ),
            Type::Named {
                definition,
                arguments,
            } => Type::Named {
                definition: *definition,
                arguments: arguments
                    .iter()
                    .map(|argument| match argument {
                        crate::check::types::TypeArgument::Type(inner) => {
                            crate::check::types::TypeArgument::Type(
                                self.free_variables_into_parameters(inner, free),
                            )
                        }
                        crate::check::types::TypeArgument::Effects(set) => {
                            crate::check::types::TypeArgument::Effects(set.clone())
                        }
                    })
                    .collect(),
            },
            Type::AnonymousRecord(fields) => Type::AnonymousRecord(
                fields
                    .iter()
                    .map(|(name, field)| {
                        (
                            name.clone(),
                            self.free_variables_into_parameters(field, free),
                        )
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}
