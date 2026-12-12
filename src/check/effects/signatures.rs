use crate::check::program::Environment;
use crate::check::types::{EffectSet, Type, TypeNames};
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::syntax::ast;

use super::facts;
use super::instances::instances_equal;
use super::scope::ScopeOwner;

fn owner_definition(owner: ScopeOwner) -> Option<DefinitionId> {
    match owner {
        ScopeOwner::Function(definition) => Some(definition),
        ScopeOwner::HandlerSetup(definition)
        | ScopeOwner::HandlerOperation {
            handler: definition,
            ..
        }
        | ScopeOwner::HandlerFinally(definition) => Some(definition),
        ScopeOwner::MachineOperation { machine, .. } => Some(machine),
        ScopeOwner::Lambda(_) => None,
    }
}

pub(crate) fn owner_name(program: &ResolvedProgram, owner: ScopeOwner) -> Option<String> {
    let definition = owner_definition(owner)?;
    Some(match owner {
        ScopeOwner::Function(definition) => match facts::function(program, definition) {
            Some((_, declaration)) => written_function_name(declaration),
            None => program.definition(definition).name.clone(),
        },
        _ => program.definition(definition).name.clone(),
    })
}

fn written_function_name(declaration: &ast::FunctionDeclaration) -> String {
    match &declaration.name.namespace {
        Some(namespace) => format!("{}.{}", namespace.name, declaration.name.name.name),
        None => declaration.name.name.name.clone(),
    }
}

fn type_parameters_text(program: &ResolvedProgram, parameters: &[ast::TypeParameter]) -> String {
    if parameters.is_empty() {
        return String::new();
    }
    let written: Vec<String> = parameters
        .iter()
        .map(|parameter| type_parameter_text(program, parameter))
        .collect();
    format!("<{}>", written.join(", "))
}

fn type_parameter_text(program: &ResolvedProgram, parameter: &ast::TypeParameter) -> String {
    let name = &parameter.name.name;
    match &parameter.constraint {
        None => name.clone(),
        Some(ast::ConstraintExpression::Named(constraint)) => {
            format!("{name}: {}", constraint.name)
        }
        Some(ast::ConstraintExpression::Shape(fields)) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|field| {
                    format!(
                        "{}: {}",
                        field.name.name,
                        facts::span_text(program, field.field_type.span)
                    )
                })
                .collect();
            format!("{name}: {{ {} }}", fields.join(", "))
        }
    }
}

