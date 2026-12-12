use std::collections::HashSet;

use crate::check::program::Environment;
use crate::check::types::{EffectSet, Type, TypeArgument};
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
    check_host_provisions(program, &facts, &mut diagnostics);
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
    if declaration.initial.name.name != "initial"
        || !declaration.initial.parameters.is_empty()
        || declaration.transition.name.name != "transition"
        || declaration.transition.parameters.len() != 2
    {
        diagnostics.push(Diagnostic::new(
            "a machine has exactly two operations: initial() and transition(state, event)",
            declaration.span,
        ));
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
        let Some(TypeArgument::Type(Type::Parameter(parameter))) =
            signature.provides.arguments.first()
        else {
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
    facts: &Facts<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let main = facts::main_node(program);
    for site in &facts.applications {
        if main.is_some() && site.callable == main {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::test_support::{
        Fixture, effect, effect_declaration, effect_of, empty_effects, function_signature,
        function_type, handler_declaration, handler_signature, machine_declaration, operation,
        operation_declaration, project_module, simple_function, std_module, type_expression,
        type_parameter, with_statement,
    };
    use crate::check::program::{MachineSignature, OperationSignature, TypeKind};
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
            arguments: vec![TypeArgument::Type(Type::Parameter(parameter))],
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
}
