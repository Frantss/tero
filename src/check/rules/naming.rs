use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use crate::syntax::ast::{
    Block, Body, ConstraintExpression, EffectDeclaration, Expression, ExpressionKind,
    FieldDeclaration, FunctionDeclaration, HandlerApplication, HandlerDeclaration,
    HandlerGroupDeclaration, Identifier, Item, Lambda, MachineDeclaration, MatchArm, Parameter,
    Pattern, PatternKind, PatternPayload, Statement, TypeDeclaration, TypeDefinition,
    TypeParameter, VariantPayload,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameCase {
    Snake,
    Pascal,
}

impl NameCase {
    fn label(self) -> &'static str {
        match self {
            NameCase::Snake => "snake_case",
            NameCase::Pascal => "PascalCase",
        }
    }

    fn accepts(self, name: &str) -> bool {
        match self {
            NameCase::Snake => is_snake_case(name),
            NameCase::Pascal => is_pascal_case(name),
        }
    }
}

fn is_snake_case(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    let mut previous_underscore = false;
    for character in characters {
        if character == '_' {
            if previous_underscore {
                return false;
            }
            previous_underscore = true;
        } else if character.is_ascii_lowercase() || character.is_ascii_digit() {
            previous_underscore = false;
        } else {
            return false;
        }
    }
    !previous_underscore
}

fn is_pascal_case(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    first.is_ascii_uppercase() && characters.all(|character| character.is_ascii_alphanumeric())
}

pub fn check_naming(program: &ResolvedProgram) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            check_item(item, &mut diagnostics);
        }
    }
    diagnostics
}

fn check_item(item: &Item, diagnostics: &mut Vec<Diagnostic>) {
    match item {
        Item::Import(_) | Item::Export(_) => {}
        Item::Layer(declaration) => {
            check_name("layer", &declaration.name, NameCase::Snake, diagnostics)
        }
        Item::Layers(declaration) => {
            for name in &declaration.names {
                check_name("layer", name, NameCase::Snake, diagnostics);
            }
        }
        Item::Type(declaration) => check_type_declaration(declaration, diagnostics),
        Item::TypeAlias(declaration) => {
            check_name("alias", &declaration.name, NameCase::Pascal, diagnostics)
        }
        Item::Effect(declaration) => check_effect_declaration(declaration, diagnostics),
        Item::Function(declaration) => check_function_declaration(declaration, diagnostics),
        Item::Handler(declaration) => check_handler_declaration(declaration, diagnostics),
        Item::HandlerGroup(declaration) => {
            check_handler_group_declaration(declaration, diagnostics)
        }
        Item::Machine(declaration) => check_machine_declaration(declaration, diagnostics),
    }
}

fn check_name(
    kind: &str,
    identifier: &Identifier,
    case: NameCase,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !case.accepts(&identifier.name) {
        diagnostics.push(Diagnostic::new(
            format!("{kind} `{}` must be {}", identifier.name, case.label()),
            identifier.span,
        ));
    }
}

fn check_type_parameters(parameters: &[TypeParameter], diagnostics: &mut Vec<Diagnostic>) {
    for parameter in parameters {
        check_name(
            "type parameter",
            &parameter.name,
            NameCase::Pascal,
            diagnostics,
        );
        if let Some(ConstraintExpression::Shape(fields)) = &parameter.constraint {
            check_field_declarations(fields, diagnostics);
        }
    }
}

fn check_field_declarations(fields: &[FieldDeclaration], diagnostics: &mut Vec<Diagnostic>) {
    for field in fields {
        check_name("field", &field.name, NameCase::Snake, diagnostics);
    }
}

fn check_type_declaration(declaration: &TypeDeclaration, diagnostics: &mut Vec<Diagnostic>) {
    check_name("type", &declaration.name, NameCase::Pascal, diagnostics);
    check_type_parameters(&declaration.type_parameters, diagnostics);
    match &declaration.definition {
        TypeDefinition::Record(fields) => check_field_declarations(fields, diagnostics),
        TypeDefinition::Sum(variants) => {
            for variant in variants {
                check_name("variant", &variant.name, NameCase::Pascal, diagnostics);
                match &variant.payload {
                    VariantPayload::None | VariantPayload::Positional(_) => {}
                    VariantPayload::Fields(fields) => check_field_declarations(fields, diagnostics),
                }
            }
        }
        TypeDefinition::Brand(_) => {}
    }
}

