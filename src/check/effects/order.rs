use crate::check::program::{BodyResults, Environment};
use crate::check::types::{EffectInstance, EffectSet, TypeArgument, TypeParameterId};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ParsedFile, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast;

use super::facts;
use super::instances;

pub fn check_with_groups(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Diagnostic> {
    let facts = facts::collect(program);
    let mut diagnostics = Vec::new();
    for site in &facts.blocks {
        check_block(
            program,
            environment,
            results,
            site.file,
            site.block,
            &mut diagnostics,
        );
    }
    for site in &facts.with_lists {
        let applications: Vec<&ast::HandlerApplication> = site.handlers.iter().collect();
        check_list(
            program,
            environment,
            results,
            site.file,
            &applications,
            site.span,
            &mut diagnostics,
        );
    }
    for site in &facts.groups {
        let applications: Vec<&ast::HandlerApplication> = site.group.handlers.iter().collect();
        check_list(
            program,
            environment,
            results,
            site.file,
            &applications,
            site.group.span,
            &mut diagnostics,
        );
    }
    diagnostics
}

fn check_block(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    file: &ParsedFile,
    block: &ast::Block,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let statements = &block.statements;
    let mut position = 0;
    while position < statements.len() {
        if !matches!(statements[position], ast::Statement::With(_)) {
            position += 1;
            continue;
        }
        let start = position;
        while position < statements.len() && matches!(statements[position], ast::Statement::With(_))
        {
            position += 1;
        }
        let run = &statements[start..position];
        let applications: Vec<&ast::HandlerApplication> = run
            .iter()
            .filter_map(|statement| match statement {
                ast::Statement::With(with) => Some(&with.handler),
                _ => None,
            })
            .collect();
        let span = facts::statement_span(&run[0]).to(facts::statement_span(&run[run.len() - 1]));
        check_list(
            program,
            environment,
            results,
            file,
            &applications,
            span,
            diagnostics,
        );
        check_placement(results, run, statements.get(position), span, diagnostics);
    }
}

struct Expanded<'a> {
    application: &'a ast::HandlerApplication,
    provided: Option<EffectInstance>,
    needs: EffectSet,
}

fn check_list(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    file: &ParsedFile,
    applications: &[&ast::HandlerApplication],
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let expanded: Vec<Expanded<'_>> = applications
        .iter()
        .flat_map(|application| expand(program, environment, results, file, application))
        .collect();
    if expanded.len() < 2 {
        return;
    }
    let expected = expected_order(program, environment, &expanded);
    let actual: Vec<usize> = (0..expanded.len()).collect();
    if expected != actual {
        let order: Vec<String> = expected
            .iter()
            .map(|index| application_text(program, expanded[*index].application))
            .collect();
        diagnostics.push(Diagnostic::new(
            format!(
                "handlers in this group must be in the order: {}",
                order.join(", ")
            ),
            span,
        ));
    }
}

fn application_text(program: &ResolvedProgram, application: &ast::HandlerApplication) -> String {
    let mut text = application.handler.name.clone();
    if !application.type_arguments.is_empty() {
        let arguments: Vec<String> = application
            .type_arguments
            .iter()
            .map(|argument| match argument {
                ast::TypeArgumentExpression::Type(expression) => {
                    facts::span_text(program, expression.span)
                }
                ast::TypeArgumentExpression::Effects(_, span) => facts::span_text(program, *span),
            })
            .collect();
        text.push('<');
        text.push_str(&arguments.join(", "));
        text.push('>');
    }
    text.push('(');
    text.push_str(&facts::application_arguments_text(program, application));
    text.push(')');
    text
}

fn expand<'a>(
    program: &'a ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    file: &'a ParsedFile,
    application: &'a ast::HandlerApplication,
) -> Vec<Expanded<'a>> {
    let Some(definition) = file.scope.values.get(&application.handler.name).copied() else {
        return Vec::new();
    };
    if let Some((group_file, group)) = facts::handler_group(program, definition) {
        return group
            .handlers
            .iter()
            .flat_map(|member| expand(program, environment, results, group_file, member))
            .collect();
    }
    vec![Expanded {
        application,
        provided: results
            .provides
            .get(&application.id)
            .and_then(|provide| provide.instance.clone()),
        needs: handler_needs(environment, results, definition, application),
    }]
}

