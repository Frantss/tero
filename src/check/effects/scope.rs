use std::cell::Cell;
use std::rc::Rc;

use crate::check::infer::{Inference, Mismatch};
use crate::check::program::Environment;
use crate::check::types::{
    EffectInstance, EffectSet, EffectVariable, Type, TypeArgument, TypeNames,
};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast::NodeId;

use super::instances;
use super::naming;
use super::signatures;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeOwner {
    Function(DefinitionId),
    Lambda(NodeId),
    HandlerSetup(DefinitionId),
    HandlerOperation {
        handler: DefinitionId,
        operation: NodeId,
    },
    HandlerFinally(DefinitionId),
    MachineOperation {
        machine: DefinitionId,
        operation: NodeId,
    },
}

#[derive(Debug)]
struct Provider {
    application: Option<NodeId>,
    instance: EffectInstance,
    span: Option<Span>,
    group: usize,
    used: Cell<bool>,
}

#[derive(Debug, Clone)]
struct Requirement {
    span: Span,
    needs: EffectSet,
    variables: Vec<EffectVariable>,
    available: Vec<Rc<Provider>>,
    later: Option<(usize, usize)>,
    unavailable: bool,
}

#[derive(Debug, Clone)]
pub struct EffectScope {
    pub owner: ScopeOwner,
    lambda: bool,
    base: Vec<Rc<Provider>>,
    variables: Vec<EffectVariable>,
    captured: Vec<Rc<Provider>>,
    frames: Vec<Vec<Rc<Provider>>>,
    groups: Vec<usize>,
    next_group: usize,
    providers: Vec<Rc<Provider>>,
    requirements: Vec<Requirement>,
}

#[derive(Debug)]
pub struct SelectionFailure {
    pub diagnostic: Diagnostic,
    pub unresolved_instance: bool,
}

