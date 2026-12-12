use crate::check::program::{Provide, Reference, TypeKind, VariantPayloadType};
use crate::check::types::{
    Constraint, EffectInstance, EffectSet, FunctionType, Type, TypeArgument, TypeParameterId,
};
use crate::resolve::{DefinitionId, DefinitionKind};
use crate::span::Span;
use crate::syntax::ast::{
    Callee, Expression, ExpressionKind, FieldInitializer, HandlerApplication, Identifier, Item,
    TypeArgumentExpression,
};

use super::checker::{BodyChecker, MissingTypeArguments};
use super::keys::{KeyUse, Used};

const TASK_JOIN_HINT: &str =
    "Task.join takes a record of actions: Task.join({ user: () => load_user(id) })";

#[derive(Debug, Clone)]
pub struct AppliedHandler {
    pub handler: DefinitionId,
    pub abort_type: Option<Type>,
}

impl BodyChecker<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn apply_callee(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        callee: &Callee,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        match callee {
            Callee::Name(identifier) => {
                if let Some(binding) = self.lookup_local(&identifier.name) {
                    self.record_reference(node, Reference::Local(binding.binder));
                    return self.apply_function_value(
                        node,
                        &identifier.name,
                        &binding.value_type,
                        piped,
                        arguments,
                        span,
                        expected,
                    );
                }
                let Some(definition) = self.value_definition(&identifier.name, span.file) else {
                    self.error(format!("unknown name `{}`", identifier.name), span);
                    self.infer_arguments(piped, arguments);
                    return Type::Never;
                };
                match self.program.definition(definition).kind {
                    DefinitionKind::Function { .. } => self.apply_function(
                        node,
                        span,
                        definition,
                        &identifier.name,
                        piped,
                        arguments,
                        expected,
                    ),
                    DefinitionKind::Handler(_) => {
                        self.error(
                            format!("`{}` is a handler; provide it with `with`", identifier.name),
                            span,
                        );
                        self.infer_arguments(piped, arguments);
                        Type::Never
                    }
                    DefinitionKind::HandlerGroup(_) => {
                        self.error(
                            format!(
                                "`{}` is a handler group; provide it with `with`",
                                identifier.name
                            ),
                            span,
                        );
                        self.infer_arguments(piped, arguments);
                        Type::Never
                    }
                    DefinitionKind::Machine(_) => {
                        self.error(
                            format!("`{}` is a machine; provide it with `with`", identifier.name),
                            span,
                        );
                        self.infer_arguments(piped, arguments);
                        Type::Never
                    }
                    _ => {
                        self.error(format!("unknown name `{}`", identifier.name), span);
                        self.infer_arguments(piped, arguments);
                        Type::Never
                    }
                }
            }
            Callee::Constructor(identifier) => {
                self.apply_constructor(node, span, identifier, piped, arguments, expected)
            }
            Callee::Qualified {
                namespace,
                type_arguments,
                name,
            } => self.apply_qualified(
                node,
                span,
                namespace,
                type_arguments,
                name,
                piped,
                arguments,
                expected,
            ),
        }
    }

    fn infer_arguments(&mut self, piped: Option<&Type>, arguments: &[Expression]) {
        let _ = piped;
        for argument in arguments {
            self.infer(argument);
        }
    }

    fn check_argument_list(
        &mut self,
        parameters: &[Type],
        piped: Option<&Type>,
        arguments: &[Expression],
        display_name: &str,
        span: Span,
    ) {
        let count = arguments.len() + usize::from(piped.is_some());
        if count != parameters.len() {
            self.error(
                format!(
                    "`{display_name}` expects {} argument{}, found {count}",
                    parameters.len(),
                    arguments_plural(parameters.len())
                ),
                span,
            );
        }
        let mut index = 0;
        if let (Some(piped_type), Some(parameter)) = (piped, parameters.first()) {
            self.unify_expected(parameter, piped_type, span);
            index = 1;
        }
        for argument in arguments {
            match parameters.get(index) {
                Some(parameter) => {
                    self.check(argument, parameter);
                }
                None => {
                    self.infer(argument);
                }
            }
            index += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_function(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        definition: DefinitionId,
        display_name: &str,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        let Some(signature) = self.environment.functions.get(&definition).cloned() else {
            self.infer_arguments(piped, arguments);
            return Type::Never;
        };
        let substitution = self.instantiate(&signature.type_parameters);
        let parameters: Vec<Type> = signature
            .parameters
            .iter()
            .map(|parameter| substitution.apply(parameter))
            .collect();
        let result = substitution.apply(&signature.result);
        if let Some(expected) = expected {
            self.unify_expected(expected, &result, span);
        }
        self.check_argument_list(&parameters, piped, arguments, display_name, span);
        let effects = substitution.apply_effects(&signature.effects);
        self.effects
            .require(&mut self.inference, node, &effects, span);
        self.record_reference(node, Reference::Definition(definition));
        self.record_instantiation(node, substitution.arguments());
        self.check_constraints(&signature.type_parameters, &substitution, span);
        self.key_facts
            .uses
            .push(KeyUse::definition(definition, substitution.arguments()));
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_function_value(
        &mut self,
        node: crate::syntax::ast::NodeId,
        name: &str,
        value_type: &Type,
        piped: Option<&Type>,
        arguments: &[Expression],
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        match self.inference.resolve(value_type) {
            Type::Function(function) => {
                if let Some(expected) = expected {
                    self.unify_expected(expected, &function.result, span);
                }
                self.check_argument_list(&function.parameters, piped, arguments, name, span);
                self.effects
                    .require(&mut self.inference, node, &function.effects, span);
                function.result
            }
            Type::Variable(variable) => {
                let parameters = arguments
                    .iter()
                    .map(|_| self.inference.fresh_type())
                    .collect::<Vec<Type>>();
                let mut parameters = parameters;
                if piped.is_some() {
                    parameters.insert(0, self.inference.fresh_type());
                }
                let result = self.inference.fresh_type();
                let function = Type::Function(Box::new(FunctionType {
                    parameters: parameters.clone(),
                    effects: EffectSet::default(),
                    result: result.clone(),
                }));
                let _ = self.inference.unify(&Type::Variable(variable), &function);
                if let Some(expected) = expected {
                    self.unify_expected(expected, &result, span);
                }
                self.check_argument_list(&parameters, piped, arguments, name, span);
                result
            }
            other => {
                let display = self.names().display(&other);
                self.error(
                    format!("`{name}` is not a function; its type is {display}"),
                    span,
                );
                self.infer_arguments(piped, arguments);
                let _ = node;
                Type::Never
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_constructor(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        identifier: &Identifier,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        if let Some(definition) = self.value_definition(&identifier.name, span.file) {
            match self.program.definition(definition).kind {
                DefinitionKind::Variant { parent, .. } => {
                    let payload = self
                        .environment
                        .variants
                        .get(&definition)
                        .map(|info| info.payload.clone())
                        .unwrap_or(VariantPayloadType::None);
                    match payload {
                        VariantPayloadType::Positional(payload_type) => {
                            let substitution = self.instantiate_type_definition(parent);
                            let parameter = substitution.apply(&payload_type);
                            let result = Type::Named {
                                definition: parent,
                                arguments: substitution.arguments(),
                            };
                            if let Some(expected) = expected {
                                self.unify_expected(expected, &result, span);
                            }
                            self.check_argument_list(
                                &[parameter],
                                piped,
                                arguments,
                                &identifier.name,
                                span,
                            );
                            self.record_reference(node, Reference::Definition(definition));
                            self.record_instantiation(node, substitution.arguments());
                            result
                        }
                        VariantPayloadType::Fields(_) => {
                            self.error(
                                format!(
                                    "`{}` has named fields; write `{} {{ ... }}`",
                                    identifier.name, identifier.name
                                ),
                                span,
                            );
                            self.infer_arguments(piped, arguments);
                            Type::Never
                        }
                        VariantPayloadType::None => {
                            self.error(format!("`{}` takes no value", identifier.name), span);
                            self.infer_arguments(piped, arguments);
                            Type::Never
                        }
                    }
                }
                DefinitionKind::Type(_) => self.apply_type_constructor(
                    node, span, identifier, definition, piped, arguments, expected,
                ),
                DefinitionKind::Effect(_) => {
                    let message = self.effect_value_message(&identifier.name, definition);
                    self.error(message, span);
                    self.infer_arguments(piped, arguments);
                    Type::Never
                }
                _ => {
                    self.error(format!("unknown constructor `{}`", identifier.name), span);
                    self.infer_arguments(piped, arguments);
                    Type::Never
                }
            }
        } else if let Some(definition) = self
            .program
            .file(span.file)
            .scope
            .types
            .get(&identifier.name)
            .copied()
        {
            self.apply_type_constructor(
                node, span, identifier, definition, piped, arguments, expected,
            )
        } else {
            self.error(format!("unknown constructor `{}`", identifier.name), span);
            self.infer_arguments(piped, arguments);
            Type::Never
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_type_constructor(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        identifier: &Identifier,
        definition: DefinitionId,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        match self
            .environment
            .types
            .get(&definition)
            .map(|info| info.kind.clone())
        {
            Some(TypeKind::Brand(underlying)) => {
                let substitution = self.instantiate_type_definition(definition);
                let parameter = substitution.apply(&underlying);
                let result = Type::Named {
                    definition,
                    arguments: substitution.arguments(),
                };
                if let Some(expected) = expected {
                    self.unify_expected(expected, &result, span);
                }
                self.check_argument_list(&[parameter], piped, arguments, &identifier.name, span);
                self.record_reference(node, Reference::Definition(definition));
                self.record_instantiation(node, substitution.arguments());
                result
            }
            Some(TypeKind::Record(_)) => {
                self.error(
                    format!(
                        "`{}` has named fields; write `{} {{ ... }}`",
                        identifier.name, identifier.name
                    ),
                    span,
                );
                self.infer_arguments(piped, arguments);
                Type::Never
            }
            Some(TypeKind::Sum(_)) => {
                self.error(
                    format!(
                        "`{}` is a sum type; write one of its variants",
                        identifier.name
                    ),
                    span,
                );
                self.infer_arguments(piped, arguments);
                Type::Never
            }
            _ => {
                self.error(format!("unknown constructor `{}`", identifier.name), span);
                self.infer_arguments(piped, arguments);
                Type::Never
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_qualified(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        namespace: &Identifier,
        type_arguments: &[TypeArgumentExpression],
        name: &Identifier,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        let Some(namespace_definition) = self
            .program
            .file(span.file)
            .scope
            .types
            .get(&namespace.name)
            .copied()
        else {
            self.error(format!("unknown type `{}`", namespace.name), span);
            self.infer_arguments(piped, arguments);
            return Type::Never;
        };
        match self.program.definition(namespace_definition).kind {
            DefinitionKind::Effect(_) => {
                if self.is_library_named(namespace_definition, "Task") && name.name == "join" {
                    return self.apply_task_join(node, span, piped, arguments, expected);
                }
                let signature_index = self
                    .environment
                    .effects
                    .get(&namespace_definition)
                    .and_then(|info| {
                        info.operations
                            .iter()
                            .position(|operation| operation.name == name.name)
                    });
                let Some(index) = signature_index else {
                    self.error(
                        format!(
                            "effect `{}` has no operation `{}`",
                            namespace.name, name.name
                        ),
                        span,
                    );
                    self.infer_arguments(piped, arguments);
                    return Type::Never;
                };
                self.apply_operation(
                    node,
                    span,
                    namespace_definition,
                    index as u32,
                    &name.name,
                    type_arguments,
                    piped,
                    arguments,
                )
            }
            DefinitionKind::Type(_) | DefinitionKind::BuiltinType(_) => {
                let Some(member) = self
                    .program
                    .namespaces
                    .get(&namespace_definition)
                    .and_then(|members| members.get(&name.name))
                    .copied()
                else {
                    self.error(
                        format!("`{}` has no function `{}`", namespace.name, name.name),
                        span,
                    );
                    self.infer_arguments(piped, arguments);
                    return Type::Never;
                };
                self.apply_function(node, span, member, &name.name, piped, arguments, expected)
            }
            _ => {
                self.error(format!("unknown type `{}`", namespace.name), span);
                self.infer_arguments(piped, arguments);
                Type::Never
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_operation(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        effect: DefinitionId,
        index: u32,
        display_name: &str,
        type_arguments: &[TypeArgumentExpression],
        piped: Option<&Type>,
        arguments: &[Expression],
    ) -> Type {
        let Some(signature) = self
            .environment
            .effects
            .get(&effect)
            .and_then(|info| info.operations.get(index as usize))
            .cloned()
        else {
            self.infer_arguments(piped, arguments);
            return Type::Never;
        };
        let effect_parameters: Vec<TypeParameterId> = self
            .environment
            .effects
            .get(&effect)
            .map(|info| info.type_parameters.clone())
            .unwrap_or_default();
        let mut parameters = effect_parameters.clone();
        parameters.extend(signature.type_parameters.iter().copied());
        let substitution = self.instantiate(&parameters);
        let parameter_types: Vec<Type> = signature
            .parameters
            .iter()
            .map(|parameter| substitution.apply(parameter))
            .collect();
        let result = substitution.apply(&signature.result);
        self.check_argument_list(&parameter_types, piped, arguments, display_name, span);
        let candidate = substitution_arguments(&substitution, effect_parameters.len());
        let instance = match self.effects.select_operation(
            &mut self.inference,
            effect,
            candidate.clone(),
            type_arguments.len(),
            span,
        ) {
            Ok(instance) => instance,
            Err(failure) => {
                if failure.unresolved_instance {
                    let result = substitution.apply(&signature.result);
                    return self.inference.resolve(&result);
                }
                self.diagnostics.push(failure.diagnostic);
                return Type::Never;
            }
        };
        self.inference
            .unify_arguments(&candidate, &instance.arguments)
            .ok();
        if !type_arguments.is_empty() && !effect_parameters.is_empty() {
            let mut written = Vec::new();
            for (position, argument) in type_arguments.iter().enumerate() {
                let expects_effects = effect_parameters
                    .get(position)
                    .map(|parameter| self.constraint_of(*parameter) == Constraint::Effects)
                    .unwrap_or(false);
                written.push(self.resolve_type_argument(argument, expects_effects));
            }
            self.inference.unify_arguments(&candidate, &written).ok();
        }
        let instance = self.inference.resolve_instance(&instance);
        let mut needs = substitution.apply_effects(&signature.effects);
        needs.instances.insert(0, instance.clone());
        self.effects
            .require(&mut self.inference, node, &needs, span);
        self.record_reference(
            node,
            Reference::Operation {
                effect,
                operation: index,
            },
        );
        let operation_arguments: Vec<TypeArgument> = substitution
            .arguments()
            .into_iter()
            .skip(effect_parameters.len())
            .collect();
        self.record_instantiation(node, operation_arguments.clone());
        self.results.operations.insert(
            node,
            crate::check::program::OperationUse {
                instance: instance.clone(),
                operation: index,
            },
        );
        self.key_facts.uses.push(KeyUse {
            used: Used::Operation {
                effect,
                operation: index,
            },
            arguments: operation_arguments,
        });
        self.key_facts.mark_instance(&instance);
        self.check_constraints(&signature.type_parameters, &substitution, span);
        result
    }

    fn apply_task_join(
        &mut self,
        node: crate::syntax::ast::NodeId,
        span: Span,
        piped: Option<&Type>,
        arguments: &[Expression],
        expected: Option<&Type>,
    ) -> Type {
        let mut argument_list: Vec<&Expression> = Vec::new();
        if piped.is_some() {
            self.error(TASK_JOIN_HINT, span);
        }
        argument_list.extend(arguments);
        if argument_list.len() != 1 {
            self.error(TASK_JOIN_HINT, span);
            for argument in argument_list {
                self.infer(argument);
            }
            return Type::Never;
        }
        let expression = argument_list[0];
        let ExpressionKind::Record { name: None, fields } = &expression.kind else {
            self.infer(expression);
            self.error(TASK_JOIN_HINT, expression.span);
            return Type::Never;
        };
        self.record_reference(node, Reference::TaskJoin);
        let error_effect = self.fail_effect();
        let mut result_fields: Vec<(String, Type)> = Vec::new();
        let mut other_instances: Vec<EffectInstance> = Vec::new();
        let mut other_variables = Vec::new();
        let mut shared_error: Option<Type> = None;
        for field in fields {
            let FieldInitializer::Field { name, value } = field else {
                self.infer(match field {
                    FieldInitializer::Spread(value) => value,
                    FieldInitializer::Field { value, .. } => value,
                });
                self.error(TASK_JOIN_HINT, expression.span);
                continue;
            };
            let expected = Type::Function(Box::new(FunctionType {
                parameters: Vec::new(),
                effects: self.inference.fresh_effect_set(),
                result: self.inference.fresh_type(),
            }));
            let field_type = self.check(value, &expected);
            match self.inference.resolve(&field_type) {
                Type::Function(function) if function.parameters.is_empty() => {
                    for instance in &function.effects.instances {
                        if self.is_fail(instance.effect) {
                            if let Some(TypeArgument::Type(error)) = instance.arguments.first() {
                                match &shared_error {
                                    Some(previous) => {
                                        self.unify_expected(previous, error, value.span);
                                    }
                                    None => shared_error = Some(error.clone()),
                                }
                            }
                        } else if !other_instances.contains(instance) {
                            other_instances.push(instance.clone());
                        }
                    }
                    for variable in &function.effects.variables {
                        if !other_variables.contains(variable) {
                            other_variables.push(*variable);
                        }
                    }
                    result_fields.push((name.name.clone(), function.result));
                }
                _ => {
                    self.error(TASK_JOIN_HINT, value.span);
                }
            }
        }
        let mut required = EffectSet {
            instances: other_instances,
            variables: other_variables,
        };
        if let (Some(error_effect), Some(error)) = (error_effect, shared_error) {
            required.instances.push(EffectInstance {
                effect: error_effect,
                arguments: vec![TypeArgument::Type(error)],
            });
        }
        self.effects
            .require(&mut self.inference, node, &required, span);
        for instance in &required.instances {
            self.key_facts.mark_instance(instance);
        }
        let result = Type::AnonymousRecord(result_fields);
        if let Some(expected) = expected {
            self.unify_expected(expected, &result, span);
        }
        result
    }

    fn fail_effect(&self) -> Option<DefinitionId> {
        self.program
            .definitions
            .iter()
            .find(|definition| {
                definition.name == "Fail"
                    && self.program.is_library(definition.id)
                    && matches!(definition.kind, DefinitionKind::Effect(_))
            })
            .map(|definition| definition.id)
    }

    pub fn check_handler_application(
        &mut self,
        application: &HandlerApplication,
        in_group: bool,
    ) -> Option<AppliedHandler> {
        let Some(definition) =
            self.value_definition(&application.handler.name, application.span.file)
        else {
            self.error(
                format!("unknown name `{}`", application.handler.name),
                application.span,
            );
            for argument in &application.arguments {
                self.infer(argument);
            }
            return None;
        };
        match self.program.definition(definition).kind {
            DefinitionKind::Handler(_) => {
                let signature = self.environment.handlers.get(&definition).cloned()?;
                let substitution = self.instantiate(&signature.type_parameters);
                let parameters: Vec<Type> = signature
                    .parameters
                    .iter()
                    .map(|parameter| substitution.apply(parameter))
                    .collect();
                self.check_argument_list(
                    &parameters,
                    None,
                    &application.arguments,
                    &application.handler.name,
                    application.span,
                );
                let determined =
                    self.determined_parameters(&signature.type_parameters, &substitution);
                self.apply_written_type_arguments(
                    &signature.type_parameters,
                    &substitution,
                    &application.type_arguments,
                );
                self.check_type_argument_need(
                    &signature.type_parameters,
                    &determined,
                    &substitution,
                    application,
                );
                self.check_constraints(&signature.type_parameters, &substitution, application.span);
                self.record_reference(application.id, Reference::Definition(definition));
                self.record_instantiation(application.id, substitution.arguments());
                self.key_facts.uses.push(KeyUse {
                    used: Used::Handler(definition),
                    arguments: substitution.arguments(),
                });
                let instance = substitution.apply_instance(&signature.provides);
                let needs = substitution.apply_effects(&signature.effects);
                let available = if in_group {
                    None
                } else {
                    let available = self.effects.available(&self.inference);
                    self.effects
                        .provide(application.id, instance.clone(), needs, application.span);
                    available
                };
                self.results.provides.insert(
                    application.id,
                    Provide {
                        handler: definition,
                        instance: Some(instance.clone()),
                        available,
                    },
                );
                self.key_facts.mark_instance(&instance);
                let abort_type = signature
                    .abort_type
                    .as_ref()
                    .map(|abort| self.instantiate_abort(abort, &substitution));
                Some(AppliedHandler {
                    handler: definition,
                    abort_type,
                })
            }
            DefinitionKind::HandlerGroup(_) => {
                let signature = self.environment.handler_groups.get(&definition).cloned()?;
                self.check_argument_list(
                    &signature.parameters,
                    None,
                    &application.arguments,
                    &application.handler.name,
                    application.span,
                );
                self.record_reference(application.id, Reference::Definition(definition));
                if in_group {
                    return Some(AppliedHandler {
                        handler: definition,
                        abort_type: None,
                    });
                }
                let available = self.effects.available(&self.inference);
                let DefinitionKind::HandlerGroup(item) = self.program.definition(definition).kind
                else {
                    return None;
                };
                let Item::HandlerGroup(declaration) = self.program.item(item) else {
                    return None;
                };
                for member in &declaration.handlers {
                    if let Some((member_definition, member_instance, member_needs)) =
                        self.group_member(member)
                    {
                        let _ = member_definition;
                        self.effects.provide(
                            application.id,
                            member_instance,
                            member_needs,
                            application.span,
                        );
                    }
                }
                self.results.provides.insert(
                    application.id,
                    Provide {
                        handler: definition,
                        instance: None,
                        available,
                    },
                );
                Some(AppliedHandler {
                    handler: definition,
                    abort_type: None,
                })
            }
            DefinitionKind::Machine(_) => {
                let signature = self.environment.machines.get(&definition).cloned()?;
                let substitution = self.instantiate(&signature.type_parameters);
                let parameters: Vec<Type> = signature
                    .parameters
                    .iter()
                    .map(|parameter| substitution.apply(parameter))
                    .collect();
                self.check_argument_list(
                    &parameters,
                    None,
                    &application.arguments,
                    &application.handler.name,
                    application.span,
                );
                let determined =
                    self.determined_parameters(&signature.type_parameters, &substitution);
                self.apply_written_type_arguments(
                    &signature.type_parameters,
                    &substitution,
                    &application.type_arguments,
                );
                self.check_type_argument_need(
                    &signature.type_parameters,
                    &determined,
                    &substitution,
                    application,
                );
                self.check_constraints(&signature.type_parameters, &substitution, application.span);
                self.record_reference(application.id, Reference::Definition(definition));
                self.record_instantiation(application.id, substitution.arguments());
                self.key_facts.uses.push(KeyUse {
                    used: Used::Machine(definition),
                    arguments: substitution.arguments(),
                });
                let instance = substitution.apply_instance(&signature.provides);
                let needs = substitution.apply_effects(&signature.effects);
                let available = if in_group {
                    None
                } else {
                    let available = self.effects.available(&self.inference);
                    self.effects
                        .provide(application.id, instance.clone(), needs, application.span);
                    available
                };
                self.results.provides.insert(
                    application.id,
                    Provide {
                        handler: definition,
                        instance: Some(instance.clone()),
                        available,
                    },
                );
                self.key_facts.mark_instance(&instance);
                Some(AppliedHandler {
                    handler: definition,
                    abort_type: None,
                })
            }
            DefinitionKind::Function { .. } => {
                self.error(
                    format!(
                        "`{}` is a function, not a handler; `with` takes a handler",
                        application.handler.name
                    ),
                    application.span,
                );
                for argument in &application.arguments {
                    self.infer(argument);
                }
                None
            }
            _ => {
                self.error(
                    format!("unknown name `{}`", application.handler.name),
                    application.span,
                );
                for argument in &application.arguments {
                    self.infer(argument);
                }
                None
            }
        }
    }

    fn group_member(
        &mut self,
        member: &HandlerApplication,
    ) -> Option<(DefinitionId, EffectInstance, EffectSet)> {
        let definition = self.value_definition(&member.handler.name, member.span.file)?;
        match self.program.definition(definition).kind {
            DefinitionKind::Handler(_) => {
                let signature = self.environment.handlers.get(&definition).cloned()?;
                let substitution = self.instantiate(&signature.type_parameters);
                self.apply_written_type_arguments(
                    &signature.type_parameters,
                    &substitution,
                    &member.type_arguments,
                );
                Some((
                    definition,
                    substitution.apply_instance(&signature.provides),
                    substitution.apply_effects(&signature.effects),
                ))
            }
            DefinitionKind::Machine(_) => {
                let signature = self.environment.machines.get(&definition).cloned()?;
                let substitution = self.instantiate(&signature.type_parameters);
                self.apply_written_type_arguments(
                    &signature.type_parameters,
                    &substitution,
                    &member.type_arguments,
                );
                Some((
                    definition,
                    substitution.apply_instance(&signature.provides),
                    substitution.apply_effects(&signature.effects),
                ))
            }
            _ => None,
        }
    }

    fn apply_written_type_arguments(
        &mut self,
        parameters: &[TypeParameterId],
        substitution: &crate::check::infer::Substitution,
        written: &[TypeArgumentExpression],
    ) {
        if written.is_empty() {
            return;
        }
        let mut resolved = Vec::new();
        for (index, argument) in written.iter().enumerate() {
            let expects_effects = parameters
                .get(index)
                .map(|parameter| self.constraint_of(*parameter) == Constraint::Effects)
                .unwrap_or(false);
            resolved.push(self.resolve_type_argument(argument, expects_effects));
        }
        let expected = substitution_arguments(substitution, parameters.len());
        let _ = self.inference.unify_arguments(&expected, &resolved);
    }

    fn determined_parameters(
        &self,
        parameters: &[TypeParameterId],
        substitution: &crate::check::infer::Substitution,
    ) -> Vec<bool> {
        parameters
            .iter()
            .map(|parameter| match substitution.type_for(*parameter) {
                Some(value) => self
                    .inference
                    .free_variables(&self.inference.resolve(value))
                    .is_empty(),
                None => match substitution.effects_for(*parameter) {
                    Some(set) => self.inference.resolve_effects(set).variables.is_empty(),
                    None => false,
                },
            })
            .collect()
    }

    fn check_type_argument_need(
        &mut self,
        parameters: &[TypeParameterId],
        determined: &[bool],
        substitution: &crate::check::infer::Substitution,
        application: &HandlerApplication,
    ) {
        if parameters.is_empty() {
            return;
        }
        let written = &application.type_arguments;
        let handler_name = &application.handler.name;
        let span = application.span;
        let unresolved: Vec<(TypeParameterId, Option<Type>)> = parameters
            .iter()
            .zip(determined)
            .filter(|(_, determined)| !**determined)
            .map(|(parameter, _)| (*parameter, substitution.type_for(*parameter).cloned()))
            .collect();
        if written.is_empty() && !unresolved.is_empty() {
            self.missing_type_arguments.push(MissingTypeArguments {
                handler_name: handler_name.clone(),
                parameters: unresolved,
                has_arguments: !application.arguments.is_empty(),
                span,
            });
        } else if !written.is_empty() && unresolved.is_empty() {
            self.error(
                format!("the arguments already decide the type; write `with {handler_name}(...)`"),
                span,
            );
        }
    }
}

fn substitution_arguments(
    substitution: &crate::check::infer::Substitution,
    count: usize,
) -> Vec<TypeArgument> {
    substitution.arguments().into_iter().take(count).collect()
}

fn arguments_plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

impl BodyChecker<'_> {
    pub(super) fn instantiate_type_definition(
        &mut self,
        definition: DefinitionId,
    ) -> crate::check::infer::Substitution {
        let parameters: Vec<TypeParameterId> = self
            .environment
            .type_parameters
            .iter()
            .filter(|parameter| parameter.owner == definition)
            .map(|parameter| parameter.id)
            .collect();
        self.instantiate(&parameters)
    }
}
