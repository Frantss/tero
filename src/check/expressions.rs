use crate::syntax::ast::{
    BinaryOperator, Expression, ExpressionKind, FieldInitializer, Identifier, PipeStep, TextPart,
};

use super::body::BodyChecker;
use super::calls::Argument;
use super::declarations::{TypeKind, is_result_constructor};
use super::types::Type;
use crate::span::Span;

impl BodyChecker<'_, '_> {
    pub fn infer_expression(&mut self, expression: &Expression) -> Type {
        let value_type = match &expression.kind {
            ExpressionKind::Integer(_) => Type::Int,
            ExpressionKind::Boolean(_) => Type::Bool,
            ExpressionKind::Unit => Type::Unit,
            ExpressionKind::Text(parts) => {
                for part in parts {
                    if let TextPart::Interpolation(interpolated) = part {
                        self.check_interpolation(interpolated);
                    }
                }
                Type::Text
            }
            ExpressionKind::Name(name) => self.infer_name(expression, name),
            ExpressionKind::Field { record, field } => self.infer_field(record, field),
            ExpressionKind::Call { callee, arguments } => {
                let arguments = self.infer_arguments(arguments);
                self.apply_callee(callee, expression.id, expression.span, arguments)
            }
            ExpressionKind::Construct {
                constructor,
                fields,
            } => self.infer_construct(constructor, fields, expression.span),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.infer_binary(*operator, left, right),
            ExpressionKind::Pipe { head, steps } => self.infer_pipe(head, steps),
            ExpressionKind::Match { scrutinee, arms } => {
                self.infer_match(expression.span, scrutinee, arms)
            }
            ExpressionKind::Block(block) => self.infer_block(block),
            ExpressionKind::Abort(value) => self.infer_abort(value),
        };
        self.record_type(expression.id, expression.span, value_type.clone());
        value_type
    }

    fn infer_name(&mut self, expression: &Expression, name: &str) -> Type {
        match self.lookup_local(name) {
            Some((binder, value_type)) => {
                self.state.resolved_names.insert(expression.id, binder);
                value_type
            }
            None => {
                self.error(format!("unknown name `{name}`"), expression.span);
                Type::Never
            }
        }
    }

    fn check_interpolation(&mut self, interpolated: &Expression) {
        let value_type = self.infer_expression(interpolated);
        let resolved = self.resolve(&value_type);
        if !matches!(resolved, Type::Int | Type::Text | Type::Bool | Type::Never) {
            self.error(
                format!("cannot interpolate a value of type {resolved}; only Int, Text and Bool can be interpolated"),
                interpolated.span,
            );
        }
    }

    fn infer_field(&mut self, record: &Expression, field: &Identifier) -> Type {
        let record_type = self.infer_expression(record);
        let resolved = self.resolve(&record_type);
        let declarations = self.declarations;
        match &resolved {
            Type::Never => Type::Never,
            Type::Variable(_) => {
                self.error("cannot infer the type of this expression", record.span);
                Type::Never
            }
            Type::Named(name) if declarations.types.get(name) == Some(&TypeKind::Record) => {
                let definition = &declarations.constructors[name];
                match definition
                    .info
                    .fields
                    .iter()
                    .position(|candidate| *candidate == field.name)
                {
                    Some(index) => definition.field_types[index].clone(),
                    None => {
                        self.error(
                            format!("type `{name}` has no field `{}`", field.name),
                            field.span,
                        );
                        Type::Never
                    }
                }
            }
            other => {
                self.error(
                    format!("type `{other}` has no field `{}`", field.name),
                    field.span,
                );
                Type::Never
            }
        }
    }

    fn infer_construct(
        &mut self,
        constructor: &Identifier,
        initializers: &[FieldInitializer],
        span: Span,
    ) -> Type {
        let value_types: Vec<Type> = initializers
            .iter()
            .map(|initializer| self.infer_expression(&initializer.value))
            .collect();
        let declarations = self.declarations;
        let Some(definition) = declarations.constructors.get(&constructor.name) else {
            self.error(
                format!("unknown constructor `{}`", constructor.name),
                constructor.span,
            );
            return Type::Never;
        };
        if is_result_constructor(&constructor.name) {
            self.error(
                format!(
                    "`{0}` takes one value: write `{0}(value)`",
                    constructor.name
                ),
                constructor.span,
            );
            return Type::Never;
        }
        let mut seen: Vec<&str> = Vec::new();
        for (initializer, value_type) in initializers.iter().zip(&value_types) {
            let name = initializer.name.name.as_str();
            let Some(index) = definition
                .info
                .fields
                .iter()
                .position(|field| field == name)
            else {
                self.error(
                    format!("type `{}` has no field `{name}`", constructor.name),
                    initializer.name.span,
                );
                continue;
            };
            if seen.contains(&name) {
                self.error(format!("`{name}` is declared twice"), initializer.name.span);
                continue;
            }
            seen.push(name);
            self.coerce(
                &definition.field_types[index],
                value_type,
                initializer.value.span,
            );
        }
        for field in &definition.info.fields {
            if !seen.contains(&field.as_str()) {
                self.error(
                    format!("missing field `{field}` in `{}`", constructor.name),
                    span,
                );
            }
        }
        Type::Named(definition.info.type_name.clone())
    }

    fn infer_binary(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
    ) -> Type {
        let left_type = self.infer_expression(left);
        let right_type = self.infer_expression(right);
        if operator == BinaryOperator::Equal {
            self.coerce(&left_type, &right_type, right.span);
            return Type::Bool;
        }
        self.expect_int(operator, &left_type, left.span);
        self.expect_int(operator, &right_type, right.span);
        match operator {
            BinaryOperator::Add
            | BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder => Type::Int,
            _ => Type::Bool,
        }
    }

    fn expect_int(&mut self, operator: BinaryOperator, value_type: &Type, span: Span) {
        match self.resolve(value_type) {
            Type::Int | Type::Never => {}
            Type::Variable(_) => self.coerce(&Type::Int, value_type, span),
            other => self.error(
                format!(
                    "operator `{}` expects Int, found {other}",
                    operator_symbol(operator)
                ),
                span,
            ),
        }
    }

    fn infer_pipe(&mut self, head: &Expression, steps: &[PipeStep]) -> Type {
        let mut previous = Argument {
            value_type: self.infer_expression(head),
            span: head.span,
        };
        for step in steps {
            let mut arguments = vec![previous];
            arguments.extend(self.infer_arguments(&step.arguments));
            let step_type = self.apply_callee(&step.callee, step.id, step.span, arguments);
            self.record_type(step.id, step.span, step_type.clone());
            previous = Argument {
                value_type: step_type,
                span: step.span,
            };
        }
        previous.value_type
    }

    fn infer_abort(&mut self, value: &Expression) -> Type {
        let value_type = self.infer_expression(value);
        match self.handler_abort.clone() {
            None => self.error(
                "abort is only allowed inside a handler operation",
                value.span,
            ),
            Some(None) => self.handler_abort = Some(Some(value_type)),
            Some(Some(existing)) => self.coerce(&existing, &value_type, value.span),
        }
        Type::Never
    }
}

fn operator_symbol(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::Add => "+",
        BinaryOperator::Subtract => "-",
        BinaryOperator::Multiply => "*",
        BinaryOperator::Divide => "/",
        BinaryOperator::Remainder => "%",
        BinaryOperator::Equal => "==",
        BinaryOperator::Less => "<",
        BinaryOperator::LessEqual => "<=",
        BinaryOperator::Greater => ">",
        BinaryOperator::GreaterEqual => ">=",
    }
}
