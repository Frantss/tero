use crate::diagnostic::Diagnostic;
use crate::resolve::ResolvedProgram;
use crate::syntax::ast::{
    Block, Body, Element, Expression, ExpressionKind, FieldInitializer, HandlerApplication, Item,
    Lambda, MapElement, MatchArm, PatternKind, Statement, StringPart,
};

const WITH_END_MESSAGE: &str =
    "a `with` block at the end of a block says the same as a `with` line; write `with h();`";
const WITH_PLACEMENT_MESSAGE: &str =
    "a `with` block is only valid as a `let` value or a statement followed by more code";
const ABORT_MESSAGE: &str = "abort is only allowed in a handler's operations";
const THEN_MESSAGE: &str = "`then` is valid only as the result of a machine's `transition`";
const GUARD_MESSAGE: &str = "a guard can't follow `_` or a bare name; match on a Bool instead";

#[derive(Clone, Copy)]
struct Placement {
    abort_allowed: bool,
    result_position: bool,
}

impl Placement {
    fn plain() -> Self {
        Self {
            abort_allowed: false,
            result_position: false,
        }
    }

    fn operation() -> Self {
        Self {
            abort_allowed: true,
            result_position: false,
        }
    }

    fn transition() -> Self {
        Self {
            abort_allowed: false,
            result_position: true,
        }
    }

    fn without_result(self) -> Self {
        Self {
            abort_allowed: self.abort_allowed,
            result_position: false,
        }
    }
}

pub fn check_placement(program: &ResolvedProgram) -> Vec<Diagnostic> {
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
                check_block(body, Placement::plain(), diagnostics);
            }
        }
        Item::Handler(declaration) => {
            let Some(body) = &declaration.body else {
                return;
            };
            for statement in &body.setup {
                check_statement_expression(&statement.value, Placement::plain(), diagnostics);
            }
            for operation in &body.operations {
                check_block(&operation.body, Placement::operation(), diagnostics);
            }
            if let Some(finally) = &body.finally {
                check_block(&finally.body, Placement::plain(), diagnostics);
            }
        }
        Item::HandlerGroup(declaration) => {
            for application in &declaration.handlers {
                check_handler_application(application, Placement::plain(), diagnostics);
            }
        }
        Item::Machine(declaration) => {
            check_block(&declaration.initial.body, Placement::plain(), diagnostics);
            check_block(
                &declaration.transition.body,
                Placement::transition(),
                diagnostics,
            );
        }
    }
}

fn check_handler_application(
    application: &HandlerApplication,
    placement: Placement,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for argument in &application.arguments {
        check_expression(argument, placement.without_result(), false, diagnostics);
    }
}

fn check_statement_expression(
    expression: &Expression,
    placement: Placement,
    diagnostics: &mut Vec<Diagnostic>,
) {
    check_with_placement(expression, None, diagnostics);
    check_expression(expression, placement, true, diagnostics);
}

fn check_block(block: &Block, placement: Placement, diagnostics: &mut Vec<Diagnostic>) {
    let last = block.statements.len().saturating_sub(1);
    for (index, statement) in block.statements.iter().enumerate() {
        let is_last = index == last;
        match statement {
            Statement::Let(statement) => {
                check_with_placement(&statement.value, Some(is_last), diagnostics);
                check_expression(
                    &statement.value,
                    placement.without_result(),
                    true,
                    diagnostics,
                );
            }
            Statement::With(statement) => {
                check_handler_application(
                    &statement.handler,
                    placement.without_result(),
                    diagnostics,
                );
            }
            Statement::Return(statement) => {
                check_with_placement(&statement.value, None, diagnostics);
                let expression_placement = Placement {
                    abort_allowed: placement.abort_allowed,
                    result_position: placement.result_position && is_last,
                };
                check_expression(&statement.value, expression_placement, true, diagnostics);
            }
            Statement::Expression(statement) => {
                check_with_placement(&statement.expression, Some(is_last), diagnostics);
                check_expression(
                    &statement.expression,
                    placement.without_result(),
                    true,
                    diagnostics,
                );
            }
        }
    }
}