fn check_effect_declaration(declaration: &EffectDeclaration, diagnostics: &mut Vec<Diagnostic>) {
    check_name("effect", &declaration.name, NameCase::Pascal, diagnostics);
    check_type_parameters(&declaration.type_parameters, diagnostics);
    for operation in &declaration.operations {
        check_name("operation", &operation.name, NameCase::Snake, diagnostics);
        check_type_parameters(&operation.type_parameters, diagnostics);
        check_parameters(&operation.parameters, diagnostics);
    }
}

fn check_function_declaration(
    declaration: &FunctionDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    check_name(
        "function",
        &declaration.name.name,
        NameCase::Snake,
        diagnostics,
    );
    check_type_parameters(&declaration.type_parameters, diagnostics);
    check_parameters(&declaration.parameters, diagnostics);
    if let Some(body) = &declaration.body {
        check_block(body, diagnostics);
    }
}

fn check_handler_declaration(declaration: &HandlerDeclaration, diagnostics: &mut Vec<Diagnostic>) {
    check_name("handler", &declaration.name, NameCase::Snake, diagnostics);
    check_type_parameters(&declaration.type_parameters, diagnostics);
    check_parameters(&declaration.parameters, diagnostics);
    let Some(body) = &declaration.body else {
        return;
    };
    for statement in &body.setup {
        check_expression(&statement.value, diagnostics);
        check_pattern(&statement.pattern, "variable", diagnostics);
    }
    for operation in &body.operations {
        check_name("operation", &operation.name, NameCase::Snake, diagnostics);
        for pattern in &operation.parameters {
            check_pattern(pattern, "parameter", diagnostics);
        }
        check_block(&operation.body, diagnostics);
    }
    if let Some(finally) = &body.finally {
        check_block(&finally.body, diagnostics);
    }
}

fn check_handler_group_declaration(
    declaration: &HandlerGroupDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    check_name(
        "handler group",
        &declaration.name,
        NameCase::Snake,
        diagnostics,
    );
    check_parameters(&declaration.parameters, diagnostics);
    for application in &declaration.handlers {
        check_handler_application(application, diagnostics);
    }
}

fn check_machine_declaration(declaration: &MachineDeclaration, diagnostics: &mut Vec<Diagnostic>) {
    check_name("machine", &declaration.name, NameCase::Snake, diagnostics);
    check_type_parameters(&declaration.type_parameters, diagnostics);
    check_parameters(&declaration.parameters, diagnostics);
    for operation in [&declaration.initial, &declaration.transition] {
        check_name("operation", &operation.name, NameCase::Snake, diagnostics);
        for pattern in &operation.parameters {
            check_pattern(pattern, "parameter", diagnostics);
        }
        check_block(&operation.body, diagnostics);
    }
}

fn check_parameters(parameters: &[Parameter], diagnostics: &mut Vec<Diagnostic>) {
    for parameter in parameters {
        check_pattern(&parameter.pattern, "parameter", diagnostics);
    }
}

fn check_handler_application(application: &HandlerApplication, diagnostics: &mut Vec<Diagnostic>) {
    for argument in &application.arguments {
        check_expression(argument, diagnostics);
    }
}

fn check_pattern(pattern: &Pattern, binding_kind: &str, diagnostics: &mut Vec<Diagnostic>) {
    match &pattern.kind {
        PatternKind::Wildcard
        | PatternKind::Integer(_)
        | PatternKind::Decimal(_)
        | PatternKind::String(_)
        | PatternKind::Boolean(_)
        | PatternKind::Unit => {}
        PatternKind::Binding(identifier) => {
            if identifier.name != "_" {
                check_name(binding_kind, identifier, NameCase::Snake, diagnostics);
            }
        }
        PatternKind::Constructor { payload, .. } => match payload {
            PatternPayload::None => {}
            PatternPayload::Positional(inner) => check_pattern(inner, binding_kind, diagnostics),
            PatternPayload::Fields { fields, .. } => {
                check_field_patterns(fields, binding_kind, diagnostics);
            }
        },
        PatternKind::AnonymousRecord { fields, .. } => {
            check_field_patterns(fields, binding_kind, diagnostics);
        }
        PatternKind::Array { items, rest } => {
            for item in items {
                check_pattern(item, binding_kind, diagnostics);
            }
            if let Some(crate::syntax::ast::ArrayRest::Bind(inner)) = rest {
                check_pattern(inner, binding_kind, diagnostics);
            }
        }
    }
}

