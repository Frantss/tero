use std::collections::{HashMap, HashSet};

use crate::check::program::{BodyResults, Environment, Reference};
use crate::check::types::{EffectSet, EffectVariable, Type, TypeArgument, TypeParameterId};
use crate::diagnostic::Diagnostic;
use crate::project::ModuleOrigin;
use crate::resolve::{DefinitionId, DefinitionKind, ItemIndex, ParsedFile, ResolvedProgram};
use crate::syntax::ast;

use super::facts::{self, Facts};
use super::instances;
use super::naming;

pub fn check_declarations(program: &ResolvedProgram, environment: &Environment) -> Vec<Diagnostic> {
    let facts = facts::collect(program);
    naming::publish(program, environment, &facts);
    let mut diagnostics = Vec::new();
    for file in &program.files {
        for (position, item) in file.ast.items.iter().enumerate() {
            let index = ItemIndex {
                file: file.id,
                index: position,
            };
            match item {
                ast::Item::Effect(declaration) => {
                    check_effect(program, file, declaration, &mut diagnostics)
                }
                ast::Item::Handler(declaration) => {
                    check_handler(program, environment, index, declaration, &mut diagnostics)
                }
                ast::Item::Machine(declaration) => {
                    check_machine(program, environment, index, declaration, &mut diagnostics)
                }
                _ => {}
            }
        }
    }
    check_spawn(program, environment, &mut diagnostics);
    check_spawn_arguments(program, environment, &facts, &mut diagnostics);
    check_host_provisions(program, environment, &facts, &mut diagnostics);
    diagnostics
}

fn check_effect(
    program: &ResolvedProgram,
    file: &ParsedFile,
    declaration: &ast::EffectDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if matches!(
        program.module(file.module).origin,
        ModuleOrigin::Std | ModuleOrigin::Host
    ) {
        return;
    }
    for operation in &declaration.operations {
        if operation.needs.is_some() || !operation.type_parameters.is_empty() {
            diagnostics.push(Diagnostic::new(
                "only std effects declare operations with type parameters or `needs`",
                operation.span,
            ));
        }
    }
}

fn check_handler(
    program: &ResolvedProgram,
    environment: &Environment,
    index: ItemIndex,
    declaration: &ast::HandlerDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(body) = &declaration.body else {
        return;
    };
    let Some(definition) = facts::definition_for_item(program, index) else {
        return;
    };
    let Some(signature) = environment.handlers.get(&definition) else {
        return;
    };
    let Some(effect) = environment.effects.get(&signature.provides.effect) else {
        return;
    };
    let effect_name = program.definition(signature.provides.effect).name.clone();
    let mut handled: Vec<usize> = Vec::new();
    for operation in &body.operations {
        let name = &operation.name.name;
        match effect
            .operations
            .iter()
            .position(|candidate| candidate.name == *name)
        {
            None => diagnostics.push(Diagnostic::new(
                format!("effect `{effect_name}` has no operation `{name}`"),
                operation.span,
            )),
            Some(position) => {
                if handled.contains(&position) {
                    diagnostics.push(Diagnostic::new(
                        format!("operation `{name}` is handled twice"),
                        operation.span,
                    ));
                    continue;
                }
                handled.push(position);
                let expected = effect.operations[position].parameters.len();
                let found = operation.parameters.len();
                if expected != found {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "operation `{name}` takes {expected} {}, found {found}",
                            parameter_word(expected)
                        ),
                        operation.span,
                    ));
                }
            }
        }
    }
    for (position, operation) in effect.operations.iter().enumerate() {
        if !handled.contains(&position) {
            diagnostics.push(Diagnostic::new(
                format!(
                    "handler `{}` does not handle operation `{}`",
                    declaration.name.name, operation.name
                ),
                declaration.span,
            ));
        }
    }
}

fn parameter_word(count: usize) -> &'static str {
    if count == 1 {
        "parameter"
    } else {
        "parameters"
    }
}

fn check_machine(
    program: &ResolvedProgram,
    environment: &Environment,
    index: ItemIndex,
    declaration: &ast::MachineDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(definition) = facts::definition_for_item(program, index) else {
        return;
    };
    let Some(signature) = environment.machines.get(&definition) else {
        return;
    };
    let initial_is_valid =
        declaration.initial.name.name == "initial" && declaration.initial.parameters.is_empty();
    let transition_is_valid = declaration.transition.name.name == "transition"
        && declaration.transition.parameters.len() == 2;
    if !initial_is_valid || !transition_is_valid {
        let swapped = declaration.initial.name.name == "transition"
            && declaration.initial.parameters.len() == 2
            && declaration.transition.name.name == "initial"
            && declaration.transition.parameters.is_empty();
        let message = if swapped {
            "write `initial()` first, then `transition(state, event)`"
        } else {
            "a machine has exactly two operations: initial() and transition(state, event)"
        };
        diagnostics.push(Diagnostic::new(message, declaration.span));
    }
    if instances::has_fail(&signature.effects, program) {
        diagnostics.push(Diagnostic::new(
            "a machine's transition can't fail; handle errors inside it and pick the next state",
            declaration.span,
        ));
    }
    if signature
        .effects
        .instances
        .iter()
        .any(|instance| instances::instances_equal(instance, &signature.provides))
    {
        diagnostics.push(Diagnostic::new(
            "a transition can't send events to its own machine",
            declaration.span,
        ));
    }
    if let Some(TypeArgument::Type(state)) = signature.provides.arguments.first()
        && instances::contains_function(environment, state)
    {
        diagnostics.push(Diagnostic::new(
            "a machine's state can't hold functions",
            declaration.span,
        ));
    }
    if signature.uses_then
        && !signature
            .effects
            .instances
            .iter()
            .any(|instance| instances::is_task(program, instance.effect))
    {
        diagnostics.push(Diagnostic::new(
            "a machine that uses `then` needs `Task`",
            declaration.span,
        ));
    }
}