fn handler_needs(
    environment: &Environment,
    results: &BodyResults,
    definition: DefinitionId,
    application: &ast::HandlerApplication,
) -> EffectSet {
    let (type_parameters, effects) = match (
        environment.handlers.get(&definition),
        environment.machines.get(&definition),
    ) {
        (Some(signature), _) => (&signature.type_parameters, &signature.effects),
        (None, Some(signature)) => (&signature.type_parameters, &signature.effects),
        (None, None) => return EffectSet::default(),
    };
    if type_parameters.is_empty() {
        return effects.clone();
    }
    let Some(arguments) = results.instantiations.get(&application.id) else {
        return effects.clone();
    };
    let substitution: Vec<(TypeParameterId, TypeArgument)> = type_parameters
        .iter()
        .copied()
        .zip(arguments.iter().cloned())
        .collect();
    instances::substitute_effects(effects, &substitution)
}

fn expected_order(
    program: &ResolvedProgram,
    environment: &Environment,
    expanded: &[Expanded<'_>],
) -> Vec<usize> {
    let names = environment.names(program);
    let texts: Vec<String> = expanded
        .iter()
        .map(|entry| match &entry.provided {
            Some(instance) => names.display_instance(instance),
            None => entry.application.handler.name.clone(),
        })
        .collect();
    let mut prerequisites: Vec<Vec<usize>> = vec![Vec::new(); expanded.len()];
    for (index, entry) in expanded.iter().enumerate() {
        for needed in &entry.needs.instances {
            for (other, candidate) in expanded.iter().enumerate() {
                if other == index {
                    continue;
                }
                let provides = candidate
                    .provided
                    .as_ref()
                    .is_some_and(|provided| instances::instances_equal(provided, needed));
                if provides && !prerequisites[index].contains(&other) {
                    prerequisites[index].push(other);
                }
            }
        }
    }
    let mut remaining: Vec<usize> = (0..expanded.len()).collect();
    let mut order: Vec<usize> = Vec::new();
    while !remaining.is_empty() {
        let ready: Vec<usize> = remaining
            .iter()
            .copied()
            .filter(|index| {
                prerequisites[*index]
                    .iter()
                    .all(|required| order.contains(required))
            })
            .collect();
        let next = if ready.is_empty() {
            smallest(&remaining, &texts)
        } else {
            smallest(&ready, &texts)
        };
        remaining.retain(|index| *index != next);
        order.push(next);
    }
    order
}

fn smallest(candidates: &[usize], texts: &[String]) -> usize {
    *candidates
        .iter()
        .min_by(|first, second| texts[**first].cmp(&texts[**second]).then(first.cmp(second)))
        .unwrap()
}

fn check_placement(
    results: &BodyResults,
    run: &[ast::Statement],
    next: Option<&ast::Statement>,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut uses: Vec<Span> = Vec::new();
    for statement in run {
        if let ast::Statement::With(with) = statement
            && let Some(spans) = results.provider_uses.get(&with.handler.id)
        {
            uses.extend(spans.iter().copied());
        }
    }
    let Some(first_use) = uses
        .iter()
        .filter(|use_span| {
            !run.iter()
                .any(|statement| contains(facts::statement_span(statement), **use_span))
        })
        .min_by_key(|span| (span.file, span.start))
    else {
        return;
    };
    let placed =
        next.is_some_and(|statement| contains(facts::statement_span(statement), *first_use));
    if !placed {
        diagnostics.push(Diagnostic::new(
            "these `with` lines must sit directly above the first line that uses them",
            span,
        ));
    }
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::test_support::{
        Fixture, effect, empty_effects, function_signature, handler_declaration, handler_signature,
        simple_function, std_module, with_statement,
    };
    use crate::check::program::Provide;
    use crate::check::types::Type;
    use crate::syntax::ast;

    struct World {
        fixture: Fixture,
        log: DefinitionId,
        clock: DefinitionId,
        http: DefinitionId,
        results: BodyResults,
    }

    fn world(source: &str) -> World {
        let mut fixture = Fixture::new(source);
        let log = fixture.define_effect("Log", std_module(), Vec::new());
        let clock = fixture.define_effect("Clock", std_module(), Vec::new());
        let http = fixture.define_effect("Http", std_module(), Vec::new());
        World {
            fixture,
            log,
            clock,
            http,
            results: BodyResults::default(),
        }
    }

    fn add_handler(
        world: &mut World,
        name: &str,
        provides: DefinitionId,
        needs: Option<DefinitionId>,
    ) -> DefinitionId {
        let declaration = handler_declaration(&mut world.fixture, name, "Log", Vec::new());
        let mut effects = EffectSet::default();
        if let Some(needed) = needs {
            effects.instances.push(effect(needed));
        }
        world
            .fixture
            .add_handler(declaration, handler_signature(effect(provides), effects))
    }

    fn provide(
        world: &mut World,
        application: &ast::HandlerApplication,
        handler: DefinitionId,
        instance: DefinitionId,
    ) {
        world.results.provides.insert(
            application.id,
            Provide {
                handler,
                instance: Some(effect(instance)),
                available: None,
            },
        );
    }

    fn application_of(statement: &ast::Statement) -> &ast::HandlerApplication {
        match statement {
            ast::Statement::With(with) => &with.handler,
            _ => unreachable!(),
        }
    }

    #[test]
    fn handlers_are_ordered_by_provided_instance_text() {
        let mut world = world("with print_log(); with terminal();");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let statements = vec![
            with_statement(&mut world.fixture, "print_log"),
            with_statement(&mut world.fixture, "terminal"),
        ];
        provide(&mut world, application_of(&statements[0]), print_log, log);
        provide(&mut world, application_of(&statements[1]), terminal, clock);
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "handlers in this group must be in the order: terminal(), print_log()"
        );
    }

    #[test]
    fn handlers_in_the_right_order_are_fine() {
        let mut world = world("with terminal(); with print_log();");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let statements = vec![
            with_statement(&mut world.fixture, "terminal"),
            with_statement(&mut world.fixture, "print_log"),
        ];
        provide(&mut world, application_of(&statements[0]), terminal, clock);
        provide(&mut world, application_of(&statements[1]), print_log, log);
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn a_handler_comes_after_the_handler_it_needs() {
        let mut world = world("with retrying(); with print_log();");
        let log = world.log;
        let http = world.http;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let retrying = add_handler(&mut world, "retrying", http, Some(log));
        let statements = vec![
            with_statement(&mut world.fixture, "retrying"),
            with_statement(&mut world.fixture, "print_log"),
        ];
        provide(&mut world, application_of(&statements[0]), retrying, http);
        provide(&mut world, application_of(&statements[1]), print_log, log);
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "handlers in this group must be in the order: print_log(), retrying()"
        );
    }

    fn handler_application(fixture: &mut Fixture, name: &str) -> ast::HandlerApplication {
        crate::check::effects::test_support::handler_application(fixture, name, Vec::new())
    }

    #[test]
    fn a_with_list_is_ordered_like_a_group_of_lines() {
        let mut world = world("with print_log(), terminal() { }");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let print_application = handler_application(&mut world.fixture, "print_log");
        let terminal_application = handler_application(&mut world.fixture, "terminal");
        provide(&mut world, &print_application, print_log, log);
        provide(&mut world, &terminal_application, terminal, clock);
        let body = ast::Block {
            id: world.fixture.node(),
            statements: Vec::new(),
            span: world.fixture.span("with"),
        };
        let statement = ast::Statement::Expression(ast::ExpressionStatement {
            id: world.fixture.node(),
            expression: ast::Expression {
                id: world.fixture.node(),
                kind: ast::ExpressionKind::With {
                    handlers: vec![print_application, terminal_application],
                    body,
                },
                span: world.fixture.span("with"),
            },
            span: world.fixture.span("with"),
        });
        simple_function(
            &mut world.fixture,
            "report",
            vec![statement],
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "handlers in this group must be in the order: terminal(), print_log()"
        );
    }

    #[test]
    fn the_order_message_shows_written_type_arguments() {
        let mut world = world("with print_log(); with fixed_db<Primary>();");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let fixed_db = add_handler(&mut world, "fixed_db", clock, None);
        let print_application = handler_application(&mut world.fixture, "print_log");
        let mut fixed_application = handler_application(&mut world.fixture, "fixed_db");
        fixed_application
            .type_arguments
            .push(ast::TypeArgumentExpression::Type(
                crate::check::effects::test_support::type_expression(
                    "Primary",
                    world.fixture.span("Primary"),
                ),
            ));
        provide(&mut world, &print_application, print_log, log);
        provide(&mut world, &fixed_application, fixed_db, clock);
        let span = world.fixture.span("with");
        let statements = vec![
            ast::Statement::With(ast::WithStatement {
                id: world.fixture.node(),
                handler: print_application,
                span,
            }),
            ast::Statement::With(ast::WithStatement {
                id: world.fixture.node(),
                handler: fixed_application,
                span,
            }),
        ];
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "handlers in this group must be in the order: fixed_db<Primary>(), print_log()"
        );
    }

    #[test]
    fn a_handler_group_declaration_is_ordered() {
        let mut world = world("handlers production { print_log(), terminal() }");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let print_application = handler_application(&mut world.fixture, "print_log");
        let terminal_application = handler_application(&mut world.fixture, "terminal");
        provide(&mut world, &print_application, print_log, log);
        provide(&mut world, &terminal_application, terminal, clock);
        let group_id = world.fixture.node();
        let span = world.fixture.span("production");
        world.fixture.add_group(ast::HandlerGroupDeclaration {
            id: group_id,
            name: crate::check::effects::test_support::identifier("production", span),
            parameters: Vec::new(),
            handlers: vec![print_application, terminal_application],
            span,
        });
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "handlers in this group must be in the order: terminal(), print_log()"
        );
    }

    #[test]
    fn a_group_of_with_lines_sits_above_its_first_use() {
        let mut world = world("with terminal();with print_log();Log.write();");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let use_span = world.fixture.span("Log.write");
        let statements = vec![
            with_statement(&mut world.fixture, "terminal"),
            with_statement(&mut world.fixture, "print_log"),
            ast::Statement::Expression(ast::ExpressionStatement {
                id: world.fixture.node(),
                expression: ast::Expression {
                    id: world.fixture.node(),
                    kind: ast::ExpressionKind::Unit,
                    span: use_span,
                },
                span: use_span,
            }),
        ];
        provide(&mut world, application_of(&statements[0]), terminal, clock);
        provide(&mut world, application_of(&statements[1]), print_log, log);
        world
            .results
            .provider_uses
            .insert(application_of(&statements[1]).id, vec![use_span]);
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn a_group_of_with_lines_must_sit_above_the_use() {
        let mut world = world("with terminal();with print_log();let value = 0i;Log.write();");
        let log = world.log;
        let clock = world.clock;
        let print_log = add_handler(&mut world, "print_log", log, None);
        let terminal = add_handler(&mut world, "terminal", clock, None);
        let binding_span = world.fixture.span("let value = 0i");
        let use_span = world.fixture.span("Log.write");
        let statements = vec![
            with_statement(&mut world.fixture, "terminal"),
            with_statement(&mut world.fixture, "print_log"),
            ast::Statement::Expression(ast::ExpressionStatement {
                id: world.fixture.node(),
                expression: ast::Expression {
                    id: world.fixture.node(),
                    kind: ast::ExpressionKind::Unit,
                    span: binding_span,
                },
                span: binding_span,
            }),
        ];
        provide(&mut world, application_of(&statements[0]), terminal, clock);
        provide(&mut world, application_of(&statements[1]), print_log, log);
        world
            .results
            .provider_uses
            .insert(application_of(&statements[1]).id, vec![use_span]);
        simple_function(
            &mut world.fixture,
            "report",
            statements,
            function_signature(Vec::new(), empty_effects(), Type::Unit),
        );
        let diagnostics = check_with_groups(
            &world.fixture.program,
            &world.fixture.environment,
            &world.results,
        );
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.message
            == "these `with` lines must sit directly above the first line that uses them"));
    }
}
