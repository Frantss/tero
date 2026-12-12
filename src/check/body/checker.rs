use std::collections::{HashMap, HashSet};

use crate::check::environment::{Signatures, TypeContext, parameters_of};
use crate::check::infer::Inference;
use crate::check::program::{AbortType, BodyResults, Environment, Reference};
use crate::check::types::{
    Constraint, EffectInstance, EffectSet, EffectVariable, FunctionType, InferenceVariable, Type,
    TypeArgument, TypeNames, TypeParameterId,
};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::{NodeId, TypeExpression};

use super::effects::BodyEffects;
use super::keys::KeyFacts;

#[derive(Debug, Clone)]
pub struct LocalBinding {
    pub binder: NodeId,
    pub value_type: Type,
}

#[derive(Debug, Clone)]
pub struct MachineContext {
    pub event: Type,
    pub effects: EffectSet,
}

#[derive(Debug)]
pub struct HandlerContext {
    pub aborts: Vec<Type>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct DeferredAbort {
    pub handler: DefinitionId,
    pub abort_type: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct MissingTypeArguments {
    pub handler_name: String,
    pub parameters: Vec<(TypeParameterId, Option<Type>)>,
    pub has_arguments: bool,
    pub span: Span,
}

pub struct BodyChecker<'a> {
    pub program: &'a ResolvedProgram,
    pub environment: &'a mut Environment,
    pub results: BodyResults,
    pub inference: Inference,
    pub diagnostics: Vec<Diagnostic>,
    pub spans: HashMap<NodeId, Span>,
    pub let_names: HashMap<NodeId, String>,
    pub scopes: Vec<HashMap<String, LocalBinding>>,
    pub effects: BodyEffects,
    pub type_parameters: Vec<(String, TypeParameterId)>,
    pub owner: DefinitionId,
    pub machine: Option<MachineContext>,
    pub handler: Option<HandlerContext>,
    pub block_aborts: Vec<Vec<DeferredAbort>>,
    pub deferred_keys: Vec<(Type, Span)>,
    pub deferred_interpolations: Vec<(Type, Span)>,
    pub missing_type_arguments: Vec<MissingTypeArguments>,
    pub key_facts: KeyFacts,
}

impl<'a> BodyChecker<'a> {
    pub fn new_with(
        program: &'a ResolvedProgram,
        environment: &'a mut Environment,
        owner: DefinitionId,
        effect_scopes: bool,
    ) -> Self {
        let type_parameters = parameters_of(program, &environment.type_parameters, owner);
        let mut effects = BodyEffects::default();
        effects.set_enabled(effect_scopes);
        Self {
            program,
            environment,
            results: BodyResults::default(),
            inference: Inference::new(),
            diagnostics: Vec::new(),
            spans: HashMap::new(),
            let_names: HashMap::new(),
            scopes: Vec::new(),
            effects,
            type_parameters,
            owner,
            machine: None,
            handler: None,
            block_aborts: Vec::new(),
            deferred_keys: Vec::new(),
            deferred_interpolations: Vec::new(),
            missing_type_arguments: Vec::new(),
            key_facts: KeyFacts::default(),
        }
    }

    pub fn error(&mut self, message: impl Into<String>, span: Span) {
        self.diagnostics.push(Diagnostic::new(message, span));
    }

    pub fn names(&self) -> TypeNames<'_> {
        self.environment.names(self.program)
    }

    pub fn display(&self, value: &Type) -> String {
        self.environment
            .names(self.program)
            .display(&self.inference.resolve(value))
    }

    pub fn record_type(&mut self, node: NodeId, span: Span, value: Type) {
        self.spans.insert(node, span);
        self.results.types.insert(node, value);
    }

    pub fn record_reference(&mut self, node: NodeId, reference: Reference) {
        self.results.references.insert(node, reference);
    }