fn parameters_text(
    program: &ResolvedProgram,
    parameters: &[ast::Parameter],
    signature: &[Type],
    names: &TypeNames<'_>,
) -> String {
    parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| {
            let pattern = facts::span_text(program, parameter.pattern.span);
            let pattern = if pattern.is_empty() {
                "_".to_string()
            } else {
                pattern
            };
            let written = facts::span_text(program, parameter.parameter_type.span);
            let parameter_type = if written.is_empty() {
                signature
                    .get(index)
                    .map(|value| names.display(value))
                    .unwrap_or_else(|| "_".to_string())
            } else {
                written
            };
            format!("{pattern}: {parameter_type}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn needs_text(
    program: &ResolvedProgram,
    needs: Option<&ast::Needs>,
    declared: &EffectSet,
    missing: &EffectSet,
    names: &TypeNames<'_>,
) -> String {
    let Some(needs) = needs else {
        return names.display_effects(&combined_needs(declared, missing));
    };
    if missing.is_empty() {
        return names.display_effects(declared);
    }
    let written: Vec<String> = needs
        .effects
        .iter()
        .map(|reference| facts::span_text(program, reference.span))
        .collect();
    let extra = names.display_effects(missing);
    let extra = extra.trim_start_matches('[').trim_end_matches(']');
    if written.is_empty() {
        format!("[{extra}]")
    } else {
        format!("[{}, {extra}]", written.join(", "))
    }
}

fn combined_needs(declared: &EffectSet, missing: &EffectSet) -> EffectSet {
    let mut combined = declared.clone();
    for instance in &missing.instances {
        if !combined
            .instances
            .iter()
            .any(|other| instances_equal(other, instance))
        {
            combined.instances.push(instance.clone());
        }
    }
    for variable in &missing.variables {
        if !combined.variables.contains(variable) {
            combined.variables.push(*variable);
        }
    }
    combined
}

pub(crate) fn corrected_signature(
    program: &ResolvedProgram,
    environment: &Environment,
    owner: ScopeOwner,
    missing: &EffectSet,
) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let definition = owner_definition(owner)?;
    let names = environment.names(program);
    match owner {
        ScopeOwner::Function(_) => {
            let (_, declaration) = facts::function(program, definition)?;
            let signature = environment.functions.get(&definition)?;
            let type_parameters = type_parameters_text(program, &declaration.type_parameters);
            let parameters = parameters_text(
                program,
                &declaration.parameters,
                &signature.parameters,
                &names,
            );
            let needs = needs_text(
                program,
                declaration.needs.as_ref(),
                &signature.effects,
                missing,
                &names,
            );
            let result = written_or_display(program, declaration.result.span, || {
                names.display(&signature.result)
            });
            Some(format!(
                "fn {}{type_parameters}({parameters}) needs {needs} -> {result}",
                written_function_name(declaration)
            ))
        }
        ScopeOwner::HandlerSetup(_)
        | ScopeOwner::HandlerOperation { .. }
        | ScopeOwner::HandlerFinally(_) => {
            let (_, declaration) = facts::handler(program, definition)?;
            let signature = environment.handlers.get(&definition)?;
            let type_parameters = type_parameters_text(program, &declaration.type_parameters);
            let parameters = parameters_text(
                program,
                &declaration.parameters,
                &signature.parameters,
                &names,
            );
            let needs = needs_text(
                program,
                declaration.needs.as_ref(),
                &signature.effects,
                missing,
                &names,
            );
            let effect = written_or_display(program, declaration.effect.span, || {
                names.display_instance(&signature.provides)
            });
            Some(format!(
                "handler {}{type_parameters}({parameters}) needs {needs} -> {effect}",
                declaration.name.name
            ))
        }
        ScopeOwner::MachineOperation { .. } => {
            let (_, declaration) = facts::machine(program, definition)?;
            let signature = environment.machines.get(&definition)?;
            let type_parameters = type_parameters_text(program, &declaration.type_parameters);
            let parameters = parameters_text(
                program,
                &declaration.parameters,
                &signature.parameters,
                &names,
            );
            let needs = needs_text(
                program,
                declaration.needs.as_ref(),
                &signature.effects,
                missing,
                &names,
            );
            let effect = written_or_display(program, declaration.machine.span, || {
                names.display_instance(&signature.provides)
            });
            Some(format!(
                "machine {}{type_parameters}({parameters}) needs {needs} -> {effect}",
                declaration.name.name
            ))
        }
        ScopeOwner::Lambda(_) => None,
    }
}

fn written_or_display(
    program: &ResolvedProgram,
    span: crate::span::Span,
    fallback: impl FnOnce() -> String,
) -> String {
    let written = facts::span_text(program, span);
    if written.is_empty() {
        fallback()
    } else {
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::test_support::{
        Fixture, effect, effect_of, empty_effects, function_signature, handler_signature,
        identifier, machine_signature, parameter, std_module, type_expression,
    };
    use crate::check::types::{EffectInstance, EffectSet, Type, TypeArgument};
    use crate::syntax::ast;

    struct World {
        fixture: Fixture,
        http: DefinitionId,
        db: DefinitionId,
        log: DefinitionId,
        clock: DefinitionId,
        fail: DefinitionId,
        task: DefinitionId,
        machine: DefinitionId,
        api_error: DefinitionId,
        customer_id: DefinitionId,
        count_event: DefinitionId,
    }

    fn world(source: &str) -> World {
        let mut fixture = Fixture::new(source);
        let http = fixture.define_effect("Http", std_module(), Vec::new());
        let db = fixture.define_effect("Db", std_module(), Vec::new());
        let log = fixture.define_effect("Log", std_module(), Vec::new());
        let clock = fixture.define_effect("Clock", std_module(), Vec::new());
        let fail = fixture.define_effect("Fail", std_module(), Vec::new());
        let task = fixture.define_effect("Task", std_module(), Vec::new());
        let machine = fixture.define_effect("Machine", std_module(), Vec::new());
        let api_error = fixture.define_sum("ApiError", &[]);
        let customer_id = fixture.define_sum("CustomerId", &[]);
        let count_event = fixture.define_sum("CountEvent", &[]);
        World {
            fixture,
            http,
            db,
            log,
            clock,
            fail,
            task,
            machine,
            api_error,
            customer_id,
            count_event,
        }
    }

    fn named(definition: DefinitionId) -> Type {
        Type::Named {
            definition,
            arguments: Vec::new(),
        }
    }

    fn single(instance: EffectInstance) -> EffectSet {
        EffectSet {
            instances: vec![instance],
            variables: Vec::new(),
        }
    }

    #[test]
    fn a_function_signature_gains_the_missing_effect() {
        let mut world =
            world("fn sync(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>] -> Int");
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
        let effects = EffectSet {
            instances: vec![
                effect(world.http),
                effect(world.db),
                effect_of(world.fail, named(world.api_error)),
            ],
            variables: Vec::new(),
        };
        let defined = world.fixture.add_function(
            declaration,
            function_signature(vec![named(world.customer_id)], effects, Type::Int),
        );
        let missing = single(effect(world.log));
        let text = corrected_signature(
            &world.fixture.program,
            &world.fixture.environment,
            ScopeOwner::Function(defined),
            &missing,
        )
        .unwrap();
        assert_eq!(
            text,
            "fn sync(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>, Log] -> Int"
        );
    }

    #[test]
    fn a_handler_signature_gains_the_missing_effect() {
        let mut world = world("handler retrying_http(pause: Duration) needs [Log] -> Http");
        let effect_span = world.fixture.span("Http");
        let declaration = ast::HandlerDeclaration {
            id: world.fixture.node(),
            name: identifier("retrying_http", world.fixture.span("retrying_http")),
            type_parameters: Vec::new(),
            parameters: vec![parameter(&world.fixture, "pause", "Duration")],
            needs: None,
            effect: ast::EffectReference {
                name: identifier("Http", effect_span),
                arguments: Vec::new(),
                span: effect_span,
            },
            body: None,
            span: world.fixture.whole_span(),
        };
        let defined = world.fixture.add_handler(
            declaration,
            handler_signature(effect(world.http), single(effect(world.log))),
        );
        let missing = single(effect(world.clock));
        let text = corrected_signature(
            &world.fixture.program,
            &world.fixture.environment,
            ScopeOwner::HandlerOperation {
                handler: defined,
                operation: ast::NodeId(0),
            },
            &missing,
        )
        .unwrap();
        assert_eq!(
            text,
            "handler retrying_http(pause: Duration) needs [Log, Clock] -> Http"
        );
    }

    #[test]
    fn a_machine_signature_gains_the_missing_effect() {
        let mut world = world("machine counter() needs [Task] -> Machine<Int, CountEvent>");
        let machine_span = world.fixture.span("Machine<Int, CountEvent>");
        let declaration = ast::MachineDeclaration {
            id: world.fixture.node(),
            name: identifier("counter", world.fixture.span("counter")),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            machine: ast::EffectReference {
                name: identifier("Machine", machine_span),
                arguments: Vec::new(),
                span: machine_span,
            },
            initial: ast::MachineOperation {
                id: ast::NodeId(0),
                name: identifier("initial", machine_span),
                parameters: Vec::new(),
                body: ast::Block {
                    id: ast::NodeId(0),
                    statements: Vec::new(),
                    span: machine_span,
                },
                span: machine_span,
            },
            transition: ast::MachineOperation {
                id: ast::NodeId(0),
                name: identifier("transition", machine_span),
                parameters: Vec::new(),
                body: ast::Block {
                    id: ast::NodeId(0),
                    statements: Vec::new(),
                    span: machine_span,
                },
                span: machine_span,
            },
            span: world.fixture.whole_span(),
        };
        let provides = EffectInstance {
            effect: world.machine,
            arguments: vec![
                TypeArgument::Type(Type::Int),
                TypeArgument::Type(named(world.count_event)),
            ],
        };
        let defined = world.fixture.add_machine(
            declaration,
            machine_signature(provides, single(effect(world.task))),
        );
        let missing = single(effect(world.log));
        let text = corrected_signature(
            &world.fixture.program,
            &world.fixture.environment,
            ScopeOwner::MachineOperation {
                machine: defined,
                operation: ast::NodeId(0),
            },
            &missing,
        )
        .unwrap();
        assert_eq!(
            text,
            "machine counter() needs [Task, Log] -> Machine<Int, CountEvent>"
        );
    }

    #[test]
    fn a_type_parameter_keeps_its_constraint() {
        let mut world = world("fn run<R: Effects>(action: () -> Unit) needs [Log] -> Unit");
        let type_parameter_id = world.fixture.node();
        let constraint_span = world.fixture.span("Effects");
        let declaration = ast::FunctionDeclaration {
            id: world.fixture.node(),
            name: ast::QualifiedName {
                namespace: None,
                name: identifier("run", world.fixture.span("run")),
                span: world.fixture.span("run"),
            },
            type_parameters: vec![ast::TypeParameter {
                id: type_parameter_id,
                name: identifier("R", world.fixture.span("R")),
                constraint: Some(ast::ConstraintExpression::Named(identifier(
                    "Effects",
                    constraint_span,
                ))),
                span: constraint_span,
            }],
            parameters: vec![ast::Parameter {
                id: world.fixture.node(),
                pattern: crate::check::effects::test_support::binding_pattern(
                    "action",
                    world.fixture.span("action"),
                ),
                parameter_type: ast::TypeExpression {
                    kind: ast::TypeExpressionKind::Function(ast::FunctionTypeExpression {
                        parameters: Vec::new(),
                        needs: None,
                        result: Box::new(type_expression("Unit", world.fixture.span("Unit"))),
                        span: world.fixture.span("() -> Unit"),
                    }),
                    span: world.fixture.span("() -> Unit"),
                },
                span: world.fixture.span("action"),
            }],
            needs: None,
            result: type_expression("Unit", world.fixture.span("Unit")),
            body: None,
            span: world.fixture.whole_span(),
        };
        let action_type = crate::check::effects::test_support::function_type(
            Vec::new(),
            empty_effects(),
            Type::Unit,
        );
        let defined = world.fixture.add_function(
            declaration,
            function_signature(vec![action_type], single(effect(world.log)), Type::Unit),
        );
        let missing = single(effect(world.http));
        let text = corrected_signature(
            &world.fixture.program,
            &world.fixture.environment,
            ScopeOwner::Function(defined),
            &missing,
        )
        .unwrap();
        assert_eq!(
            text,
            "fn run<R: Effects>(action: () -> Unit) needs [Log, Http] -> Unit"
        );
    }

    #[test]
    fn a_written_needs_entry_stays_written() {
        let world = world("type alias AppEffects = [Db]; needs [AppEffects]");
        let span = world.fixture.span("AppEffects");
        let needs = ast::Needs {
            effects: vec![ast::EffectReference {
                name: identifier("AppEffects", span),
                arguments: Vec::new(),
                span,
            }],
            span,
        };
        let names = world.fixture.environment.names(&world.fixture.program);
        let text = needs_text(
            &world.fixture.program,
            Some(&needs),
            &single(effect(world.db)),
            &single(effect(world.log)),
            &names,
        );
        assert_eq!(text, "[AppEffects, Log]");
    }

    #[test]
    fn no_missing_effect_needs_no_signature() {
        let world = world("fn pure() -> Int");
        assert!(
            corrected_signature(
                &world.fixture.program,
                &world.fixture.environment,
                ScopeOwner::Function(DefinitionId(0)),
                &empty_effects(),
            )
            .is_none()
        );
    }
}