impl SelectionFailure {
    fn new(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostic,
            unresolved_instance: false,
        }
    }

    fn unresolved(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostic,
            unresolved_instance: true,
        }
    }

    pub fn unavailable(span: Span) -> Self {
        Self::new(Diagnostic::new(
            "an operation is not available here".to_string(),
            span,
        ))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectOutcome {
    pub diagnostics: Vec<Diagnostic>,
    pub inferred: EffectSet,
    pub provider_uses: Vec<(NodeId, Vec<Span>)>,
}

struct ResolvedProvider {
    provider: Rc<Provider>,
    instance: EffectInstance,
}

struct ResolvedRequirement {
    span: Span,
    needs: EffectSet,
    variables: Vec<EffectVariable>,
    available: Vec<ResolvedProvider>,
    unavailable: bool,
}

impl EffectScope {
    pub fn new(owner: ScopeOwner, needs: EffectSet) -> Self {
        let base = needs
            .instances
            .iter()
            .map(|instance| {
                Rc::new(Provider {
                    application: None,
                    instance: instance.clone(),
                    span: None,
                    group: 0,
                    used: Cell::new(true),
                })
            })
            .collect();
        Self {
            owner,
            lambda: false,
            base,
            variables: needs.variables,
            captured: Vec::new(),
            frames: Vec::new(),
            groups: Vec::new(),
            next_group: 1,
            providers: Vec::new(),
            requirements: Vec::new(),
        }
    }

    pub fn for_lambda(lambda: NodeId, enclosing: &EffectScope) -> Self {
        Self {
            owner: ScopeOwner::Lambda(lambda),
            lambda: true,
            base: Vec::new(),
            variables: Vec::new(),
            captured: enclosing.available_providers(),
            frames: Vec::new(),
            groups: Vec::new(),
            next_group: 1,
            providers: Vec::new(),
            requirements: Vec::new(),
        }
    }

    pub fn enter_block(&mut self) {
        self.frames.push(Vec::new());
        self.groups.push(self.next_group);
        self.next_group += 1;
    }

    pub fn leave_block(&mut self) {
        self.frames.pop();
        self.groups.pop();
    }

    pub fn provide(
        &mut self,
        application: NodeId,
        provided: EffectInstance,
        handler_needs: EffectSet,
        span: Span,
    ) {
        let group = self.groups.last().copied().unwrap_or(0);
        let position = self.providers.len();
        self.require_from(application, handler_needs, span, Some((group, position)));
        let provider = Rc::new(Provider {
            application: Some(application),
            instance: provided,
            span: Some(span),
            group,
            used: Cell::new(false),
        });
        if self.frames.is_empty() {
            self.frames.push(Vec::new());
        }
        if let Some(frame) = self.frames.last_mut() {
            frame.push(provider.clone());
        }
        self.providers.push(provider);
    }

    pub fn available(&self, inference: &Inference) -> Option<Vec<EffectInstance>> {
        if self.lambda || !self.variables.is_empty() {
            return None;
        }
        Some(self.available_instances(inference))
    }

    fn available_instances(&self, inference: &Inference) -> Vec<EffectInstance> {
        let mut available: Vec<EffectInstance> = Vec::new();
        for provider in self.available_providers() {
            let instance = inference.resolve_instance(&provider.instance);
            if !available
                .iter()
                .any(|other| instances::instances_equal(other, &instance))
            {
                available.push(instance);
            }
        }
        available
    }

    pub fn pending_effects(&self, inference: &Inference) -> EffectSet {
        let mut pending = EffectSet::default();
        for requirement in &self.requirements {
            let needs = inference.resolve_effects(&requirement.needs);
            for instance in needs.instances {
                let provided = requirement.available.iter().any(|provider| {
                    instances::instances_equal(
                        &inference.resolve_instance(&provider.instance),
                        &instance,
                    )
                });
                if !provided {
                    pending.instances.push(instance);
                }
            }
            for variable in needs.variables {
                if !requirement.variables.contains(&variable) {
                    pending.variables.push(variable);
                }
            }
        }
        instances::dedupe(&pending)
    }

    pub fn decide_providers(&self, inference: &mut Inference, needs: &EffectSet) {
        let providers = self.own_providers();
        for needed in &needs.instances {
            let needed = inference.resolve_instance(needed);
            let resolved: Vec<EffectInstance> = providers
                .iter()
                .map(|provider| inference.resolve_instance(&provider.instance))
                .collect();
            if resolved
                .iter()
                .any(|provided| instances::instances_equal(provided, &needed))
            {
                continue;
            }
            let undecided: Vec<&EffectInstance> = resolved
                .iter()
                .filter(|provided| {
                    provided.effect == needed.effect
                        && !instances::arguments_determined(&provided.arguments)
                })
                .collect();
            if let [provided] = undecided.as_slice() {
                let snapshot = inference.snapshot();
                if inference
                    .unify_arguments(&provided.arguments, &needed.arguments)
                    .is_err()
                {
                    inference.rollback(snapshot);
                }
            }
        }
    }

    pub fn require(&mut self, site: NodeId, needs: EffectSet, span: Span) {
        self.require_from(site, needs, span, None);
    }

    fn require_from(
        &mut self,
        _site: NodeId,
        needs: EffectSet,
        span: Span,
        later: Option<(usize, usize)>,
    ) {
        self.requirements.push(Requirement {
            span,
            needs,
            variables: self.variables.clone(),
            available: self.own_providers(),
            later,
            unavailable: false,
        });
    }

    pub fn require_unavailable(&mut self, instance: EffectInstance, span: Span) {
        self.require_from(
            NodeId(0),
            EffectSet {
                instances: vec![instance],
                variables: Vec::new(),
            },
            span,
            None,
        );
        if let Some(requirement) = self.requirements.last_mut() {
            requirement.unavailable = true;
        }
    }

    pub fn select_operation(
        &mut self,
        inference: &mut Inference,
        effect: DefinitionId,
        candidate: Vec<TypeArgument>,
        written: usize,
        span: Span,
    ) -> Result<EffectInstance, SelectionFailure> {
        let arguments = candidate
            .iter()
            .map(|argument| resolve_argument(inference, argument))
            .collect();
        let instance = EffectInstance { effect, arguments };
        if written > 0 && written != instance.arguments.len() {
            self.mark_effect_used(inference, effect);
            return Err(SelectionFailure::new(Diagnostic::new(
                instances::type_argument_count_message(
                    effect_name(effect).as_deref(),
                    instance.arguments.len(),
                    written,
                ),
                span,
            )));
        }
        let explicit = written > 0;
        if instances::arguments_determined(&instance.arguments) {
            if let Some(exact) = self.exact_instance(inference, &instance) {
                if explicit {
                    return Err(SelectionFailure::new(Diagnostic::new(
                        explicit_type_arguments_message(effect, &exact, span),
                        span,
                    )));
                }
                return Ok(exact);
            }
            let mut including = self.including_instances(inference, &instance);
            match including.len() {
                0 => return Ok(instance),
                1 => return Ok(including.remove(0)),
                _ => {
                    self.mark_effect_used(inference, effect);
                    return Err(SelectionFailure::new(Diagnostic::new(
                        several_instances_message(effect, span),
                        span,
                    )));
                }
            }
        }
        if explicit {
            return Ok(instance);
        }
        let candidates: Vec<EffectInstance> = self
            .available_instances(inference)
            .into_iter()
            .filter(|available| available.effect == effect)
            .collect();
        let snapshot = inference.snapshot();
        let mut fitting = Vec::new();
        let mut mismatches = Vec::new();
        for available in &candidates {
            inference.rollback(snapshot.clone());
            match inference.unify_arguments(&instance.arguments, &available.arguments) {
                Ok(()) => fitting.push(available.clone()),
                Err(mismatch) => mismatches.push(mismatch),
            }
        }
        inference.rollback(snapshot);
        match fitting.len() {
            0 => {
                if let Some(message) = single_instance_mismatch(&candidates, &mismatches) {
                    self.mark_effect_used(inference, effect);
                    return Err(SelectionFailure::new(Diagnostic::new(message, span)));
                }
                self.require_unavailable(instance, span);
                Err(SelectionFailure::unresolved(Diagnostic::new(
                    no_instance_message(effect),
                    span,
                )))
            }
            1 => {
                self.mark_provider_used(inference, &fitting[0]);
                match inference.unify_arguments(&instance.arguments, &fitting[0].arguments) {
                    Ok(()) => Ok(inference.resolve_instance(&fitting[0])),
                    Err(_) => Ok(fitting[0].clone()),
                }
            }
            _ => {
                self.mark_effect_used(inference, effect);
                Err(SelectionFailure::new(Diagnostic::new(
                    several_instances_message(effect, span),
                    span,
                )))
            }
        }
    }

    fn exact_instance(
        &self,
        inference: &Inference,
        instance: &EffectInstance,
    ) -> Option<EffectInstance> {
        self.available_instances(inference)
            .into_iter()
            .find(|available| instances::instances_equal(available, instance))
    }

    fn including_instances(
        &self,
        inference: &Inference,
        instance: &EffectInstance,
    ) -> Vec<EffectInstance> {
        self.available_instances(inference)
            .into_iter()
            .filter(|available| {
                available.effect == instance.effect
                    && instances::arguments_include(&instance.arguments, &available.arguments)
            })
            .collect()
    }

    fn mark_provider_used(&self, inference: &Inference, instance: &EffectInstance) {
        for provider in self.own_providers() {
            if instances::instances_equal(&inference.resolve_instance(&provider.instance), instance)
            {
                provider.used.set(true);
            }
        }
    }

    fn mark_effect_used(&self, inference: &Inference, effect: DefinitionId) {
        for provider in self.own_providers() {
            if inference.resolve_instance(&provider.instance).effect == effect {
                provider.used.set(true);
            }
        }
    }

    pub fn finish(
        self,
        program: &ResolvedProgram,
        environment: &Environment,
        inference: &Inference,
    ) -> EffectOutcome {
        let requirements = self
            .requirements
            .iter()
            .map(|requirement| {
                let mut available: Vec<ResolvedProvider> = requirement
                    .available
                    .iter()
                    .map(|provider| ResolvedProvider {
                        provider: provider.clone(),
                        instance: inference.resolve_instance(&provider.instance),
                    })
                    .collect();
                if let Some((group, position)) = requirement.later {
                    for provider in self.providers.iter().skip(position + 1) {
                        if provider.group == group {
                            available.push(ResolvedProvider {
                                provider: provider.clone(),
                                instance: inference.resolve_instance(&provider.instance),
                            });
                        }
                    }
                }
                ResolvedRequirement {
                    span: requirement.span,
                    needs: inference.resolve_effects(&requirement.needs),
                    variables: requirement.variables.clone(),
                    available,
                    unavailable: requirement.unavailable,
                }
            })
            .collect();
        let providers = self
            .providers
            .iter()
            .map(|provider| ResolvedProvider {
                provider: provider.clone(),
                instance: inference.resolve_instance(&provider.instance),
            })
            .collect();
        self.report(program, environment, requirements, providers)
    }

    fn report(
        &self,
        program: &ResolvedProgram,
        environment: &Environment,
        requirements: Vec<ResolvedRequirement>,
        providers: Vec<ResolvedProvider>,
    ) -> EffectOutcome {
        let names = environment.names(program);
        let mut outcome = EffectOutcome::default();
        let mut missing_instances: Vec<(Span, EffectInstance)> = Vec::new();
        let mut missing_variables: Vec<(Span, EffectVariable)> = Vec::new();
        let finally = matches!(self.owner, ScopeOwner::HandlerFinally(_));
        let machine = matches!(self.owner, ScopeOwner::MachineOperation { .. });
        for requirement in &requirements {
            if requirement.unavailable {
                for instance in &requirement.needs.instances {
                    let head = no_instance_message(instance.effect);
                    let message = match signatures::corrected_signature(
                        program,
                        environment,
                        self.owner,
                        &requirement.needs,
                    ) {
                        Some(signature) => format!("{head}; write: {signature}"),
                        None => head,
                    };
                    outcome
                        .diagnostics
                        .push(Diagnostic::new(message, requirement.span));
                }
                continue;
            }
            let needs = instances::remove_fail_never(&requirement.needs, program);
            if finally && instances::has_fail(&needs, program) {
                outcome.diagnostics.push(Diagnostic::new(
                    "a `finally` block can't fail",
                    requirement.span,
                ));
                continue;
            }
            for instance in &needs.instances {
                match requirement
                    .available
                    .iter()
                    .find(|candidate| instances::instances_equal(&candidate.instance, instance))
                {
                    Some(candidate) => {
                        candidate.provider.used.set(true);
                        if let Some(application) = candidate.provider.application {
                            push_provider_use(
                                &mut outcome.provider_uses,
                                application,
                                requirement.span,
                            );
                        }
                    }
                    None if machine && instances::is_fail(program, instance.effect) => {
                        outcome.diagnostics.push(Diagnostic::new(
                            "a machine's transition can't fail; handle errors inside it and pick the next state",
                            requirement.span,
                        ));
                    }
                    None => missing_instances.push((requirement.span, instance.clone())),
                }
            }
            for variable in &needs.variables {
                if !requirement.variables.contains(variable) {
                    missing_variables.push((requirement.span, *variable));
                }
            }
        }
        if self.lambda {
            let mut inferred = EffectSet::default();
            inferred.instances.extend(
                missing_instances
                    .iter()
                    .map(|(_, instance)| instance.clone()),
            );
            inferred
                .variables
                .extend(missing_variables.iter().map(|(_, variable)| *variable));
            outcome.inferred = instances::dedupe(&inferred);
        } else if !missing_instances.is_empty() || !missing_variables.is_empty() {
            let mut missing = EffectSet::default();
            missing.instances.extend(
                missing_instances
                    .iter()
                    .map(|(_, instance)| instance.clone()),
            );
            missing
                .variables
                .extend(missing_variables.iter().map(|(_, variable)| *variable));
            let missing = instances::dedupe(&missing);
            if let Some(signature) =
                signatures::corrected_signature(program, environment, self.owner, &missing)
            {
                let owner = signatures::owner_name(program, self.owner).unwrap_or_default();
                for (span, instance) in &missing_instances {
                    let text = names.display_instance(instance);
                    outcome.diagnostics.push(Diagnostic::new(
                        format!("`{owner}` uses `{text}`, which its `needs` doesn't list; write: {signature}"),
                        *span,
                    ));
                }
                for (span, variable) in &missing_variables {
                    let text = variable_text(&names, *variable);
                    outcome.diagnostics.push(Diagnostic::new(
                        format!("`{owner}` uses `{text}`, which its `needs` doesn't list; write: {signature}"),
                        *span,
                    ));
                }
            }
        }
        outcome.diagnostics.extend(unused_provider_diagnostics(
            program,
            environment,
            &providers,
        ));
        outcome
    }

    fn own_providers(&self) -> Vec<Rc<Provider>> {
        let mut available = Vec::new();
        for frame in self.frames.iter().rev() {
            for provider in frame.iter().rev() {
                available.push(provider.clone());
            }
        }
        available.extend(self.base.iter().cloned());
        available
    }

    fn available_providers(&self) -> Vec<Rc<Provider>> {
        let mut available = self.own_providers();
        available.extend(self.captured.iter().cloned());
        available
    }
}

fn resolve_argument(inference: &Inference, argument: &TypeArgument) -> TypeArgument {
    match argument {
        TypeArgument::Type(value) => TypeArgument::Type(inference.resolve(value)),
        TypeArgument::Effects(set) => TypeArgument::Effects(inference.resolve_effects(set)),
    }
}

fn effect_name(effect: DefinitionId) -> Option<String> {
    naming::current().map(|naming| naming.definition_name(effect))
}

fn explicit_type_arguments_message(
    effect: DefinitionId,
    instance: &EffectInstance,
    span: Span,
) -> String {
    match naming::current() {
        Some(naming) => {
            let display = naming.names().display_instance(instance);
            match naming.operation(span) {
                Some(operation) => format!(
                    "the arguments already pick `{display}`; write `{}.{operation}(...)`",
                    naming.definition_name(effect)
                ),
                None => format!("the arguments already pick `{display}`; remove the type argument"),
            }
        }
        None => {
            "the arguments already pick this effect instance; remove the type argument".to_string()
        }
    }
}

fn no_instance_message(effect: DefinitionId) -> String {
    match effect_name(effect) {
        Some(name) => format!("no `{name}` instance is available here; add one to `needs`"),
        None => "no instance of this effect is available here; add one to `needs`".to_string(),
    }
}

fn several_instances_message(effect: DefinitionId, span: Span) -> String {
    let placeholders = type_placeholders(effect);
    match effect_name(effect) {
        Some(name) => match naming::current().and_then(|naming| naming.operation(span).cloned()) {
            Some(operation) => format!(
                "several `{name}` instances fit here; write `{name}<{placeholders}>.{operation}(...)`"
            ),
            None => {
                format!(
                    "several `{name}` instances fit here; add a type argument: `{name}<{placeholders}>`"
                )
            }
        },
        None => "several instances of this effect fit here; add a type argument".to_string(),
    }
}

fn type_placeholders(effect: DefinitionId) -> String {
    let count = naming::current()
        .map(|naming| naming.type_parameter_count(effect))
        .unwrap_or(1)
        .max(1);
    vec!["Type"; count].join(", ")
}

fn single_instance_mismatch(
    candidates: &[EffectInstance],
    mismatches: &[Mismatch],
) -> Option<String> {
    let [_] = candidates else {
        return None;
    };
    let mismatch = mismatches.first()?;
    if mismatch.expected == Type::Unit && mismatch.actual == Type::Unit {
        return None;
    }
    let naming = naming::current()?;
    let names = naming.names();
    let expected = names.display(&mismatch.actual);
    let found = names.display(&mismatch.expected);
    Some(format!("type mismatch: expected {expected}, found {found}"))
}

fn variable_text(names: &TypeNames<'_>, variable: EffectVariable) -> String {
    let set = EffectSet {
        instances: Vec::new(),
        variables: vec![variable],
    };
    names
        .display_effects(&set)
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

fn push_provider_use(uses: &mut Vec<(NodeId, Vec<Span>)>, application: NodeId, span: Span) {
    match uses.iter_mut().find(|(id, _)| *id == application) {
        Some((_, spans)) => {
            if !spans.contains(&span) {
                spans.push(span);
            }
        }
        None => uses.push((application, vec![span])),
    }
}

fn unused_provider_diagnostics(
    program: &ResolvedProgram,
    environment: &Environment,
    providers: &[ResolvedProvider],
) -> Vec<Diagnostic> {
    let names = environment.names(program);
    let naming = naming::current();
    let mut grouped: Vec<(NodeId, Vec<&ResolvedProvider>)> = Vec::new();
    for provider in providers {
        let Some(application) = provider.provider.application else {
            continue;
        };
        match grouped.iter_mut().find(|(id, _)| *id == application) {
            Some((_, group)) => group.push(provider),
            None => grouped.push((application, vec![provider])),
        }
    }
    let mut diagnostics = Vec::new();
    for (application, group) in grouped {
        if group.iter().any(|provider| provider.provider.used.get()) {
            continue;
        }
        let Some(first) = group.first() else {
            continue;
        };
        let Some(span) = first.provider.span else {
            continue;
        };
        let summary = naming
            .as_ref()
            .and_then(|naming| naming.application(application));
        let message = match (summary, &first.instance) {
            (Some(summary), _) if summary.group => {
                format!(
                    "none of the handlers in `{}` is used in its scope",
                    summary.group_text()
                )
            }
            (Some(summary), instance) => format!(
                "`{}` provides `{}`, but nothing in its scope uses it",
                summary.call_text(),
                names.display_instance(instance)
            ),
            (None, instance) => format!(
                "`{}` is provided here, but nothing in its scope uses it",
                names.display_instance(instance)
            ),
        };
        diagnostics.push(Diagnostic::new(message, span));
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::facts;
    use crate::check::effects::naming;
    use crate::check::effects::test_support::{
        Fixture, effect, effect_of, empty_effects, function_signature, handler_signature,
        identifier, parameter, simple_function, std_module, type_expression, with_statement,
    };
    use crate::check::types::{EffectInstance, Type, TypeArgument};
    use crate::syntax::ast;

    struct World {
        fixture: Fixture,
        http: DefinitionId,
        db: DefinitionId,
        log: DefinitionId,
        fail: DefinitionId,
        api_error: Type,
        customer_id: Type,
    }

    fn world(source: &str) -> World {
        let mut fixture = Fixture::new(source);
        let http = fixture.define_effect("Http", std_module(), Vec::new());
        let db = fixture.define_effect("Db", std_module(), Vec::new());
        let log = fixture.define_effect("Log", std_module(), Vec::new());
        let fail = fixture.define_effect("Fail", std_module(), Vec::new());
        let api_error = fixture.define_sum("ApiError", &[]);
        let customer_id = fixture.define_sum("CustomerId", &[]);
        World {
            fixture,
            http,
            db,
            log,
            fail,
            api_error: Type::Named {
                definition: api_error,
                arguments: Vec::new(),
            },
            customer_id: Type::Named {
                definition: customer_id,
                arguments: Vec::new(),
            },
        }
    }

    fn needs(instances: Vec<EffectInstance>) -> EffectSet {
        EffectSet {
            instances,
            variables: Vec::new(),
        }
    }

    fn resolved(scope: &EffectScope, span: Span, needs: EffectSet) -> ResolvedRequirement {
        ResolvedRequirement {
            span,
            needs,
            variables: scope.variables.clone(),
            available: scope
                .own_providers()
                .iter()
                .map(|provider| ResolvedProvider {
                    provider: provider.clone(),
                    instance: provider.instance.clone(),
                })
                .collect(),
            unavailable: false,
        }
    }

    fn providers(scope: &EffectScope) -> Vec<ResolvedProvider> {
        scope
            .providers
            .iter()
            .map(|provider| ResolvedProvider {
                provider: provider.clone(),
                instance: provider.instance.clone(),
            })
            .collect()
    }

    fn sync_function(world: &mut World) -> DefinitionId {
        let declaration = ast::FunctionDeclaration {
            id: world.fixture.node(),
            name: ast::QualifiedName {
                namespace: None,
                name: identifier("sync", world.fixture.span("sync")),
                span: world.fixture.span("sync"),
            },
            type_parameters: Vec::new(),
            parameters: vec![parameter(&world.fixture, "customer_id", "CustomerId")],
            needs: None,
            result: type_expression("Int", world.fixture.span("Int")),
            body: None,
            span: world.fixture.whole_span(),
        };
        let effects = needs(vec![
            effect(world.http),
            effect(world.db),
            effect_of(world.fail, world.api_error.clone()),
        ]);
        let signature = function_signature(vec![world.customer_id.clone()], effects, Type::Int);
        world.fixture.add_function(declaration, signature)
    }

    fn publish(world: &World) {
        let collected = facts::collect(&world.fixture.program);
        naming::publish(
            &world.fixture.program,
            &world.fixture.environment,
            &collected,
        );
    }

    fn with_application(statement: &ast::Statement) -> (NodeId, Span) {
        match statement {
            ast::Statement::With(with) => (with.handler.id, with.span),
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_missing_effect_names_the_full_corrected_signature() {
        let mut world =
            world("fn sync(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>] -> Int");
        let defined = sync_function(&mut world);
        let declared = needs(vec![
            effect(world.http),
            effect(world.db),
            effect_of(world.fail, world.api_error.clone()),
        ]);
        let scope = EffectScope::new(ScopeOwner::Function(defined), declared);
        let requirement = resolved(
            &scope,
            world.fixture.span("sync"),
            needs(vec![effect(world.log)]),
        );
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            Vec::new(),
        );
        assert_eq!(outcome.diagnostics.len(), 1);
        assert_eq!(
            outcome.diagnostics[0].message,
            "`sync` uses `Log`, which its `needs` doesn't list; write: fn sync(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>, Log] -> Int"
        );
    }

    #[test]
    fn a_satisfied_requirement_marks_the_provider_used_and_records_the_use() {
        let mut world = world("with quiet_log();");
        let log = world.log;
        let application = with_statement(&mut world.fixture, "quiet_log");
        let (application_id, span) = with_application(&application);
        let defined = simple_function(
            &mut world.fixture,
            "report",
            vec![application],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        publish(&world);

        let mut scope = EffectScope::new(ScopeOwner::Function(defined), empty_effects());
        scope.enter_block();
        scope.provide(application_id, effect(log), empty_effects(), span);
        let requirement = resolved(&scope, span, needs(vec![effect(log)]));
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            providers(&scope),
        );
        assert!(outcome.diagnostics.is_empty());
        assert_eq!(outcome.provider_uses.len(), 1);
        assert_eq!(outcome.provider_uses[0].0, application_id);
        assert_eq!(outcome.provider_uses[0].1, vec![span]);
    }

    #[test]
    fn an_unused_handler_names_the_handler_and_its_effect() {
        let mut world = world("with quiet_log();");
        let log = world.log;
        let application = with_statement(&mut world.fixture, "quiet_log");
        let (application_id, span) = with_application(&application);
        let defined = simple_function(
            &mut world.fixture,
            "report",
            vec![application],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        publish(&world);

        let mut scope = EffectScope::new(ScopeOwner::Function(defined), empty_effects());
        scope.enter_block();
        scope.provide(application_id, effect(log), empty_effects(), span);
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            Vec::new(),
            providers(&scope),
        );
        assert_eq!(outcome.diagnostics.len(), 1);
        assert_eq!(
            outcome.diagnostics[0].message,
            "`quiet_log()` provides `Log`, but nothing in its scope uses it"
        );
    }

    #[test]
    fn an_unused_group_names_the_group() {
        let mut world = world("with production();");
        let log = world.log;
        let application = with_statement(&mut world.fixture, "production");
        let (application_id, span) = with_application(&application);
        let defined = simple_function(
            &mut world.fixture,
            "report",
            vec![application],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let group_id = world.fixture.node();
        let group_span = world.fixture.span("production");
        let group = world.fixture.add_group(ast::HandlerGroupDeclaration {
            id: group_id,
            name: identifier("production", group_span),
            parameters: Vec::new(),
            handlers: Vec::new(),
            span: group_span,
        });
        world.fixture.bind("production", group);
        publish(&world);

        let mut scope = EffectScope::new(ScopeOwner::Function(defined), empty_effects());
        scope.enter_block();
        scope.provide(application_id, effect(log), empty_effects(), span);
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            Vec::new(),
            providers(&scope),
        );
        assert_eq!(outcome.diagnostics.len(), 1);
        assert_eq!(
            outcome.diagnostics[0].message,
            "none of the handlers in `production(...)` is used in its scope"
        );
    }

    #[test]
    fn a_finally_block_cannot_fail() {
        let world = world("finally");
        let scope = EffectScope::new(ScopeOwner::HandlerFinally(DefinitionId(0)), empty_effects());
        let requirement = resolved(
            &scope,
            world.fixture.span("finally"),
            needs(vec![effect_of(world.fail, world.api_error.clone())]),
        );
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            Vec::new(),
        );
        assert_eq!(outcome.diagnostics.len(), 1);
        assert_eq!(
            outcome.diagnostics[0].message,
            "a `finally` block can't fail"
        );
    }

    #[test]
    fn a_lambda_infers_every_effect_it_does_not_provide() {
        let mut world = world("x");
        let handler_id = world.fixture.node();
        let span = world.fixture.span("x");
        let handler = world.fixture.add_handler(
            ast::HandlerDeclaration {
                id: handler_id,
                name: identifier("quiet_log", span),
                type_parameters: Vec::new(),
                parameters: Vec::new(),
                needs: None,
                effect: ast::EffectReference {
                    name: identifier("Log", span),
                    arguments: Vec::new(),
                    span,
                },
                body: None,
                span,
            },
            handler_signature(effect(world.log), empty_effects()),
        );
        let mut enclosing = EffectScope::new(ScopeOwner::Function(handler), empty_effects());
        enclosing.enter_block();
        enclosing.provide(
            world.fixture.node(),
            effect(world.log),
            empty_effects(),
            span,
        );
        let mut lambda = EffectScope::for_lambda(ast::NodeId(1), &enclosing);
        lambda.require(
            ast::NodeId(2),
            needs(vec![effect(world.log), effect(world.http)]),
            span,
        );
        let requirement = resolved(
            &lambda,
            span,
            needs(vec![effect(world.log), effect(world.http)]),
        );
        let outcome = lambda.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            providers(&lambda),
        );
        assert!(outcome.diagnostics.is_empty());
        assert_eq!(outcome.inferred.instances.len(), 2);
        assert_eq!(outcome.inferred.instances[0].effect, world.log);
        assert_eq!(outcome.inferred.instances[1].effect, world.http);
    }

    #[test]
    fn a_fail_never_requirement_needs_no_provider() {
        let world = world("call");
        let scope = EffectScope::new(ScopeOwner::Function(DefinitionId(0)), empty_effects());
        let requirement = resolved(
            &scope,
            world.fixture.span("call"),
            needs(vec![effect_of(world.fail, Type::Never)]),
        );
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            Vec::new(),
        );
        assert!(outcome.diagnostics.is_empty());
    }

    #[test]
    fn instance_selection_messages_name_the_effect_and_operation() {
        let mut world = world("Db.invoices_for(customer)");
        let primary = world.fixture.define_sum("Primary", &[]);
        let database = world.fixture.define_effect("Db", std_module(), Vec::new());
        let call_span = world.fixture.span("Db.invoices_for");
        let name_span = world.fixture.span("invoices_for");
        let call_id = world.fixture.node();
        let statement_id = world.fixture.node();
        let expression_id = world.fixture.node();
        let statement = ast::Statement::Expression(ast::ExpressionStatement {
            id: statement_id,
            expression: ast::Expression {
                id: expression_id,
                kind: ast::ExpressionKind::Call {
                    callee: ast::Callee::Qualified {
                        namespace: identifier("Db", call_span),
                        type_arguments: Vec::new(),
                        name: identifier("invoices_for", name_span),
                    },
                    arguments: Vec::new(),
                },
                span: call_span,
            },
            span: call_span,
        });
        simple_function(
            &mut world.fixture,
            "report",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        publish(&world);
        let instance = EffectInstance {
            effect: database,
            arguments: vec![TypeArgument::Type(Type::Named {
                definition: primary,
                arguments: Vec::new(),
            })],
        };
        assert_eq!(
            explicit_type_arguments_message(database, &instance, call_span),
            "the arguments already pick `Db<Primary>`; write `Db.invoices_for(...)`"
        );
        assert_eq!(
            no_instance_message(world.http),
            "no `Http` instance is available here; add one to `needs`"
        );
        assert_eq!(
            several_instances_message(database, call_span),
            "several `Db` instances fit here; write `Db<Type>.invoices_for(...)`"
        );
        let _ = call_id;
    }

    #[test]
    fn an_effect_variable_satisfies_its_own_requirement() {
        let world = world("call");
        let parameter = crate::check::types::TypeParameterId(0);
        let mut declared = EffectSet::default();
        declared
            .variables
            .push(EffectVariable::Parameter(parameter));
        let scope = EffectScope::new(ScopeOwner::Function(DefinitionId(0)), declared);
        let mut required = EffectSet::default();
        required
            .variables
            .push(EffectVariable::Parameter(parameter));
        let requirement = resolved(&scope, world.fixture.span("call"), required);
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            Vec::new(),
        );
        assert!(outcome.diagnostics.is_empty());
        let _ = TypeArgument::Type(Type::Unit);
    }

    fn effect_list(instances: Vec<EffectInstance>) -> TypeArgument {
        TypeArgument::Effects(EffectSet {
            instances,
            variables: Vec::new(),
        })
    }

    #[test]
    fn a_job_that_needs_fewer_effects_fits_a_wider_instance() {
        let mut world = world("Spawn");
        let spawn = world.fixture.define_generic_effect(
            "Spawn",
            std_module(),
            vec![crate::check::types::TypeParameterId(0)],
            Vec::new(),
        );
        let provided = EffectInstance {
            effect: spawn,
            arguments: vec![effect_list(vec![effect(world.db), effect(world.log)])],
        };
        let span = world.fixture.span("Spawn");
        let application = world.fixture.node();
        let mut scope = EffectScope::new(ScopeOwner::Function(DefinitionId(0)), empty_effects());
        scope.enter_block();
        scope.provide(application, provided.clone(), empty_effects(), span);
        let mut inference = Inference::new();
        let selected = scope
            .select_operation(
                &mut inference,
                spawn,
                vec![effect_list(vec![effect(world.log)])],
                0,
                span,
            )
            .expect("the narrower job fits the wider instance");
        assert_eq!(selected, provided);
    }

    #[test]
    fn several_instances_that_include_the_job_are_ambiguous() {
        let mut world = world("Spawn");
        let spawn = world.fixture.define_generic_effect(
            "Spawn",
            std_module(),
            vec![crate::check::types::TypeParameterId(0)],
            Vec::new(),
        );
        let span = world.fixture.span("Spawn");
        let first = world.fixture.node();
        let second = world.fixture.node();
        let mut scope = EffectScope::new(ScopeOwner::Function(DefinitionId(0)), empty_effects());
        scope.enter_block();
        scope.provide(
            first,
            EffectInstance {
                effect: spawn,
                arguments: vec![effect_list(vec![effect(world.db), effect(world.log)])],
            },
            empty_effects(),
            span,
        );
        scope.provide(
            second,
            EffectInstance {
                effect: spawn,
                arguments: vec![effect_list(vec![effect(world.http), effect(world.log)])],
            },
            empty_effects(),
            span,
        );
        let mut inference = Inference::new();
        assert!(
            scope
                .select_operation(
                    &mut inference,
                    spawn,
                    vec![effect_list(vec![effect(world.log)])],
                    0,
                    span,
                )
                .is_err()
        );
    }

    #[test]
    fn a_later_handler_in_the_same_group_satisfies_an_earlier_handlers_need() {
        let mut world = world("with print_log(); with http();");
        let log = world.log;
        let http = world.http;
        let span = world.fixture.span("with");
        let first = world.fixture.node();
        let second = world.fixture.node();
        let mut scope = EffectScope::new(ScopeOwner::Function(DefinitionId(0)), empty_effects());
        scope.enter_block();
        scope.provide(first, effect(log), needs(vec![effect(http)]), span);
        scope.provide(second, effect(http), empty_effects(), span);
        scope.require(world.fixture.node(), needs(vec![effect(log)]), span);
        let outcome = scope.finish(
            &world.fixture.program,
            &world.fixture.environment,
            &Inference::new(),
        );
        assert!(outcome.diagnostics.is_empty());
        assert_eq!(
            outcome.provider_uses,
            vec![(second, vec![span]), (first, vec![span])]
        );
    }

    #[test]
    fn a_machine_reports_a_missing_fail_as_a_forbidden_failure() {
        let world = world("transition");
        let scope = EffectScope::new(
            ScopeOwner::MachineOperation {
                machine: DefinitionId(0),
                operation: crate::syntax::ast::NodeId(0),
            },
            empty_effects(),
        );
        let requirement = resolved(
            &scope,
            world.fixture.span("transition"),
            needs(vec![effect_of(world.fail, world.api_error.clone())]),
        );
        let outcome = scope.report(
            &world.fixture.program,
            &world.fixture.environment,
            vec![requirement],
            Vec::new(),
        );
        assert_eq!(outcome.diagnostics.len(), 1);
        assert_eq!(
            outcome.diagnostics[0].message,
            "a machine's transition can't fail; handle errors inside it and pick the next state"
        );
    }
}