fn check_spawn(
    program: &ResolvedProgram,
    environment: &Environment,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for definition in &program.definitions {
        let Some(span) = definition.span else {
            continue;
        };
        let invalid = match definition.kind {
            DefinitionKind::Function { .. } => environment
                .functions
                .get(&definition.id)
                .is_some_and(|signature| {
                    effect_set_holds_spawn_fail(program, &signature.effects)
                        || signature
                            .parameters
                            .iter()
                            .any(|value| type_holds_spawn_fail(program, value))
                        || type_holds_spawn_fail(program, &signature.result)
                }),
            DefinitionKind::Handler(_) => {
                environment
                    .handlers
                    .get(&definition.id)
                    .is_some_and(|signature| {
                        effect_set_holds_spawn_fail(program, &signature.effects)
                            || signature
                                .parameters
                                .iter()
                                .any(|value| type_holds_spawn_fail(program, value))
                            || instance_holds_spawn_fail(program, &signature.provides)
                    })
            }
            DefinitionKind::Machine(_) => {
                environment
                    .machines
                    .get(&definition.id)
                    .is_some_and(|signature| {
                        effect_set_holds_spawn_fail(program, &signature.effects)
                            || signature
                                .parameters
                                .iter()
                                .any(|value| type_holds_spawn_fail(program, value))
                            || instance_holds_spawn_fail(program, &signature.provides)
                    })
            }
            DefinitionKind::Effect(_) => {
                environment
                    .effects
                    .get(&definition.id)
                    .is_some_and(|effect| {
                        effect.operations.iter().any(|operation| {
                            effect_set_holds_spawn_fail(program, &operation.effects)
                                || operation
                                    .parameters
                                    .iter()
                                    .any(|value| type_holds_spawn_fail(program, value))
                                || type_holds_spawn_fail(program, &operation.result)
                        })
                    })
            }
            _ => false,
        };
        if invalid {
            diagnostics.push(Diagnostic::new(
                "a job can't need `Fail`; handle failures inside the job",
                span,
            ));
        }
    }
}

fn effect_set_holds_spawn_fail(program: &ResolvedProgram, set: &EffectSet) -> bool {
    set.instances
        .iter()
        .any(|instance| instance_holds_spawn_fail(program, instance))
}

fn instance_holds_spawn_fail(
    program: &ResolvedProgram,
    instance: &crate::check::types::EffectInstance,
) -> bool {
    instances::is_spawn(program, instance.effect)
        && instance.arguments.iter().any(|argument| match argument {
            TypeArgument::Effects(inner) => instances::has_fail(inner, program),
            TypeArgument::Type(_) => false,
        })
}

fn type_holds_spawn_fail(program: &ResolvedProgram, value: &Type) -> bool {
    match value {
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            type_holds_spawn_fail(program, inner)
        }
        Type::Map(key, map_value) => {
            type_holds_spawn_fail(program, key) || type_holds_spawn_fail(program, map_value)
        }
        Type::AnonymousRecord(fields) => fields
            .iter()
            .any(|(_, field)| type_holds_spawn_fail(program, field)),
        Type::Named { arguments, .. } => arguments.iter().any(|argument| match argument {
            TypeArgument::Type(inner) => type_holds_spawn_fail(program, inner),
            TypeArgument::Effects(set) => effect_set_holds_spawn_fail(program, set),
        }),
        Type::Function(function) => {
            effect_set_holds_spawn_fail(program, &function.effects)
                || function
                    .parameters
                    .iter()
                    .any(|value| type_holds_spawn_fail(program, value))
                || type_holds_spawn_fail(program, &function.result)
        }
        _ => false,
    }
}

fn check_spawn_arguments(
    program: &ResolvedProgram,
    environment: &Environment,
    facts: &Facts<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for site in &facts.applications {
        let Some(definition) = site.file.scope.values.get(&site.application.handler.name) else {
            continue;
        };
        let Some(signature) = environment.handlers.get(definition) else {
            continue;
        };
        if !instances::is_spawn(program, signature.provides.effect) {
            continue;
        }
        let Some(TypeArgument::Effects(provided)) = signature.provides.arguments.first() else {
            continue;
        };
        let [EffectVariable::Parameter(parameter)] = provided.variables.as_slice() else {
            continue;
        };
        let Some(position) = signature
            .type_parameters
            .iter()
            .position(|candidate| candidate == parameter)
        else {
            continue;
        };
        let Some(ast::TypeArgumentExpression::Effects(references, _)) =
            site.application.type_arguments.get(position)
        else {
            continue;
        };
        let holds_fail = references.iter().any(|reference| {
            site.file
                .scope
                .types
                .get(&reference.name.name)
                .is_some_and(|definition| instances::is_fail(program, *definition))
        });
        if holds_fail {
            diagnostics.push(Diagnostic::new(
                "a job can't need `Fail`; handle failures inside the job",
                site.application.span,
            ));
        }
    }
}

fn check_host_provisions(
    program: &ResolvedProgram,
    environment: &Environment,
    facts: &Facts<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for site in &facts.applications {
        let in_entry_main_body = !site.in_lambda
            && site
                .callable
                .and_then(|node| facts::definition_for_declaration(program, node))
                .is_some_and(|definition| is_entry_main(program, environment, definition));
        if in_entry_main_body {
            continue;
        }
        let mut visited = HashSet::new();
        if let Some(name) = host_handler_name(program, site.file, site.application, &mut visited) {
            diagnostics.push(Diagnostic::new(
                format!("host handlers such as `{name}` are provided only in `main`"),
                site.application.span,
            ));
        }
    }
}

