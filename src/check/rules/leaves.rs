use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use crate::syntax::ast::{
    Block, Body, Element, Expression, ExpressionKind, FieldInitializer, HandlerApplication, Item,
    Lambda, MapElement, MatchArm, Statement, StringPart,
};

const LEAF_MESSAGE: &str = "a call's arguments must be leaves (names, literals, field accesses, record and list literals, lambdas, constructors of leaves); move this into a `let` or a pipe";
const PIPE_HEAD_MESSAGE: &str = "a pipe's head must be a leaf; bind it with `let` first";
const PIPE_STEPS_MESSAGE: &str = "a pipe needs at least two steps; write a single call as `f(x)`";

pub fn check_leaves_and_pipes(program: &ResolvedProgram) -> Vec<Diagnostic> {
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
        Item::Import(_)
        | Item::Layer(_)
        | Item::Layers(_)
        | Item::Export(_)
        | Item::Type(_)
        | Item::TypeAlias(_)
        | Item::Effect(_) => {}
        Item::Function(declaration) => {
            if let Some(body) = &declaration.body {
                check_block(body, diagnostics);
            }
        }
        Item::Handler(declaration) => {
            let Some(body) = &declaration.body else {
                return;
            };
            for statement in &body.setup {
                check_expression(&statement.value, diagnostics);
            }
            for operation in &body.operations {
                check_block(&operation.body, diagnostics);
            }
            if let Some(finally) = &body.finally {
                check_block(&finally.body, diagnostics);
            }
        }
        Item::HandlerGroup(declaration) => {
            for application in &declaration.handlers {
                check_handler_application(application, diagnostics);
            }
        }
        Item::Machine(declaration) => {
            check_block(&declaration.initial.body, diagnostics);
            check_block(&declaration.transition.body, diagnostics);
        }
    }
}

fn check_handler_application(application: &HandlerApplication, diagnostics: &mut Vec<Diagnostic>) {
    for argument in &application.arguments {
        check_leaf_position(argument, diagnostics);
        check_expression(argument, diagnostics);
    }
}

fn check_leaf_position(expression: &Expression, diagnostics: &mut Vec<Diagnostic>) {
    if !is_leaf(expression) {
        diagnostics.push(Diagnostic::new(LEAF_MESSAGE, expression.span));
    }
}

fn check_block(block: &Block, diagnostics: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => check_expression(&statement.value, diagnostics),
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
    check_body(&lambda.body, diagnostics);
}

