use std::collections::HashMap;

use crate::check::program::{
    AliasInfo, EffectInfo, Environment, FunctionSignature, HandlerGroupSignature, HandlerSignature,
    MachineSignature, OperationSignature, TypeInfo, TypeKind, VariantInfo, VariantPayloadType,
};
use crate::check::types::{
    Constraint, EffectInstance, EffectSet, EffectVariable, FunctionType, Type, TypeArgument,
    TypeNames, TypeParameterId, TypeParameterInfo,
};
use crate::diagnostic::Diagnostic;
use crate::resolve::{
    BuiltinConstraint, BuiltinType, Definition, DefinitionId, DefinitionKind, ResolvedProgram,
};
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::{
    AliasTarget, Block, Body, ConstraintExpression, EffectReference, Expression, ExpressionKind,
    FieldDeclaration, FunctionTypeExpression, HandlerBody, Item, Needs, NodeId, Statement,
    TypeArgumentExpression, TypeDefinition, TypeExpression, TypeExpressionKind, TypeParameter,
};

pub fn collect(program: &ResolvedProgram) -> Result<Environment, Vec<Diagnostic>> {
    let mut environment = Environment::default();
    let mut diagnostics = Vec::new();
    let declared = declare_type_parameters(program, &mut environment);
    let aliases = collect_aliases(program, &environment.type_parameters, &mut diagnostics);
    environment.aliases = aliases;
    let constraints = collect_constraints(
        program,
        &environment.type_parameters,
        &environment.aliases,
        &declared,
        &mut diagnostics,
    );
    for (index, constraint) in constraints {
        environment.type_parameters[index].constraint = constraint;
    }
    let collected = {
        let mut signatures = Signatures {
            program,
            type_parameters: &environment.type_parameters,
            aliases: environment.aliases.clone(),
            diagnostics: &mut diagnostics,
        };
        collect_signatures(program, &mut signatures, &declared)
    };
    environment.types = collected.types;
    environment.variants = collected.variants;
    environment.effects = collected.effects;
    environment.functions = collected.functions;
    environment.handlers = collected.handlers;
    environment.handler_groups = collected.handler_groups;
    environment.machines = collected.machines;
    environment.to_string = collected.to_string;
    check_brand_cycles(program, &environment, &mut diagnostics);
    check_declared_collection_keys(program, &environment, &mut diagnostics);
    if diagnostics.is_empty() {
        Ok(environment)
    } else {
        Err(diagnostics)
    }
}

#[derive(Debug, Default)]
pub struct DeclaredParameters {
    pub by_node: HashMap<NodeId, TypeParameterId>,
    pub by_definition: HashMap<DefinitionId, Vec<TypeParameterId>>,
    pub by_operation: HashMap<NodeId, Vec<TypeParameterId>>,
}

fn declare_type_parameters(
    program: &ResolvedProgram,
    environment: &mut Environment,
) -> DeclaredParameters {
    let mut declared = DeclaredParameters::default();
    for definition in &program.definitions {
        let parameters = match definition.kind {
            DefinitionKind::Type(item) => match program.item(item) {
                Item::Type(declaration) => Some((declaration.type_parameters.as_slice(), None)),
                _ => None,
            },
            DefinitionKind::Effect(item) => match program.item(item) {
                Item::Effect(declaration) => {
                    Some((declaration.type_parameters.as_slice(), Some(declaration)))
                }
                _ => None,
            },
            DefinitionKind::Function { item, .. } => match program.item(item) {
                Item::Function(declaration) => Some((declaration.type_parameters.as_slice(), None)),
                _ => None,
            },
            DefinitionKind::Handler(item) => match program.item(item) {
                Item::Handler(declaration) => Some((declaration.type_parameters.as_slice(), None)),
                _ => None,
            },
            DefinitionKind::Machine(item) => match program.item(item) {
                Item::Machine(declaration) => Some((declaration.type_parameters.as_slice(), None)),
                _ => None,
            },
            _ => None,
        };
        let Some((parameters, effect)) = parameters else {
            continue;
        };
        declare_parameters(environment, &mut declared, parameters, definition.id, None);
        if let Some(declaration) = effect {
            for operation in &declaration.operations {
                declare_parameters(
                    environment,
                    &mut declared,
                    &operation.type_parameters,
                    definition.id,
                    Some(operation.id),
                );
            }
        }
    }
    declared
}

fn declare_parameters(
    environment: &mut Environment,
    declared: &mut DeclaredParameters,
    parameters: &[TypeParameter],
    owner: DefinitionId,
    operation: Option<NodeId>,
) {
    let mut ids = Vec::new();
    for parameter in parameters {
        let id = TypeParameterId(environment.type_parameters.len() as u32);
        environment.type_parameters.push(TypeParameterInfo {
            id,
            name: parameter.name.name.clone(),
            constraint: Constraint::None,
            owner,
        });
        declared.by_node.insert(parameter.id, id);
        ids.push(id);
    }
    match operation {
        Some(node) => {
            declared.by_operation.insert(node, ids);
        }
        None => {
            declared.by_definition.insert(owner, ids);
        }
    }
}

pub(crate) fn parameters_of(
    program: &ResolvedProgram,
    type_parameters: &[TypeParameterInfo],
    definition: DefinitionId,
) -> Vec<(String, TypeParameterId)> {
    let own_count = match program.definition(definition).kind {
        DefinitionKind::Effect(item) => match program.item(item) {
            Item::Effect(declaration) => declaration.type_parameters.len(),
            _ => 0,
        },
        _ => usize::MAX,
    };
    type_parameters
        .iter()
        .filter(|parameter| parameter.owner == definition)
        .take(own_count)
        .map(|parameter| (parameter.name.clone(), parameter.id))
        .collect()
}

#[derive(Debug, Clone)]
pub struct TypeContext {
    pub file: FileId,
    pub parameters: Vec<(String, TypeParameterId)>,
}

impl TypeContext {
    pub fn new(file: FileId, parameters: Vec<(String, TypeParameterId)>) -> Self {
        Self { file, parameters }
    }
}

