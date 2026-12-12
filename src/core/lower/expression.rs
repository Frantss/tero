use crate::check::types::{HandlerKind, Type};
use crate::core::ir::{Atom, Block, HandlerReference, InterpolationPart, Statement, Value};
use crate::syntax::ast::{
    self, BinaryOperator, Callee, Expression, ExpressionKind, MatchArm, NodeId, PipeStep, TextPart,
};

use super::Lowerer;

impl Lowerer<'_> {
    pub(super) fn lower_block_into(
        &mut self,
        statements: &[ast::Statement],
        result: &Expression,
        block_type: &Type,
        out: &mut Vec<Statement>,
    ) -> Atom {
        for (index, statement) in statements.iter().enumerate() {
            match statement {
                ast::Statement::Let(let_statement) => {
                    let value = self.lower_expression(&let_statement.value, out);
                    let local = self.bind(let_statement.id, &let_statement.name.name);
                    out.push(Statement::Let {
                        local,
                        value: Value::Atom(value),
                    });
                }
                ast::Statement::Provide(provide) => {
                    let rest = &statements[index + 1..];
                    return self.lower_provide(provide, rest, result, block_type, out);
                }
                ast::Statement::Expression(expression) => {
                    self.lower_expression(expression, out);
                }
            }
        }
        self.lower_expression(result, out)
    }

    fn lower_provide(
        &mut self,
        provide: &ast::ProvideStatement,
        rest: &[ast::Statement],
        result: &Expression,
        block_type: &Type,
        out: &mut Vec<Statement>,
    ) -> Atom {
        let arguments = self.lower_all(&provide.arguments, out);
        let resolution = &self.checked.provides[&provide.id];
        let handler_name = provide.handler.name.clone();
        let handler = match resolution.handler {
            HandlerKind::Declared => HandlerReference::Declared(handler_name),
            HandlerKind::Builtin => HandlerReference::Builtin(handler_name),
        };
        let effect = resolution.effect.to_string();
        let outer_evidence = self.evidence;
        let inner_evidence = self.fresh_evidence();
        self.evidence = inner_evidence;
        let body = self.lower_rest_of_block(rest, result, block_type);
        self.evidence = outer_evidence;
        self.push_value(
            out,
            "result",
            block_type.clone(),
            Value::Provide {
                evidence: outer_evidence,
                effect,
                handler,
                arguments,
                inner_evidence,
                body,
            },
        )
    }

    fn lower_rest_of_block(
        &mut self,
        rest: &[ast::Statement],
        result: &Expression,
        block_type: &Type,
    ) -> Block {
        let mut statements = Vec::new();
        let result = self.lower_block_into(rest, result, block_type, &mut statements);
        Block { statements, result }
    }

    pub(super) fn lower_expression(
        &mut self,
        expression: &Expression,
        out: &mut Vec<Statement>,
    ) -> Atom {
        match &expression.kind {
            ExpressionKind::Integer(number) => Atom::Integer(*number),
            ExpressionKind::Boolean(truth) => Atom::Boolean(*truth),
            ExpressionKind::Unit => Atom::Unit,
            ExpressionKind::Text(parts) => self.lower_text(expression, parts, out),
            ExpressionKind::Name(_) => self.lower_name(expression),
            ExpressionKind::Field { record, field } => {
                let record = self.lower_expression(record, out);
                let value = Value::Field {
                    record,
                    field: field.name.clone(),
                };
                self.push_value(out, &field.name, self.type_of(expression.id), value)
            }
            ExpressionKind::Call { callee, arguments } => {
                let arguments = self.lower_all(arguments, out);
                self.lower_call(callee, arguments, expression.id, out)
            }
            ExpressionKind::Construct {
                constructor,
                fields,
            } => {
                let information = &self.checked.constructors[&constructor.name];
                let tag = information.tag.clone();
                let field_names = information.fields.clone();
                let mut lowered_fields = Vec::new();
                for field_name in field_names {
                    let initializer = fields
                        .iter()
                        .find(|initializer| initializer.name.name == field_name)
                        .expect("the checker requires every field");
                    let atom = self.lower_expression(&initializer.value, out);
                    lowered_fields.push((field_name, atom));
                }
                let value = Value::Construct {
                    tag,
                    fields: lowered_fields,
                };
                self.push_value(out, "value", self.type_of(expression.id), value)
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                let left = self.lower_expression(left, out);
                let right = self.lower_expression(right, out);
                let name = match operator {
                    BinaryOperator::Add
                    | BinaryOperator::Subtract
                    | BinaryOperator::Multiply
                    | BinaryOperator::Divide
                    | BinaryOperator::Remainder => "value",
                    _ => "test",
                };
                let value = Value::Binary {
                    operator: *operator,
                    left,
                    right,
                };
                self.push_value(out, name, self.type_of(expression.id), value)
            }
            ExpressionKind::Pipe { head, steps } => self.lower_pipe(head, steps, out),
            ExpressionKind::Match { scrutinee, arms } => {
                let scrutinee = self.lower_expression(scrutinee, out);
                let arms = arms
                    .iter()
                    .map(|arm| self.lower_arm(arm, &scrutinee))
                    .collect();
                self.push_value(
                    out,
                    "result",
                    self.type_of(expression.id),
                    Value::Match { arms },
                )
            }
            ExpressionKind::Block(block) => {
                let block_type = self.type_of(expression.id);
                self.lower_block_into(&block.statements, &block.result, &block_type, out)
            }
            ExpressionKind::Abort(value) => {
                let value = self.lower_expression(value, out);
                self.push_value(
                    out,
                    "aborted",
                    self.type_of(expression.id),
                    Value::Abort { value },
                )
            }
        }
    }

    fn lower_all(&mut self, expressions: &[Expression], out: &mut Vec<Statement>) -> Vec<Atom> {
        expressions
            .iter()
            .map(|expression| self.lower_expression(expression, out))
            .collect()
    }

    fn lower_name(&self, expression: &Expression) -> Atom {
        let binder = self.checked.resolved_names[&expression.id];
        Atom::Local(self.locals_by_binder[&binder])
    }

    fn lower_text(
        &mut self,
        expression: &Expression,
        parts: &[TextPart],
        out: &mut Vec<Statement>,
    ) -> Atom {
        if parts
            .iter()
            .all(|part| matches!(part, TextPart::Literal(_)))
        {
            let text = parts
                .iter()
                .map(|part| match part {
                    TextPart::Literal(literal) => literal.as_str(),
                    TextPart::Interpolation(_) => "",
                })
                .collect();
            return Atom::Text(text);
        }
        let parts = parts
            .iter()
            .map(|part| match part {
                TextPart::Literal(literal) => InterpolationPart::Literal(literal.clone()),
                TextPart::Interpolation(interpolated) => {
                    let value_type = self.type_of(interpolated.id);
                    let atom = self.lower_expression(interpolated, out);
                    match value_type {
                        Type::Int => InterpolationPart::Integer(atom),
                        Type::Bool => InterpolationPart::Boolean(atom),
                        _ => InterpolationPart::Text(atom),
                    }
                }
            })
            .collect();
        self.push_value(
            out,
            "text",
            self.type_of(expression.id),
            Value::Interpolate { parts },
        )
    }

    fn lower_pipe(
        &mut self,
        head: &Expression,
        steps: &[PipeStep],
        out: &mut Vec<Statement>,
    ) -> Atom {
        let mut piped = self.lower_expression(head, out);
        for step in steps {
            let mut arguments = vec![piped];
            arguments.extend(self.lower_all(&step.arguments, out));
            piped = self.lower_call(&step.callee, arguments, step.id, out);
        }
        piped
    }

    fn lower_call(
        &mut self,
        callee: &Callee,
        arguments: Vec<Atom>,
        node: NodeId,
        out: &mut Vec<Statement>,
    ) -> Atom {
        let result_type = self.type_of(node);
        let value = match callee {
            Callee::Function(function) => Value::Call {
                function: function.name.clone(),
                evidence: self.evidence,
                arguments,
            },
            Callee::Operation { operation, .. } => Value::Perform {
                evidence: self.evidence,
                effect: self.checked.operations[&node].to_string(),
                operation: operation.name.clone(),
                arguments,
            },
            Callee::Constructor(constructor) => {
                let information = &self.checked.constructors[&constructor.name];
                Value::Construct {
                    tag: information.tag.clone(),
                    fields: information.fields.iter().cloned().zip(arguments).collect(),
                }
            }
        };
        let name = match callee {
            Callee::Constructor(_) => "value",
            _ => "result",
        };
        self.push_value(out, name, result_type, value)
    }

    fn lower_arm(&mut self, arm: &MatchArm, scrutinee: &Atom) -> Block {
        let mut statements = Vec::new();
        self.lower_pattern(&arm.pattern, scrutinee.clone(), &mut statements);
        if let Some(guard) = &arm.guard {
            let condition = self.lower_expression(guard, &mut statements);
            statements.push(Statement::Check { condition });
        }
        let result = self.lower_expression(&arm.body, &mut statements);
        Block { statements, result }
    }
}
