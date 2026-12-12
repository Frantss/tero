use crate::check::types::Type;
use crate::syntax::ast::{Block, HandlerApplication, LetStatement, Statement, WithStatement};

use super::checker::{BodyChecker, DeferredAbort};
use super::expressions::number_literal_type;

impl BodyChecker<'_> {
    pub fn check_block(&mut self, block: &Block, expected: Option<&Type>) -> Type {
        self.push_scope();
        self.effects.enter_block();
        self.block_aborts.push(Vec::new());
        let mut value = Type::Unit;
        let mut returned = false;
        for statement in &block.statements {
            match statement {
                Statement::Let(let_statement) => self.check_let(let_statement),
                Statement::With(with_statement) => self.check_with_line(with_statement),
                Statement::Return(return_statement) => {
                    let return_type = match expected {
                        Some(expected)
                            if !matches!(
                                self.inference.resolve(expected),
                                Type::Unit | Type::Never
                            ) =>
                        {
                            self.check(&return_statement.value, expected)
                        }
                        _ => self.infer(&return_statement.value),
                    };
                    if self.inference.resolve(&return_type) == Type::Unit {
                        self.error(
                            "a block that produces Unit has no `return`",
                            return_statement.span,
                        );
                    }
                    value = return_type;
                    returned = true;
                }
                Statement::Expression(expression_statement) => {
                    let statement_type = self.infer(&expression_statement.expression);
                    if self.inference.resolve(&statement_type) == Type::Never {
                        value = Type::Never;
                        returned = true;
                    }
                }
            }
        }
        if let Some(expected) = expected {
            let resolved = self.inference.resolve(expected);
            if returned {
                self.unify_expected(expected, &value, block.span);
            } else {
                match resolved {
                    Type::Variable(_) => {
                        self.unify_expected(expected, &value, block.span);
                    }
                    Type::Unit | Type::Never => {}
                    _ => {
                        self.error(
                            "this block has no `return`, so its value is Unit",
                            block.span,
                        );
                    }
                }
            }
        }
        let aborts = self.block_aborts.pop().unwrap_or_default();
        for deferred in aborts.into_iter().rev() {
            self.unify_abort(&deferred, &value);
        }
        self.effects.leave_block();
        self.pop_scope();
        self.record_type(block.id, block.span, value.clone());
        value
    }

    pub fn check_let(&mut self, statement: &LetStatement) {
        let Some(annotation) = &statement.annotation else {
            let value_type = self.infer(&statement.value);
            self.check_pattern(&statement.pattern, &value_type);
            self.record_type(statement.id, statement.span, value_type);
            self.record_let_name(statement);
            return;
        };
        let annotated = self.resolve_annotation(annotation);
        self.check_collection_key_types(&annotated, annotation.span);
        if matches!(self.inference.resolve(&annotated), Type::NonZero(_))
            && number_literal_type(&statement.value).is_some()
        {
            self.check(&statement.value, &annotated);
            self.check_pattern(&statement.pattern, &annotated);
            self.record_type(statement.id, statement.span, annotated);
            self.record_let_name(statement);
            return;
        }
        if annotation_guides_value(&statement.value) {
            self.check(&statement.value, &annotated);
            self.check_pattern(&statement.pattern, &annotated);
            self.record_type(statement.id, statement.span, annotated);
            self.record_let_name(statement);
            return;
        }
        let value_type = self.infer(&statement.value);
        let resolved = self.inference.resolve(&value_type);
        if self.inference.free_variables(&resolved).is_empty() {
            let annotated_resolved = self.inference.resolve(&annotated);
            if annotated_resolved == resolved {
                let display = self.names().display(&resolved);
                self.error(
                    format!("remove this type; the compiler infers `{display}`"),
                    annotation.span,
                );
                self.check_pattern(&statement.pattern, &value_type);
                self.record_type(statement.id, statement.span, value_type);
            } else {
                let expected = self.names().display(&annotated);
                let actual = self.names().display(&resolved);
                self.error(
                    format!("type mismatch: expected {expected}, found {actual}"),
                    statement.span,
                );
                self.check_pattern(&statement.pattern, &annotated);
                self.record_type(statement.id, statement.span, annotated);
            }
        } else {
            self.unify_expected(&annotated, &value_type, statement.span);
            self.check_pattern(&statement.pattern, &annotated);
            self.record_type(statement.id, statement.span, annotated);
        }
        self.record_let_name(statement);
    }

    fn record_let_name(&mut self, statement: &LetStatement) {
        if let crate::syntax::ast::PatternKind::Binding(identifier) = &statement.pattern.kind {
            self.let_names.insert(statement.id, identifier.name.clone());
        }
    }

    fn check_with_line(&mut self, statement: &WithStatement) {
        if let Some(applied) = self.check_handler_application(&statement.handler, false)
            && let Some(abort_type) = applied.abort_type
            && let Some(block) = self.block_aborts.last_mut()
        {
            block.push(DeferredAbort {
                handler: applied.handler,
                abort_type,
                span: statement.span,
            });
        }
    }

    pub fn check_with(
        &mut self,
        expression: &crate::syntax::ast::Expression,
        handlers: &[HandlerApplication],
        body: &Block,
        expected: Option<&Type>,
    ) -> Type {
        self.push_scope();
        self.effects.enter_block();
        let mut aborts = Vec::new();
        for application in handlers {
            if let Some(applied) = self.check_handler_application(application, false)
                && let Some(abort_type) = applied.abort_type
            {
                aborts.push(DeferredAbort {
                    handler: applied.handler,
                    abort_type,
                    span: application.span,
                });
            }
        }
        let value = self.check_block(body, expected);
        for deferred in aborts.into_iter().rev() {
            self.unify_abort(&deferred, &value);
        }
        self.effects.leave_block();
        self.pop_scope();
        let _ = expression;
        value
    }

    fn unify_abort(&mut self, deferred: &DeferredAbort, value: &Type) {
        let expected = self.inference.resolve(&deferred.abort_type);
        let actual = self.inference.resolve(value);
        if self.inference.unify(&expected, &actual).is_err() {
            let name = self.program.definition(deferred.handler).name.clone();
            let expected = self.names().display(&expected);
            let actual = self.names().display(&actual);
            self.error(
                format!(
                    "the handler `{name}` aborts with {expected}, but this block produces {actual}"
                ),
                deferred.span,
            );
        }
    }
}

fn annotation_guides_value(expression: &crate::syntax::ast::Expression) -> bool {
    matches!(
        expression.kind,
        crate::syntax::ast::ExpressionKind::Call { .. }
            | crate::syntax::ast::ExpressionKind::Pipe { .. }
            | crate::syntax::ast::ExpressionKind::With { .. }
            | crate::syntax::ast::ExpressionKind::Match { .. }
    )
}
