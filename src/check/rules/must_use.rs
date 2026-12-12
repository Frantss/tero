use crate::check::program::BodyResults;
use crate::check::types::{EffectSet, Type, TypeArgument};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use crate::syntax::ast::{
    Block, Body, Element, Expression, ExpressionKind, FieldInitializer, HandlerApplication, Item,
    MapElement, MatchArm, Statement, StringPart,
};

pub fn check_must_use(program: &ResolvedProgram, results: &BodyResults) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            check_item(item, program, results, &mut diagnostics);
        }
    }
    diagnostics
}

fn check_item(
    item: &Item,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        Item::Import(_)
        | Item::Layer(_)
        | Item::Layers(_)
        | Item::Export(_)
        | Item::Type(_)
        | Item::TypeAlias(_)
        | Item::Effect(_) => {}
        Item::Function(declaration) => {
            if let Some(body) = &declaration.body {
                check_block(body, program, results, diagnostics);
            }
        }
        Item::Handler(declaration) => {
            let Some(body) = &declaration.body else {
                return;
            };
            for statement in &body.setup {
                check_expression(&statement.value, program, results, diagnostics);
            }
            for operation in &body.operations {
                check_block(&operation.body, program, results, diagnostics);
            }
            if let Some(finally) = &body.finally {
                check_block(&finally.body, program, results, diagnostics);
            }
        }
        Item::HandlerGroup(declaration) => {
            for application in &declaration.handlers {
                check_handler_application(application, program, results, diagnostics);
            }
        }
        Item::Machine(declaration) => {
            check_block(&declaration.initial.body, program, results, diagnostics);
            check_block(&declaration.transition.body, program, results, diagnostics);
        }
    }
}

fn check_handler_application(
    application: &HandlerApplication,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for argument in &application.arguments {
        check_expression(argument, program, results, diagnostics);
    }
}

fn check_block(
    block: &Block,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => {
                check_expression(&statement.value, program, results, diagnostics)
            }
            Statement::With(statement) => {
                check_handler_application(&statement.handler, program, results, diagnostics)
            }
            Statement::Return(statement) => {
                check_expression(&statement.value, program, results, diagnostics)
            }
            Statement::Expression(statement) => {
                if let Some(value) = results.types.get(&statement.expression.id)
                    && !matches!(value, Type::Unit | Type::Never | Type::Variable(_))
                {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "unused value of type {}; bind it with `let _ = ...` or make the line return Unit",
                            display_type(program, value)
                        ),
                        statement.expression.span,
                    ));
                }
                check_expression(&statement.expression, program, results, diagnostics);
            }
        }
    }
}

fn check_body(
    body: &Body,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match body {
        Body::Expression(expression) => check_expression(expression, program, results, diagnostics),
        Body::Block(block) => check_block(block, program, results, diagnostics),
    }
}

fn check_match_arm(
    arm: &MatchArm,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(guard) = &arm.guard {
        check_expression(guard, program, results, diagnostics);
    }
    check_body(&arm.body, program, results, diagnostics);
}