    pub fn record_instantiation(&mut self, node: NodeId, arguments: Vec<TypeArgument>) {
        if !arguments.is_empty() {
            self.results.instantiations.insert(node, arguments);
        }
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub fn bind(&mut self, name: &str, binder: NodeId, value_type: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), LocalBinding { binder, value_type });
        }
    }

    pub fn lookup_local(&self, name: &str) -> Option<LocalBinding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    pub fn value_definition(&self, name: &str, file: FileId) -> Option<DefinitionId> {
        self.program.file(file).scope.values.get(name).copied()
    }

    pub fn resolve_annotation(&mut self, expression: &TypeExpression) -> Type {
        let context = TypeContext::new(expression.span.file, self.type_parameters.clone());
        let mut signatures = Signatures::new(
            self.program,
            &self.environment.type_parameters,
            self.environment.aliases.clone(),
            &mut self.diagnostics,
        );
        signatures.resolve_type(&context, expression)
    }

    pub fn resolve_type_argument(
        &mut self,
        argument: &crate::syntax::ast::TypeArgumentExpression,
        expects_effects: bool,
    ) -> TypeArgument {
        let context = TypeContext::new(argument_span(argument).file, self.type_parameters.clone());
        let mut signatures = Signatures::new(
            self.program,
            &self.environment.type_parameters,
            self.environment.aliases.clone(),
            &mut self.diagnostics,
        );
        signatures.resolve_type_argument(&context, argument, expects_effects)
    }

    pub fn unify_expected(&mut self, expected: &Type, actual: &Type, span: Span) -> bool {
        match self.inference.unify(expected, actual) {
            Ok(()) => true,
            Err(mismatch) => {
                let message = match &mismatch.detail {
                    Some(crate::check::infer::MismatchDetail::AmbiguousInstance(instance)) => {
                        let effect = self.program.definition(instance.effect).name.clone();
                        let instance = self.names().display_instance(instance);
                        format!("can't tell which `{effect}` instance `{instance}` stands for")
                    }
                    None => {
                        let expected = self.names().display(&mismatch.expected);
                        let actual = self.names().display(&mismatch.actual);
                        format!("type mismatch: expected {expected}, found {actual}")
                    }
                };
                self.error(message, span);
                false
            }
        }
    }

    pub fn check_collection_key_types(&mut self, value: &Type, span: Span) {
        let resolved = self.inference.resolve(value);
        self.walk_collection_key_types(&resolved, span);
    }

    fn walk_collection_key_types(&mut self, value: &Type, span: Span) {
        match value {
            Type::Map(key, value) => {
                self.report_type_key(key, span);
                self.walk_collection_key_types(key, span);
                self.walk_collection_key_types(value, span);
            }
            Type::Set(inner) => {
                self.report_type_key(inner, span);
                self.walk_collection_key_types(inner, span);
            }
            Type::NonZero(inner) | Type::Array(inner) => {
                self.walk_collection_key_types(inner, span)
            }
            Type::Named { arguments, .. } => {
                for argument in arguments {
                    match argument {
                        TypeArgument::Type(value) => self.walk_collection_key_types(value, span),
                        TypeArgument::Effects(set) => {
                            for instance in &set.instances {
                                for argument in &instance.arguments {
                                    if let TypeArgument::Type(value) = argument {
                                        self.walk_collection_key_types(value, span);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Type::AnonymousRecord(fields) => {
                for (_, field) in fields {
                    self.walk_collection_key_types(field, span);
                }
            }
            Type::Function(function) => {
                for parameter in &function.parameters {
                    self.walk_collection_key_types(parameter, span);
                }
                self.walk_collection_key_types(&function.result, span);
            }
            _ => {}
        }
    }

    fn report_type_key(&mut self, value: &Type, span: Span) {
        let resolved = self.inference.resolve(value);
        match resolved {
            Type::Variable(_) => {}
            Type::Parameter(parameter) => {
                if self.constraint_of(parameter) != Constraint::Key {
                    let name = self.parameter_name(parameter);
                    self.error(
                        format!("`{name}` is used as a `Key`; declare it as `{name}: Key`"),
                        span,
                    );
                }
            }
            other => {
                if !self.is_key(&other, &mut HashSet::new()) {
                    let display = self.names().display(&other);
                    self.error(format!("`{display}` is not a `Key`"), span);
                }
            }
        }
    }

    pub fn effect_value_message(&self, name: &str, definition: DefinitionId) -> String {
        let operation = self
            .environment
            .effects
            .get(&definition)
            .and_then(|info| info.operations.first())
            .map(|operation| operation.name.clone());
        match operation {
            Some(operation) => {
                format!("`{name}` is an effect; call its operations as `{name}.{operation}(...)`")
            }
            None => format!("`{name}` is an effect; call one of its operations"),
        }
    }

    pub fn is_library_named(&self, definition: DefinitionId, name: &str) -> bool {
        self.program.definition(definition).name == name && self.program.is_library(definition)
    }

    pub fn is_fail(&self, effect: DefinitionId) -> bool {
        self.is_library_named(effect, "Fail")
    }

    pub fn is_fail_never(&self, instance: &EffectInstance) -> bool {
        self.is_fail(instance.effect)
            && instance.arguments.len() == 1
            && matches!(instance.arguments[0], TypeArgument::Type(Type::Never))
    }

    pub fn instantiate(
        &mut self,
        parameters: &[TypeParameterId],
    ) -> crate::check::infer::Substitution {
        let effect_parameters: Vec<TypeParameterId> = parameters
            .iter()
            .filter(|parameter| {
                self.environment.type_parameters[parameter.0 as usize].constraint
                    == Constraint::Effects
            })
            .copied()
            .collect();
        self.inference.instantiate(parameters, &effect_parameters)
    }

    pub fn constraint_of(&self, parameter: TypeParameterId) -> Constraint {
        self.environment.type_parameters[parameter.0 as usize]
            .constraint
            .clone()
    }

    pub fn parameter_name(&self, parameter: TypeParameterId) -> String {
        self.environment.type_parameters[parameter.0 as usize]
            .name
            .clone()
    }

    pub fn check_constraints(
        &mut self,
        parameters: &[TypeParameterId],
        substitution: &crate::check::infer::Substitution,
        span: Span,
    ) {
        for parameter in parameters {
            let constraint = self.constraint_of(*parameter);
            if matches!(constraint, Constraint::None | Constraint::Effects) {
                continue;
            }
            let Some(argument) = substitution.type_for(*parameter).cloned() else {
                continue;
            };
            let resolved = self.inference.resolve(&argument);
            if !self.inference.free_variables(&resolved).is_empty() {
                continue;
            }
            self.check_constraint(&constraint, &resolved, *parameter, span);
        }
    }

    fn check_constraint(
        &mut self,
        constraint: &Constraint,
        value: &Type,
        parameter: TypeParameterId,
        span: Span,
    ) {
        match constraint {
            Constraint::None | Constraint::Effects => {}
            Constraint::Key => {
                if !self.is_key(value, &mut HashSet::new()) {
                    let display = self.display(value);
                    self.error(format!("`{display}` is not a `Key`"), span);
                }
            }
            Constraint::Ordered => {
                if !self.is_ordered(value) {
                    let display = self.display(value);
                    self.error(
                        format!(
                            "`{display}` is not `Ordered`; sort keys are numbers, String, Decimal, brands over them, Descending(...) or anonymous records of those"
                        ),
                        span,
                    );
                }
            }
            Constraint::Number => {
                if !self.is_number(value) {
                    let display = self.display(value);
                    self.error(format!("`{display}` is not a `Number`"), span);
                }
            }
            Constraint::Printable => {
                if !self.is_printable(value) {
                    let display = self.display(value);
                    self.error(format!("`{display}` is not `Printable`"), span);
                }
            }
            Constraint::Shape(fields) => {
                let Some(actual_fields) = self.shape_fields(value) else {
                    let display = self.display(value);
                    let name = self.parameter_name(parameter);
                    for (field, field_type) in fields {
                        let field_display = self.display(field_type);
                        self.error(
                            format!(
                                "`{display}` has no field `{field}: {field_display}` required by `{name}`"
                            ),
                            span,
                        );
                    }
                    return;
                };
                let name = self.parameter_name(parameter);
                for (field, field_type) in fields {
                    match actual_fields
                        .iter()
                        .find(|(candidate, _)| candidate == field)
                    {
                        Some((_, actual_type)) => {
                            self.unify_expected(field_type, actual_type, span);
                        }
                        None => {
                            let display = self.display(value);
                            let field_display = self.display(field_type);
                            self.error(
                                format!(
                                    "`{display}` has no field `{field}: {field_display}` required by `{name}`"
                                ),
                                span,
                            );
                        }
                    }
                }
            }
        }
    }

    fn shape_fields(&mut self, value: &Type) -> Option<Vec<(String, Type)>> {
        match self.inference.resolve(value) {
            Type::AnonymousRecord(fields) => Some(fields),
            Type::Named {
                definition,
                arguments,
            } => match self
                .environment
                .types
                .get(&definition)
                .map(|info| info.kind.clone())
            {
                Some(crate::check::program::TypeKind::Record(fields)) => {
                    let substitution = substitution_for_record(
                        &arguments,
                        &self.environment.type_parameters,
                        definition,
                    );
                    Some(
                        fields
                            .iter()
                            .map(|(name, field)| {
                                (
                                    name.clone(),
                                    match &substitution {
                                        Some(substitution) => substitution.apply(field),
                                        None => field.clone(),
                                    },
                                )
                            })
                            .collect(),
                    )
                }
                _ => None,
            },
            Type::Parameter(parameter) => match self.constraint_of(parameter) {
                Constraint::Shape(fields) => Some(fields),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn is_printable(&self, value: &Type) -> bool {
        match self.inference.resolve(value) {
            Type::Bool
            | Type::Int
            | Type::Float
            | Type::Decimal
            | Type::String
            | Type::Unit
            | Type::Never => true,
            Type::NonZero(inner) => self.is_printable(&inner),
            Type::Named {
                definition,
                arguments,
            } => {
                if self.environment.to_string.contains_key(&definition) {
                    return true;
                }
                match self
                    .environment
                    .types
                    .get(&definition)
                    .map(|info| info.kind.clone())
                {
                    Some(crate::check::program::TypeKind::Brand(underlying)) => {
                        let substitution = substitution_for_record(
                            &arguments,
                            &self.environment.type_parameters,
                            definition,
                        );
                        let underlying = match &substitution {
                            Some(substitution) => substitution.apply(&underlying),
                            None => underlying,
                        };
                        self.is_printable(&underlying)
                    }
                    _ => false,
                }
            }
            Type::Parameter(parameter) => self.constraint_of(parameter) == Constraint::Printable,
            _ => false,
        }
    }

    pub fn is_number(&self, value: &Type) -> bool {
        match self.inference.resolve(value) {
            Type::Int | Type::Float | Type::Decimal => true,
            Type::Parameter(parameter) => self.constraint_of(parameter) == Constraint::Number,
            _ => false,
        }
    }

    pub fn is_ordered(&self, value: &Type) -> bool {
        match self.inference.resolve(value) {
            Type::Int | Type::Float | Type::Decimal | Type::String | Type::Never => true,
            Type::NonZero(inner) => self.is_ordered(&inner),
            Type::Named {
                definition,
                arguments,
            } => {
                if self.is_library_named(definition, "Descending") {
                    return arguments.first().is_some_and(|argument| match argument {
                        TypeArgument::Type(inner) => self.is_ordered(inner),
                        TypeArgument::Effects(_) => false,
                    });
                }
                match self
                    .environment
                    .types
                    .get(&definition)
                    .map(|info| info.kind.clone())
                {
                    Some(crate::check::program::TypeKind::Brand(underlying)) => {
                        let substitution = substitution_for_record(
                            &arguments,
                            &self.environment.type_parameters,
                            definition,
                        );
                        let underlying = match &substitution {
                            Some(substitution) => substitution.apply(&underlying),
                            None => underlying,
                        };
                        self.is_ordered(&underlying)
                    }
                    _ => false,
                }
            }
            Type::AnonymousRecord(fields) => fields.iter().all(|(_, field)| self.is_ordered(field)),
            Type::Parameter(parameter) => self.constraint_of(parameter) == Constraint::Ordered,
            _ => false,
        }
    }

    pub fn is_key(&self, value: &Type, visiting: &mut HashSet<DefinitionId>) -> bool {
        match self.inference.resolve(value) {
            Type::Bool | Type::Int | Type::Decimal | Type::String | Type::Unit | Type::Never => {
                true
            }
            Type::Float | Type::Function(_) | Type::Variable(_) => false,
            Type::NonZero(inner) => self.is_key(&inner, visiting),
            Type::Array(inner) | Type::Set(inner) => self.is_key(&inner, visiting),
            Type::Map(key, value) => self.is_key(&key, visiting) && self.is_key(&value, visiting),
            Type::AnonymousRecord(fields) => {
                fields.iter().all(|(_, field)| self.is_key(field, visiting))
            }
            Type::Named {
                definition,
                arguments,
            } => {
                if !visiting.insert(definition) {
                    return true;
                }
                let substitution = substitution_for_record(
                    &arguments,
                    &self.environment.type_parameters,
                    definition,
                );
                let apply = |value: &Type| match &substitution {
                    Some(substitution) => substitution.apply(value),
                    None => value.clone(),
                };
                let result = match self
                    .environment
                    .types
                    .get(&definition)
                    .map(|info| info.kind.clone())
                {
                    Some(crate::check::program::TypeKind::Brand(underlying)) => {
                        self.is_key(&apply(&underlying), visiting)
                    }
                    Some(crate::check::program::TypeKind::Record(fields)) => fields
                        .iter()
                        .all(|(_, field)| self.is_key(&apply(field), visiting)),
                    Some(crate::check::program::TypeKind::Sum(variants)) => {
                        variants.iter().all(|variant| {
                            match self
                                .environment
                                .variants
                                .get(variant)
                                .map(|info| info.payload.clone())
                            {
                                Some(crate::check::program::VariantPayloadType::None) => true,
                                Some(crate::check::program::VariantPayloadType::Positional(
                                    value,
                                )) => self.is_key(&apply(&value), visiting),
                                Some(crate::check::program::VariantPayloadType::Fields(fields)) => {
                                    fields
                                        .iter()
                                        .all(|(_, field)| self.is_key(&apply(field), visiting))
                                }
                                None => true,
                            }
                        })
                    }
                    _ => false,
                };
                visiting.remove(&definition);
                result
            }
            Type::Parameter(parameter) => self.constraint_of(parameter) == Constraint::Key,
        }
    }

    pub fn contains_function(&self, value: &Type) -> bool {
        self.type_contains_function(value, &mut HashSet::new())
    }

    fn type_contains_function(&self, value: &Type, visiting: &mut HashSet<DefinitionId>) -> bool {
        match self.inference.resolve(value) {
            Type::Function(_) => true,
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.type_contains_function(&inner, visiting)
            }
            Type::Map(key, value) => {
                self.type_contains_function(&key, visiting)
                    || self.type_contains_function(&value, visiting)
            }
            Type::Named {
                definition,
                arguments,
            } => {
                if !visiting.insert(definition) {
                    return false;
                }
                let arguments_contain = arguments.iter().any(|argument| match argument {
                    TypeArgument::Type(value) => self.type_contains_function(value, visiting),
                    TypeArgument::Effects(set) => set.instances.iter().any(|instance| {
                        instance.arguments.iter().any(|argument| match argument {
                            TypeArgument::Type(value) => {
                                self.type_contains_function(value, visiting)
                            }
                            TypeArgument::Effects(_) => false,
                        })
                    }),
                });
                if arguments_contain {
                    visiting.remove(&definition);
                    return true;
                }
                let substitution = substitution_for_record(
                    &arguments,
                    &self.environment.type_parameters,
                    definition,
                );
                let apply = |value: &Type| match &substitution {
                    Some(substitution) => substitution.apply(value),
                    None => value.clone(),
                };
                let result = match self
                    .environment
                    .types
                    .get(&definition)
                    .map(|info| info.kind.clone())
                {
                    Some(crate::check::program::TypeKind::Brand(underlying)) => {
                        self.type_contains_function(&apply(&underlying), visiting)
                    }
                    Some(crate::check::program::TypeKind::Record(fields)) => fields
                        .iter()
                        .any(|(_, field)| self.type_contains_function(&apply(field), visiting)),
                    Some(crate::check::program::TypeKind::Sum(variants)) => {
                        variants.iter().any(|variant| {
                            match self
                                .environment
                                .variants
                                .get(variant)
                                .map(|info| info.payload.clone())
                            {
                                Some(crate::check::program::VariantPayloadType::None) => false,
                                Some(crate::check::program::VariantPayloadType::Positional(
                                    value,
                                )) => self.type_contains_function(&apply(&value), visiting),
                                Some(crate::check::program::VariantPayloadType::Fields(fields)) => {
                                    fields.iter().any(|(_, field)| {
                                        self.type_contains_function(&apply(field), visiting)
                                    })
                                }
                                None => false,
                            }
                        })
                    }
                    _ => false,
                };
                visiting.remove(&definition);
                result
            }
            Type::AnonymousRecord(fields) => fields
                .iter()
                .any(|(_, field)| self.type_contains_function(field, visiting)),
            _ => false,
        }
    }

    pub fn instantiate_abort(
        &mut self,
        abort: &AbortType,
        substitution: &crate::check::infer::Substitution,
    ) -> Type {
        let free = abort.free.clone();
        let inner = substitution.apply(&abort.value);
        let free_substitution = self.inference.instantiate(&free, &[]);
        free_substitution.apply(&inner)
    }

    pub fn finish(
        mut self,
        results: &mut BodyResults,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> KeyFacts {
        self.report_missing_type_arguments();
        self.default_fail_never();
        let effects = std::mem::take(&mut self.effects);
        let finished = effects.finish(self.program, self.environment, &self.inference);
        self.diagnostics.extend(finished.diagnostics);
        for (application, spans) in finished.provider_uses {
            results
                .provider_uses
                .entry(application)
                .or_default()
                .extend(spans);
        }
        for (lambda, inferred) in finished.lambda_effects {
            let cleaned = self.clean_effects(&self.inference.resolve_effects(&inferred));
            results.lambda_effects.insert(lambda, cleaned);
        }
        let types = std::mem::take(&mut self.results.types);
        let mut ordered: Vec<(NodeId, Type)> = types.into_iter().collect();
        ordered.sort_by_key(|(node, _)| *node);
        let mut reported: HashSet<InferenceVariable> = HashSet::new();
        self.check_deferred_keys();
        self.check_deferred_interpolations();
        for prefer_let in [true, false] {
            for (node, value) in &ordered {
                let is_let = self.let_names.contains_key(node);
                if is_let != prefer_let {
                    continue;
                }
                let resolved = self.inference.resolve(value);
                let free = self.inference.free_variables(&resolved);
                if !free.iter().any(|variable| !reported.contains(variable)) {
                    continue;
                }
                for variable in &free {
                    reported.insert(*variable);
                }
                let message = match self.let_names.get(node) {
                    Some(name) => {
                        format!("can't infer the type of `{name}`; add a type to its `let`")
                    }
                    None => "can't infer the type of this expression".to_string(),
                };
                if let Some(span) = self.spans.get(node).copied() {
                    self.diagnostics.push(Diagnostic::new(message, span));
                }
            }
        }
        for (node, value) in ordered {
            let resolved = self.inference.resolve(&value);
            let cleaned = self.clean_type(&resolved);
            results.types.insert(node, cleaned);
        }
        for (node, arguments) in std::mem::take(&mut self.results.instantiations) {
            let resolved = self.inference.resolve_arguments(&arguments);
            let cleaned = resolved
                .iter()
                .map(|argument| self.clean_argument(argument))
                .collect();
            results.instantiations.insert(node, cleaned);
        }
        for (node, usage) in std::mem::take(&mut self.results.operations) {
            let instance = self.inference.resolve_instance(&usage.instance);
            results.operations.insert(
                node,
                crate::check::program::OperationUse {
                    instance: self.clean_instance(&instance),
                    operation: usage.operation,
                },
            );
        }
        for (node, provide) in std::mem::take(&mut self.results.provides) {
            let instance = provide
                .instance
                .as_ref()
                .map(|instance| self.clean_instance(&self.inference.resolve_instance(instance)));
            let available = provide.available.as_ref().map(|instances| {
                instances
                    .iter()
                    .map(|instance| self.clean_instance(&self.inference.resolve_instance(instance)))
                    .collect()
            });
            results.provides.insert(
                node,
                crate::check::program::Provide {
                    handler: provide.handler,
                    instance,
                    available,
                },
            );
        }
        for (node, reference) in std::mem::take(&mut self.results.references) {
            results.references.insert(node, reference);
        }
        diagnostics.extend(self.diagnostics);
        self.key_facts
    }

    fn check_deferred_keys(&mut self) {
        for (value, span) in std::mem::take(&mut self.deferred_keys) {
            let resolved = self.inference.resolve(&value);
            if matches!(resolved, Type::Variable(_)) {
                continue;
            }
            if !self.is_key(&resolved, &mut HashSet::new()) {
                let display = self.names().display(&resolved);
                self.error(format!("`{display}` is not a `Key`"), span);
            }
        }
    }

    fn check_deferred_interpolations(&mut self) {
        for (value, span) in std::mem::take(&mut self.deferred_interpolations) {
            let resolved = self.inference.resolve(&value);
            if !matches!(resolved, Type::Variable(_)) {
                self.check_interpolatable(&resolved, span);
            }
        }
    }

    fn report_missing_type_arguments(&mut self) {
        for missing in std::mem::take(&mut self.missing_type_arguments) {
            let names: Vec<String> = missing
                .parameters
                .iter()
                .map(|(parameter, value)| {
                    let resolved = value.as_ref().map(|value| self.inference.resolve(value));
                    match resolved {
                        Some(value) if self.inference.free_variables(&value).is_empty() => {
                            self.names().display(&value)
                        }
                        _ => self.parameter_name(*parameter),
                    }
                })
                .collect();
            let arguments = if missing.has_arguments { "..." } else { "" };
            self.error(
                format!(
                    "write the type: `with {}<{}>({arguments})`",
                    missing.handler_name,
                    names.join(", ")
                ),
                missing.span,
            );
        }
    }

    fn default_fail_never(&mut self) {
        let mut inside: HashSet<InferenceVariable> = HashSet::new();
        let mut outside: HashSet<InferenceVariable> = HashSet::new();
        let types: Vec<Type> = self
            .results
            .types
            .values()
            .map(|value| self.inference.resolve(value))
            .collect();
        for value in &types {
            self.scan_type(value, false, &mut inside, &mut outside);
        }
        for needs in &self.effects.required {
            let needs = self.inference.resolve_effects(needs);
            self.scan_effects(&needs, false, &mut inside, &mut outside);
        }
        for usage in self.results.operations.values() {
            let instance = self.inference.resolve_instance(&usage.instance);
            self.scan_instance(&instance, false, &mut inside, &mut outside);
        }
        for provide in self.results.provides.values() {
            if let Some(instance) = &provide.instance {
                let instance = self.inference.resolve_instance(instance);
                self.scan_instance(&instance, false, &mut inside, &mut outside);
            }
        }
        for variable in inside.difference(&outside) {
            if self
                .inference
                .free_variables(&Type::Variable(*variable))
                .is_empty()
            {
                continue;
            }
            let _ = self
                .inference
                .unify(&Type::Variable(*variable), &Type::Never);
        }
    }

    fn scan_type(
        &self,
        value: &Type,
        inside_fail: bool,
        inside: &mut HashSet<InferenceVariable>,
        outside: &mut HashSet<InferenceVariable>,
    ) {
        match value {
            Type::Variable(variable) => {
                if inside_fail {
                    inside.insert(*variable);
                } else {
                    outside.insert(*variable);
                }
            }
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.scan_type(inner, inside_fail, inside, outside)
            }
            Type::Map(key, value) => {
                self.scan_type(key, inside_fail, inside, outside);
                self.scan_type(value, inside_fail, inside, outside);
            }
            Type::Named { arguments, .. } => {
                for argument in arguments {
                    self.scan_argument(argument, inside_fail, inside, outside);
                }
            }
            Type::AnonymousRecord(fields) => {
                for (_, field) in fields {
                    self.scan_type(field, inside_fail, inside, outside);
                }
            }
            Type::Function(function) => {
                for parameter in &function.parameters {
                    self.scan_type(parameter, inside_fail, inside, outside);
                }
                self.scan_type(&function.result, inside_fail, inside, outside);
                self.scan_effects(&function.effects, inside_fail, inside, outside);
            }
            _ => {}
        }
    }

    fn scan_argument(
        &self,
        argument: &TypeArgument,
        inside_fail: bool,
        inside: &mut HashSet<InferenceVariable>,
        outside: &mut HashSet<InferenceVariable>,
    ) {
        match argument {
            TypeArgument::Type(value) => self.scan_type(value, inside_fail, inside, outside),
            TypeArgument::Effects(set) => self.scan_effects(set, inside_fail, inside, outside),
        }
    }

    fn scan_effects(
        &self,
        set: &EffectSet,
        inside_fail: bool,
        inside: &mut HashSet<InferenceVariable>,
        outside: &mut HashSet<InferenceVariable>,
    ) {
        for instance in &set.instances {
            for (index, argument) in instance.arguments.iter().enumerate() {
                let is_fail_argument =
                    self.is_fail(instance.effect) && index == 0 && instance.arguments.len() == 1;
                self.scan_argument(argument, inside_fail || is_fail_argument, inside, outside);
            }
        }
        for variable in &set.variables {
            if let EffectVariable::Inference(variable) = variable {
                match self.inference.effects_binding(*variable) {
                    Some(bound) => self.scan_effects(&bound, inside_fail, inside, outside),
                    None => {
                        outside.insert(*variable);
                    }
                }
            }
        }
    }

    fn scan_instance(
        &self,
        instance: &EffectInstance,
        inside_fail: bool,
        inside: &mut HashSet<InferenceVariable>,
        outside: &mut HashSet<InferenceVariable>,
    ) {
        let set = EffectSet {
            instances: vec![instance.clone()],
            variables: Vec::new(),
        };
        self.scan_effects(&set, inside_fail, inside, outside);
    }

    fn clean_type(&self, value: &Type) -> Type {
        match value {
            Type::NonZero(inner) => Type::NonZero(Box::new(self.clean_type(inner))),
            Type::Array(inner) => Type::Array(Box::new(self.clean_type(inner))),
            Type::Map(key, value) => Type::Map(
                Box::new(self.clean_type(key)),
                Box::new(self.clean_type(value)),
            ),
            Type::Set(inner) => Type::Set(Box::new(self.clean_type(inner))),
            Type::Named {
                definition,
                arguments,
            } => Type::Named {
                definition: *definition,
                arguments: arguments
                    .iter()
                    .map(|argument| self.clean_argument(argument))
                    .collect(),
            },
            Type::AnonymousRecord(fields) => Type::AnonymousRecord(
                fields
                    .iter()
                    .map(|(name, field)| (name.clone(), self.clean_type(field)))
                    .collect(),
            ),
            Type::Function(function) => Type::Function(Box::new(FunctionType {
                parameters: function
                    .parameters
                    .iter()
                    .map(|parameter| self.clean_type(parameter))
                    .collect(),
                effects: self.clean_effects(&function.effects),
                result: self.clean_type(&function.result),
            })),
            other => other.clone(),
        }
    }

    pub fn clean_argument(&self, argument: &TypeArgument) -> TypeArgument {
        match argument {
            TypeArgument::Type(value) => TypeArgument::Type(self.clean_type(value)),
            TypeArgument::Effects(set) => TypeArgument::Effects(self.clean_effects(set)),
        }
    }

    pub fn clean_effects(&self, set: &EffectSet) -> EffectSet {
        EffectSet {
            instances: set
                .instances
                .iter()
                .filter(|instance| !self.is_fail_never(instance))
                .map(|instance| self.clean_instance(instance))
                .collect(),
            variables: set
                .variables
                .iter()
                .filter(|variable| matches!(variable, EffectVariable::Parameter(_)))
                .copied()
                .collect(),
        }
    }

    pub fn clean_instance(&self, instance: &EffectInstance) -> EffectInstance {
        EffectInstance {
            effect: instance.effect,
            arguments: instance
                .arguments
                .iter()
                .map(|argument| self.clean_argument(argument))
                .collect(),
        }
    }
}

fn argument_span(argument: &crate::syntax::ast::TypeArgumentExpression) -> Span {
    match argument {
        crate::syntax::ast::TypeArgumentExpression::Type(expression) => expression.span,
        crate::syntax::ast::TypeArgumentExpression::Effects(_, span) => *span,
    }
}

fn substitution_for_record(
    arguments: &[TypeArgument],
    type_parameters: &[crate::check::types::TypeParameterInfo],
    definition: DefinitionId,
) -> Option<crate::check::infer::Substitution> {
    let parameters: Vec<TypeParameterId> = type_parameters
        .iter()
        .filter(|parameter| parameter.owner == definition)
        .map(|parameter| parameter.id)
        .collect();
    if parameters.len() != arguments.len() {
        return None;
    }
    Some(crate::check::infer::Substitution::from_pairs(
        parameters
            .into_iter()
            .zip(arguments.iter().cloned())
            .collect(),
    ))
}