fn is_entry_main(
    program: &ResolvedProgram,
    environment: &Environment,
    definition: DefinitionId,
) -> bool {
    let is_main = program.definition(definition).name == "main";
    let has_entry_signature = environment
        .functions
        .get(&definition)
        .is_some_and(|signature| {
            signature.type_parameters.is_empty()
                && signature.parameters.is_empty()
                && signature.effects.is_empty()
                && signature.result == Type::Unit
        });
    let exported = definition == program.main
        || program
            .module(program.definition(definition).module)
            .exports
            .contains(&definition);
    is_main && has_entry_signature && exported
}

fn host_handler_name(
    program: &ResolvedProgram,
    file: &ParsedFile,
    application: &ast::HandlerApplication,
    visited: &mut HashSet<DefinitionId>,
) -> Option<String> {
    let definition = *file.scope.values.get(&application.handler.name)?;
    if program.is_host(definition) {
        return Some(application.handler.name.clone());
    }
    let (group_file, group) = facts::handler_group(program, definition)?;
    if !visited.insert(definition) {
        return None;
    }
    for member in &group.handlers {
        if let Some(name) = host_handler_name(program, group_file, member, visited) {
            return Some(name);
        }
    }
    None
}

#[derive(Default, Clone)]
struct Guards {
    spawn: HashSet<TypeParameterId>,
    machine: HashSet<TypeParameterId>,
    finally: HashSet<TypeParameterId>,
    data: HashSet<TypeParameterId>,
}

impl Guards {
    fn is_empty(&self) -> bool {
        self.spawn.is_empty()
            && self.machine.is_empty()
            && self.finally.is_empty()
            && self.data.is_empty()
    }

    fn union(&mut self, other: &Guards) -> bool {
        let mut changed = extend_set(&mut self.spawn, &other.spawn);
        changed |= extend_set(&mut self.machine, &other.machine);
        changed |= extend_set(&mut self.finally, &other.finally);
        changed |= extend_set(&mut self.data, &other.data);
        changed
    }
}

fn extend_set(target: &mut HashSet<TypeParameterId>, source: &HashSet<TypeParameterId>) -> bool {
    let mut changed = false;
    for value in source {
        if target.insert(*value) {
            changed = true;
        }
    }
    changed
}

struct SiteFact {
    node: ast::NodeId,
    owner: Option<DefinitionId>,
    in_lambda: bool,
    in_finally: bool,
    callee: Option<String>,
}

