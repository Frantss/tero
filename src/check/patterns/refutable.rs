use crate::check::program::{BodyResults, Environment, Reference, TypeKind};
use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use crate::syntax::ast::{
    Block, Body, Element, Expression, ExpressionKind, FieldInitializer, HandlerApplication, Item,
    MapElement, MatchArm, Parameter, Pattern, PatternKind, PatternPayload, Statement, StringPart,
};

pub fn check_irrefutable_bindings(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            check_item(item, environment, results, &mut diagnostics);
        }
    }
    diagnostics
}

fn check_item(
    item: &Item,
    environment: &Environment,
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
            check_parameters(&declaration.parameters, environment, results, diagnostics);
            if let Some(body) = &declaration.body {
                check_block(body, environment, results, diagnostics);
            }
        }
        Item::Handler(declaration) => {
            check_parameters(&declaration.parameters, environment, results, diagnostics);
            let Some(body) = &declaration.body else {
                return;
            };
            for statement in &body.setup {
                check_pattern(&statement.pattern, environment, results, diagnostics);
                check_expression(&statement.value, environment, results, diagnostics);
            }
            for operation in &body.operations {
                check_patterns(&operation.parameters, environment, results, diagnostics);
                check_block(&operation.body, environment, results, diagnostics);
            }
            if let Some(finally) = &body.finally {
                check_block(&finally.body, environment, results, diagnostics);
            }
        }
        Item::HandlerGroup(declaration) => {
            check_parameters(&declaration.parameters, environment, results, diagnostics);
            for application in &declaration.handlers {
                check_handler_application(application, environment, results, diagnostics);
            }
        }
        Item::Machine(declaration) => {
            check_parameters(&declaration.parameters, environment, results, diagnostics);
            for operation in [&declaration.initial, &declaration.transition] {
                check_patterns(&operation.parameters, environment, results, diagnostics);
                check_block(&operation.body, environment, results, diagnostics);
            }
        }
    }
}

fn check_parameters(
    parameters: &[Parameter],
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for parameter in parameters {
        check_pattern(&parameter.pattern, environment, results, diagnostics);
    }
}

fn check_patterns(
    patterns: &[Pattern],
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for pattern in patterns {
        check_pattern(pattern, environment, results, diagnostics);
    }
}

fn check_pattern(
    pattern: &Pattern,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !is_irrefutable(pattern, environment, results) {
        diagnostics.push(Diagnostic::new(
            "this pattern can fail to match; use `match`",
            pattern.span,
        ));
    }
}

fn is_irrefutable(pattern: &Pattern, environment: &Environment, results: &BodyResults) -> bool {
    match &pattern.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) | PatternKind::Unit => true,
        PatternKind::Integer(_)
        | PatternKind::Decimal(_)
        | PatternKind::String(_)
        | PatternKind::Boolean(_)
        | PatternKind::Array { .. } => false,
        PatternKind::AnonymousRecord { fields, .. } => fields
            .iter()
            .all(|field| is_irrefutable(&field.pattern, environment, results)),
        PatternKind::Constructor { payload, .. } => {
            let Some(Reference::Definition(definition)) = results.references.get(&pattern.id)
            else {
                return false;
            };
            if environment.variants.contains_key(definition) {
                return false;
            }
            match environment.types.get(definition).map(|info| &info.kind) {
                Some(TypeKind::Record(fields)) => match payload {
                    PatternPayload::Fields {
                        fields: patterns, ..
                    } => fields.iter().all(|(name, _)| {
                        patterns
                            .iter()
                            .find(|field| field.name.name == *name)
                            .is_none_or(|field| {
                                is_irrefutable(&field.pattern, environment, results)
                            })
                    }),
                    _ => false,
                },
                Some(TypeKind::Brand(_)) => match payload {
                    PatternPayload::Positional(value) => {
                        is_irrefutable(value, environment, results)
                    }
                    _ => false,
                },
                _ => false,
            }
        }
    }
}

fn check_handler_application(
    application: &HandlerApplication,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for argument in &application.arguments {
        check_expression(argument, environment, results, diagnostics);
    }
}

fn check_block(
    block: &Block,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => {
                check_pattern(&statement.pattern, environment, results, diagnostics);
                check_expression(&statement.value, environment, results, diagnostics);
            }
            Statement::With(statement) => {
                check_handler_application(&statement.handler, environment, results, diagnostics)
            }
            Statement::Return(statement) => {
                check_expression(&statement.value, environment, results, diagnostics)
            }
            Statement::Expression(statement) => {
                check_expression(&statement.expression, environment, results, diagnostics)
            }
        }
    }
}