fn check_expression(
    expression: &Expression,
    program: &ResolvedProgram,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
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
                if let StringPart::Interpolation(value) = part {
                    check_expression(value, program, results, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => {
            check_expression(record, program, results, diagnostics)
        }
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_expression(argument, program, results, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    FieldInitializer::Field { value, .. } | FieldInitializer::Spread(value) => {
                        check_expression(value, program, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    Element::Item(value) | Element::Spread(value) => {
                        check_expression(value, program, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    MapElement::Entry { key, value } => {
                        check_expression(key, program, results, diagnostics);
                        check_expression(value, program, results, diagnostics);
                    }
                    MapElement::Spread(value) => {
                        check_expression(value, program, results, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => {
            check_expression(operand, program, results, diagnostics)
        }
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, program, results, diagnostics);
            check_expression(right, program, results, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            check_expression(head, program, results, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_expression(argument, program, results, diagnostics);
                }
            }
        }
        ExpressionKind::Lambda(lambda) => check_body(&lambda.body, program, results, diagnostics),
        ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                check_expression(scrutinee, program, results, diagnostics);
            }
            for arm in arms {
                check_match_arm(arm, program, results, diagnostics);
            }
        }
        ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                check_handler_application(handler, program, results, diagnostics);
            }
            check_block(body, program, results, diagnostics);
        }
        ExpressionKind::Abort(value) => check_expression(value, program, results, diagnostics),
        ExpressionKind::Then { state, action } => {
            check_expression(state, program, results, diagnostics);
            check_expression(action, program, results, diagnostics);
        }
    }
}

fn display_type(program: &ResolvedProgram, value: &Type) -> String {
    match value {
        Type::Bool => "Bool".to_string(),
        Type::Int => "Int".to_string(),
        Type::Float => "Float".to_string(),
        Type::Decimal => "Decimal".to_string(),
        Type::String => "String".to_string(),
        Type::Unit => "Unit".to_string(),
        Type::Never => "Never".to_string(),
        Type::NonZero(inner) => format!("NonZero<{}>", display_type(program, inner)),
        Type::Array(inner) => format!("Array<{}>", display_type(program, inner)),
        Type::Map(key, item) => format!(
            "Map<{}, {}>",
            display_type(program, key),
            display_type(program, item)
        ),
        Type::Set(inner) => format!("Set<{}>", display_type(program, inner)),
        Type::Named {
            definition,
            arguments,
        } => {
            let name = program
                .definitions
                .get(definition.0 as usize)
                .map_or_else(|| "_".to_string(), |definition| definition.name.clone());
            display_arguments(program, name, arguments)
        }
        Type::AnonymousRecord(fields) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|(name, field_type)| format!("{name}: {}", display_type(program, field_type)))
                .collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Type::Function(function) => {
            let parameters: Vec<String> = function
                .parameters
                .iter()
                .map(|parameter| display_type(program, parameter))
                .collect();
            format!(
                "({}) -> {}",
                parameters.join(", "),
                display_type(program, &function.result)
            )
        }
        Type::Parameter(_) | Type::Variable(_) => "_".to_string(),
    }
}

fn display_arguments(
    program: &ResolvedProgram,
    name: String,
    arguments: &[TypeArgument],
) -> String {
    if arguments.is_empty() {
        return name;
    }
    let arguments: Vec<String> = arguments
        .iter()
        .map(|argument| match argument {
            TypeArgument::Type(value) => display_type(program, value),
            TypeArgument::Effects(effects) => display_effects(program, effects),
        })
        .collect();
    format!("{name}<{}>", arguments.join(", "))
}

fn display_effects(program: &ResolvedProgram, effects: &EffectSet) -> String {
    let instances: Vec<String> = effects
        .instances
        .iter()
        .map(|instance| {
            let name = program
                .definitions
                .get(instance.effect.0 as usize)
                .map_or_else(|| "_".to_string(), |definition| definition.name.clone());
            display_arguments(program, name, &instance.arguments)
        })
        .collect();
    format!("[{}]", instances.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::program::BodyResults;
    use crate::check::types::Type;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{DefinitionId, FileRole, ModuleId, ModuleInfo, ParsedFile, Scope};
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        Block, Expression, ExpressionKind, ExpressionStatement, File, FunctionDeclaration,
        Identifier, NodeId, QualifiedName, ReturnStatement, Statement, TypeExpression,
        TypeExpressionKind,
    };
    use std::collections::HashMap;

    fn span() -> Span {
        Span::new(FileId(0), 0, 0)
    }

    fn identifier(name: &str) -> Identifier {
        Identifier {
            name: name.to_string(),
            span: span(),
        }
    }

    fn type_expression(name: &str) -> TypeExpression {
        TypeExpression {
            kind: TypeExpressionKind::Named {
                name: identifier(name),
                arguments: Vec::new(),
            },
            span: span(),
        }
    }

    fn program_with(items: Vec<Item>) -> ResolvedProgram {
        let ast = File {
            id: FileId(0),
            items,
            span: span(),
        };
        ResolvedProgram {
            sources: SourceMap::default(),
            entry: crate::project::EntryModule::Standalone,
            files: vec![ParsedFile {
                id: FileId(0),
                module: ModuleId(0),
                role: FileRole::Code,
                ast,
                scope: Scope::default(),
            }],
            modules: vec![ModuleInfo {
                id: ModuleId(0),
                path: ModulePath(String::new()),
                origin: ModuleOrigin::Standalone,
                layer: None,
                files: vec![FileId(0)],
                exports: Vec::new(),
            }],
            definitions: Vec::new(),
            namespaces: HashMap::new(),
            main: DefinitionId(0),
            node_count: 0,
        }
    }

    fn expression(kind: ExpressionKind, id: u32) -> Expression {
        Expression {
            id: NodeId(id),
            kind,
            span: span(),
        }
    }

    fn statement(expression: Expression) -> Statement {
        Statement::Expression(ExpressionStatement {
            id: NodeId(expression.id.0 + 1),
            expression,
            span: span(),
        })
    }

    fn function_with(
        statements: Vec<Statement>,
        types: Vec<(u32, Type)>,
    ) -> (ResolvedProgram, BodyResults) {
        let body = Block {
            id: NodeId(0),
            statements,
            span: span(),
        };
        let item = Item::Function(FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier("main"),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            result: type_expression("Unit"),
            body: Some(body),
            span: span(),
        });
        let program = program_with(vec![item]);
        let mut results = BodyResults::default();
        for (id, value) in types {
            results.types.insert(NodeId(id), value);
        }
        (program, results)
    }

    fn messages(program: &ResolvedProgram, results: &BodyResults) -> Vec<String> {
        check_must_use(program, results)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    #[test]
    fn reports_an_unused_value() {
        let (program, results) = function_with(
            vec![
                statement(expression(ExpressionKind::Integer("1".to_string()), 1)),
                Statement::Return(ReturnStatement {
                    id: NodeId(3),
                    value: expression(ExpressionKind::Unit, 2),
                    span: span(),
                }),
            ],
            vec![(1, Type::Int)],
        );
        assert_eq!(
            messages(&program, &results),
            vec![
                "unused value of type Int; bind it with `let _ = ...` or make the line return Unit"
                    .to_string()
            ]
        );
    }

    #[test]
    fn accepts_unit_and_never_statements() {
        let (program, results) = function_with(
            vec![
                statement(expression(ExpressionKind::Unit, 1)),
                statement(expression(
                    ExpressionKind::Abort(Box::new(expression(ExpressionKind::Unit, 3))),
                    2,
                )),
                Statement::Return(ReturnStatement {
                    id: NodeId(5),
                    value: expression(ExpressionKind::Unit, 4),
                    span: span(),
                }),
            ],
            vec![(1, Type::Unit), (2, Type::Never)],
        );
        assert_eq!(messages(&program, &results), Vec::<String>::new());
    }

    #[test]
    fn reports_an_unused_named_type() {
        let definition = crate::resolve::Definition {
            id: DefinitionId(0),
            name: "Invoice".to_string(),
            module: ModuleId(0),
            kind: crate::resolve::DefinitionKind::BuiltinType(crate::resolve::BuiltinType::Int),
            span: None,
        };
        let (mut program, results) = function_with(
            vec![
                statement(expression(ExpressionKind::Unit, 1)),
                Statement::Return(ReturnStatement {
                    id: NodeId(3),
                    value: expression(ExpressionKind::Unit, 2),
                    span: span(),
                }),
            ],
            vec![(
                1,
                Type::Named {
                    definition: DefinitionId(0),
                    arguments: Vec::new(),
                },
            )],
        );
        program.definitions.push(definition);
        assert_eq!(
            messages(&program, &results),
            vec!["unused value of type Invoice; bind it with `let _ = ...` or make the line return Unit".to_string()]
        );
    }

    #[test]
    fn reports_an_unused_value_inside_a_lambda_body() {
        let lambda = expression(
            ExpressionKind::Lambda(crate::syntax::ast::Lambda {
                parameters: Vec::new(),
                body: crate::syntax::ast::Body::Block(Block {
                    id: NodeId(3),
                    statements: vec![statement(expression(
                        ExpressionKind::Integer("2".to_string()),
                        2,
                    ))],
                    span: span(),
                }),
            }),
            1,
        );
        let (program, results) = function_with(
            vec![
                Statement::Let(Box::new(crate::syntax::ast::LetStatement {
                    id: NodeId(6),
                    pattern: crate::syntax::ast::Pattern {
                        id: NodeId(7),
                        kind: crate::syntax::ast::PatternKind::Wildcard,
                        span: span(),
                    },
                    annotation: None,
                    value: lambda,
                    span: span(),
                })),
                Statement::Return(ReturnStatement {
                    id: NodeId(5),
                    value: expression(ExpressionKind::Unit, 4),
                    span: span(),
                }),
            ],
            vec![
                (
                    1,
                    Type::Function(Box::new(crate::check::types::FunctionType {
                        parameters: Vec::new(),
                        effects: EffectSet::default(),
                        result: Type::Unit,
                    })),
                ),
                (2, Type::Int),
            ],
        );
        assert_eq!(
            messages(&program, &results),
            vec![
                "unused value of type Int; bind it with `let _ = ...` or make the line return Unit"
                    .to_string()
            ]
        );
    }
}