fn check_field_patterns(
    fields: &[crate::syntax::ast::FieldPattern],
    binding_kind: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: Vec<&str> = Vec::new();
    for field in fields {
        check_name("field", &field.name, NameCase::Snake, diagnostics);
        if seen.contains(&field.name.name.as_str()) {
            diagnostics.push(Diagnostic::new(
                format!("field `{}` is written twice", field.name.name),
                field.name.span,
            ));
        } else {
            seen.push(&field.name.name);
        }
        check_pattern(&field.pattern, binding_kind, diagnostics);
    }
}

fn check_block(block: &Block, diagnostics: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => {
                check_expression(&statement.value, diagnostics);
                check_pattern(&statement.pattern, "variable", diagnostics);
            }
            Statement::With(statement) => {
                check_handler_application(&statement.handler, diagnostics)
            }
            Statement::Return(statement) => check_expression(&statement.value, diagnostics),
            Statement::Expression(statement) => {
                check_expression(&statement.expression, diagnostics)
            }
        }
    }
}

fn check_body(body: &Body, diagnostics: &mut Vec<Diagnostic>) {
    match body {
        Body::Expression(expression) => check_expression(expression, diagnostics),
        Body::Block(block) => check_block(block, diagnostics),
    }
}

fn check_lambda(lambda: &Lambda, diagnostics: &mut Vec<Diagnostic>) {
    for pattern in &lambda.parameters {
        check_pattern(pattern, "parameter", diagnostics);
    }
    check_body(&lambda.body, diagnostics);
}

fn check_match_arm(arm: &MatchArm, diagnostics: &mut Vec<Diagnostic>) {
    for pattern in &arm.patterns {
        check_pattern(pattern, "variable", diagnostics);
    }
    if let Some(guard) = &arm.guard {
        check_expression(guard, diagnostics);
    }
    check_body(&arm.body, diagnostics);
}