pub struct Signatures<'a> {
    program: &'a ResolvedProgram,
    type_parameters: &'a [TypeParameterInfo],
    aliases: HashMap<DefinitionId, AliasInfo>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> Signatures<'a> {
    pub fn new(
        program: &'a ResolvedProgram,
        type_parameters: &'a [TypeParameterInfo],
        aliases: HashMap<DefinitionId, AliasInfo>,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            program,
            type_parameters,
            aliases,
            diagnostics,
        }
    }

    pub fn names(&self) -> TypeNames<'_> {
        TypeNames {
            program: self.program,
            type_parameters: self.type_parameters,
        }
    }

    pub fn push(&mut self, message: impl Into<String>, span: Span) {
        self.diagnostics.push(Diagnostic::new(message, span));
    }

    fn parameter(&self, context: &TypeContext, name: &str) -> Option<TypeParameterId> {
        context
            .parameters
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, id)| *id)
    }

    pub fn constraint(&self, parameter: TypeParameterId) -> Constraint {
        self.type_parameters[parameter.0 as usize]
            .constraint
            .clone()
    }

    pub fn parameter_name(&self, parameter: TypeParameterId) -> String {
        self.type_parameters[parameter.0 as usize].name.clone()
    }

    fn looks_up(&self, context: &TypeContext, name: &str) -> Option<DefinitionId> {
        self.program
            .file(context.file)
            .scope
            .types
            .get(name)
            .copied()
    }

    pub fn resolve_type(&mut self, context: &TypeContext, expression: &TypeExpression) -> Type {
        match &expression.kind {
            TypeExpressionKind::Named { name, arguments } => {
                self.resolve_named_type(context, name.name.as_str(), name.span, arguments)
            }
            TypeExpressionKind::Function(function) => {
                Type::Function(Box::new(self.resolve_function_type(context, function)))
            }
        }
    }

    pub fn resolve_function_type(
        &mut self,
        context: &TypeContext,
        function: &FunctionTypeExpression,
    ) -> FunctionType {
        FunctionType {
            parameters: function
                .parameters
                .iter()
                .map(|parameter| self.resolve_type(context, parameter))
                .collect(),
            effects: self.resolve_needs(context, function.needs.as_ref()),
            result: self.resolve_type(context, &function.result),
        }
    }

    fn resolve_named_type(
        &mut self,
        context: &TypeContext,
        name: &str,
        span: Span,
        arguments: &[TypeArgumentExpression],
    ) -> Type {
        if let Some(parameter) = self.parameter(context, name) {
            if !arguments.is_empty() {
                self.push(format!("`{name}` takes no type arguments"), span);
            }
            if self.constraint(parameter) == Constraint::Effects {
                self.push(
                    format!("`{name}` is an effect variable; use it inside `needs [...]`"),
                    span,
                );
                return Type::Never;
            }
            return Type::Parameter(parameter);
        }
        let Some(definition) = self.looks_up(context, name) else {
            self.push(format!("unknown type `{name}`"), span);
            return Type::Never;
        };
        match self.program.definition(definition).kind {
            DefinitionKind::BuiltinType(builtin) => {
                self.resolve_builtin(builtin, name, span, context, arguments)
            }
            DefinitionKind::Type(_) => {
                let parameters = parameters_of(self.program, self.type_parameters, definition);
                let arguments =
                    self.resolve_type_arguments(context, arguments, &parameters, name, span);
                Type::Named {
                    definition,
                    arguments,
                }
            }
            DefinitionKind::TypeAlias(_) => match self.alias(definition) {
                Some(AliasInfo::Function(function)) => {
                    if !arguments.is_empty() {
                        self.push(format!("`{name}` takes no type arguments"), span);
                    }
                    Type::Function(Box::new(function))
                }
                Some(AliasInfo::Effects(_)) => {
                    self.push(
                        format!("`{name}` is a list of effects; use it inside `needs [...]`"),
                        span,
                    );
                    Type::Never
                }
                None => Type::Never,
            },
            DefinitionKind::Effect(_) => {
                self.push(format!("`{name}` is an effect, not a type"), span);
                Type::Never
            }
            DefinitionKind::Constraint(_) => {
                self.push(format!("`{name}` is a constraint, not a type"), span);
                Type::Never
            }
            _ => {
                self.push(format!("unknown type `{name}`"), span);
                Type::Never
            }
        }
    }

    fn resolve_builtin(
        &mut self,
        builtin: BuiltinType,
        name: &str,
        span: Span,
        context: &TypeContext,
        arguments: &[TypeArgumentExpression],
    ) -> Type {
        let expected = match builtin {
            BuiltinType::NonZero | BuiltinType::Array | BuiltinType::Set => 1,
            BuiltinType::Map => 2,
            _ => 0,
        };
        if arguments.len() != expected {
            self.push(
                format!(
                    "`{name}` takes {} type argument{}, found {}",
                    expected,
                    plural(expected),
                    arguments.len()
                ),
                span,
            );
        }
        let mut values = Vec::new();
        for argument in arguments.iter().take(expected) {
            match argument {
                TypeArgumentExpression::Type(expression) => {
                    values.push(self.resolve_type(context, expression));
                }
                TypeArgumentExpression::Effects(_, effects_span) => {
                    self.push(
                        format!("`{name}` takes a type, not an effect list"),
                        *effects_span,
                    );
                    values.push(Type::Never);
                }
            }
        }
        while values.len() < expected {
            values.push(Type::Never);
        }
        match builtin {
            BuiltinType::Bool => Type::Bool,
            BuiltinType::Int => Type::Int,
            BuiltinType::Float => Type::Float,
            BuiltinType::Decimal => Type::Decimal,
            BuiltinType::String => Type::String,
            BuiltinType::Unit => Type::Unit,
            BuiltinType::Never => Type::Never,
            BuiltinType::NonZero => Type::NonZero(Box::new(values.remove(0))),
            BuiltinType::Array => Type::Array(Box::new(values.remove(0))),
            BuiltinType::Set => Type::Set(Box::new(values.remove(0))),
            BuiltinType::Map => Type::Map(Box::new(values.remove(0)), Box::new(values.remove(0))),
        }
    }

    fn resolve_type_arguments(
        &mut self,
        context: &TypeContext,
        arguments: &[TypeArgumentExpression],
        parameters: &[(String, TypeParameterId)],
        owner: &str,
        span: Span,
    ) -> Vec<TypeArgument> {
        if arguments.len() != parameters.len() {
            self.push(
                format!(
                    "`{owner}` takes {} type argument{}, found {}",
                    parameters.len(),
                    plural(parameters.len()),
                    arguments.len()
                ),
                span,
            );
        }
        let mut resolved = Vec::new();
        for (index, argument) in arguments.iter().take(parameters.len()).enumerate() {
            let expects_effects = parameters
                .get(index)
                .map(|(_, id)| self.constraint(*id) == Constraint::Effects)
                .unwrap_or(false);
            resolved.push(self.resolve_type_argument(context, argument, expects_effects));
        }
        resolved
    }

    pub fn resolve_type_argument(
        &mut self,
        context: &TypeContext,
        argument: &TypeArgumentExpression,
        expects_effects: bool,
    ) -> TypeArgument {
        match argument {
            TypeArgumentExpression::Type(expression) => {
                if let Some(variable) = self.effect_variable_argument(context, expression)
                    && expects_effects
                {
                    TypeArgument::Effects(EffectSet {
                        instances: Vec::new(),
                        variables: vec![EffectVariable::Parameter(variable)],
                    })
                } else if expects_effects {
                    self.push(
                        "this type parameter takes an effect list, found a type",
                        expression.span,
                    );
                    TypeArgument::Type(Type::Never)
                } else {
                    TypeArgument::Type(self.resolve_type(context, expression))
                }
            }
            TypeArgumentExpression::Effects(references, span) => {
                let set = self.resolve_effect_list(context, references, *span);
                if expects_effects {
                    TypeArgument::Effects(set)
                } else {
                    self.push(
                        "this type parameter takes a type, found an effect list",
                        *span,
                    );
                    TypeArgument::Type(Type::Never)
                }
            }
        }
    }

    fn effect_variable_argument(
        &self,
        context: &TypeContext,
        expression: &TypeExpression,
    ) -> Option<TypeParameterId> {
        let TypeExpressionKind::Named { name, arguments } = &expression.kind else {
            return None;
        };
        let parameter = self.parameter(context, &name.name)?;
        (arguments.is_empty() && self.constraint(parameter) == Constraint::Effects)
            .then_some(parameter)
    }

    fn resolve_effect_list(
        &mut self,
        context: &TypeContext,
        references: &[EffectReference],
        span: Span,
    ) -> EffectSet {
        let mut set = EffectSet::default();
        for reference in references {
            let expanded = self.effect_set(context, reference);
            for instance in expanded.instances {
                if !set.instances.contains(&instance) {
                    set.instances.push(instance);
                }
            }
            for variable in expanded.variables {
                if !set.variables.contains(&variable) {
                    set.variables.push(variable);
                }
            }
        }
        if !set.variables.is_empty() && !set.instances.is_empty() {
            self.push(
                "an effect list argument is either a list of effects or a single effect variable",
                span,
            );
        }
        set
    }

    pub fn resolve_needs(&mut self, context: &TypeContext, needs: Option<&Needs>) -> EffectSet {
        let Some(needs) = needs else {
            return EffectSet::default();
        };
        let mut set = EffectSet::default();
        for reference in &needs.effects {
            let expanded = self.effect_set(context, reference);
            for instance in expanded.instances {
                if set.instances.contains(&instance) {
                    let text = self.names().display_instance(&instance);
                    self.push(
                        format!("`{text}` is listed twice in `needs`"),
                        reference.span,
                    );
                } else {
                    set.instances.push(instance);
                }
            }
            for variable in expanded.variables {
                if !set.variables.is_empty() {
                    self.push(
                        "a `needs` list holds at most one effect variable",
                        reference.span,
                    );
                } else {
                    set.variables.push(variable);
                }
            }
        }
        set
    }

    fn effect_set(&mut self, context: &TypeContext, reference: &EffectReference) -> EffectSet {
        let name = reference.name.name.as_str();
        if let Some(parameter) = self.parameter(context, name) {
            if self.constraint(parameter) == Constraint::Effects {
                if !reference.arguments.is_empty() {
                    self.push(format!("`{name}` takes no type arguments"), reference.span);
                }
                return EffectSet {
                    instances: Vec::new(),
                    variables: vec![EffectVariable::Parameter(parameter)],
                };
            }
            self.push(format!("`{name}` is not an effect"), reference.span);
            return EffectSet::default();
        }
        let Some(definition) = self.looks_up(context, name) else {
            self.push(format!("unknown effect `{name}`"), reference.span);
            return EffectSet::default();
        };
        let definition_name = self.program.definition(definition).name.clone();
        match self.program.definition(definition).kind {
            DefinitionKind::Effect(_) => {
                match self.effect_instance(
                    context,
                    definition,
                    &definition_name,
                    &reference.arguments,
                    reference.span,
                ) {
                    Some(instance) => EffectSet {
                        instances: vec![instance],
                        variables: Vec::new(),
                    },
                    None => EffectSet::default(),
                }
            }
            DefinitionKind::TypeAlias(_) => match self.alias(definition) {
                Some(AliasInfo::Effects(set)) => {
                    if !reference.arguments.is_empty() {
                        self.push(format!("`{name}` takes no type arguments"), reference.span);
                    }
                    set
                }
                Some(AliasInfo::Function(_)) => {
                    self.push(format!("`{name}` is a function type"), reference.span);
                    EffectSet::default()
                }
                None => EffectSet::default(),
            },
            _ => {
                self.push(format!("`{name}` is not an effect"), reference.span);
                EffectSet::default()
            }
        }
    }

    fn effect_instance(
        &mut self,
        context: &TypeContext,
        definition: DefinitionId,
        name: &str,
        arguments: &[TypeArgumentExpression],
        span: Span,
    ) -> Option<EffectInstance> {
        let parameters = parameters_of(self.program, self.type_parameters, definition);
        let arguments = self.resolve_type_arguments(context, arguments, &parameters, name, span);
        Some(EffectInstance {
            effect: definition,
            arguments,
        })
    }

    pub fn declared_effect(
        &mut self,
        context: &TypeContext,
        reference: &EffectReference,
        wrong_kind: impl FnOnce(&str) -> String,
    ) -> Option<EffectInstance> {
        let name = reference.name.name.as_str();
        if self.parameter(context, name).is_some() {
            self.push(wrong_kind(name), reference.span);
            return None;
        }
        let Some(definition) = self.looks_up(context, name) else {
            self.push(format!("unknown effect `{name}`"), reference.span);
            return None;
        };
        match self.program.definition(definition).kind {
            DefinitionKind::Effect(_) => {
                let definition_name = self.program.definition(definition).name.clone();
                self.effect_instance(
                    context,
                    definition,
                    &definition_name,
                    &reference.arguments,
                    reference.span,
                )
            }
            DefinitionKind::TypeAlias(_)
            | DefinitionKind::Type(_)
            | DefinitionKind::BuiltinType(_) => {
                self.push(wrong_kind(name), reference.span);
                None
            }
            _ => {
                self.push(format!("unknown effect `{name}`"), reference.span);
                None
            }
        }
    }

    pub fn alias(&mut self, definition: DefinitionId) -> Option<AliasInfo> {
        if let Some(found) = self.aliases.get(&definition) {
            return Some(found.clone());
        }
        match self.program.definition(definition).kind {
            DefinitionKind::TypeAlias(item) => {
                let Item::TypeAlias(declaration) = self.program.item(item) else {
                    return None;
                };
                self.aliases
                    .insert(definition, AliasInfo::Effects(EffectSet::default()));
                let context = TypeContext::new(item.file, Vec::new());
                let resolved = match &declaration.target {
                    AliasTarget::Effects(references) => {
                        AliasInfo::Effects(self.resolve_alias_effects(&context, references))
                    }
                    AliasTarget::Function(function) => {
                        AliasInfo::Function(self.resolve_function_type(&context, function))
                    }
                };
                self.aliases.insert(definition, resolved.clone());
                Some(resolved)
            }
            _ => None,
        }
    }

    fn resolve_alias_effects(
        &mut self,
        context: &TypeContext,
        references: &[EffectReference],
    ) -> EffectSet {
        let mut set = EffectSet::default();
        for reference in references {
            let expanded = self.effect_set(context, reference);
            for instance in expanded.instances {
                if set.instances.contains(&instance) {
                    let text = self.names().display_instance(&instance);
                    self.push(
                        format!("`{text}` is listed twice in `needs`"),
                        reference.span,
                    );
                } else {
                    set.instances.push(instance);
                }
            }
            for variable in expanded.variables {
                if !set.variables.is_empty() {
                    self.push(
                        "a `needs` list holds at most one effect variable",
                        reference.span,
                    );
                } else {
                    set.variables.push(variable);
                }
            }
        }
        set
    }

    pub fn into_aliases(self) -> HashMap<DefinitionId, AliasInfo> {
        self.aliases
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

fn collect_aliases(
    program: &ResolvedProgram,
    type_parameters: &[TypeParameterInfo],
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<DefinitionId, AliasInfo> {
    let mut signatures = Signatures::new(program, type_parameters, HashMap::new(), diagnostics);
    for definition in &program.definitions {
        if let DefinitionKind::TypeAlias(_) = definition.kind {
            signatures.alias(definition.id);
        }
    }
    signatures.into_aliases()
}

fn collect_constraints(
    program: &ResolvedProgram,
    type_parameters: &[TypeParameterInfo],
    aliases: &HashMap<DefinitionId, AliasInfo>,
    declared: &DeclaredParameters,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(usize, Constraint)> {
    let mut updates = Vec::new();
    let mut signatures = Signatures::new(program, type_parameters, aliases.clone(), diagnostics);
    for definition in &program.definitions {
        let Some((parameters, context, operations)) =
            constraint_scope(program, type_parameters, definition)
        else {
            continue;
        };
        signatures.resolve_constraint_list(&context, parameters, declared, &mut updates);
        for operation in operations {
            let mut operation_context = context.clone();
            if let Some(ids) = declared.by_operation.get(&operation.id) {
                for id in ids {
                    let name = signatures.parameter_name(*id);
                    operation_context.parameters.push((name, *id));
                }
            }
            signatures.resolve_constraint_list(
                &operation_context,
                &operation.type_parameters,
                declared,
                &mut updates,
            );
        }
    }
    updates
}

fn constraint_scope<'a>(
    program: &'a ResolvedProgram,
    type_parameters: &[TypeParameterInfo],
    definition: &'a Definition,
) -> Option<(
    &'a [TypeParameter],
    TypeContext,
    Vec<&'a crate::syntax::ast::OperationDeclaration>,
)> {
    let (parameters, file, operations) = match definition.kind {
        DefinitionKind::Type(item) => match program.item(item) {
            Item::Type(declaration) => (
                declaration.type_parameters.as_slice(),
                item.file,
                Vec::new(),
            ),
            _ => return None,
        },
        DefinitionKind::Effect(item) => match program.item(item) {
            Item::Effect(declaration) => (
                declaration.type_parameters.as_slice(),
                item.file,
                declaration.operations.iter().collect(),
            ),
            _ => return None,
        },
        DefinitionKind::Function { item, .. } => match program.item(item) {
            Item::Function(declaration) => (
                declaration.type_parameters.as_slice(),
                item.file,
                Vec::new(),
            ),
            _ => return None,
        },
        DefinitionKind::Handler(item) => match program.item(item) {
            Item::Handler(declaration) => (
                declaration.type_parameters.as_slice(),
                item.file,
                Vec::new(),
            ),
            _ => return None,
        },
        DefinitionKind::Machine(item) => match program.item(item) {
            Item::Machine(declaration) => (
                declaration.type_parameters.as_slice(),
                item.file,
                Vec::new(),
            ),
            _ => return None,
        },
        _ => return None,
    };
    Some((
        parameters,
        TypeContext::new(file, parameters_of(program, type_parameters, definition.id)),
        operations,
    ))
}

impl Signatures<'_> {
    fn resolve_constraint_list(
        &mut self,
        context: &TypeContext,
        parameters: &[TypeParameter],
        declared: &DeclaredParameters,
        updates: &mut Vec<(usize, Constraint)>,
    ) {
        for parameter in parameters {
            let Some(constraint) = &parameter.constraint else {
                continue;
            };
            let Some(id) = declared.by_node.get(&parameter.id) else {
                continue;
            };
            let resolved = match constraint {
                ConstraintExpression::Named(identifier) => {
                    match self.looks_up(context, identifier.name.as_str()) {
                        Some(definition) => match self.program.definition(definition).kind {
                            DefinitionKind::Constraint(constraint) => match constraint {
                                BuiltinConstraint::Effects => Constraint::Effects,
                                BuiltinConstraint::Key => Constraint::Key,
                                BuiltinConstraint::Ordered => Constraint::Ordered,
                                BuiltinConstraint::Printable => Constraint::Printable,
                                BuiltinConstraint::Number => Constraint::Number,
                            },
                            _ => {
                                self.unknown_constraint(&identifier.name, identifier.span);
                                Constraint::None
                            }
                        },
                        None => {
                            if self.is_known_constraint(&identifier.name) {
                                self.push(
                                    format!(
                                        "`{}` is not imported; add it to the `std/core` import",
                                        identifier.name
                                    ),
                                    identifier.span,
                                );
                            } else {
                                self.unknown_constraint(&identifier.name, identifier.span);
                            }
                            Constraint::None
                        }
                    }
                }
                ConstraintExpression::Shape(fields) => {
                    Constraint::Shape(self.resolve_fields(context, fields))
                }
            };
            updates.push((id.0 as usize, resolved));
        }
    }

    fn is_known_constraint(&self, name: &str) -> bool {
        self.program.definitions.iter().any(|definition| {
            definition.name == name && matches!(definition.kind, DefinitionKind::Constraint(_))
        })
    }

    fn unknown_constraint(&mut self, name: &str, span: Span) {
        self.push(
            format!(
                "unknown constraint `{name}`; the constraints are Effects, Key, Ordered, Printable and Number"
            ),
            span,
        );
    }

    pub fn resolve_fields(
        &mut self,
        context: &TypeContext,
        fields: &[FieldDeclaration],
    ) -> Vec<(String, Type)> {
        let mut resolved: Vec<(String, Type)> = Vec::new();
        for field in fields {
            if resolved.iter().any(|(name, _)| name == &field.name.name) {
                self.push(
                    format!("field `{}` is declared twice", field.name.name),
                    field.name.span,
                );
                continue;
            }
            resolved.push((
                field.name.name.clone(),
                self.resolve_type(context, &field.field_type),
            ));
        }
        resolved
    }
}

#[derive(Debug, Default)]
struct Collected {
    types: HashMap<DefinitionId, TypeInfo>,
    variants: HashMap<DefinitionId, VariantInfo>,
    effects: HashMap<DefinitionId, EffectInfo>,
    functions: HashMap<DefinitionId, FunctionSignature>,
    handlers: HashMap<DefinitionId, HandlerSignature>,
    handler_groups: HashMap<DefinitionId, HandlerGroupSignature>,
    machines: HashMap<DefinitionId, MachineSignature>,
    to_string: HashMap<DefinitionId, DefinitionId>,
}

fn collect_signatures(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    declared: &DeclaredParameters,
) -> Collected {
    let mut collected = Collected::default();
    let variant_definitions = variant_definitions(program);
    collect_types(program, signatures, &variant_definitions, &mut collected);
    collect_effects(program, signatures, declared, &mut collected);
    collect_functions(program, signatures, &mut collected);
    collect_handlers(program, signatures, &mut collected);
    collect_groups(program, signatures, &mut collected);
    collect_machines(program, signatures, &mut collected);
    collected
}

fn variant_definitions(program: &ResolvedProgram) -> HashMap<(DefinitionId, u32), DefinitionId> {
    let mut definitions = HashMap::new();
    for definition in &program.definitions {
        if let DefinitionKind::Variant { parent, index } = definition.kind {
            definitions.insert((parent, index), definition.id);
        }
    }
    definitions
}

fn collect_types(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    variant_definitions: &HashMap<(DefinitionId, u32), DefinitionId>,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::Type(item) = definition.kind else {
            continue;
        };
        let Item::Type(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let parameter_ids: Vec<TypeParameterId> = parameters.iter().map(|(_, id)| *id).collect();
        let context = TypeContext::new(item.file, parameters);
        let kind = match &declaration.definition {
            TypeDefinition::Record(fields) => {
                TypeKind::Record(signatures.resolve_fields(&context, fields))
            }
            TypeDefinition::Sum(variants) => {
                let mut ids = Vec::new();
                let mut names: Vec<String> = Vec::new();
                for (index, variant) in variants.iter().enumerate() {
                    if names.contains(&variant.name.name) {
                        signatures.push(
                            format!("variant `{}` is declared twice", variant.name.name),
                            variant.name.span,
                        );
                        continue;
                    }
                    names.push(variant.name.name.clone());
                    let payload = match &variant.payload {
                        crate::syntax::ast::VariantPayload::None => VariantPayloadType::None,
                        crate::syntax::ast::VariantPayload::Positional(expression) => {
                            VariantPayloadType::Positional(
                                signatures.resolve_type(&context, expression),
                            )
                        }
                        crate::syntax::ast::VariantPayload::Fields(fields) => {
                            VariantPayloadType::Fields(signatures.resolve_fields(&context, fields))
                        }
                    };
                    let Some(variant_id) = variant_definitions
                        .get(&(definition.id, index as u32))
                        .copied()
                    else {
                        continue;
                    };
                    ids.push(variant_id);
                    collected.variants.insert(
                        variant_id,
                        VariantInfo {
                            parent: definition.id,
                            index: index as u32,
                            payload,
                        },
                    );
                }
                TypeKind::Sum(ids)
            }
            TypeDefinition::Brand(underlying) => {
                TypeKind::Brand(signatures.resolve_type(&context, underlying))
            }
        };
        collected.types.insert(
            definition.id,
            TypeInfo {
                type_parameters: parameter_ids,
                kind,
            },
        );
    }
}

fn collect_effects(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    declared: &DeclaredParameters,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::Effect(item) = definition.kind else {
            continue;
        };
        let Item::Effect(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let parameter_ids: Vec<TypeParameterId> = parameters.iter().map(|(_, id)| *id).collect();
        let context = TypeContext::new(item.file, parameters);
        let mut operations = Vec::new();
        for operation in &declaration.operations {
            let mut operation_context = context.clone();
            let operation_ids = declared
                .by_operation
                .get(&operation.id)
                .cloned()
                .unwrap_or_default();
            for id in &operation_ids {
                let name = signatures.parameter_name(*id);
                operation_context.parameters.push((name, *id));
            }
            let needs = signatures.resolve_needs(&operation_context, operation.needs.as_ref());
            let resolved = OperationSignature {
                name: operation.name.name.clone(),
                type_parameters: operation_ids,
                parameters: operation
                    .parameters
                    .iter()
                    .map(|parameter| {
                        signatures.resolve_type(&operation_context, &parameter.parameter_type)
                    })
                    .collect(),
                effects: needs,
                result: signatures.resolve_type(&operation_context, &operation.result),
            };
            if !program.is_library(definition.id)
                && (!operation.type_parameters.is_empty() || operation.needs.is_some())
            {
                signatures.push(
                    "only std effects declare operations with type parameters or `needs`",
                    operation.span,
                );
            }
            operations.push(resolved);
        }
        collected.effects.insert(
            definition.id,
            EffectInfo {
                type_parameters: parameter_ids,
                operations,
            },
        );
    }
}

fn collect_functions(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::Function { item, namespace } = definition.kind else {
            continue;
        };
        let Item::Function(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let parameter_ids: Vec<TypeParameterId> = parameters.iter().map(|(_, id)| *id).collect();
        let context = TypeContext::new(item.file, parameters);
        let needs = signatures.resolve_needs(&context, declaration.needs.as_ref());
        let native = declaration.body.is_none();
        let signature = FunctionSignature {
            type_parameters: parameter_ids,
            parameters: declaration
                .parameters
                .iter()
                .map(|parameter| signatures.resolve_type(&context, &parameter.parameter_type))
                .collect(),
            effects: needs,
            result: signatures.resolve_type(&context, &declaration.result),
            native,
        };
        if native && !signature.effects.instances.is_empty() {
            signatures.push(
                "a native function's `needs` holds only effect variables",
                declaration
                    .needs
                    .as_ref()
                    .map_or(declaration.span, |needs| needs.span),
            );
        }
        if let Some(namespace) = namespace
            && declaration.name.name.name == "to_string"
        {
            check_to_string(
                program,
                signatures,
                definition.id,
                namespace,
                &signature,
                collected,
            );
        }
        collected.functions.insert(definition.id, signature);
    }
}

fn check_to_string(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    definition: DefinitionId,
    target: DefinitionId,
    signature: &FunctionSignature,
    collected: &mut Collected,
) {
    let name = &program.definition(definition).name;
    let type_name = &program.definition(target).name;
    let message = format!("`{name}` must be `fn {name}(value: {type_name}) -> String`");
    let span = program.definition(definition).span;
    let target_parameters = parameters_of(program, signatures.type_parameters, target);
    let expected_parameter = Type::Named {
        definition: target,
        arguments: Vec::new(),
    };
    let valid = target_parameters.is_empty()
        && signature.type_parameters.is_empty()
        && signature.effects.is_empty()
        && signature.parameters.len() == 1
        && signature.parameters[0] == expected_parameter
        && signature.result == Type::String;
    if !valid {
        if let Some(span) = span {
            signatures.push(message, span);
        }
        return;
    }
    collected.to_string.insert(target, definition);
}

fn collect_handlers(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::Handler(item) = definition.kind else {
            continue;
        };
        let Item::Handler(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let parameter_ids: Vec<TypeParameterId> = parameters.iter().map(|(_, id)| *id).collect();
        let context = TypeContext::new(item.file, parameters);
        let needs = signatures.resolve_needs(&context, declaration.needs.as_ref());
        let target = signatures.declared_effect(&context, &declaration.effect, |name| {
            format!("`-> {name}` must name an effect")
        });
        let provides = target.unwrap_or(EffectInstance {
            effect: definition.id,
            arguments: Vec::new(),
        });
        let (aborts, has_finally) = match &declaration.body {
            Some(body) => (handler_aborts(body), body.finally.is_some()),
            None => (false, false),
        };
        collected.handlers.insert(
            definition.id,
            HandlerSignature {
                type_parameters: parameter_ids,
                parameters: declaration
                    .parameters
                    .iter()
                    .map(|parameter| signatures.resolve_type(&context, &parameter.parameter_type))
                    .collect(),
                effects: needs,
                provides,
                native: declaration.body.is_none(),
                aborts,
                has_finally,
                abort_type: None,
            },
        );
    }
}

fn collect_groups(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::HandlerGroup(item) = definition.kind else {
            continue;
        };
        let Item::HandlerGroup(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let context = TypeContext::new(item.file, parameters);
        collected.handler_groups.insert(
            definition.id,
            HandlerGroupSignature {
                parameters: declaration
                    .parameters
                    .iter()
                    .map(|parameter| signatures.resolve_type(&context, &parameter.parameter_type))
                    .collect(),
            },
        );
    }
}

fn collect_machines(
    program: &ResolvedProgram,
    signatures: &mut Signatures,
    collected: &mut Collected,
) {
    for definition in &program.definitions {
        let DefinitionKind::Machine(item) = definition.kind else {
            continue;
        };
        let Item::Machine(declaration) = program.item(item) else {
            continue;
        };
        let parameters = parameters_of(program, signatures.type_parameters, definition.id);
        let parameter_ids: Vec<TypeParameterId> = parameters.iter().map(|(_, id)| *id).collect();
        let context = TypeContext::new(item.file, parameters);
        let needs = signatures.resolve_needs(&context, declaration.needs.as_ref());
        let target = signatures.declared_effect(&context, &declaration.machine, |_| {
            "a machine returns `Machine<State, Event>`".to_string()
        });
        let mut provides = target.clone().unwrap_or(EffectInstance {
            effect: definition.id,
            arguments: Vec::new(),
        });
        let mut state = Type::Never;
        let mut event = Type::Never;
        let valid = target.as_ref().is_some_and(|instance| {
            let name = &program.definition(instance.effect).name;
            name == "Machine"
                && program.is_library(instance.effect)
                && instance.arguments.len() == 2
        });
        if valid {
            let arguments = provides.arguments.clone();
            if let (Some(TypeArgument::Type(first)), Some(TypeArgument::Type(second))) =
                (arguments.first().cloned(), arguments.get(1).cloned())
            {
                state = first;
                event = second;
            }
            provides.arguments.truncate(2);
        } else {
            provides.arguments.clear();
            if target.is_some() {
                signatures.push(
                    "a machine returns `Machine<State, Event>`",
                    declaration.machine.span,
                );
            }
        }
        collected.machines.insert(
            definition.id,
            MachineSignature {
                type_parameters: parameter_ids,
                parameters: declaration
                    .parameters
                    .iter()
                    .map(|parameter| signatures.resolve_type(&context, &parameter.parameter_type))
                    .collect(),
                effects: needs,
                provides,
                state,
                event,
                uses_then: block_contains_then(&declaration.transition.body),
            },
        );
    }
}

fn check_brand_cycles(
    program: &ResolvedProgram,
    environment: &Environment,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (definition, info) in &environment.types {
        let TypeKind::Brand(underlying) = &info.kind else {
            continue;
        };
        let mut current = underlying;
        let mut visited = vec![*definition];
        while let Type::Named {
            definition: next, ..
        } = current
        {
            if visited.contains(next) {
                let name = &program.definition(*definition).name;
                let span = program.definition(*definition).span;
                if let Some(span) = span {
                    diagnostics.push(Diagnostic::new(
                        format!("`{name}` can't be defined in terms of itself"),
                        span,
                    ));
                }
                break;
            }
            visited.push(*next);
            let Some(next_info) = environment.types.get(next) else {
                break;
            };
            let TypeKind::Brand(next_underlying) = &next_info.kind else {
                break;
            };
            current = next_underlying;
        }
    }
}

fn handler_aborts(body: &HandlerBody) -> bool {
    body.operations
        .iter()
        .any(|operation| block_contains_abort(&operation.body))
}

pub(crate) fn block_contains_abort(block: &Block) -> bool {
    block.statements.iter().any(|statement| match statement {
        Statement::Let(statement) => expression_contains_abort(&statement.value),
        Statement::With(statement) => statement
            .handler
            .arguments
            .iter()
            .any(expression_contains_abort),
        Statement::Return(statement) => expression_contains_abort(&statement.value),
        Statement::Expression(statement) => expression_contains_abort(&statement.expression),
    })
}

fn expression_contains_abort(expression: &Expression) -> bool {
    expression_children(expression)
        .into_iter()
        .any(expression_contains_abort)
        || matches!(expression.kind, ExpressionKind::Abort(_))
}

fn block_contains_then(block: &Block) -> bool {
    block.statements.iter().any(|statement| match statement {
        Statement::Let(statement) => expression_contains_then(&statement.value),
        Statement::With(statement) => statement
            .handler
            .arguments
            .iter()
            .any(expression_contains_then),
        Statement::Return(statement) => expression_contains_then(&statement.value),
        Statement::Expression(statement) => expression_contains_then(&statement.expression),
    })
}

fn expression_contains_then(expression: &Expression) -> bool {
    if matches!(expression.kind, ExpressionKind::Lambda(_)) {
        return false;
    }
    expression_children(expression)
        .into_iter()
        .any(expression_contains_then)
        || matches!(expression.kind, ExpressionKind::Then { .. })
}

fn expression_children(expression: &Expression) -> Vec<&Expression> {
    let mut children = Vec::new();
    match &expression.kind {
        ExpressionKind::Integer(_)
        | ExpressionKind::Float(_)
        | ExpressionKind::Decimal(_)
        | ExpressionKind::Boolean(_)
        | ExpressionKind::Unit
        | ExpressionKind::Name(_)
        | ExpressionKind::Constructor(_)
        | ExpressionKind::Qualified { .. } => {}
        ExpressionKind::String(parts) => {
            for part in parts {
                if let crate::syntax::ast::StringPart::Interpolation(value) = part {
                    children.push(value);
                }
            }
        }
        ExpressionKind::Field { record, .. } => children.push(record),
        ExpressionKind::Call { arguments, .. } => children.extend(arguments),
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    crate::syntax::ast::FieldInitializer::Field { value, .. } => {
                        children.push(value)
                    }
                    crate::syntax::ast::FieldInitializer::Spread(value) => children.push(value),
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::Element::Item(value) => children.push(value),
                    crate::syntax::ast::Element::Spread(value) => children.push(value),
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::MapElement::Entry { key, value } => {
                        children.push(key);
                        children.push(value);
                    }
                    crate::syntax::ast::MapElement::Spread(value) => children.push(value),
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => children.push(operand),
        ExpressionKind::Binary { left, right, .. } => {
            children.push(left);
            children.push(right);
        }
        ExpressionKind::Pipe { head, steps } => {
            children.push(head);
            for step in steps {
                children.extend(&step.arguments);
            }
        }
        ExpressionKind::Lambda(lambda) => match &lambda.body {
            Body::Expression(value) => children.push(value),
            Body::Block(block) => children.extend(block_expressions(block)),
        },
        ExpressionKind::Match { scrutinees, arms } => {
            children.extend(scrutinees);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    children.push(guard);
                }
                match &arm.body {
                    Body::Expression(value) => children.push(value),
                    Body::Block(block) => children.extend(block_expressions(block)),
                }
            }
        }
        ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                children.extend(&handler.arguments);
            }
            children.extend(block_expressions(body));
        }
        ExpressionKind::Abort(value) => children.push(value),
        ExpressionKind::Then { state, action } => {
            children.push(state);
            children.push(action);
        }
    }
    children
}

