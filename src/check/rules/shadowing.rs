use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionKind, ParsedFile, ResolvedProgram};
use crate::syntax::ast::{
    ArrayRest, Block, Body, Element, Expression, ExpressionKind, FieldInitializer,
    HandlerApplication, Item, Lambda, MapElement, MatchArm, Parameter, Pattern, PatternKind,
    PatternPayload, Statement, StringPart,
};

pub fn check_shadowing(program: &ResolvedProgram) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in &program.files {
        let base = file_value_names(program, file);
        let mut checker = Shadowing {
            base: &base,
            scopes: Vec::new(),
            diagnostics: &mut diagnostics,
        };
        checker.file(file);
    }
    diagnostics
}

struct Shadowing<'a> {
    base: &'a HashSet<String>,
    scopes: Vec<HashMap<String, ()>>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

fn file_value_names(program: &ResolvedProgram, file: &ParsedFile) -> HashSet<String> {
    let mut names = HashSet::new();
    for (name, definition) in &file.scope.values {
        if name.contains('.') {
            continue;
        }
        let Some(definition) = program.definitions.get(definition.0 as usize) else {
            continue;
        };
        if matches!(
            definition.kind,
            DefinitionKind::Function {
                namespace: None,
                ..
            } | DefinitionKind::Handler(_)
                | DefinitionKind::HandlerGroup(_)
                | DefinitionKind::Machine(_)
        ) {
            names.insert(name.clone());
        }
    }
    names
}

