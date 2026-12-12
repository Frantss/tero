use crate::syntax::ast::{Block, Expression, LetStatement, Statement};

use super::body::BodyChecker;
use super::types::Type;

impl BodyChecker<'_, '_> {
    pub fn infer_block(&mut self, block: &Block) -> Type {
        let locals_mark = self.locals_mark();
        let effects_mark = self.effects.len();
        for statement in &block.statements {
            match statement {
                Statement::Let(let_statement) => self.check_let(let_statement),
                Statement::Provide(provide) => self.check_provide(provide),
                Statement::Expression(expression) => self.check_expression_statement(expression),
            }
        }
        let result_type = self.infer_expression(&block.result);
        self.release_locals(locals_mark);
        self.release_effects(effects_mark, result_type)
    }

    fn check_let(&mut self, statement: &LetStatement) {
        let value_type = self.infer_expression(&statement.value);
        self.record_type(statement.id, statement.span, value_type.clone());
        self.declare_local(
            &statement.name.name,
            statement.name.span,
            statement.id,
            value_type,
            "variable",
        );
    }

    fn check_expression_statement(&mut self, expression: &Expression) {
        let value_type = self.infer_expression(expression);
        let resolved = self.resolve(&value_type);
        if resolved != Type::Unit && resolved != Type::Never {
            self.error(
                format!("unused value of type {resolved}; bind it with `let` or make the line return Unit"),
                expression.span,
            );
        }
    }
}