fn block_expressions(block: &Block) -> Vec<&Expression> {
    let mut expressions = Vec::new();
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => expressions.push(&statement.value),
            Statement::With(statement) => expressions.extend(&statement.handler.arguments),
            Statement::Return(statement) => expressions.push(&statement.value),
            Statement::Expression(statement) => expressions.push(&statement.expression),
        }
    }
    expressions
}

fn check_declared_collection_keys(
    program: &ResolvedProgram,
    environment: &Environment,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let names = environment.names(program);
    let mut definitions: Vec<&Definition> = program.definitions.iter().collect();
    definitions.sort_by_key(|definition| definition.id);
    for definition in definitions {
        let Some(span) = definition.span else {
            continue;
        };
        match definition.kind {
            DefinitionKind::Type(_) => {
                let Some(info) = environment.types.get(&definition.id) else {
                    continue;
                };
                match &info.kind {
                    TypeKind::Record(fields) => {
                        for (_, field) in fields {
                            validate_collection_keys(environment, &names, field, span, diagnostics);
                        }
                    }
                    TypeKind::Brand(underlying) => {
                        validate_collection_keys(
                            environment,
                            &names,
                            underlying,
                            span,
                            diagnostics,
                        );
                    }
                    TypeKind::Sum(variants) => {
                        for variant in variants {
                            let Some(info) = environment.variants.get(variant) else {
                                continue;
                            };
                            match &info.payload {
                                VariantPayloadType::None => {}
                                VariantPayloadType::Positional(value) => {
                                    validate_collection_keys(
                                        environment,
                                        &names,
                                        value,
                                        span,
                                        diagnostics,
                                    );
                                }
                                VariantPayloadType::Fields(fields) => {
                                    for (_, field) in fields {
                                        validate_collection_keys(
                                            environment,
                                            &names,
                                            field,
                                            span,
                                            diagnostics,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    TypeKind::Builtin(_) => {}
                }
            }
            DefinitionKind::Function { .. } => {
                if let Some(signature) = environment.functions.get(&definition.id) {
                    for parameter in &signature.parameters {
                        validate_collection_keys(environment, &names, parameter, span, diagnostics);
                    }
                    validate_collection_keys(
                        environment,
                        &names,
                        &signature.result,
                        span,
                        diagnostics,
                    );
                }
            }
            _ => {}
        }
    }
}

fn validate_collection_keys(
    environment: &Environment,
    names: &TypeNames<'_>,
    value: &Type,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match value {
        Type::Map(key, value) => {
            report_not_key(environment, names, key, span, diagnostics);
            validate_collection_keys(environment, names, key, span, diagnostics);
            validate_collection_keys(environment, names, value, span, diagnostics);
        }
        Type::Set(inner) => {
            report_not_key(environment, names, inner, span, diagnostics);
            validate_collection_keys(environment, names, inner, span, diagnostics);
        }
        Type::NonZero(inner) | Type::Array(inner) => {
            validate_collection_keys(environment, names, inner, span, diagnostics)
        }
        Type::Named { arguments, .. } => {
            for argument in arguments {
                match argument {
                    TypeArgument::Type(value) => {
                        validate_collection_keys(environment, names, value, span, diagnostics)
                    }
                    TypeArgument::Effects(set) => {
                        for instance in &set.instances {
                            for argument in &instance.arguments {
                                if let TypeArgument::Type(value) = argument {
                                    validate_collection_keys(
                                        environment,
                                        names,
                                        value,
                                        span,
                                        diagnostics,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        Type::AnonymousRecord(fields) => {
            for (_, field) in fields {
                validate_collection_keys(environment, names, field, span, diagnostics);
            }
        }
        Type::Function(function) => {
            for parameter in &function.parameters {
                validate_collection_keys(environment, names, parameter, span, diagnostics);
            }
            validate_collection_keys(environment, names, &function.result, span, diagnostics);
        }
        _ => {}
    }
}

fn report_not_key(
    environment: &Environment,
    names: &TypeNames<'_>,
    value: &Type,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match value {
        Type::Variable(_) => {}
        Type::Parameter(parameter) => {
            let info = &environment.type_parameters[parameter.0 as usize];
            if info.constraint != Constraint::Key {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "`{}` is used as a `Key`; declare it as `{}: Key`",
                        info.name, info.name
                    ),
                    span,
                ));
            }
        }
        other => {
            if !type_is_key(environment, other, &mut std::collections::HashSet::new()) {
                diagnostics.push(Diagnostic::new(
                    format!("`{}` is not a `Key`", names.display(other)),
                    span,
                ));
            }
        }
    }
}

fn type_is_key(
    environment: &Environment,
    value: &Type,
    visiting: &mut std::collections::HashSet<DefinitionId>,
) -> bool {
    match value {
        Type::Bool | Type::Int | Type::Decimal | Type::String | Type::Unit | Type::Never => true,
        Type::Float | Type::Function(_) | Type::Variable(_) => false,
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            type_is_key(environment, inner, visiting)
        }
        Type::Map(key, value) => {
            type_is_key(environment, key, visiting) && type_is_key(environment, value, visiting)
        }
        Type::AnonymousRecord(fields) => fields
            .iter()
            .all(|(_, field)| type_is_key(environment, field, visiting)),
        Type::Named {
            definition,
            arguments,
        } => {
            if !visiting.insert(*definition) {
                return true;
            }
            let substitution = substitution_for_definition(environment, *definition, arguments);
            let apply = |value: &Type| match &substitution {
                Some(substitution) => substitution.apply(value),
                None => value.clone(),
            };
            let result = match environment
                .types
                .get(definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Brand(underlying)) => {
                    type_is_key(environment, &apply(&underlying), visiting)
                }
                Some(TypeKind::Record(fields)) => fields
                    .iter()
                    .all(|(_, field)| type_is_key(environment, &apply(field), visiting)),
                Some(TypeKind::Sum(variants)) => variants.iter().all(|variant| {
                    match environment
                        .variants
                        .get(variant)
                        .map(|info| info.payload.clone())
                    {
                        Some(VariantPayloadType::None) | None => true,
                        Some(VariantPayloadType::Positional(value)) => {
                            type_is_key(environment, &apply(&value), visiting)
                        }
                        Some(VariantPayloadType::Fields(fields)) => fields
                            .iter()
                            .all(|(_, field)| type_is_key(environment, &apply(field), visiting)),
                    }
                }),
                Some(TypeKind::Builtin(_)) => true,
                None => false,
            };
            visiting.remove(definition);
            result
        }
        Type::Parameter(parameter) => {
            environment.type_parameters[parameter.0 as usize].constraint == Constraint::Key
        }
    }
}

fn substitution_for_definition(
    environment: &Environment,
    definition: DefinitionId,
    arguments: &[TypeArgument],
) -> Option<crate::check::infer::Substitution> {
    let parameters: Vec<TypeParameterId> = environment
        .type_parameters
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

#[cfg(test)]
mod tests {
    use crate::check::body::support::{Fixture, USER};
    use crate::check::program::TypeKind;
    use crate::check::types::Constraint;

    #[test]
    fn records_a_valid_to_string_mapping() {
        let mut fixture = Fixture::new();
        let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
        let invoice = fixture.add_record("Invoice", Vec::new(), vec![total], USER);
        let value = fixture.parameter("value", fixture.plain_type("Invoice"));
        let result = fixture.plain_type("String");
        let body = fixture.block(vec![fixture.add_return(fixture.string("invoice"))]);
        fixture.add_namespace_function(
            "Invoice",
            "to_string",
            vec![value],
            result,
            Some(body),
            USER,
        );
        let environment = fixture.collect_environment().expect("valid signatures");
        assert!(environment.to_string.contains_key(&invoice));
    }

    #[test]
    fn expands_an_effects_alias_inside_needs() {
        let mut fixture = Fixture::new();
        let write = fixture.operation_declaration_for_test(
            "write",
            vec![fixture.plain_type("String")],
            fixture.plain_type("Unit"),
        );
        fixture.add_effect("Log", Vec::new(), vec![write], USER);
        let reference = fixture.effect_ref("Log", Vec::new());
        fixture.add_alias(
            "AppEffects",
            crate::syntax::ast::AliasTarget::Effects(vec![reference]),
        );
        let needs = fixture.needs(vec![fixture.effect_ref("AppEffects", Vec::new())]);
        let unit = fixture.plain_type("Unit");
        let body = fixture.block(Vec::new());
        let definition = fixture.add_function(
            "report",
            Vec::new(),
            Vec::new(),
            Some(needs),
            unit,
            Some(body),
        );
        let environment = fixture.collect_environment().expect("valid signatures");
        let signature = environment
            .functions
            .get(&definition)
            .expect("a function signature");
        assert_eq!(signature.effects.instances.len(), 1);
    }

    #[test]
    fn records_shape_constraints() {
        let mut fixture = Fixture::new();
        let parameter = fixture.shape_constraint(vec![("name", fixture.plain_type("String"))]);
        let value = fixture.parameter("item", fixture.plain_type("T"));
        let result = fixture.plain_type("String");
        let body = fixture.block(vec![fixture.add_return(fixture.string("x"))]);
        let definition = fixture.add_function(
            "label",
            vec![parameter],
            vec![value],
            None,
            result,
            Some(body),
        );
        let environment = fixture.collect_environment().expect("valid signatures");
        let constraint = environment
            .type_parameters
            .iter()
            .find(|parameter| parameter.owner == definition)
            .map(|parameter| parameter.constraint.clone())
            .expect("a type parameter");
        match constraint {
            Constraint::Shape(fields) => {
                assert_eq!(fields.len(), 1);
                assert_eq!(fields[0].0, "name");
            }
            other => panic!("expected a shape constraint, got {other:?}"),
        }
    }

    #[test]
    fn keeps_record_fields_in_declaration_order() {
        let mut fixture = Fixture::new();
        let second = fixture.field_declaration("second", fixture.plain_type("Int"));
        let first = fixture.field_declaration("first", fixture.plain_type("String"));
        let definition = fixture.add_record("Pair", Vec::new(), vec![second, first], USER);
        let environment = fixture.collect_environment().expect("valid signatures");
        match environment
            .types
            .get(&definition)
            .map(|info| info.kind.clone())
        {
            Some(TypeKind::Record(fields)) => {
                assert_eq!(fields[0].0, "second");
                assert_eq!(fields[1].0, "first");
            }
            other => panic!("expected a record, got {other:?}"),
        }
    }
}