pub fn check_instantiations(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Diagnostic> {
    let facts = facts::collect(program);
    let mut spans: HashMap<ast::NodeId, crate::span::Span> = HashMap::new();
    let mut sites: Vec<SiteFact> = Vec::new();
    for site in &facts.applications {
        spans.insert(site.application.id, site.application.span);
        sites.push(SiteFact {
            node: site.application.id,
            owner: site
                .callable
                .and_then(|node| facts::definition_for_declaration(program, node)),
            in_lambda: site.in_lambda,
            in_finally: site.in_finally,
            callee: None,
        });
    }
    for site in &facts.calls {
        if let Some(span) = site.spans.first().copied() {
            spans.insert(site.node, span);
        }
        sites.push(SiteFact {
            node: site.node,
            owner: site
                .callable
                .and_then(|node| facts::definition_for_declaration(program, node)),
            in_lambda: site.in_lambda,
            in_finally: site.in_finally,
            callee: match site.callee {
                ast::Callee::Name(name) => Some(name.name.clone()),
                _ => None,
            },
        });
    }
    let guarded = guarded_effects(program, environment, results, &sites);
    let mut diagnostics = Vec::new();
    let mut reported: HashSet<(String, crate::span::Span)> = HashSet::new();
    for (node, arguments) in &results.instantiations {
        let Some((definition, parameters)) = callable_at(environment, results, *node) else {
            continue;
        };
        let Some(guards) = guarded.get(&definition) else {
            continue;
        };
        let Some(span) = spans.get(node).copied() else {
            continue;
        };
        for (parameter, argument) in parameters.iter().zip(arguments) {
            let message = if guards.data.contains(parameter)
                && argument_contains_function(environment, argument)
            {
                Some("a machine's state can't hold functions")
            } else if argument_holds_fail(program, argument) && guards.spawn.contains(parameter) {
                Some("a job can't need `Fail`; handle failures inside the job")
            } else if argument_holds_fail(program, argument) && guards.machine.contains(parameter) {
                Some(
                    "a machine's transition can't fail; handle errors inside it and pick the next state",
                )
            } else if argument_holds_fail(program, argument) && guards.finally.contains(parameter) {
                Some("a `finally` block can't fail")
            } else {
                None
            };
            let Some(message) = message else {
                continue;
            };
            if reported.insert((message.to_string(), span)) {
                diagnostics.push(Diagnostic::new(message, span));
            }
        }
    }
    diagnostics
}

fn callable_at(
    environment: &Environment,
    results: &BodyResults,
    node: ast::NodeId,
) -> Option<(DefinitionId, Vec<TypeParameterId>)> {
    if let Some(provide) = results.provides.get(&node) {
        if let Some(signature) = environment.machines.get(&provide.handler)
            && !signature.type_parameters.is_empty()
        {
            return Some((provide.handler, signature.type_parameters.clone()));
        }
        if let Some(signature) = environment.handlers.get(&provide.handler)
            && !signature.type_parameters.is_empty()
        {
            return Some((provide.handler, signature.type_parameters.clone()));
        }
    }
    if let Some(Reference::Definition(definition)) = results.references.get(&node)
        && let Some(signature) = environment.functions.get(definition)
        && !signature.type_parameters.is_empty()
    {
        return Some((*definition, signature.type_parameters.clone()));
    }
    None
}

fn guarded_effects(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    sites: &[SiteFact],
) -> HashMap<DefinitionId, Guards> {
    let mut guarded: HashMap<DefinitionId, Guards> = HashMap::new();
    for definition in &program.definitions {
        let guards = base_guards(program, environment, results, sites, definition.id);
        if !guards.is_empty() {
            guarded.insert(definition.id, guards);
        }
    }
    loop {
        let snapshot = guarded.clone();
        let mut changed = false;
        for site in sites {
            let Some(owner) = site.owner else {
                continue;
            };
            let Some((child, parameters)) = callable_at(environment, results, site.node) else {
                continue;
            };
            let Some(arguments) = results.instantiations.get(&site.node) else {
                continue;
            };
            let Some(child_guards) = snapshot.get(&child) else {
                continue;
            };
            let mut update = Guards::default();
            for (parameter, argument) in parameters.iter().zip(arguments) {
                if child_guards.spawn.contains(parameter) {
                    update.spawn.extend(effect_variables_in_argument(argument));
                }
                if child_guards.machine.contains(parameter) {
                    update
                        .machine
                        .extend(effect_variables_in_argument(argument));
                }
                if child_guards.finally.contains(parameter) {
                    update
                        .finally
                        .extend(effect_variables_in_argument(argument));
                }
                if child_guards.data.contains(parameter) {
                    update.data.extend(type_parameters_in_argument(argument));
                }
            }
            if !update.is_empty() {
                let entry = guarded.entry(owner).or_default();
                if entry.union(&update) {
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    guarded
}

fn base_guards(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    sites: &[SiteFact],
    definition: DefinitionId,
) -> Guards {
    let mut guards = Guards::default();
    if let Some(effects) = effects_of(environment, definition) {
        for instance in &effects.instances {
            if instances::is_spawn(program, instance.effect) {
                guards
                    .spawn
                    .extend(effect_variables_in_arguments(&instance.arguments));
            }
        }
        if let Some(machine) = environment.machines.get(&definition) {
            guards.machine.extend(effect_variables_in_set(effects));
            guards.data.extend(type_parameters_in_type(&machine.state));
        }
    }
    if let Some(provided) = provided_of(environment, definition)
        && instances::is_spawn(program, provided.effect)
    {
        guards
            .spawn
            .extend(effect_variables_in_arguments(&provided.arguments));
    }
    for site in sites {
        if site.owner != Some(definition) {
            continue;
        }
        if let Some(provided) = results
            .provides
            .get(&site.node)
            .and_then(|provide| provide.instance.as_ref())
            && instances::is_spawn(program, provided.effect)
        {
            guards
                .spawn
                .extend(effect_variables_in_arguments(&provided.arguments));
        }
    }
    if let Some(signature) = environment.handlers.get(&definition)
        && signature.has_finally
        && let Some((_, declaration)) = facts::handler(program, definition)
        && declaration
            .body
            .as_ref()
            .and_then(|body| body.finally.as_ref())
            .is_some()
    {
        let called_names: HashSet<&str> = sites
            .iter()
            .filter(|site| site.owner == Some(definition) && site.in_finally && !site.in_lambda)
            .filter_map(|site| site.callee.as_deref())
            .collect();
        for (parameter, value) in declaration.parameters.iter().zip(&signature.parameters) {
            let Some(name) = binding_name(parameter) else {
                continue;
            };
            if called_names.contains(name.as_str()) {
                guards.finally.extend(effect_variables_in_type(value));
            }
        }
    }
    guards
}

fn binding_name(parameter: &ast::Parameter) -> Option<String> {
    match &parameter.pattern.kind {
        ast::PatternKind::Binding(identifier) => Some(identifier.name.clone()),
        _ => None,
    }
}

fn effects_of(environment: &Environment, definition: DefinitionId) -> Option<&EffectSet> {
    environment
        .functions
        .get(&definition)
        .map(|signature| &signature.effects)
        .or_else(|| {
            environment
                .handlers
                .get(&definition)
                .map(|signature| &signature.effects)
        })
        .or_else(|| {
            environment
                .machines
                .get(&definition)
                .map(|signature| &signature.effects)
        })
}

fn provided_of(
    environment: &Environment,
    definition: DefinitionId,
) -> Option<&crate::check::types::EffectInstance> {
    environment
        .handlers
        .get(&definition)
        .map(|signature| &signature.provides)
        .or_else(|| {
            environment
                .machines
                .get(&definition)
                .map(|signature| &signature.provides)
        })
}

fn effect_variables_in_argument(argument: &TypeArgument) -> Vec<TypeParameterId> {
    let mut found = Vec::new();
    collect_effect_variables_in_argument(argument, &mut found);
    found
}

fn effect_variables_in_arguments(arguments: &[TypeArgument]) -> Vec<TypeParameterId> {
    let mut found = Vec::new();
    for argument in arguments {
        collect_effect_variables_in_argument(argument, &mut found);
    }
    found
}

fn effect_variables_in_set(set: &EffectSet) -> Vec<TypeParameterId> {
    let mut found = Vec::new();
    collect_effect_variables_in_set(set, &mut found);
    found
}

fn effect_variables_in_type(value: &Type) -> Vec<TypeParameterId> {
    let mut found = Vec::new();
    collect_effect_variables_in_type(value, &mut found);
    found
}

fn collect_effect_variables_in_argument(argument: &TypeArgument, found: &mut Vec<TypeParameterId>) {
    match argument {
        TypeArgument::Type(value) => collect_effect_variables_in_type(value, found),
        TypeArgument::Effects(set) => collect_effect_variables_in_set(set, found),
    }
}

fn collect_effect_variables_in_set(set: &EffectSet, found: &mut Vec<TypeParameterId>) {
    for variable in &set.variables {
        if let EffectVariable::Parameter(parameter) = variable
            && !found.contains(parameter)
        {
            found.push(*parameter);
        }
    }
    for instance in &set.instances {
        for argument in &instance.arguments {
            collect_effect_variables_in_argument(argument, found);
        }
    }
}

fn collect_effect_variables_in_type(value: &Type, found: &mut Vec<TypeParameterId>) {
    match value {
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            collect_effect_variables_in_type(inner, found)
        }
        Type::Map(key, map_value) => {
            collect_effect_variables_in_type(key, found);
            collect_effect_variables_in_type(map_value, found);
        }
        Type::AnonymousRecord(fields) => {
            for (_, field) in fields {
                collect_effect_variables_in_type(field, found);
            }
        }
        Type::Named { arguments, .. } => {
            for argument in arguments {
                collect_effect_variables_in_argument(argument, found);
            }
        }
        Type::Function(function) => {
            collect_effect_variables_in_set(&function.effects, found);
            for parameter in &function.parameters {
                collect_effect_variables_in_type(parameter, found);
            }
            collect_effect_variables_in_type(&function.result, found);
        }
        _ => {}
    }
}

fn type_parameters_in_argument(argument: &TypeArgument) -> Vec<TypeParameterId> {
    match argument {
        TypeArgument::Type(value) => {
            let mut found = Vec::new();
            collect_type_parameters(value, &mut found);
            found
        }
        TypeArgument::Effects(_) => Vec::new(),
    }
}

fn type_parameters_in_type(value: &Type) -> Vec<TypeParameterId> {
    let mut found = Vec::new();
    collect_type_parameters(value, &mut found);
    found
}

fn collect_type_parameters(value: &Type, found: &mut Vec<TypeParameterId>) {
    match value {
        Type::Parameter(parameter) => {
            if !found.contains(parameter) {
                found.push(*parameter);
            }
        }
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            collect_type_parameters(inner, found)
        }
        Type::Map(key, map_value) => {
            collect_type_parameters(key, found);
            collect_type_parameters(map_value, found);
        }
        Type::AnonymousRecord(fields) => {
            for (_, field) in fields {
                collect_type_parameters(field, found);
            }
        }
        Type::Named { arguments, .. } => {
            for argument in arguments {
                if let TypeArgument::Type(inner) = argument {
                    collect_type_parameters(inner, found);
                }
            }
        }
        Type::Function(function) => {
            for parameter in &function.parameters {
                collect_type_parameters(parameter, found);
            }
            collect_type_parameters(&function.result, found);
        }
        _ => {}
    }
}

fn argument_contains_function(environment: &Environment, argument: &TypeArgument) -> bool {
    match argument {
        TypeArgument::Type(value) => instances::contains_function(environment, value),
        TypeArgument::Effects(_) => false,
    }
}

fn argument_holds_fail(program: &ResolvedProgram, argument: &TypeArgument) -> bool {
    match argument {
        TypeArgument::Type(value) => type_holds_fail(program, value),
        TypeArgument::Effects(set) => effect_set_holds_fail(program, set),
    }
}

fn effect_set_holds_fail(program: &ResolvedProgram, set: &EffectSet) -> bool {
    set.instances.iter().any(|instance| {
        instances::is_fail(program, instance.effect)
            || instance
                .arguments
                .iter()
                .any(|argument| argument_holds_fail(program, argument))
    })
}

fn type_holds_fail(program: &ResolvedProgram, value: &Type) -> bool {
    match value {
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            type_holds_fail(program, inner)
        }
        Type::Map(key, map_value) => {
            type_holds_fail(program, key) || type_holds_fail(program, map_value)
        }
        Type::AnonymousRecord(fields) => fields
            .iter()
            .any(|(_, field)| type_holds_fail(program, field)),
        Type::Named { arguments, .. } => arguments
            .iter()
            .any(|argument| argument_holds_fail(program, argument)),
        Type::Function(function) => {
            effect_set_holds_fail(program, &function.effects)
                || function
                    .parameters
                    .iter()
                    .any(|value| type_holds_fail(program, value))
                || type_holds_fail(program, &function.result)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::test_support::{
        Fixture, binding_pattern, effect, effect_declaration, effect_of, empty_effects,
        function_signature, function_type, handler_declaration, handler_signature, identifier,
        machine_declaration, operation, operation_declaration, project_module, simple_function,
        std_module, type_expression, type_parameter, with_statement,
    };
    use crate::check::program::{
        HandlerSignature, MachineSignature, OperationSignature, Provide, TypeKind,
    };
    use crate::check::types::{EffectInstance, EffectSet, Type, TypeArgument};
    use crate::syntax::ast;

    struct World {
        fixture: Fixture,
        log: DefinitionId,
        http: DefinitionId,
        fail: DefinitionId,
        spawn: DefinitionId,
        task: DefinitionId,
        machine_effect: DefinitionId,
        api_error: DefinitionId,
        event: DefinitionId,
    }

    fn world(source: &str) -> World {
        let mut fixture = Fixture::new(source);
        let log = fixture.define_effect("Log", std_module(), Vec::new());
        let http = fixture.define_effect("Http", std_module(), Vec::new());
        let fail = fixture.define_effect("Fail", std_module(), Vec::new());
        let spawn = fixture.define_effect("Spawn", std_module(), Vec::new());
        let task = fixture.define_effect("Task", std_module(), Vec::new());
        let machine_effect = fixture.define_effect("Machine", std_module(), Vec::new());
        let api_error = fixture.define_sum("ApiError", &[]);
        let event = fixture.define_sum("Event", &[]);
        World {
            fixture,
            log,
            http,
            fail,
            spawn,
            task,
            machine_effect,
            api_error,
            event,
        }
    }

    fn named(world: &World, definition: DefinitionId) -> Type {
        let _ = world;
        Type::Named {
            definition,
            arguments: Vec::new(),
        }
    }

    fn check(world: &World) -> Vec<Diagnostic> {
        check_declarations(&world.fixture.program, &world.fixture.environment)
    }

    fn messages(diagnostics: &[Diagnostic]) -> Vec<String> {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    }

    fn log_operations() -> Vec<OperationSignature> {
        vec![
            operation("write", vec![Type::Unit]),
            operation("get", Vec::new()),
        ]
    }

    fn check_handler_operations(operations: Vec<(&str, usize)>) -> Vec<String> {
        let mut world = world("handler quiet_log");
        world
            .fixture
            .environment
            .effects
            .get_mut(&world.log)
            .unwrap()
            .operations = log_operations();
        let declaration = handler_declaration(&mut world.fixture, "quiet_log", "Log", operations);
        world.fixture.add_handler(
            declaration,
            handler_signature(effect(world.log), empty_effects()),
        );
        messages(&check(&world))
    }

    #[test]
    fn every_operation_handled_once_is_fine() {
        assert!(check_handler_operations(vec![("write", 1), ("get", 0)]).is_empty());
    }

    #[test]
    fn an_unknown_operation_is_reported() {
        let messages = check_handler_operations(vec![("write", 1), ("get", 0), ("shout", 0)]);
        assert!(messages.contains(&"effect `Log` has no operation `shout`".to_string()));
    }

    #[test]
    fn a_missing_operation_is_reported() {
        let messages = check_handler_operations(vec![("write", 1)]);
        assert!(
            messages.contains(&"handler `quiet_log` does not handle operation `get`".to_string())
        );
    }

    #[test]
    fn a_duplicate_operation_is_reported() {
        let messages = check_handler_operations(vec![("write", 1), ("get", 0), ("get", 0)]);
        assert!(messages.contains(&"operation `get` is handled twice".to_string()));
    }

    #[test]
    fn a_wrong_parameter_count_is_reported() {
        let messages = check_handler_operations(vec![("write", 2), ("get", 0)]);
        assert!(messages.contains(&"operation `write` takes 1 parameter, found 2".to_string()));
    }

    fn machine_provides(world: &World, state: Type) -> EffectInstance {
        EffectInstance {
            effect: world.machine_effect,
            arguments: vec![
                TypeArgument::Type(state),
                TypeArgument::Type(named(world, world.event)),
            ],
        }
    }

    fn add_machine(
        world: &mut World,
        provides: EffectInstance,
        effects: EffectSet,
        uses_then: bool,
        initial_parameters: usize,
    ) -> DefinitionId {
        let declaration = machine_declaration(
            &mut world.fixture,
            "counter",
            "Machine",
            initial_parameters,
            2,
        );
        let state = match &provides.arguments[0] {
            TypeArgument::Type(value) => value.clone(),
            _ => Type::Unit,
        };
        let signature = MachineSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects,
            provides,
            state,
            event: named(world, world.event),
            uses_then,
        };
        world.fixture.add_machine(declaration, signature)
    }

    #[test]
    fn a_machine_cannot_need_fail() {
        let mut world = world("machine counter");
        let fail = effect_of(world.fail, named(&world, world.api_error));
        let provides = machine_provides(&world, Type::Int);
        let mut effects = EffectSet::default();
        effects.instances.push(fail);
        add_machine(&mut world, provides, effects, false, 0);
        let messages = messages(&check(&world));
        assert!(messages.contains(
            &"a machine's transition can't fail; handle errors inside it and pick the next state".to_string()
        ));
    }

    #[test]
    fn a_machine_cannot_need_itself() {
        let mut world = world("machine counter");
        let provides = machine_provides(&world, Type::Int);
        let mut effects = EffectSet::default();
        effects.instances.push(provides.clone());
        add_machine(&mut world, provides, effects, false, 0);
        let messages = messages(&check(&world));
        assert!(
            messages.contains(&"a transition can't send events to its own machine".to_string())
        );
    }

    #[test]
    fn a_machine_state_cannot_hold_functions() {
        let mut world = world("machine counter Holder");
        let holder = world.fixture.define_type(
            "Holder",
            project_module(),
            TypeKind::Record(vec![(
                "action".to_string(),
                function_type(Vec::new(), EffectSet::default(), Type::Unit),
            )]),
        );
        let provides = machine_provides(&world, named(&world, holder));
        add_machine(&mut world, provides, empty_effects(), false, 0);
        let messages = messages(&check(&world));
        assert!(messages.contains(&"a machine's state can't hold functions".to_string()));
    }

    #[test]
    fn a_machine_that_uses_then_needs_task() {
        let mut world = world("machine counter");
        let provides = machine_provides(&world, Type::Int);
        add_machine(&mut world, provides, empty_effects(), true, 0);
        let messages = messages(&check(&world));
        assert!(messages.contains(&"a machine that uses `then` needs `Task`".to_string()));
    }

    #[test]
    fn a_machine_that_uses_then_with_task_is_fine() {
        let mut world = world("machine counter");
        let provides = machine_provides(&world, Type::Int);
        let mut effects = EffectSet::default();
        effects.instances.push(effect(world.task));
        add_machine(&mut world, provides, effects, true, 0);
        let messages = messages(&check(&world));
        assert!(
            !messages
                .iter()
                .any(|message| message.contains("needs `Task`"))
        );
    }

    #[test]
    fn a_machine_needs_exactly_two_operations() {
        let mut world = world("machine counter");
        let provides = machine_provides(&world, Type::Int);
        add_machine(&mut world, provides, empty_effects(), false, 1);
        let messages = messages(&check(&world));
        assert!(
            messages.contains(
                &"a machine has exactly two operations: initial() and transition(state, event)"
                    .to_string()
            )
        );
    }

    #[test]
    fn a_job_cannot_need_fail() {
        let mut world = world("fn start");
        let mut inner = EffectSet::default();
        inner
            .instances
            .push(effect_of(world.fail, named(&world, world.api_error)));
        let mut effects = EffectSet::default();
        effects.instances.push(EffectInstance {
            effect: world.spawn,
            arguments: vec![TypeArgument::Effects(inner)],
        });
        simple_function(
            &mut world.fixture,
            "start",
            Vec::new(),
            function_signature(Vec::new(), effects, Type::Unit),
        );
        let messages = messages(&check(&world));
        assert!(
            messages
                .contains(&"a job can't need `Fail`; handle failures inside the job".to_string())
        );
    }

    #[test]
    fn a_spawn_scope_type_argument_cannot_hold_fail() {
        let mut world = world("with spawn_scope<[Fail<ApiError>]>();");
        let parameter = crate::check::types::TypeParameterId(0);
        let mut effects = EffectSet::default();
        effects
            .variables
            .push(crate::check::types::EffectVariable::Parameter(parameter));
        let provides = EffectInstance {
            effect: world.spawn,
            arguments: vec![TypeArgument::Effects(effects.clone())],
        };
        let signature = crate::check::program::HandlerSignature {
            type_parameters: vec![parameter],
            parameters: Vec::new(),
            effects,
            provides,
            native: false,
            aborts: false,
            has_finally: false,
            abort_type: None,
        };
        let declaration =
            handler_declaration(&mut world.fixture, "spawn_scope", "Spawn", Vec::new());
        world.fixture.add_handler(declaration, signature);
        let span = world.fixture.span("spawn_scope");
        let fail_reference = ast::EffectReference {
            name: crate::check::effects::test_support::identifier("Fail", span),
            arguments: vec![ast::TypeArgumentExpression::Type(type_expression(
                "ApiError", span,
            ))],
            span,
        };
        let application = ast::HandlerApplication {
            id: world.fixture.node(),
            handler: crate::check::effects::test_support::identifier("spawn_scope", span),
            type_arguments: vec![ast::TypeArgumentExpression::Effects(
                vec![fail_reference],
                span,
            )],
            arguments: Vec::new(),
            span,
        };
        let statement_id = world.fixture.node();
        simple_function(
            &mut world.fixture,
            "run",
            vec![ast::Statement::With(ast::WithStatement {
                id: statement_id,
                handler: application,
                span,
            })],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let messages = messages(&check(&world));
        assert!(
            messages
                .contains(&"a job can't need `Fail`; handle failures inside the job".to_string())
        );
    }

    #[test]
    fn a_host_handler_is_provided_only_in_main() {
        let mut world = world("with native_http();");
        let native = world.fixture.add_host_handler(
            "native_http",
            handler_signature(effect(world.http), empty_effects()),
        );
        world.fixture.bind("native_http", native);
        let statement = with_statement(&mut world.fixture, "native_http");
        simple_function(
            &mut world.fixture,
            "run",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let messages = messages(&check(&world));
        assert!(messages.contains(
            &"host handlers such as `native_http` are provided only in `main`".to_string()
        ));
    }

    #[test]
    fn main_may_provide_a_host_handler() {
        let mut world = world("with native_http();");
        let native = world.fixture.add_host_handler(
            "native_http",
            handler_signature(effect(world.http), empty_effects()),
        );
        world.fixture.bind("native_http", native);
        let statement = with_statement(&mut world.fixture, "native_http");
        let main = simple_function(
            &mut world.fixture,
            "main",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        world.fixture.set_main(main);
        let messages = messages(&check(&world));
        assert!(
            !messages
                .iter()
                .any(|message| message.contains("provided only in"))
        );
    }

    #[test]
    fn only_std_effects_declare_generic_operations() {
        let mut world = world("effect Local");
        let parameter = type_parameter(&mut world.fixture, "T");
        let operation = operation_declaration(&mut world.fixture, "peek", vec![parameter]);
        let declaration = effect_declaration(&mut world.fixture, "Local", vec![operation]);
        world.fixture.add_item(ast::Item::Effect(declaration));
        let messages = messages(&check(&world));
        assert!(messages.contains(
            &"only std effects declare operations with type parameters or `needs`".to_string()
        ));
    }
    fn fail_argument(world: &World) -> TypeArgument {
        TypeArgument::Effects(EffectSet {
            instances: vec![effect_of(world.fail, named(world, world.api_error))],
            variables: Vec::new(),
        })
    }

    fn call_of(fixture: &mut Fixture, name: &str) -> (ast::Expression, ast::NodeId) {
        let span = fixture.span(name);
        let call = ast::Expression {
            id: fixture.node(),
            kind: ast::ExpressionKind::Call {
                callee: ast::Callee::Name(identifier(name, span)),
                arguments: Vec::new(),
            },
            span,
        };
        let id = call.id;
        (call, id)
    }

    fn statement_of(fixture: &mut Fixture, expression: ast::Expression) -> ast::Statement {
        let span = expression.span;
        ast::Statement::Expression(ast::ExpressionStatement {
            id: fixture.node(),
            expression,
            span,
        })
    }

    #[test]
    fn a_fail_argument_to_a_spawn_guarded_parameter_is_reported() {
        let mut world = world("fn start_it");
        let parameter = TypeParameterId(0);
        let mut spawn_arguments = EffectSet::default();
        spawn_arguments
            .variables
            .push(EffectVariable::Parameter(parameter));
        let mut effects = EffectSet::default();
        effects.instances.push(EffectInstance {
            effect: world.spawn,
            arguments: vec![TypeArgument::Effects(spawn_arguments)],
        });
        let start_it = simple_function(
            &mut world.fixture,
            "start_it",
            Vec::new(),
            function_signature(Vec::new(), effects, Type::Unit),
        );
        world
            .fixture
            .environment
            .functions
            .get_mut(&start_it)
            .unwrap()
            .type_parameters = vec![parameter];
        let (call, call_id) = call_of(&mut world.fixture, "start_it");
        let statement = statement_of(&mut world.fixture, call);
        simple_function(
            &mut world.fixture,
            "caller",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let mut results = BodyResults::default();
        results
            .references
            .insert(call_id, Reference::Definition(start_it));
        results
            .instantiations
            .insert(call_id, vec![fail_argument(&world)]);
        let messages = messages(&check_instantiations(
            &world.fixture.program,
            &world.fixture.environment,
            &results,
        ));
        assert!(
            messages
                .contains(&"a job can't need `Fail`; handle failures inside the job".to_string())
        );
    }

    fn add_generic_machine(
        world: &mut World,
        parameter: TypeParameterId,
        state: Type,
    ) -> DefinitionId {
        let mut effects = EffectSet::default();
        effects.variables.push(EffectVariable::Parameter(parameter));
        let provides = EffectInstance {
            effect: world.machine_effect,
            arguments: vec![
                TypeArgument::Type(state),
                TypeArgument::Type(named(world, world.event)),
            ],
        };
        let machine = add_machine(world, provides.clone(), effects, false, 0);
        world
            .fixture
            .environment
            .machines
            .get_mut(&machine)
            .unwrap()
            .type_parameters = vec![parameter];
        machine
    }

    fn apply_machine(
        world: &mut World,
        machine: DefinitionId,
        arguments: Vec<TypeArgument>,
    ) -> Vec<String> {
        let statement = with_statement(&mut world.fixture, "counter");
        let application_id = match &statement {
            ast::Statement::With(with) => with.handler.id,
            _ => unreachable!(),
        };
        simple_function(
            &mut world.fixture,
            "run",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let provides = world
            .fixture
            .environment
            .machines
            .get(&machine)
            .unwrap()
            .provides
            .clone();
        let mut results = BodyResults::default();
        results.provides.insert(
            application_id,
            Provide {
                handler: machine,
                instance: Some(provides),
                available: None,
            },
        );
        results.instantiations.insert(application_id, arguments);
        messages(&check_instantiations(
            &world.fixture.program,
            &world.fixture.environment,
            &results,
        ))
    }

    #[test]
    fn a_fail_argument_to_a_machine_effect_variable_is_reported() {
        let mut world = world("with counter");
        let parameter = TypeParameterId(0);
        let machine = add_generic_machine(&mut world, parameter, Type::Int);
        let argument = fail_argument(&world);
        let messages = apply_machine(&mut world, machine, vec![argument]);
        assert!(messages.contains(
            &"a machine's transition can't fail; handle errors inside it and pick the next state"
                .to_string()
        ));
    }

    #[test]
    fn a_function_argument_to_a_machine_state_is_reported() {
        let mut world = world("with counter");
        let parameter = TypeParameterId(0);
        let machine = add_generic_machine(&mut world, parameter, Type::Parameter(parameter));
        let messages = apply_machine(
            &mut world,
            machine,
            vec![TypeArgument::Type(function_type(
                Vec::new(),
                EffectSet::default(),
                Type::Int,
            ))],
        );
        assert!(messages.contains(&"a machine's state can't hold functions".to_string()));
    }

    #[test]
    fn a_fail_argument_to_a_finally_guarded_parameter_is_reported() {
        let mut world = world("handler quiet_log");
        let parameter = TypeParameterId(0);
        let mut cleanup_effects = EffectSet::default();
        cleanup_effects
            .variables
            .push(EffectVariable::Parameter(parameter));
        let cleanup_type = function_type(Vec::new(), cleanup_effects, Type::Unit);
        let mut declaration =
            handler_declaration(&mut world.fixture, "quiet_log", "Log", Vec::new());
        let span = world.fixture.span("quiet_log");
        declaration.parameters.push(ast::Parameter {
            id: world.fixture.node(),
            pattern: binding_pattern("cleanup", span),
            parameter_type: type_expression("Unit", span),
            span,
        });
        let (call, _) = call_of(&mut world.fixture, "cleanup");
        let statement = statement_of(&mut world.fixture, call);
        let finally = ast::FinallyBlock {
            id: world.fixture.node(),
            body: ast::Block {
                id: world.fixture.node(),
                statements: vec![statement],
                span,
            },
            span,
        };
        declaration.body.as_mut().unwrap().finally = Some(finally);
        let signature = HandlerSignature {
            type_parameters: vec![parameter],
            parameters: vec![cleanup_type],
            effects: empty_effects(),
            provides: effect(world.log),
            native: false,
            aborts: false,
            has_finally: true,
            abort_type: None,
        };
        let handler = world.fixture.add_handler(declaration, signature);
        let statement = with_statement(&mut world.fixture, "quiet_log");
        let application_id = match &statement {
            ast::Statement::With(with) => with.handler.id,
            _ => unreachable!(),
        };
        simple_function(
            &mut world.fixture,
            "run",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let mut results = BodyResults::default();
        results.provides.insert(
            application_id,
            Provide {
                handler,
                instance: Some(effect(world.log)),
                available: None,
            },
        );
        let argument = fail_argument(&world);
        results
            .instantiations
            .insert(application_id, vec![argument]);
        let messages = messages(&check_instantiations(
            &world.fixture.program,
            &world.fixture.environment,
            &results,
        ));
        assert!(messages.contains(&"a `finally` block can't fail".to_string()));
    }
}