fn check_body(
    body: &Body,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match body {
        Body::Expression(expression) => {
            check_expression(expression, environment, results, diagnostics)
        }
        Body::Block(block) => check_block(block, environment, results, diagnostics),
    }
}

fn check_match_arm(
    arm: &MatchArm,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(guard) = &arm.guard {
        check_expression(guard, environment, results, diagnostics);
    }
    check_body(&arm.body, environment, results, diagnostics);
}

fn check_expression(
    expression: &Expression,
    environment: &Environment,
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
                    check_expression(value, environment, results, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => {
            check_expression(record, environment, results, diagnostics)
        }
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_expression(argument, environment, results, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    FieldInitializer::Field { value, .. } | FieldInitializer::Spread(value) => {
                        check_expression(value, environment, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    Element::Item(value) | Element::Spread(value) => {
                        check_expression(value, environment, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    MapElement::Entry { key, value } => {
                        check_expression(key, environment, results, diagnostics);
                        check_expression(value, environment, results, diagnostics);
                    }
                    MapElement::Spread(value) => {
                        check_expression(value, environment, results, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => {
            check_expression(operand, environment, results, diagnostics)
        }
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, environment, results, diagnostics);
            check_expression(right, environment, results, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            check_expression(head, environment, results, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_expression(argument, environment, results, diagnostics);
                }
            }
        }
        ExpressionKind::Lambda(lambda) => {
            check_patterns(&lambda.parameters, environment, results, diagnostics);
            check_body(&lambda.body, environment, results, diagnostics);
        }
        ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                check_expression(scrutinee, environment, results, diagnostics);
            }
            for arm in arms {
                check_match_arm(arm, environment, results, diagnostics);
            }
        }
        ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                check_handler_application(handler, environment, results, diagnostics);
            }
            check_block(body, environment, results, diagnostics);
        }
        ExpressionKind::Abort(value) => check_expression(value, environment, results, diagnostics),
        ExpressionKind::Then { state, action } => {
            check_expression(state, environment, results, diagnostics);
            check_expression(action, environment, results, diagnostics);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::program::{
        BodyResults, Environment, Reference, TypeInfo, TypeKind, VariantInfo, VariantPayloadType,
    };
    use crate::check::types::Type;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{
        Definition, DefinitionId, DefinitionKind, FileRole, ItemIndex, ModuleId, ModuleInfo,
        ParsedFile, ResolvedProgram, Scope,
    };
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        Block, Body, Expression, ExpressionKind, FieldPattern, File, FunctionDeclaration,
        Identifier, Lambda, LetStatement, NodeId, Pattern, PatternKind, PatternPayload,
        QualifiedName, ReturnStatement, Statement, TypeExpression, TypeExpressionKind,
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

    fn program(definitions: Vec<Definition>, items: Vec<Item>) -> ResolvedProgram {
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
            definitions,
            namespaces: HashMap::new(),
            main: DefinitionId(0),
            node_count: 0,
        }
    }

    fn definition(id: u32, name: &str, kind: DefinitionKind) -> Definition {
        Definition {
            id: DefinitionId(id),
            name: name.to_string(),
            module: ModuleId(0),
            kind,
            span: None,
        }
    }

    fn plan_setup() -> (Vec<Definition>, Environment) {
        let definitions = vec![
            definition(
                0,
                "Plan",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 0,
                }),
            ),
            definition(
                1,
                "Free",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 0,
                },
            ),
            definition(
                2,
                "Team",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 1,
                },
            ),
        ];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Sum(vec![DefinitionId(1), DefinitionId(2)]),
            },
        );
        environment.variants.insert(
            DefinitionId(1),
            VariantInfo {
                parent: DefinitionId(0),
                index: 0,
                payload: VariantPayloadType::None,
            },
        );
        environment.variants.insert(
            DefinitionId(2),
            VariantInfo {
                parent: DefinitionId(0),
                index: 1,
                payload: VariantPayloadType::Fields(vec![("seats".to_string(), Type::Int)]),
            },
        );
        (definitions, environment)
    }

    fn wildcard(id: u32) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Wildcard,
            span: span(),
        }
    }

    fn binding(id: u32, name: &str) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Binding(identifier(name)),
            span: span(),
        }
    }

    fn constructor(id: u32, name: &str, payload: PatternPayload) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Constructor {
                name: identifier(name),
                payload,
            },
            span: span(),
        }
    }

    fn expression(kind: ExpressionKind, id: u32) -> Expression {
        Expression {
            id: NodeId(id),
            kind,
            span: span(),
        }
    }

    fn check_with_pattern(
        pattern: Pattern,
        references: Vec<(NodeId, DefinitionId)>,
        environment: &Environment,
        defs: &[Definition],
    ) -> Vec<String> {
        let mut results = BodyResults::default();
        for (id, definition) in references {
            results
                .references
                .insert(id, Reference::Definition(definition));
        }
        let item = Item::Function(FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier("main"),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: vec![crate::syntax::ast::Parameter {
                id: NodeId(1),
                pattern,
                parameter_type: type_expression("Plan"),
                span: span(),
            }],
            needs: None,
            result: type_expression("Unit"),
            body: Some(Block {
                id: NodeId(2),
                statements: vec![Statement::Return(ReturnStatement {
                    id: NodeId(3),
                    value: expression(ExpressionKind::Unit, 4),
                    span: span(),
                })],
                span: span(),
            }),
            span: span(),
        });
        let program = program(defs.to_vec(), vec![item]);
        check_irrefutable_bindings(&program, environment, &results)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    #[test]
    fn reports_a_variant_parameter() {
        let (definitions, environment) = plan_setup();
        let found = check_with_pattern(
            constructor(
                10,
                "Team",
                PatternPayload::Fields {
                    fields: Vec::new(),
                    rest: true,
                },
            ),
            vec![(NodeId(10), DefinitionId(2))],
            &environment,
            &definitions,
        );
        assert_eq!(
            found,
            vec!["this pattern can fail to match; use `match`".to_string()]
        );
    }

    #[test]
    fn accepts_a_record_parameter() {
        let defs = vec![definition(
            0,
            "Invoice",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(vec![
                    ("id".to_string(), Type::Int),
                    ("total".to_string(), Type::Decimal),
                ]),
            },
        );
        let pattern = Pattern {
            id: NodeId(10),
            kind: PatternKind::AnonymousRecord {
                fields: vec![
                    FieldPattern {
                        name: identifier("id"),
                        pattern: binding(11, "id"),
                    },
                    FieldPattern {
                        name: identifier("total"),
                        pattern: binding(12, "total"),
                    },
                ],
                rest: true,
            },
            span: span(),
        };
        assert_eq!(
            check_with_pattern(pattern, Vec::new(), &environment, &defs),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_a_literal_let_pattern() {
        let environment = Environment::default();
        let mut results = BodyResults::default();
        results.types.insert(NodeId(10), Type::Int);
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
            body: Some(Block {
                id: NodeId(1),
                statements: vec![
                    Statement::Let(Box::new(LetStatement {
                        id: NodeId(2),
                        pattern: Pattern {
                            id: NodeId(10),
                            kind: PatternKind::Integer("1".to_string()),
                            span: span(),
                        },
                        annotation: None,
                        value: expression(ExpressionKind::Unit, 3),
                        span: span(),
                    })),
                    Statement::Return(ReturnStatement {
                        id: NodeId(4),
                        value: expression(ExpressionKind::Unit, 5),
                        span: span(),
                    }),
                ],
                span: span(),
            }),
            span: span(),
        });
        let program = program(Vec::new(), vec![item]);
        assert_eq!(
            check_irrefutable_bindings(&program, &environment, &results)
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect::<Vec<String>>(),
            vec!["this pattern can fail to match; use `match`".to_string()]
        );
    }

    #[test]
    fn reports_an_array_lambda_parameter() {
        let environment = Environment::default();
        let results = BodyResults::default();
        let array = Pattern {
            id: NodeId(10),
            kind: PatternKind::Array {
                items: vec![wildcard(11)],
                rest: None,
            },
            span: span(),
        };
        let lambda = expression(
            ExpressionKind::Lambda(Lambda {
                parameters: vec![array],
                body: Body::Expression(Box::new(expression(ExpressionKind::Unit, 12))),
            }),
            13,
        );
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
            body: Some(Block {
                id: NodeId(1),
                statements: vec![Statement::Return(ReturnStatement {
                    id: NodeId(2),
                    value: lambda,
                    span: span(),
                })],
                span: span(),
            }),
            span: span(),
        });
        let program = program(Vec::new(), vec![item]);
        assert_eq!(
            check_irrefutable_bindings(&program, &environment, &results)
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect::<Vec<String>>(),
            vec!["this pattern can fail to match; use `match`".to_string()]
        );
    }

    #[test]
    fn accepts_a_branded_parameter() {
        let defs = vec![definition(
            0,
            "InvoiceId",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Brand(Type::String),
            },
        );
        let pattern = constructor(
            10,
            "InvoiceId",
            PatternPayload::Positional(Box::new(binding(11, "text"))),
        );
        assert_eq!(
            check_with_pattern(
                pattern,
                vec![(NodeId(10), DefinitionId(0))],
                &environment,
                &defs
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn accepts_a_wildcard_binding() {
        let environment = Environment::default();
        assert_eq!(
            check_with_pattern(wildcard(10), Vec::new(), &environment, &[]),
            Vec::<String>::new()
        );
    }
}