impl Shadowing<'_> {
    fn file(&mut self, file: &ParsedFile) {
        for item in &file.ast.items {
            self.item(item);
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Import(_)
            | Item::Layer(_)
            | Item::Layers(_)
            | Item::Export(_)
            | Item::Type(_)
            | Item::TypeAlias(_)
            | Item::Effect(_) => {}
            Item::Function(declaration) => {
                self.push_scope();
                self.bind_parameters(&declaration.parameters);
                if let Some(body) = &declaration.body {
                    self.block(body);
                }
                self.pop_scope();
            }
            Item::Handler(declaration) => {
                self.push_scope();
                self.bind_parameters(&declaration.parameters);
                let Some(body) = &declaration.body else {
                    self.pop_scope();
                    return;
                };
                for statement in &body.setup {
                    self.expression(&statement.value);
                    self.bind_pattern(&statement.pattern);
                }
                for operation in &body.operations {
                    let saved = self.scopes.clone();
                    self.push_scope();
                    self.bind_patterns(&operation.parameters);
                    self.block(&operation.body);
                    self.scopes = saved;
                }
                if let Some(finally) = &body.finally {
                    let saved = self.scopes.clone();
                    self.push_scope();
                    self.block(&finally.body);
                    self.scopes = saved;
                }
                self.pop_scope();
            }
            Item::HandlerGroup(declaration) => {
                self.push_scope();
                self.bind_parameters(&declaration.parameters);
                for application in &declaration.handlers {
                    self.handler_application(application);
                }
                self.pop_scope();
            }
            Item::Machine(declaration) => {
                self.push_scope();
                self.bind_parameters(&declaration.parameters);
                for operation in [&declaration.initial, &declaration.transition] {
                    let saved = self.scopes.clone();
                    self.push_scope();
                    self.bind_patterns(&operation.parameters);
                    self.block(&operation.body);
                    self.scopes = saved;
                }
                self.pop_scope();
            }
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn bind_name(&mut self, name: &str, span: crate::span::Span) {
        if name == "_" {
            return;
        }
        let visible =
            self.base.contains(name) || self.scopes.iter().any(|scope| scope.contains_key(name));
        if visible {
            self.diagnostics.push(Diagnostic::new(
                format!("`{name}` is already defined; pick another name"),
                span,
            ));
        } else if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ());
        }
    }

    fn bind_parameters(&mut self, parameters: &[Parameter]) {
        for parameter in parameters {
            self.bind_pattern(&parameter.pattern);
        }
    }

    fn bind_patterns(&mut self, patterns: &[Pattern]) {
        for pattern in patterns {
            self.bind_pattern(pattern);
        }
    }

    fn bind_pattern(&mut self, pattern: &Pattern) {
        match &pattern.kind {
            PatternKind::Wildcard
            | PatternKind::Integer(_)
            | PatternKind::Decimal(_)
            | PatternKind::String(_)
            | PatternKind::Boolean(_)
            | PatternKind::Unit => {}
            PatternKind::Binding(identifier) => self.bind_name(&identifier.name, identifier.span),
            PatternKind::Constructor { payload, .. } => match payload {
                PatternPayload::None => {}
                PatternPayload::Positional(inner) => self.bind_pattern(inner),
                PatternPayload::Fields { fields, .. } => {
                    for field in fields {
                        self.bind_pattern(&field.pattern);
                    }
                }
            },
            PatternKind::AnonymousRecord { fields, .. } => {
                for field in fields {
                    self.bind_pattern(&field.pattern);
                }
            }
            PatternKind::Array { items, rest } => {
                for item in items {
                    self.bind_pattern(item);
                }
                if let Some(ArrayRest::Bind(inner)) = rest {
                    self.bind_pattern(inner);
                }
            }
        }
    }

    fn block(&mut self, block: &Block) {
        self.push_scope();
        for statement in &block.statements {
            match statement {
                Statement::Let(statement) => {
                    self.expression(&statement.value);
                    self.bind_pattern(&statement.pattern);
                }
                Statement::With(statement) => self.handler_application(&statement.handler),
                Statement::Return(statement) => self.expression(&statement.value),
                Statement::Expression(statement) => self.expression(&statement.expression),
            }
        }
        self.pop_scope();
    }

    fn body(&mut self, body: &Body) {
        match body {
            Body::Expression(expression) => self.expression(expression),
            Body::Block(block) => self.block(block),
        }
    }

    fn lambda(&mut self, lambda: &Lambda) {
        self.push_scope();
        self.bind_patterns(&lambda.parameters);
        self.body(&lambda.body);
        self.pop_scope();
    }

    fn match_arm(&mut self, arm: &MatchArm) {
        self.push_scope();
        for pattern in &arm.patterns {
            self.bind_pattern(pattern);
        }
        if let Some(guard) = &arm.guard {
            self.expression(guard);
        }
        self.body(&arm.body);
        self.pop_scope();
    }

    fn handler_application(&mut self, application: &HandlerApplication) {
        for argument in &application.arguments {
            self.expression(argument);
        }
    }

    fn expression(&mut self, expression: &Expression) {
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
                        self.expression(value);
                    }
                }
            }
            ExpressionKind::Field { record, .. } => self.expression(record),
            ExpressionKind::Call { arguments, .. } => {
                for argument in arguments {
                    self.expression(argument);
                }
            }
            ExpressionKind::Record { fields, .. } => {
                for field in fields {
                    match field {
                        FieldInitializer::Field { value, .. } | FieldInitializer::Spread(value) => {
                            self.expression(value);
                        }
                    }
                }
            }
            ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
                for element in elements {
                    match element {
                        Element::Item(value) | Element::Spread(value) => self.expression(value),
                    }
                }
            }
            ExpressionKind::Map(elements) => {
                for element in elements {
                    match element {
                        MapElement::Entry { key, value } => {
                            self.expression(key);
                            self.expression(value);
                        }
                        MapElement::Spread(value) => self.expression(value),
                    }
                }
            }
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Pipe { head, steps } => {
                self.expression(head);
                for step in steps {
                    for argument in &step.arguments {
                        self.expression(argument);
                    }
                }
            }
            ExpressionKind::Lambda(lambda) => self.lambda(lambda),
            ExpressionKind::Match { scrutinees, arms } => {
                for scrutinee in scrutinees {
                    self.expression(scrutinee);
                }
                for arm in arms {
                    self.match_arm(arm);
                }
            }
            ExpressionKind::With { handlers, body } => {
                for handler in handlers {
                    self.handler_application(handler);
                }
                self.block(body);
            }
            ExpressionKind::Abort(value) => self.expression(value),
            ExpressionKind::Then { state, action } => {
                self.expression(state);
                self.expression(action);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{
        Definition, DefinitionId, FileRole, ItemIndex, ModuleId, ModuleInfo, ParsedFile,
        ResolvedProgram, Scope,
    };
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        Block, Body, Callee, Expression, ExpressionKind, FieldPattern, File, FunctionDeclaration,
        Identifier, Lambda, LetStatement, MatchArm, NodeId, Pattern, PatternKind, PatternPayload,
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

    fn binding(id: u32, name: &str) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Binding(identifier(name)),
            span: span(),
        }
    }

    fn program_with(
        items: Vec<Item>,
        definitions: Vec<Definition>,
        values: HashMap<String, DefinitionId>,
    ) -> ResolvedProgram {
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
                scope: Scope {
                    types: HashMap::new(),
                    values,
                },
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

    fn plain_program(items: Vec<Item>) -> ResolvedProgram {
        program_with(items, Vec::new(), HashMap::new())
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

    fn block(statements: Vec<Statement>, id: u32) -> Block {
        Block {
            id: NodeId(id),
            statements,
            span: span(),
        }
    }

    fn let_statement(id: u32, pattern: Pattern, value: Expression) -> Statement {
        Statement::Let(Box::new(LetStatement {
            id: NodeId(id),
            pattern,
            annotation: None,
            value,
            span: span(),
        }))
    }

    fn return_statement(value: Expression, id: u32) -> Statement {
        Statement::Return(ReturnStatement {
            id: NodeId(id),
            value,
            span: span(),
        })
    }

    fn function(name_value: &str, parameters: Vec<Pattern>, body: Block) -> Item {
        Item::Function(FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier(name_value),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: parameters
                .into_iter()
                .enumerate()
                .map(|(index, pattern)| Parameter {
                    id: NodeId(100 + index as u32),
                    pattern,
                    parameter_type: type_expression("Int"),
                    span: span(),
                })
                .collect(),
            needs: None,
            result: type_expression("Int"),
            body: Some(body),
            span: span(),
        })
    }

    fn messages(program: &ResolvedProgram) -> Vec<String> {
        check_shadowing(program)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    #[test]
    fn reports_a_let_that_shadows_an_enclosing_let() {
        let body = block(
            vec![
                let_statement(1, binding(2, "invoice"), unit(3)),
                Statement::Expression(crate::syntax::ast::ExpressionStatement {
                    id: NodeId(4),
                    expression: Expression {
                        id: NodeId(5),
                        kind: ExpressionKind::Lambda(Lambda {
                            parameters: Vec::new(),
                            body: Body::Block(block(
                                vec![let_statement(6, binding(7, "invoice"), unit(8))],
                                9,
                            )),
                        }),
                        span: span(),
                    },
                    span: span(),
                }),
            ],
            10,
        );
        let found = messages(&plain_program(vec![function("main", Vec::new(), body)]));
        assert_eq!(
            found,
            vec!["`invoice` is already defined; pick another name".to_string()]
        );
    }

    #[test]
    fn reports_a_parameter_that_names_a_file_scope_function() {
        let definitions = vec![Definition {
            id: DefinitionId(0),
            name: "invoice".to_string(),
            module: ModuleId(0),
            kind: DefinitionKind::Function {
                item: ItemIndex {
                    file: FileId(0),
                    index: 0,
                },
                namespace: None,
            },
            span: None,
        }];
        let mut values = HashMap::new();
        values.insert("invoice".to_string(), DefinitionId(0));
        let body = block(vec![return_statement(unit(1), 2)], 3);
        let program = program_with(
            vec![function("main", vec![binding(4, "invoice")], body)],
            definitions,
            values,
        );
        assert_eq!(
            messages(&program),
            vec!["`invoice` is already defined; pick another name".to_string()]
        );
    }

    #[test]
    fn accepts_sibling_scopes_reusing_a_name() {
        let lambda = |id: u32| Expression {
            id: NodeId(id),
            kind: ExpressionKind::Lambda(Lambda {
                parameters: vec![binding(id + 1, "invoice")],
                body: Body::Expression(Box::new(unit(id + 2))),
            }),
            span: span(),
        };
        let first = let_statement(1, binding(2, "first"), lambda(3));
        let second = let_statement(10, binding(11, "second"), lambda(12));
        let body = block(vec![first, second, return_statement(unit(20), 21)], 30);
        assert_eq!(
            messages(&plain_program(vec![function("main", Vec::new(), body)])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_one_pattern_binding_a_name_twice() {
        let pattern = Pattern {
            id: NodeId(1),
            kind: PatternKind::AnonymousRecord {
                fields: vec![
                    FieldPattern {
                        name: identifier("a"),
                        pattern: binding(2, "value"),
                    },
                    FieldPattern {
                        name: identifier("b"),
                        pattern: binding(3, "value"),
                    },
                ],
                rest: true,
            },
            span: span(),
        };
        let body = block(
            vec![
                let_statement(4, pattern, unit(5)),
                return_statement(unit(6), 7),
            ],
            8,
        );
        let found = messages(&plain_program(vec![function("main", Vec::new(), body)]));
        assert_eq!(
            found,
            vec!["`value` is already defined; pick another name".to_string()]
        );
    }

    #[test]
    fn accepts_two_match_arms_reusing_a_name() {
        let arm = |id: u32| MatchArm {
            id: NodeId(id),
            patterns: vec![binding(id + 1, "value")],
            guard: None,
            body: Body::Expression(Box::new(unit(id + 2))),
            span: span(),
        };
        let match_expression = Expression {
            id: NodeId(1),
            kind: ExpressionKind::Match {
                scrutinees: vec![name(2, "first"), name(3, "second")],
                arms: vec![arm(4), arm(10)],
            },
            span: span(),
        };
        let body = block(vec![return_statement(match_expression, 20)], 30);
        assert_eq!(
            messages(&plain_program(vec![function("main", Vec::new(), body)])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn accepts_handler_operations_reusing_a_parameter_name() {
        let operation = |id: u32, name_value: &str| crate::syntax::ast::OperationImplementation {
            id: NodeId(id),
            name: identifier(name_value),
            parameters: vec![binding(id + 1, "value")],
            body: block(vec![return_statement(unit(id + 2), id + 3)], id + 4),
            span: span(),
        };
        let handler = Item::Handler(crate::syntax::ast::HandlerDeclaration {
            id: NodeId(0),
            name: identifier("quiet_log"),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            effect: crate::syntax::ast::EffectReference {
                name: identifier("Log"),
                arguments: Vec::new(),
                span: span(),
            },
            body: Some(crate::syntax::ast::HandlerBody {
                setup: Vec::new(),
                operations: vec![operation(1, "write"), operation(10, "flush")],
                finally: None,
            }),
            span: span(),
        });
        assert_eq!(
            messages(&plain_program(vec![handler])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn accepts_a_record_pattern_field_binding_a_parameter_name() {
        let pattern = Pattern {
            id: NodeId(1),
            kind: PatternKind::Constructor {
                name: identifier("Customer"),
                payload: PatternPayload::Fields {
                    fields: vec![FieldPattern {
                        name: identifier("name"),
                        pattern: binding(2, "name"),
                    }],
                    rest: true,
                },
            },
            span: span(),
        };
        let body = block(vec![return_statement(unit(3), 4)], 5);
        assert_eq!(
            messages(&plain_program(vec![function("label", vec![pattern], body)])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_a_shadowed_parameter_in_a_nested_call_argument() {
        let lambda = Expression {
            id: NodeId(1),
            kind: ExpressionKind::Lambda(Lambda {
                parameters: vec![binding(2, "x")],
                body: Body::Expression(Box::new(Expression {
                    id: NodeId(3),
                    kind: ExpressionKind::Call {
                        callee: Callee::Name(identifier("f")),
                        arguments: vec![Expression {
                            id: NodeId(4),
                            kind: ExpressionKind::Lambda(Lambda {
                                parameters: vec![binding(5, "x")],
                                body: Body::Expression(Box::new(unit(6))),
                            }),
                            span: span(),
                        }],
                    },
                    span: span(),
                })),
            }),
            span: span(),
        };
        let body = block(vec![return_statement(lambda, 7)], 8);
        let found = messages(&plain_program(vec![function("main", Vec::new(), body)]));
        assert_eq!(
            found,
            vec!["`x` is already defined; pick another name".to_string()]
        );
    }
}