fn check_match_arm(arm: &MatchArm, diagnostics: &mut Vec<Diagnostic>) {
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
                if let StringPart::Interpolation(value) = part {
                    check_expression(value, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => check_expression(record, diagnostics),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_leaf_position(argument, diagnostics);
                check_expression(argument, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    FieldInitializer::Field { value, .. } => check_expression(value, diagnostics),
                    FieldInitializer::Spread(value) => check_expression(value, diagnostics),
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    Element::Item(value) | Element::Spread(value) => {
                        check_expression(value, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    MapElement::Entry { key, value } => {
                        check_expression(key, diagnostics);
                        check_expression(value, diagnostics);
                    }
                    MapElement::Spread(value) => check_expression(value, diagnostics),
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => check_expression(operand, diagnostics),
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, diagnostics);
            check_expression(right, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            if !is_leaf(head) {
                diagnostics.push(Diagnostic::new(PIPE_HEAD_MESSAGE, head.span));
            }
            if steps.len() < 2 {
                diagnostics.push(Diagnostic::new(PIPE_STEPS_MESSAGE, expression.span));
            }
            check_expression(head, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_leaf_position(argument, diagnostics);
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
        ExpressionKind::Abort(value) => {
            check_leaf_position(value, diagnostics);
            check_expression(value, diagnostics);
        }
        ExpressionKind::Then { state, action } => {
            if !matches!(
                action.kind,
                ExpressionKind::Lambda(_) | ExpressionKind::Name(_)
            ) {
                diagnostics.push(Diagnostic::new(LEAF_MESSAGE, action.span));
            }
            check_expression(state, diagnostics);
            check_expression(action, diagnostics);
        }
    }
}

fn is_leaf(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Integer(_)
        | ExpressionKind::Float(_)
        | ExpressionKind::Decimal(_)
        | ExpressionKind::Boolean(_)
        | ExpressionKind::Unit
        | ExpressionKind::Name(_)
        | ExpressionKind::Constructor(_)
        | ExpressionKind::Qualified { .. }
        | ExpressionKind::Lambda(_) => true,
        ExpressionKind::String(parts) => parts.iter().all(|part| match part {
            StringPart::Literal(_) => true,
            StringPart::Interpolation(value) => is_field_path(value),
        }),
        ExpressionKind::Field { record, .. } => is_leaf(record),
        ExpressionKind::Call { callee, arguments } => {
            matches!(callee, crate::syntax::ast::Callee::Constructor(_))
                && arguments.iter().all(is_leaf)
        }
        ExpressionKind::Record { fields, .. } => fields.iter().all(|field| match field {
            FieldInitializer::Field { value, .. } => is_leaf(value),
            FieldInitializer::Spread(value) => is_leaf(value),
        }),
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            elements.iter().all(|element| match element {
                Element::Item(value) | Element::Spread(value) => is_leaf(value),
            })
        }
        ExpressionKind::Map(elements) => elements.iter().all(|element| match element {
            MapElement::Entry { key, value } => is_leaf(key) && is_leaf(value),
            MapElement::Spread(value) => is_leaf(value),
        }),
        ExpressionKind::Unary { .. }
        | ExpressionKind::Binary { .. }
        | ExpressionKind::Pipe { .. }
        | ExpressionKind::Match { .. }
        | ExpressionKind::With { .. }
        | ExpressionKind::Abort(_)
        | ExpressionKind::Then { .. } => false,
    }
}

fn is_field_path(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Name(_) => true,
        ExpressionKind::Field { record, .. } => is_field_path(record),
        _ => false,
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
        Block, Callee, File, Identifier, Lambda, NodeId, Pattern, PatternKind, PipeStep,
        QualifiedName, ReturnStatement, TypeExpression, TypeExpressionKind,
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

    fn name(id: u32, value: &str) -> Expression {
        expression(ExpressionKind::Name(identifier(value)), id)
    }

    fn call(id: u32, callee: &str, arguments: Vec<Expression>) -> Expression {
        expression(
            ExpressionKind::Call {
                callee: Callee::Name(identifier(callee)),
                arguments,
            },
            id,
        )
    }

    fn function_returning(value: Expression) -> Item {
        Item::Function(crate::syntax::ast::FunctionDeclaration {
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
                    value,
                    span: span(),
                })],
                span: span(),
            }),
            span: span(),
        })
    }

    fn messages(item: Item) -> Vec<String> {
        check_leaves_and_pipes(&program_with(vec![item]))
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    #[test]
    fn accepts_leaf_arguments() {
        let record = expression(
            ExpressionKind::Record {
                name: None,
                fields: vec![FieldInitializer::Field {
                    name: identifier("total"),
                    value: name(11, "total"),
                }],
            },
            9,
        );
        let found = messages(function_returning(call(
            1,
            "load",
            vec![
                name(2, "invoice"),
                expression(ExpressionKind::Integer("1".to_string()), 3),
                expression(
                    ExpressionKind::String(vec![
                        StringPart::Literal("id ".to_string()),
                        StringPart::Interpolation(name(4, "invoice")),
                    ]),
                    4,
                ),
                expression(
                    ExpressionKind::Field {
                        record: Box::new(name(5, "invoice")),
                        field: identifier("id"),
                    },
                    6,
                ),
                record,
                expression(
                    ExpressionKind::Lambda(Lambda {
                        parameters: Vec::new(),
                        body: Body::Expression(Box::new(expression(ExpressionKind::Unit, 7))),
                    }),
                    8,
                ),
                expression(ExpressionKind::Constructor(identifier("None")), 12),
            ],
        )));
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_a_call_argument_that_is_a_call() {
        let found = messages(function_returning(call(
            1,
            "f",
            vec![call(2, "g", vec![name(3, "x")])],
        )));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_call_inside_a_leaf_literal_argument() {
        let record = expression(
            ExpressionKind::Record {
                name: None,
                fields: vec![FieldInitializer::Field {
                    name: identifier("total"),
                    value: call(2, "g", vec![name(3, "x")]),
                }],
            },
            4,
        );
        let found = messages(function_returning(call(1, "f", vec![record])));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_pipe_head_that_is_a_call() {
        let pipe = expression(
            ExpressionKind::Pipe {
                head: Box::new(call(2, "f", vec![name(3, "x")])),
                steps: vec![
                    PipeStep {
                        id: NodeId(4),
                        callee: Callee::Name(identifier("Array.map")),
                        arguments: Vec::new(),
                        span: span(),
                    },
                    PipeStep {
                        id: NodeId(5),
                        callee: Callee::Name(identifier("Array.sum")),
                        arguments: Vec::new(),
                        span: span(),
                    },
                ],
            },
            1,
        );
        let found = messages(function_returning(pipe));
        assert_eq!(found, vec![PIPE_HEAD_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_single_step_pipe() {
        let pipe = expression(
            ExpressionKind::Pipe {
                head: Box::new(name(2, "items")),
                steps: vec![PipeStep {
                    id: NodeId(3),
                    callee: Callee::Name(identifier("Array.sum")),
                    arguments: Vec::new(),
                    span: span(),
                }],
            },
            1,
        );
        let found = messages(function_returning(pipe));
        assert_eq!(found, vec![PIPE_STEPS_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_pipe_step_argument_that_is_a_call() {
        let pipe = expression(
            ExpressionKind::Pipe {
                head: Box::new(name(2, "items")),
                steps: vec![
                    PipeStep {
                        id: NodeId(3),
                        callee: Callee::Name(identifier("Array.map")),
                        arguments: vec![call(4, "g", vec![name(5, "x")])],
                        span: span(),
                    },
                    PipeStep {
                        id: NodeId(6),
                        callee: Callee::Name(identifier("Array.sum")),
                        arguments: Vec::new(),
                        span: span(),
                    },
                ],
            },
            1,
        );
        let found = messages(function_returning(pipe));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_with_argument_that_is_a_call() {
        let with = expression(
            ExpressionKind::With {
                handlers: vec![HandlerApplication {
                    id: NodeId(2),
                    handler: identifier("fixed_clock"),
                    type_arguments: Vec::new(),
                    arguments: vec![call(3, "instant", vec![name(4, "x")])],
                    span: span(),
                }],
                body: Block {
                    id: NodeId(5),
                    statements: Vec::new(),
                    span: span(),
                },
            },
            1,
        );
        let found = messages(function_returning(with));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_an_abort_argument_that_is_not_a_leaf() {
        let abort = expression(
            ExpressionKind::Abort(Box::new(call(2, "g", vec![name(3, "x")]))),
            1,
        );
        let found = messages(function_returning(abort));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_then_action_that_is_not_a_lambda_or_name() {
        let then = expression(
            ExpressionKind::Then {
                state: Box::new(name(2, "state")),
                action: Box::new(expression(ExpressionKind::Unit, 3)),
            },
            1,
        );
        let found = messages(function_returning(then));
        assert_eq!(found, vec![LEAF_MESSAGE.to_string()]);
    }

    #[test]
    fn accepts_a_record_of_lambdas_as_one_argument() {
        let record = expression(
            ExpressionKind::Record {
                name: None,
                fields: vec![FieldInitializer::Field {
                    name: identifier("user"),
                    value: expression(
                        ExpressionKind::Lambda(Lambda {
                            parameters: vec![Pattern {
                                id: NodeId(5),
                                kind: PatternKind::Wildcard,
                                span: span(),
                            }],
                            body: Body::Expression(Box::new(call(
                                6,
                                "load_user",
                                vec![name(7, "id")],
                            ))),
                        }),
                        4,
                    ),
                }],
            },
            3,
        );
        let join = call(1, "Task.join", vec![record]);
        assert_eq!(messages(function_returning(join)), Vec::<String>::new());
    }
}