fn check_with_placement(
    expression: &Expression,
    last_statement: Option<bool>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !matches!(expression.kind, ExpressionKind::With { .. }) {
        return;
    }
    match last_statement {
        Some(false) => {}
        Some(true) => diagnostics.push(Diagnostic::new(WITH_END_MESSAGE, expression.span)),
        None => diagnostics.push(Diagnostic::new(WITH_PLACEMENT_MESSAGE, expression.span)),
    }
}

fn check_expression(
    expression: &Expression,
    placement: Placement,
    top_level: bool,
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
                    check_expression(value, placement.without_result(), false, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => {
            check_expression(record, placement.without_result(), false, diagnostics);
        }
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_expression(argument, placement.without_result(), false, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    FieldInitializer::Field { value, .. } | FieldInitializer::Spread(value) => {
                        check_expression(value, placement.without_result(), false, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    Element::Item(value) | Element::Spread(value) => {
                        check_expression(value, placement.without_result(), false, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    MapElement::Entry { key, value } => {
                        check_expression(key, placement.without_result(), false, diagnostics);
                        check_expression(value, placement.without_result(), false, diagnostics);
                    }
                    MapElement::Spread(value) => {
                        check_expression(value, placement.without_result(), false, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => {
            check_expression(operand, placement.without_result(), false, diagnostics);
        }
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, placement.without_result(), false, diagnostics);
            check_expression(right, placement.without_result(), false, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            check_expression(head, placement.without_result(), false, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_expression(argument, placement.without_result(), false, diagnostics);
                }
            }
        }
        ExpressionKind::Lambda(lambda) => {
            check_lambda(lambda, diagnostics);
        }
        ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                check_expression(scrutinee, placement.without_result(), false, diagnostics);
            }
            for arm in arms {
                check_match_arm(arm, placement, diagnostics);
            }
        }
        ExpressionKind::With { handlers, body } => {
            if !top_level {
                diagnostics.push(Diagnostic::new(WITH_PLACEMENT_MESSAGE, expression.span));
            }
            for handler in handlers {
                check_handler_application(handler, placement.without_result(), diagnostics);
            }
            check_block(body, placement.without_result(), diagnostics);
        }
        ExpressionKind::Abort(value) => {
            if !placement.abort_allowed {
                diagnostics.push(Diagnostic::new(ABORT_MESSAGE, expression.span));
            }
            check_expression(value, placement.without_result(), false, diagnostics);
        }
        ExpressionKind::Then { state, action } => {
            if !placement.result_position {
                diagnostics.push(Diagnostic::new(THEN_MESSAGE, expression.span));
            }
            check_expression(state, placement.without_result(), false, diagnostics);
            check_expression(action, placement.without_result(), false, diagnostics);
        }
    }
}

fn check_lambda(lambda: &Lambda, diagnostics: &mut Vec<Diagnostic>) {
    match &lambda.body {
        Body::Expression(expression) => {
            check_expression(expression, Placement::plain(), false, diagnostics)
        }
        Body::Block(block) => check_block(block, Placement::plain(), diagnostics),
    }
}

fn check_match_arm(arm: &MatchArm, placement: Placement, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(guard) = &arm.guard {
        if arm.patterns.iter().all(is_irrefutable_pattern) {
            diagnostics.push(Diagnostic::new(GUARD_MESSAGE, guard.span));
        }
        check_expression(guard, placement.without_result(), false, diagnostics);
    }
    match &arm.body {
        Body::Expression(expression) => {
            check_expression(expression, placement, false, diagnostics);
        }
        Body::Block(block) => {
            check_block(block, placement, diagnostics);
        }
    }
}

fn is_irrefutable_pattern(pattern: &crate::syntax::ast::Pattern) -> bool {
    matches!(
        pattern.kind,
        PatternKind::Wildcard | PatternKind::Binding(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{DefinitionId, FileRole, ModuleId, ModuleInfo, ParsedFile, Scope};
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        Block, Callee, Expression, ExpressionKind, File, FunctionDeclaration, Identifier, Lambda,
        MachineDeclaration, MatchArm, NodeId, Pattern, QualifiedName, ReturnStatement, Statement,
        TypeExpression, TypeExpressionKind, WithStatement,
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

    fn unit(id: u32) -> Expression {
        expression(ExpressionKind::Unit, id)
    }

    fn with_block(id: u32, body: Block) -> Expression {
        expression(
            ExpressionKind::With {
                handlers: vec![crate::syntax::ast::HandlerApplication {
                    id: NodeId(id + 1),
                    handler: identifier("fail_to_result"),
                    type_arguments: Vec::new(),
                    arguments: Vec::new(),
                    span: span(),
                }],
                body,
            },
            id,
        )
    }

    fn block(statements: Vec<Statement>, id: u32) -> Block {
        Block {
            id: NodeId(id),
            statements,
            span: span(),
        }
    }

    fn expression_statement(expression: Expression) -> Statement {
        Statement::Expression(crate::syntax::ast::ExpressionStatement {
            id: NodeId(expression.id.0 + 1),
            expression,
            span: span(),
        })
    }

    fn return_statement(value: Expression, id: u32) -> Statement {
        Statement::Return(ReturnStatement {
            id: NodeId(id),
            value,
            span: span(),
        })
    }

    fn function_with_body(body: Block) -> Item {
        Item::Function(FunctionDeclaration {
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
        })
    }

    fn messages(item: Item) -> Vec<String> {
        check_placement(&program_with(vec![item]))
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    fn messages_for_body(body: Block) -> Vec<String> {
        messages(function_with_body(body))
    }

    fn empty_with_body(id: u32) -> Block {
        block(vec![return_statement(unit(id + 2), id + 3)], id)
    }

    #[test]
    fn accepts_a_with_block_with_more_statements_after_it() {
        let body = block(
            vec![
                expression_statement(with_block(1, empty_with_body(10))),
                return_statement(unit(20), 21),
            ],
            30,
        );
        assert_eq!(messages_for_body(body), Vec::<String>::new());
    }

    #[test]
    fn accepts_a_with_block_as_a_let_value_with_more_statements_after_it() {
        let body = block(
            vec![
                Statement::Let(Box::new(crate::syntax::ast::LetStatement {
                    id: NodeId(1),
                    pattern: Pattern {
                        id: NodeId(2),
                        kind: PatternKind::Binding(identifier("outcome")),
                        span: span(),
                    },
                    annotation: None,
                    value: with_block(3, empty_with_body(10)),
                    span: span(),
                })),
                return_statement(unit(20), 21),
            ],
            30,
        );
        assert_eq!(messages_for_body(body), Vec::<String>::new());
    }

    #[test]
    fn reports_a_with_block_at_the_end_of_a_block() {
        let body = block(
            vec![expression_statement(with_block(1, empty_with_body(10)))],
            30,
        );
        assert_eq!(messages_for_body(body), vec![WITH_END_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_a_with_block_in_a_nested_position() {
        let nested = expression(
            ExpressionKind::Call {
                callee: Callee::Name(identifier("f")),
                arguments: vec![with_block(2, empty_with_body(10))],
            },
            1,
        );
        let body = block(vec![return_statement(nested, 20)], 30);
        let found = messages_for_body(body);
        assert_eq!(found, vec![WITH_PLACEMENT_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_abort_outside_a_handler_operation() {
        let body = block(
            vec![return_statement(
                expression(ExpressionKind::Abort(Box::new(unit(2))), 1),
                3,
            )],
            30,
        );
        assert_eq!(messages_for_body(body), vec![ABORT_MESSAGE.to_string()]);
    }

    #[test]
    fn accepts_abort_inside_a_handler_operation() {
        let handler = Item::Handler(crate::syntax::ast::HandlerDeclaration {
            id: NodeId(0),
            name: identifier("fail_to_result"),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            effect: crate::syntax::ast::EffectReference {
                name: identifier("Fail"),
                arguments: Vec::new(),
                span: span(),
            },
            body: Some(crate::syntax::ast::HandlerBody {
                setup: Vec::new(),
                operations: vec![crate::syntax::ast::OperationImplementation {
                    id: NodeId(1),
                    name: identifier("fail"),
                    parameters: vec![Pattern {
                        id: NodeId(2),
                        kind: PatternKind::Binding(identifier("error")),
                        span: span(),
                    }],
                    body: block(
                        vec![expression_statement(expression(
                            ExpressionKind::Abort(Box::new(unit(4))),
                            3,
                        ))],
                        31,
                    ),
                    span: span(),
                }],
                finally: None,
            }),
            span: span(),
        });
        assert_eq!(messages(handler), Vec::<String>::new());
    }

    #[test]
    fn reports_abort_inside_a_lambda_within_a_handler_operation() {
        let lambda = expression(
            ExpressionKind::Lambda(Lambda {
                parameters: Vec::new(),
                body: Body::Expression(Box::new(expression(
                    ExpressionKind::Abort(Box::new(unit(4))),
                    3,
                ))),
            }),
            2,
        );
        let handler = Item::Handler(crate::syntax::ast::HandlerDeclaration {
            id: NodeId(0),
            name: identifier("fail_to_result"),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            effect: crate::syntax::ast::EffectReference {
                name: identifier("Fail"),
                arguments: Vec::new(),
                span: span(),
            },
            body: Some(crate::syntax::ast::HandlerBody {
                setup: Vec::new(),
                operations: vec![crate::syntax::ast::OperationImplementation {
                    id: NodeId(1),
                    name: identifier("fail"),
                    parameters: Vec::new(),
                    body: block(vec![expression_statement(lambda)], 31),
                    span: span(),
                }],
                finally: None,
            }),
            span: span(),
        });
        assert_eq!(messages(handler), vec![ABORT_MESSAGE.to_string()]);
    }

    fn machine_with_transition(transition_body: Block) -> Item {
        Item::Machine(MachineDeclaration {
            id: NodeId(0),
            name: identifier("counter"),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            machine: crate::syntax::ast::EffectReference {
                name: identifier("Machine"),
                arguments: Vec::new(),
                span: span(),
            },
            initial: crate::syntax::ast::MachineOperation {
                id: NodeId(1),
                name: identifier("initial"),
                parameters: Vec::new(),
                body: block(Vec::new(), 2),
                span: span(),
            },
            transition: crate::syntax::ast::MachineOperation {
                id: NodeId(3),
                name: identifier("transition"),
                parameters: Vec::new(),
                body: transition_body,
                span: span(),
            },
            span: span(),
        })
    }

    fn then_expression(id: u32) -> Expression {
        expression(
            ExpressionKind::Then {
                state: Box::new(name(id + 1, "next")),
                action: Box::new(expression(
                    ExpressionKind::Lambda(Lambda {
                        parameters: Vec::new(),
                        body: Body::Expression(Box::new(unit(id + 3))),
                    }),
                    id + 2,
                )),
            },
            id,
        )
    }

    #[test]
    fn accepts_then_as_the_transition_result_through_a_match() {
        let match_expression = expression(
            ExpressionKind::Match {
                scrutinees: vec![name(10, "event")],
                arms: vec![MatchArm {
                    id: NodeId(11),
                    patterns: vec![Pattern {
                        id: NodeId(12),
                        kind: PatternKind::Wildcard,
                        span: span(),
                    }],
                    guard: None,
                    body: Body::Expression(Box::new(then_expression(13))),
                    span: span(),
                }],
            },
            9,
        );
        let body = block(vec![return_statement(match_expression, 20)], 30);
        assert_eq!(
            messages(machine_with_transition(body)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_then_in_initial() {
        let initial_body = block(vec![return_statement(then_expression(5), 6)], 7);
        let machine = Item::Machine(MachineDeclaration {
            id: NodeId(0),
            name: identifier("counter"),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            machine: crate::syntax::ast::EffectReference {
                name: identifier("Machine"),
                arguments: Vec::new(),
                span: span(),
            },
            initial: crate::syntax::ast::MachineOperation {
                id: NodeId(1),
                name: identifier("initial"),
                parameters: Vec::new(),
                body: initial_body,
                span: span(),
            },
            transition: crate::syntax::ast::MachineOperation {
                id: NodeId(2),
                name: identifier("transition"),
                parameters: Vec::new(),
                body: block(Vec::new(), 3),
                span: span(),
            },
            span: span(),
        });
        assert_eq!(messages(machine), vec![THEN_MESSAGE.to_string()]);
    }

    #[test]
    fn reports_then_outside_the_result_position() {
        let let_statement = Statement::Let(Box::new(crate::syntax::ast::LetStatement {
            id: NodeId(1),
            pattern: Pattern {
                id: NodeId(2),
                kind: PatternKind::Binding(identifier("next")),
                span: span(),
            },
            annotation: None,
            value: then_expression(5),
            span: span(),
        }));
        let body = block(vec![let_statement, return_statement(unit(20), 21)], 30);
        assert_eq!(
            messages(machine_with_transition(body)),
            vec![THEN_MESSAGE.to_string()]
        );
    }

    #[test]
    fn reports_a_guard_after_a_wildcard() {
        let match_expression = expression(
            ExpressionKind::Match {
                scrutinees: vec![name(10, "value")],
                arms: vec![MatchArm {
                    id: NodeId(11),
                    patterns: vec![Pattern {
                        id: NodeId(12),
                        kind: PatternKind::Wildcard,
                        span: span(),
                    }],
                    guard: Some(name(13, "condition")),
                    body: Body::Expression(Box::new(unit(14))),
                    span: span(),
                }],
            },
            9,
        );
        let body = block(vec![return_statement(match_expression, 20)], 30);
        assert_eq!(messages_for_body(body), vec![GUARD_MESSAGE.to_string()]);
    }

    #[test]
    fn accepts_a_guard_after_a_constructor_pattern() {
        let match_expression = expression(
            ExpressionKind::Match {
                scrutinees: vec![name(10, "value")],
                arms: vec![MatchArm {
                    id: NodeId(11),
                    patterns: vec![Pattern {
                        id: NodeId(12),
                        kind: PatternKind::Boolean(true),
                        span: span(),
                    }],
                    guard: Some(name(13, "condition")),
                    body: Body::Expression(Box::new(unit(14))),
                    span: span(),
                }],
            },
            9,
        );
        let body = block(vec![return_statement(match_expression, 20)], 30);
        assert_eq!(messages_for_body(body), Vec::<String>::new());
    }

    #[test]
    fn reports_a_with_line_argument_that_contains_a_with_block() {
        let body = block(
            vec![Statement::With(WithStatement {
                id: NodeId(1),
                handler: crate::syntax::ast::HandlerApplication {
                    id: NodeId(2),
                    handler: identifier("fixed_clock"),
                    type_arguments: Vec::new(),
                    arguments: vec![with_block(3, empty_with_body(10))],
                    span: span(),
                },
                span: span(),
            })],
            30,
        );
        assert_eq!(
            messages_for_body(body),
            vec![WITH_PLACEMENT_MESSAGE.to_string()]
        );
    }
}