fn check_expression(expression: &Expression, diagnostics: &mut Vec<Diagnostic>) {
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
                    check_expression(value, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => check_expression(record, diagnostics),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_expression(argument, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    crate::syntax::ast::FieldInitializer::Field { name, value } => {
                        check_name("field", name, NameCase::Snake, diagnostics);
                        check_expression(value, diagnostics);
                    }
                    crate::syntax::ast::FieldInitializer::Spread(value) => {
                        check_expression(value, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::Element::Item(value)
                    | crate::syntax::ast::Element::Spread(value) => {
                        check_expression(value, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::MapElement::Entry { key, value } => {
                        check_expression(key, diagnostics);
                        check_expression(value, diagnostics);
                    }
                    crate::syntax::ast::MapElement::Spread(value) => {
                        check_expression(value, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => check_expression(operand, diagnostics),
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, diagnostics);
            check_expression(right, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            check_expression(head, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_expression(argument, diagnostics);
                }
            }
        }
        ExpressionKind::Lambda(lambda) => check_lambda(lambda, diagnostics),
        ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                check_expression(scrutinee, diagnostics);
            }
            for arm in arms {
                check_match_arm(arm, diagnostics);
            }
        }
        ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                check_handler_application(handler, diagnostics);
            }
            check_block(body, diagnostics);
        }
        ExpressionKind::Abort(value) => check_expression(value, diagnostics),
        ExpressionKind::Then { state, action } => {
            check_expression(state, diagnostics);
            check_expression(action, diagnostics);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{DefinitionId, FileRole, ModuleId, ModuleInfo, ParsedFile, Scope};
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        AliasTarget, Block, FieldInitializer, FieldPattern, File, LayerDeclaration,
        LayersDeclaration, LetStatement, MachineOperation, NodeId, OperationDeclaration,
        QualifiedName, ReturnStatement, TypeAliasDeclaration, TypeExpression, TypeExpressionKind,
        VariantDeclaration,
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

    fn messages(program: &ResolvedProgram) -> Vec<String> {
        check_naming(program)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    fn one_item(item: Item) -> Vec<String> {
        messages(&program_with(vec![item]))
    }

    fn function_with_parameter(name: &str, parameter: Pattern) -> Item {
        Item::Function(FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier(name),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: vec![Parameter {
                id: NodeId(1),
                pattern: parameter,
                parameter_type: type_expression("Int"),
                span: span(),
            }],
            needs: None,
            result: type_expression("Int"),
            body: Some(Block {
                id: NodeId(2),
                statements: Vec::new(),
                span: span(),
            }),
            span: span(),
        })
    }

    fn binding(name: &str) -> Pattern {
        Pattern {
            id: NodeId(9),
            kind: PatternKind::Binding(identifier(name)),
            span: span(),
        }
    }

    fn unit_expression(id: u32) -> Expression {
        Expression {
            id: NodeId(id),
            kind: ExpressionKind::Unit,
            span: span(),
        }
    }

    #[test]
    fn accepts_valid_declaration_names() {
        let items = vec![
            Item::Layer(LayerDeclaration {
                name: identifier("domain"),
                span: span(),
            }),
            Item::Type(TypeDeclaration {
                id: NodeId(0),
                name: identifier("Invoice"),
                type_parameters: Vec::new(),
                definition: TypeDefinition::Record(vec![FieldDeclaration {
                    name: identifier("customer_id"),
                    field_type: type_expression("String"),
                    span: span(),
                }]),
                span: span(),
            }),
            Item::TypeAlias(TypeAliasDeclaration {
                id: NodeId(0),
                name: identifier("AppEffects"),
                target: AliasTarget::Effects(Vec::new()),
                span: span(),
            }),
            Item::Effect(EffectDeclaration {
                id: NodeId(0),
                name: identifier("Log"),
                type_parameters: Vec::new(),
                operations: vec![OperationDeclaration {
                    id: NodeId(1),
                    name: identifier("write"),
                    type_parameters: Vec::new(),
                    parameters: Vec::new(),
                    needs: None,
                    result: type_expression("Unit"),
                    span: span(),
                }],
                span: span(),
            }),
            function_with_parameter("load", binding("invoice")),
        ];
        assert_eq!(messages(&program_with(items)), Vec::<String>::new());
    }

    #[test]
    fn reports_function_in_pascal_case() {
        assert!(
            one_item(function_with_parameter("sayHello", binding("x")))
                .contains(&"function `sayHello` must be snake_case".to_string())
        );
    }

    #[test]
    fn reports_type_in_snake_case() {
        let item = Item::Type(TypeDeclaration {
            id: NodeId(0),
            name: identifier("point"),
            type_parameters: Vec::new(),
            definition: TypeDefinition::Brand(type_expression("Int")),
            span: span(),
        });
        assert!(one_item(item).contains(&"type `point` must be PascalCase".to_string()));
    }

    #[test]
    fn reports_every_declaration_kind() {
        let items = vec![
            Item::TypeAlias(TypeAliasDeclaration {
                id: NodeId(0),
                name: identifier("app_effects"),
                target: AliasTarget::Effects(Vec::new()),
                span: span(),
            }),
            Item::Effect(EffectDeclaration {
                id: NodeId(0),
                name: identifier("log"),
                type_parameters: vec![TypeParameter {
                    id: NodeId(1),
                    name: identifier("e"),
                    constraint: None,
                    span: span(),
                }],
                operations: vec![OperationDeclaration {
                    id: NodeId(2),
                    name: identifier("Write"),
                    type_parameters: Vec::new(),
                    parameters: Vec::new(),
                    needs: None,
                    result: type_expression("Unit"),
                    span: span(),
                }],
                span: span(),
            }),
            Item::Handler(HandlerDeclaration {
                id: NodeId(0),
                name: identifier("quietLog"),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    id: NodeId(1),
                    pattern: binding("Detail"),
                    parameter_type: type_expression("Int"),
                    span: span(),
                }],
                needs: None,
                effect: crate::syntax::ast::EffectReference {
                    name: identifier("Log"),
                    arguments: Vec::new(),
                    span: span(),
                },
                body: None,
                span: span(),
            }),
            Item::HandlerGroup(HandlerGroupDeclaration {
                id: NodeId(0),
                name: identifier("Production"),
                parameters: Vec::new(),
                handlers: Vec::new(),
                span: span(),
            }),
            Item::Machine(MachineDeclaration {
                id: NodeId(0),
                name: identifier("Counter"),
                type_parameters: Vec::new(),
                parameters: Vec::new(),
                needs: None,
                machine: crate::syntax::ast::EffectReference {
                    name: identifier("Machine"),
                    arguments: Vec::new(),
                    span: span(),
                },
                initial: MachineOperation {
                    id: NodeId(1),
                    name: identifier("initial"),
                    parameters: Vec::new(),
                    body: Block {
                        id: NodeId(2),
                        statements: Vec::new(),
                        span: span(),
                    },
                    span: span(),
                },
                transition: MachineOperation {
                    id: NodeId(3),
                    name: identifier("transition"),
                    parameters: Vec::new(),
                    body: Block {
                        id: NodeId(4),
                        statements: Vec::new(),
                        span: span(),
                    },
                    span: span(),
                },
                span: span(),
            }),
            Item::Layers(LayersDeclaration {
                names: vec![identifier("App")],
                span: span(),
            }),
        ];
        let found = messages(&program_with(items));
        for expected in [
            "alias `app_effects` must be PascalCase",
            "effect `log` must be PascalCase",
            "type parameter `e` must be PascalCase",
            "operation `Write` must be snake_case",
            "handler `quietLog` must be snake_case",
            "parameter `Detail` must be snake_case",
            "handler group `Production` must be snake_case",
            "machine `Counter` must be snake_case",
            "layer `App` must be snake_case",
        ] {
            assert!(
                found.contains(&expected.to_string()),
                "missing {expected} in {found:?}"
            );
        }
    }

    #[test]
    fn reports_variant_field_variable_and_type_parameter_names() {
        let item = Item::Type(TypeDeclaration {
            id: NodeId(0),
            name: identifier("Plan"),
            type_parameters: vec![TypeParameter {
                id: NodeId(1),
                name: identifier("t"),
                constraint: Some(ConstraintExpression::Shape(vec![FieldDeclaration {
                    name: identifier("DisplayName"),
                    field_type: type_expression("String"),
                    span: span(),
                }])),
                span: span(),
            }],
            definition: TypeDefinition::Sum(vec![VariantDeclaration {
                id: NodeId(2),
                name: identifier("Team"),
                payload: VariantPayload::Fields(vec![FieldDeclaration {
                    name: identifier("SeatCount"),
                    field_type: type_expression("Int"),
                    span: span(),
                }]),
                span: span(),
            }]),
            span: span(),
        });
        let found = one_item(item);
        for expected in [
            "type parameter `t` must be PascalCase",
            "field `DisplayName` must be snake_case",
            "field `SeatCount` must be snake_case",
        ] {
            assert!(
                found.contains(&expected.to_string()),
                "missing {expected} in {found:?}"
            );
        }
    }

    #[test]
    fn reports_binding_names_in_bodies_and_lambdas() {
        let function = FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier("load"),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            result: type_expression("Int"),
            body: Some(Block {
                id: NodeId(1),
                statements: vec![
                    Statement::Let(Box::new(LetStatement {
                        id: NodeId(2),
                        pattern: binding("BadName"),
                        annotation: None,
                        value: unit_expression(3),
                        span: span(),
                    })),
                    Statement::Return(ReturnStatement {
                        id: NodeId(4),
                        value: Expression {
                            id: NodeId(5),
                            kind: ExpressionKind::Lambda(Lambda {
                                parameters: vec![binding("BadParameter")],
                                body: Body::Expression(Box::new(unit_expression(6))),
                            }),
                            span: span(),
                        },
                        span: span(),
                    }),
                ],
                span: span(),
            }),
            span: span(),
        };
        let found = one_item(Item::Function(function));
        assert!(found.contains(&"variable `BadName` must be snake_case".to_string()));
        assert!(found.contains(&"parameter `BadParameter` must be snake_case".to_string()));
    }

    #[test]
    fn reports_anonymous_record_field_names() {
        let function = FunctionDeclaration {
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
                    value: Expression {
                        id: NodeId(3),
                        kind: ExpressionKind::Record {
                            name: None,
                            fields: vec![FieldInitializer::Field {
                                name: identifier("myField"),
                                value: unit_expression(4),
                            }],
                        },
                        span: span(),
                    },
                    span: span(),
                })],
                span: span(),
            }),
            span: span(),
        };
        assert!(
            one_item(Item::Function(function))
                .contains(&"field `myField` must be snake_case".to_string())
        );
    }

    #[test]
    fn reports_a_pattern_field_written_twice() {
        let pattern = Pattern {
            id: NodeId(9),
            kind: PatternKind::Constructor {
                name: identifier("Invoice"),
                payload: PatternPayload::Fields {
                    fields: vec![
                        FieldPattern {
                            name: identifier("id"),
                            pattern: binding("first"),
                        },
                        FieldPattern {
                            name: identifier("id"),
                            pattern: binding("second"),
                        },
                    ],
                    rest: true,
                },
            },
            span: span(),
        };
        let found = one_item(function_with_parameter("load", pattern));
        assert!(found.contains(&"field `id` is written twice".to_string()));
    }

    #[test]
    fn accepts_underscores_and_digits() {
        assert!(is_snake_case("a1_b2"));
        assert!(is_snake_case("sync_invoices"));
        assert!(!is_snake_case("a__b"));
        assert!(!is_snake_case("a_"));
        assert!(!is_snake_case("_a"));
        assert!(is_pascal_case("A1"));
        assert!(!is_pascal_case("A_1"));
    }
}
