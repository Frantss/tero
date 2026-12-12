use crate::check::program::{Reference, TypeKind, VariantPayloadType};
use crate::check::types::{EffectSet, FunctionType, Type, TypeArgument, TypeParameterId};
use crate::span::Span;
use crate::syntax::ast::{
    BinaryOperator, Body, Element, Expression, ExpressionKind, FieldInitializer, Identifier,
    MapElement, MatchArm, StringPart, UnaryOperator,
};

use super::checker::BodyChecker;

impl BodyChecker<'_> {
    pub fn infer(&mut self, expression: &Expression) -> Type {
        let value = self.infer_kind(expression);
        self.record_type(expression.id, expression.span, value.clone());
        value
    }

    pub fn check(&mut self, expression: &Expression, expected: &Type) -> Type {
        let value = match &expression.kind {
            ExpressionKind::Lambda(lambda) => self.check_lambda(expression, lambda, Some(expected)),
            ExpressionKind::Match { scrutinees, arms } => {
                self.check_match(expression, scrutinees, arms, Some(expected))
            }
            ExpressionKind::With { handlers, body } => {
                self.check_with(expression, handlers, body, Some(expected))
            }
            _ => {
                if let ExpressionKind::Call { callee, arguments } = &expression.kind {
                    let value = self.apply_callee(
                        expression.id,
                        expression.span,
                        callee,
                        None,
                        arguments,
                        Some(expected),
                    );
                    self.unify_expected(expected, &value, expression.span);
                    value
                } else if let ExpressionKind::Pipe { head, steps } = &expression.kind {
                    let value = self.infer_pipe(head, steps, Some(expected));
                    self.unify_expected(expected, &value, expression.span);
                    value
                } else if let Some(value) = self.check_non_zero_literal(expression, expected) {
                    value
                } else {
                    let by_structure = match &expression.kind {
                        ExpressionKind::Array(elements) => {
                            if let Type::Array(element_type) = self.inference.resolve(expected) {
                                Some(self.check_array(expression, elements, Some(&element_type)))
                            } else {
                                None
                            }
                        }
                        ExpressionKind::Map(elements) => {
                            if let Type::Map(key, value) = self.inference.resolve(expected) {
                                Some(self.check_map(expression, elements, Some((&key, &value))))
                            } else {
                                None
                            }
                        }
                        ExpressionKind::Set(elements) => {
                            if let Type::Set(element_type) = self.inference.resolve(expected) {
                                Some(self.check_set(expression, elements, Some(&element_type)))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    match by_structure {
                        Some(value) => value,
                        None => {
                            let value = self.infer(expression);
                            self.unify_expected(expected, &value, expression.span);
                            value
                        }
                    }
                }
            }
        };
        self.record_type(expression.id, expression.span, value.clone());
        value
    }

    fn check_non_zero_literal(&mut self, expression: &Expression, expected: &Type) -> Option<Type> {
        let Type::NonZero(inner) = self.inference.resolve(expected) else {
            return None;
        };
        let (text, literal_type) = number_literal(expression)?;
        if self.inference.resolve(&inner) != literal_type {
            return None;
        }
        if number_is_zero(text) {
            self.error("a `NonZero` value can't be zero", expression.span);
        }
        self.record_type(expression.id, expression.span, literal_type.clone());
        Some(literal_type)
    }

    fn infer_kind(&mut self, expression: &Expression) -> Type {
        match &expression.kind {
            ExpressionKind::Integer(_) => Type::Int,
            ExpressionKind::Float(_) => Type::Float,
            ExpressionKind::Decimal(_) => Type::Decimal,
            ExpressionKind::String(parts) => self.infer_string(parts),
            ExpressionKind::Boolean(_) => Type::Bool,
            ExpressionKind::Unit => Type::Unit,
            ExpressionKind::Name(identifier) => self.infer_name(expression, identifier),
            ExpressionKind::Constructor(identifier) => {
                self.infer_constructor_value(expression, identifier)
            }
            ExpressionKind::Qualified { namespace, name } => {
                self.infer_qualified_value(expression, namespace, name)
            }
            ExpressionKind::Field { record, field } => {
                let record_type = self.infer(record);
                self.field_type(&record_type, field, expression.span)
            }
            ExpressionKind::Call { callee, arguments } => self.apply_callee(
                expression.id,
                expression.span,
                callee,
                None,
                arguments,
                None,
            ),
            ExpressionKind::Record { name, fields } => self.infer_record(expression, name, fields),
            ExpressionKind::Array(elements) => self.check_array(expression, elements, None),
            ExpressionKind::Map(elements) => self.check_map(expression, elements, None),
            ExpressionKind::Set(elements) => self.check_set(expression, elements, None),
            ExpressionKind::Unary { operator, operand } => {
                self.infer_unary(*operator, operand, expression.span)
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.infer_binary(*operator, left, right, expression.span),
            ExpressionKind::Pipe { head, steps } => self.infer_pipe(head, steps, None),
            ExpressionKind::Lambda(lambda) => self.check_lambda(expression, lambda, None),
            ExpressionKind::Match { scrutinees, arms } => {
                self.check_match(expression, scrutinees, arms, None)
            }
            ExpressionKind::With { handlers, body } => {
                self.check_with(expression, handlers, body, None)
            }
            ExpressionKind::Abort(value) => self.infer_abort(value),
            ExpressionKind::Then { state, action } => {
                self.infer_then(state, action, expression.span)
            }
        }
    }

    fn infer_string(&mut self, parts: &[StringPart]) -> Type {
        for part in parts {
            if let StringPart::Interpolation(value) = part {
                let value_type = self.infer(value);
                self.check_interpolatable(&value_type, value.span);
            }
        }
        Type::String
    }

    pub(super) fn check_interpolatable(&mut self, value: &Type, span: Span) {
        if self.is_printable(value) {
            return;
        }
        let resolved = self.inference.resolve(value);
        match &resolved {
            Type::Variable(_) => self.deferred_interpolations.push((resolved, span)),
            Type::Named { definition, .. } => {
                let name = self.program.definition(*definition).name.clone();
                let generic = self
                    .environment
                    .types
                    .get(definition)
                    .is_none_or(|info| !info.type_parameters.is_empty())
                    || self.program.is_library(*definition);
                if generic {
                    let display = self.names().display(&resolved);
                    self.error(
                        format!(
                            "can't interpolate a value of type {display}; interpolate a field or match first"
                        ),
                        span,
                    );
                } else {
                    self.error(
                        format!(
                            "can't interpolate a value of type {name}; define `fn {name}.to_string(value: {name}) -> String`"
                        ),
                        span,
                    );
                }
            }
            Type::Parameter(parameter) => {
                let name = self.parameter_name(*parameter);
                self.error(
                    format!("can't interpolate `{name}`; declare it as `{name}: Printable`"),
                    span,
                );
            }
            other => {
                let display = self.names().display(other);
                self.error(format!("can't interpolate a value of type {display}"), span);
            }
        }
    }

    fn infer_name(&mut self, expression: &Expression, identifier: &Identifier) -> Type {
        if let Some(binding) = self.lookup_local(&identifier.name) {
            self.record_reference(expression.id, Reference::Local(binding.binder));
            return binding.value_type;
        }
        let Some(definition) = self.value_definition(&identifier.name, expression.span.file) else {
            self.error(
                format!("unknown name `{}`", identifier.name),
                expression.span,
            );
            return Type::Never;
        };
        match self.program.definition(definition).kind {
            crate::resolve::DefinitionKind::Function { .. } => {
                self.function_value(expression.id, definition, expression.span)
            }
            crate::resolve::DefinitionKind::Handler(_) => {
                self.error(
                    format!("`{}` is a handler; provide it with `with`", identifier.name),
                    expression.span,
                );
                Type::Never
            }
            crate::resolve::DefinitionKind::HandlerGroup(_) => {
                self.error(
                    format!(
                        "`{}` is a handler group; provide it with `with`",
                        identifier.name
                    ),
                    expression.span,
                );
                Type::Never
            }
            crate::resolve::DefinitionKind::Machine(_) => {
                self.error(
                    format!("`{}` is a machine; provide it with `with`", identifier.name),
                    expression.span,
                );
                Type::Never
            }
            _ => {
                self.error(
                    format!("unknown name `{}`", identifier.name),
                    expression.span,
                );
                Type::Never
            }
        }
    }

    pub fn function_value(
        &mut self,
        node: crate::syntax::ast::NodeId,
        definition: crate::resolve::DefinitionId,
        span: Span,
    ) -> Type {
        let Some(signature) = self.environment.functions.get(&definition).cloned() else {
            self.error("unknown name", span);
            return Type::Never;
        };
        let substitution = self.instantiate(&signature.type_parameters);
        let parameters = signature
            .parameters
            .iter()
            .map(|parameter| substitution.apply(parameter))
            .collect();
        let effects = substitution.apply_effects(&signature.effects);
        let result = substitution.apply(&signature.result);
        self.record_reference(node, Reference::Definition(definition));
        self.record_instantiation(node, substitution.arguments());
        self.check_constraints(&signature.type_parameters, &substitution, span);
        self.key_facts.uses.push(super::keys::KeyUse::definition(
            definition,
            substitution.arguments(),
        ));
        Type::Function(Box::new(FunctionType {
            parameters,
            effects,
            result,
        }))
    }

    fn infer_constructor_value(
        &mut self,
        expression: &Expression,
        identifier: &Identifier,
    ) -> Type {
        let Some(definition) = self.value_definition(&identifier.name, expression.span.file) else {
            if let Some(definition) = self
                .program
                .file(expression.span.file)
                .scope
                .types
                .get(&identifier.name)
                .copied()
            {
                if let crate::resolve::DefinitionKind::Effect(_) =
                    self.program.definition(definition).kind
                {
                    let message = self.effect_value_message(&identifier.name, definition);
                    self.error(message, expression.span);
                    return Type::Never;
                }
                return self.constructor_type_only(definition, &identifier.name, expression.span);
            }
            self.error(
                format!("unknown constructor `{}`", identifier.name),
                expression.span,
            );
            return Type::Never;
        };
        match self.program.definition(definition).kind {
            crate::resolve::DefinitionKind::Variant { parent, .. } => {
                let payload = self
                    .environment
                    .variants
                    .get(&definition)
                    .map(|info| info.payload.clone())
                    .unwrap_or(VariantPayloadType::None);
                match payload {
                    VariantPayloadType::None => {
                        let substitution = self.instantiate_type_definition(parent);
                        self.record_reference(expression.id, Reference::Definition(definition));
                        self.record_instantiation(expression.id, substitution.arguments());
                        Type::Named {
                            definition: parent,
                            arguments: substitution.arguments(),
                        }
                    }
                    VariantPayloadType::Positional(_) => {
                        self.error(
                            format!(
                                "`{}` is a constructor, not a function; write `value => {}(value)`",
                                identifier.name, identifier.name
                            ),
                            expression.span,
                        );
                        Type::Never
                    }
                    VariantPayloadType::Fields(_) => {
                        self.error(
                            format!(
                                "`{}` has named fields; write `{} {{ ... }}`",
                                identifier.name, identifier.name
                            ),
                            expression.span,
                        );
                        Type::Never
                    }
                }
            }
            crate::resolve::DefinitionKind::Type(_) => {
                self.constructor_type_only(definition, &identifier.name, expression.span)
            }
            crate::resolve::DefinitionKind::Effect(_) => {
                let message = self.effect_value_message(&identifier.name, definition);
                self.error(message, expression.span);
                Type::Never
            }
            _ => {
                self.error(
                    format!("unknown constructor `{}`", identifier.name),
                    expression.span,
                );
                Type::Never
            }
        }
    }

    fn constructor_type_only(
        &mut self,
        definition: crate::resolve::DefinitionId,
        name: &str,
        span: Span,
    ) -> Type {
        match self
            .environment
            .types
            .get(&definition)
            .map(|info| info.kind.clone())
        {
            Some(TypeKind::Record(_)) => {
                self.error(
                    format!("`{name}` has named fields; write `{name} {{ ... }}`"),
                    span,
                );
                Type::Never
            }
            Some(TypeKind::Brand(_)) => {
                self.error(
                    format!("`{name}` takes one value; write `{name}(value)`"),
                    span,
                );
                Type::Never
            }
            _ => {
                self.error(format!("unknown constructor `{name}`"), span);
                Type::Never
            }
        }
    }

    fn infer_qualified_value(
        &mut self,
        expression: &Expression,
        namespace: &Identifier,
        name: &Identifier,
    ) -> Type {
        let Some(definition) = self
            .program
            .file(expression.span.file)
            .scope
            .types
            .get(&namespace.name)
            .copied()
        else {
            self.error(format!("unknown type `{}`", namespace.name), namespace.span);
            return Type::Never;
        };
        match self.program.definition(definition).kind {
            crate::resolve::DefinitionKind::Type(_)
            | crate::resolve::DefinitionKind::BuiltinType(_) => {
                let Some(member) = self
                    .program
                    .namespaces
                    .get(&definition)
                    .and_then(|members| members.get(&name.name))
                    .copied()
                else {
                    self.error(
                        format!("`{}` has no function `{}`", namespace.name, name.name),
                        name.span,
                    );
                    return Type::Never;
                };
                self.function_value(expression.id, member, expression.span)
            }
            crate::resolve::DefinitionKind::Effect(_) => {
                self.error(
                    format!(
                        "`{}.{}` is an operation; call it",
                        namespace.name, name.name
                    ),
                    expression.span,
                );
                Type::Never
            }
            _ => {
                self.error(format!("unknown type `{}`", namespace.name), namespace.span);
                Type::Never
            }
        }
    }

    fn field_type(&mut self, record_type: &Type, field: &Identifier, span: Span) -> Type {
        let resolved = self.inference.resolve(record_type);
        match resolved {
            Type::Variable(_) => {
                self.error("can't infer the type of this expression", span);
                Type::Never
            }
            Type::AnonymousRecord(fields) => {
                match fields.iter().find(|(name, _)| name == &field.name) {
                    Some((_, value)) => value.clone(),
                    None => {
                        let display = self.names().display(&Type::AnonymousRecord(fields));
                        self.error(
                            format!("type `{display}` has no field `{}`", field.name),
                            span,
                        );
                        Type::Never
                    }
                }
            }
            Type::Named {
                definition,
                arguments,
            } => match self
                .environment
                .types
                .get(&definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Record(fields)) => {
                    let substitution = self.definition_substitution(definition, &arguments);
                    match fields.iter().find(|(name, _)| name == &field.name) {
                        Some((_, value)) => substitution.apply(value),
                        None => {
                            let name = self.program.definition(definition).name.clone();
                            self.error(
                                format!("type `{name}` has no field `{}`", field.name),
                                span,
                            );
                            Type::Never
                        }
                    }
                }
                Some(TypeKind::Brand(underlying)) => {
                    if field.name == "value" {
                        let substitution = self.definition_substitution(definition, &arguments);
                        substitution.apply(&underlying)
                    } else {
                        let name = self.program.definition(definition).name.clone();
                        self.error(format!("type `{name}` has no field `{}`", field.name), span);
                        Type::Never
                    }
                }
                Some(TypeKind::Sum(_)) => {
                    let name = self.program.definition(definition).name.clone();
                    self.error(
                        format!("`{name}` is a sum type; use `match` to read its fields"),
                        span,
                    );
                    Type::Never
                }
                _ => Type::Never,
            },
            Type::NonZero(inner) => {
                if field.name == "value" {
                    *inner
                } else {
                    let display = self.names().display(&Type::NonZero(inner));
                    self.error(
                        format!("type `{display}` has no field `{}`", field.name),
                        span,
                    );
                    Type::Never
                }
            }
            Type::Parameter(parameter) => {
                let constraint = self.constraint_of(parameter);
                if let crate::check::types::Constraint::Shape(fields) = constraint
                    && let Some((_, value)) = fields.iter().find(|(name, _)| name == &field.name)
                {
                    return value.clone();
                }
                let name = self.parameter_name(parameter);
                self.error(format!("`{name}` has no field `{}`", field.name), span);
                Type::Never
            }
            other => {
                let display = self.names().display(&other);
                self.error(
                    format!("type `{display}` has no field `{}`", field.name),
                    span,
                );
                Type::Never
            }
        }
    }

    fn infer_unary(&mut self, operator: UnaryOperator, operand: &Expression, span: Span) -> Type {
        let operand_type = self.infer(operand);
        match operator {
            UnaryOperator::Negate => {
                let resolved = self.inference.resolve(&operand_type);
                match resolved {
                    Type::Int | Type::Float | Type::Decimal => resolved,
                    Type::Variable(_) => resolved,
                    other => {
                        let display = self.names().display(&other);
                        self.error(
                            format!(
                                "operator `-` works on Int, Float and Decimal, found {display}"
                            ),
                            span,
                        );
                        Type::Never
                    }
                }
            }
            UnaryOperator::Not => {
                self.expect_bool(&operand_type, "!", operand.span);
                Type::Bool
            }
        }
    }

    fn infer_binary(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> Type {
        match operator {
            BinaryOperator::Add => self.infer_arithmetic("+", left, right, span),
            BinaryOperator::Subtract => self.infer_arithmetic("-", left, right, span),
            BinaryOperator::Multiply => self.infer_arithmetic("*", left, right, span),
            BinaryOperator::Divide => self.infer_divide(left, right, span),
            BinaryOperator::Equal => self.infer_equality("==", left, right, span),
            BinaryOperator::NotEqual => self.infer_equality("!=", left, right, span),
            BinaryOperator::Less => self.infer_ordering("<", left, right, span),
            BinaryOperator::LessEqual => self.infer_ordering("<=", left, right, span),
            BinaryOperator::Greater => self.infer_ordering(">", left, right, span),
            BinaryOperator::GreaterEqual => self.infer_ordering(">=", left, right, span),
            BinaryOperator::And => self.infer_logic("&&", left, right),
            BinaryOperator::Or => self.infer_logic("||", left, right),
        }
    }

    fn infer_arithmetic(
        &mut self,
        operator: &str,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> Type {
        let left_type = self.infer(left);
        let right_type = self.infer(right);
        let left_resolved = self.inference.resolve(&left_type);
        let right_resolved = self.inference.resolve(&right_type);
        if operator == "+" && (left_resolved == Type::String || right_resolved == Type::String) {
            self.error(
                "`+` does not join strings; use interpolation: \"{a}{b}\"",
                span,
            );
            return Type::String;
        }
        let left_number = self.number_operand(&left_resolved);
        let Some(left_number) = left_number else {
            let display = self.names().display(&left_resolved);
            self.error(
                format!("operator `{operator}` works on Int, Float and Decimal, found {display}"),
                left.span,
            );
            return Type::Never;
        };
        let right_number = self.number_operand(&right_resolved);
        let Some(right_number) = right_number else {
            let display = self.names().display(&right_resolved);
            self.error(
                format!("operator `{operator}` works on Int, Float and Decimal, found {display}"),
                right.span,
            );
            return Type::Never;
        };
        if matches!(left_resolved, Type::Variable(_)) || matches!(right_resolved, Type::Variable(_))
        {
            let _ = self.inference.unify(&left_type, &right_type);
            return self.inference.resolve(&left_type);
        }
        if left_number != right_number {
            let left_display = self.names().display(&left_number);
            let right_display = self.names().display(&right_number);
            let hint = conversion_hint(&left_number, &right_number);
            self.error(
                format!(
                    "operator `{operator}` needs the same number type on both sides, found {left_display} and {right_display}; {hint}"
                ),
                span,
            );
            return Type::Never;
        }
        left_number
    }

    fn number_operand(&self, value: &Type) -> Option<Type> {
        match value {
            Type::Int | Type::Float | Type::Decimal => Some(value.clone()),
            Type::Variable(_) => Some(value.clone()),
            _ => None,
        }
    }

    fn infer_divide(&mut self, left: &Expression, right: &Expression, span: Span) -> Type {
        let left_type = self.infer(left);
        let right_type = self.infer(right);
        let left_resolved = self.inference.resolve(&left_type);
        let value_type = match left_resolved {
            Type::Int | Type::Float | Type::Decimal => left_resolved.clone(),
            Type::Variable(_) => match number_literal(right) {
                Some((_, literal_type)) => {
                    let _ = self.inference.unify(&left_type, &literal_type);
                    literal_type
                }
                None => match self.inference.resolve(&right_type) {
                    Type::NonZero(inner) => {
                        let _ = self.inference.unify(&left_type, &inner);
                        *inner
                    }
                    _ => left_resolved.clone(),
                },
            },
            other => {
                let display = self.names().display(&other);
                self.error(
                    format!("operator `/` works on Int, Float and Decimal, found {display}"),
                    left.span,
                );
                return Type::Never;
            }
        };
        if let Some((text, literal_type)) = number_literal(right) {
            if literal_type != value_type {
                let left_display = self.names().display(&value_type);
                let right_display = self.names().display(&literal_type);
                let hint = conversion_hint(&value_type, &literal_type);
                self.error(
                    format!(
                        "operator `/` needs the same number type on both sides, found {left_display} and {right_display}; {hint}"
                    ),
                    span,
                );
                return Type::Never;
            }
            if number_is_zero(text) {
                self.error("division by zero", right.span);
                return Type::Never;
            }
            return value_type;
        }
        let divisor = self.inference.resolve(&right_type);
        match divisor {
            Type::NonZero(inner) if self.inference.resolve(&inner) == value_type => value_type,
            _ => {
                let display = self.names().display(&value_type);
                self.error(
                    format!(
                        "the divisor of `/` must be a non-zero literal or a `NonZero<{display}>`; get one with NonZero.of"
                    ),
                    right.span,
                );
                Type::Never
            }
        }
    }

    fn infer_equality(
        &mut self,
        operator: &str,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> Type {
        let left_type = self.infer(left);
        let right_type = self.infer(right);
        self.unify_expected(&left_type, &right_type, span);
        let resolved = self.inference.resolve(&left_type);
        if self.contains_function(&resolved) {
            self.error("functions can't be compared", span);
        } else if let Type::Parameter(parameter) = resolved {
            let constraint = self.constraint_of(parameter);
            if !matches!(
                constraint,
                crate::check::types::Constraint::Key
                    | crate::check::types::Constraint::Ordered
                    | crate::check::types::Constraint::Number
            ) {
                let name = self.parameter_name(parameter);
                self.error(
                    format!("`{operator}` on `{name}` needs `{name}: Key`"),
                    span,
                );
            }
        }
        Type::Bool
    }

    fn infer_ordering(
        &mut self,
        operator: &str,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> Type {
        let left_type = self.infer(left);
        let right_type = self.infer(right);
        self.unify_expected(&left_type, &right_type, span);
        let resolved = self.inference.resolve(&left_type);
        if !self.is_comparable(&resolved) {
            let display = self.names().display(&resolved);
            self.error(
                format!(
                    "operator `{operator}` compares Int, Float, Decimal and String values, found {display}"
                ),
                span,
            );
        }
        Type::Bool
    }

    fn is_comparable(&self, value: &Type) -> bool {
        match value {
            Type::Int | Type::Float | Type::Decimal | Type::String | Type::Never => true,
            Type::Variable(_) => true,
            Type::NonZero(inner) => self.is_comparable(inner),
            Type::Named {
                definition,
                arguments,
            } => match self
                .environment
                .types
                .get(definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Brand(underlying)) => {
                    let substitution = self.definition_substitution(*definition, arguments);
                    self.is_comparable(&substitution.apply(&underlying))
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn infer_logic(&mut self, operator: &str, left: &Expression, right: &Expression) -> Type {
        let left_type = self.infer(left);
        self.expect_bool(&left_type, operator, left.span);
        let right_type = self.infer(right);
        self.expect_bool(&right_type, operator, right.span);
        Type::Bool
    }

    fn expect_bool(&mut self, value: &Type, operator: &str, span: Span) {
        match self.inference.resolve(value) {
            Type::Bool => {}
            Type::Variable(_) => {
                let _ = self.inference.unify(value, &Type::Bool);
            }
            other => {
                let display = self.names().display(&other);
                self.error(
                    format!("operator `{operator}` needs Bool, found {display}"),
                    span,
                );
            }
        }
    }

    fn infer_pipe(
        &mut self,
        head: &Expression,
        steps: &[crate::syntax::ast::PipeStep],
        expected: Option<&Type>,
    ) -> Type {
        let mut current = self.infer(head);
        for (index, step) in steps.iter().enumerate() {
            let step_expected = if index + 1 == steps.len() {
                expected
            } else {
                None
            };
            current = self.apply_callee(
                step.id,
                step.span,
                &step.callee,
                Some(&current),
                &step.arguments,
                step_expected,
            );
            self.record_type(step.id, step.span, current.clone());
        }
        current
    }

    fn infer_abort(&mut self, value: &Expression) -> Type {
        let value_type = self.infer(value);
        if let Some(handler) = &mut self.handler {
            handler.aborts.push(value_type);
        }
        Type::Never
    }

    fn infer_then(&mut self, state: &Expression, action: &Expression, span: Span) -> Type {
        let state_type = self.infer(state);
        let Some(machine) = self.machine.clone() else {
            self.infer(action);
            self.error(
                "`then` is valid only as the result of a machine's `transition`",
                span,
            );
            return state_type;
        };
        let expected = Type::Function(Box::new(FunctionType {
            parameters: Vec::new(),
            effects: self.inference.fresh_effect_set(),
            result: machine.event.clone(),
        }));
        let action_type = self.check(action, &expected);
        if let Type::Function(function) = self.inference.resolve(&action_type) {
            if !function.parameters.is_empty() {
                self.error("`then` takes an action with no parameters", action.span);
            }
            let actual = self.inference.resolve_effects(&function.effects);
            if !actual.is_empty() && machine.effects.variables.is_empty() {
                let allowed = self.inference.resolve_effects(&machine.effects);
                for instance in &actual.instances {
                    if allowed.instances.contains(instance) {
                        continue;
                    }
                    let missing = self.names().display_instance(instance);
                    self.error(
                        format!(
                            "the work started by `then` may only use the machine's effects; `{missing}` is not in its `needs`"
                        ),
                        span,
                    );
                    break;
                }
            }
        }
        state_type
    }

    fn check_match(
        &mut self,
        expression: &Expression,
        scrutinees: &[Expression],
        arms: &[MatchArm],
        expected: Option<&Type>,
    ) -> Type {
        let scrutinee_types: Vec<Type> = scrutinees
            .iter()
            .map(|scrutinee| self.infer(scrutinee))
            .collect();
        let result = match expected {
            Some(expected) => expected.clone(),
            None => self.inference.fresh_type(),
        };
        let mut joined = false;
        for arm in arms {
            self.push_scope();
            if arm.patterns.len() != scrutinee_types.len() {
                self.error(
                    format!(
                        "this arm has {} pattern{}, but the match has {} value{}",
                        arm.patterns.len(),
                        plural(arm.patterns.len()),
                        scrutinee_types.len(),
                        plural(scrutinee_types.len())
                    ),
                    arm.span,
                );
            }
            for (pattern, value_type) in arm.patterns.iter().zip(&scrutinee_types) {
                self.check_pattern(pattern, value_type);
            }
            if let Some(guard) = &arm.guard {
                let guard_type = self.infer(guard);
                self.unify_expected(&Type::Bool, &guard_type, guard.span);
            }
            let arm_expected = match self.inference.resolve(&result) {
                Type::Variable(_) => self.inference.fresh_type(),
                _ => result.clone(),
            };
            self.check_body(&arm.body, &arm_expected);
            if self.inference.resolve(&arm_expected) != Type::Never {
                self.unify_expected(&result, &arm_expected, arm.span);
                joined = true;
            }
            self.pop_scope();
        }
        if !joined && matches!(self.inference.resolve(&result), Type::Variable(_)) {
            let _ = self.inference.unify(&result, &Type::Never);
        }
        let _ = expression;
        result
    }

    pub fn check_body(&mut self, body: &Body, expected: &Type) -> Type {
        match body {
            Body::Expression(expression) => self.check(expression, expected),
            Body::Block(block) => self.check_block(block, Some(expected)),
        }
    }

    fn check_lambda(
        &mut self,
        expression: &Expression,
        lambda: &crate::syntax::ast::Lambda,
        expected: Option<&Type>,
    ) -> Type {
        let expected_function = expected.and_then(|value| match self.inference.resolve(value) {
            Type::Function(function) => Some(*function),
            _ => None,
        });
        let (parameter_types, result_type) = match &expected_function {
            Some(function) if function.parameters.len() == lambda.parameters.len() => {
                (function.parameters.clone(), function.result.clone())
            }
            Some(function) => {
                let actual = FunctionType {
                    parameters: lambda
                        .parameters
                        .iter()
                        .map(|_| self.inference.fresh_type())
                        .collect(),
                    effects: EffectSet::default(),
                    result: self.inference.fresh_type(),
                };
                let display_expected = self
                    .names()
                    .display(&Type::Function(Box::new(function.clone())));
                let display_actual = self.names().display(&Type::Function(Box::new(actual)));
                self.error(
                    format!("type mismatch: expected {display_expected}, found {display_actual}"),
                    expression.span,
                );
                (function.parameters.clone(), self.inference.fresh_type())
            }
            None => (
                lambda
                    .parameters
                    .iter()
                    .map(|_| self.inference.fresh_type())
                    .collect(),
                self.inference.fresh_type(),
            ),
        };
        self.effects.enter_lambda(expression.id);
        self.push_scope();
        for (pattern, value_type) in lambda.parameters.iter().zip(&parameter_types) {
            self.check_pattern(pattern, value_type);
        }
        match &lambda.body {
            Body::Expression(body) => {
                self.check(body, &result_type);
            }
            Body::Block(block) => {
                self.check_block(block, Some(&result_type));
            }
        }
        self.pop_scope();
        let effects = self.effects.leave_lambda(&self.inference);
        let function = Type::Function(Box::new(FunctionType {
            parameters: parameter_types,
            effects,
            result: result_type,
        }));
        if let Some(expected) = expected {
            self.unify_expected(expected, &function, expression.span);
        }
        function
    }

    fn check_array(
        &mut self,
        expression: &Expression,
        elements: &[Element],
        expected_element: Option<&Type>,
    ) -> Type {
        let element_type = match expected_element {
            Some(element_type) => {
                self.check_array_elements(elements, element_type);
                element_type.clone()
            }
            None => {
                let mut accumulator: Option<Type> = None;
                for element in elements {
                    match element {
                        Element::Item(value) => {
                            let value_type = self.infer(value);
                            accumulator =
                                Some(self.join_element_type(accumulator, value_type, value.span));
                        }
                        Element::Spread(value) => {
                            let value_type = self.infer(value);
                            match self.inference.resolve(&value_type) {
                                Type::Array(inner) => {
                                    accumulator = Some(self.join_element_type(
                                        accumulator,
                                        *inner,
                                        value.span,
                                    ));
                                }
                                other => {
                                    let display = self.names().display(&other);
                                    self.error(
                                        format!(
                                            "a spread in an array takes an array, found {display}"
                                        ),
                                        value.span,
                                    );
                                }
                            }
                        }
                    }
                }
                accumulator.unwrap_or_else(|| self.inference.fresh_type())
            }
        };
        let _ = expression;
        Type::Array(Box::new(element_type))
    }

    fn check_array_elements(&mut self, elements: &[Element], element_type: &Type) {
        for element in elements {
            match element {
                Element::Item(value) => {
                    self.check(value, element_type);
                }
                Element::Spread(value) => {
                    let value_type = self.infer(value);
                    let array = Type::Array(Box::new(element_type.clone()));
                    self.unify_expected(&array, &value_type, value.span);
                }
            }
        }
    }

    fn join_element_type(&mut self, accumulator: Option<Type>, value: Type, span: Span) -> Type {
        let Some(accumulator) = accumulator else {
            return value;
        };
        let left = self.inference.resolve(&accumulator);
        let right = self.inference.resolve(&value);
        if right == Type::Never {
            return accumulator;
        }
        if left == Type::Never {
            return value;
        }
        if matches!(left, Type::Variable(_)) {
            let _ = self.inference.unify(&accumulator, &value);
            return self.inference.resolve(&accumulator);
        }
        if matches!(right, Type::Variable(_)) {
            return accumulator;
        }
        if let (Type::Function(left_function), Type::Function(right_function)) = (&left, &right) {
            for (expected, actual) in left_function
                .parameters
                .iter()
                .zip(&right_function.parameters)
            {
                self.unify_expected(expected, actual, span);
            }
            if left_function.parameters.len() == right_function.parameters.len() {
                self.unify_expected(&left_function.result, &right_function.result, span);
            }
            let mut effects = self.inference.resolve_effects(&left_function.effects);
            let other = self.inference.resolve_effects(&right_function.effects);
            for instance in other.instances {
                if !effects.instances.contains(&instance) {
                    effects.instances.push(instance);
                }
            }
            for variable in other.variables {
                if !effects.variables.contains(&variable) {
                    effects.variables.push(variable);
                }
            }
            return Type::Function(Box::new(FunctionType {
                parameters: left_function.parameters.clone(),
                effects,
                result: left_function.result.clone(),
            }));
        }
        self.unify_expected(&accumulator, &value, span);
        accumulator
    }

    fn check_map(
        &mut self,
        expression: &Expression,
        elements: &[MapElement],
        expected: Option<(&Type, &Type)>,
    ) -> Type {
        let (key_type, value_type) = match expected {
            Some((key, value)) => (key.clone(), value.clone()),
            None => (self.inference.fresh_type(), self.inference.fresh_type()),
        };
        let mut literal_keys: Vec<String> = Vec::new();
        for element in elements {
            match element {
                MapElement::Entry { key, value } => {
                    if let Some((canonical, display)) = literal_key(key) {
                        if literal_keys.contains(&canonical) {
                            self.error(
                                format!("key `{display}` is written twice in this literal"),
                                key.span,
                            );
                        } else {
                            literal_keys.push(canonical);
                        }
                    }
                    self.check(key, &key_type);
                    self.check_key(&key_type, key.span);
                    self.check(value, &value_type);
                }
                MapElement::Spread(expression) => {
                    let spread_type = self.infer(expression);
                    let map = Type::Map(Box::new(key_type.clone()), Box::new(value_type.clone()));
                    self.unify_expected(&map, &spread_type, expression.span);
                }
            }
        }
        let _ = expression;
        Type::Map(Box::new(key_type), Box::new(value_type))
    }

    fn check_set(
        &mut self,
        expression: &Expression,
        elements: &[Element],
        expected_element: Option<&Type>,
    ) -> Type {
        let element_type = match expected_element {
            Some(element_type) => element_type.clone(),
            None => self.inference.fresh_type(),
        };
        let mut literal_values: Vec<String> = Vec::new();
        for element in elements {
            match element {
                Element::Item(value) => {
                    if let Some((canonical, display)) = literal_key(value) {
                        if literal_values.contains(&canonical) {
                            self.error(
                                format!("value `{display}` is written twice in this literal"),
                                value.span,
                            );
                        } else {
                            literal_values.push(canonical);
                        }
                    }
                    self.check(value, &element_type);
                    self.check_key(&element_type, value.span);
                }
                Element::Spread(expression) => {
                    let spread_type = self.infer(expression);
                    let set = Type::Set(Box::new(element_type.clone()));
                    self.unify_expected(&set, &spread_type, expression.span);
                }
            }
        }
        let _ = expression;
        Type::Set(Box::new(element_type))
    }

    fn check_key(&mut self, value: &Type, span: Span) {
        self.deferred_keys.push((value.clone(), span));
    }

    fn infer_record(
        &mut self,
        expression: &Expression,
        name: &Option<Identifier>,
        fields: &[FieldInitializer],
    ) -> Type {
        let Some(name) = name else {
            return self.infer_anonymous_record(fields);
        };
        if let Some(definition) = self
            .program
            .file(expression.span.file)
            .scope
            .types
            .get(&name.name)
            .copied()
        {
            match self
                .environment
                .types
                .get(&definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Record(declared)) => {
                    let substitution = self.instantiate_type_definition(definition);
                    let expected: Vec<(String, Type)> = declared
                        .iter()
                        .map(|(field, value)| (field.clone(), substitution.apply(value)))
                        .collect();
                    self.check_field_initializers(expression, fields, &expected, &name.name);
                    self.record_reference(expression.id, Reference::Definition(definition));
                    self.record_instantiation(expression.id, substitution.arguments());
                    if let Some(info) = self.environment.types.get(&definition) {
                        let parameters = info.type_parameters.clone();
                        self.check_constraints(&parameters, &substitution, expression.span);
                    }
                    return Type::Named {
                        definition,
                        arguments: substitution.arguments(),
                    };
                }
                Some(TypeKind::Brand(_)) => {
                    self.error(
                        format!(
                            "`{}` takes one value; write `{}(value)`",
                            name.name, name.name
                        ),
                        expression.span,
                    );
                    self.infer_fields(fields);
                    return Type::Never;
                }
                _ => {}
            }
        }
        if let Some(definition) = self.value_definition(&name.name, expression.span.file)
            && let crate::resolve::DefinitionKind::Variant { parent, .. } =
                self.program.definition(definition).kind
        {
            let payload = self
                .environment
                .variants
                .get(&definition)
                .map(|info| info.payload.clone())
                .unwrap_or(VariantPayloadType::None);
            let substitution = self.instantiate_type_definition(parent);
            match payload {
                VariantPayloadType::Fields(declared) => {
                    let expected: Vec<(String, Type)> = declared
                        .iter()
                        .map(|(field, value)| (field.clone(), substitution.apply(value)))
                        .collect();
                    self.check_field_initializers(expression, fields, &expected, &name.name);
                    self.record_reference(expression.id, Reference::Definition(definition));
                    self.record_instantiation(expression.id, substitution.arguments());
                    return Type::Named {
                        definition: parent,
                        arguments: substitution.arguments(),
                    };
                }
                VariantPayloadType::Positional(_) => {
                    self.error(
                        format!("`{}` takes a value; write `{}(...)`", name.name, name.name),
                        expression.span,
                    );
                }
                VariantPayloadType::None => {
                    self.error(format!("`{}` takes no value", name.name), expression.span);
                }
            }
            self.infer_fields(fields);
            return Type::Never;
        }
        if let Some(definition) = self
            .program
            .file(expression.span.file)
            .scope
            .types
            .get(&name.name)
            .copied()
            && let crate::resolve::DefinitionKind::Effect(_) =
                self.program.definition(definition).kind
        {
            let message = self.effect_value_message(&name.name, definition);
            self.error(message, expression.span);
            self.infer_fields(fields);
            return Type::Never;
        }
        self.error(
            format!("unknown constructor `{}`", name.name),
            expression.span,
        );
        self.infer_fields(fields);
        Type::Never
    }

    fn infer_fields(&mut self, fields: &[FieldInitializer]) {
        for field in fields {
            match field {
                FieldInitializer::Field { value, .. } => {
                    self.infer(value);
                }
                FieldInitializer::Spread(value) => {
                    self.infer(value);
                }
            }
        }
    }

    fn infer_anonymous_record(&mut self, fields: &[FieldInitializer]) -> Type {
        let mut spread_fields: Vec<(String, Type)> = Vec::new();
        let mut spread_seen = false;
        let mut written: Vec<(String, Type, Span)> = Vec::new();
        let mut duplicates: Vec<(String, Span)> = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            match field {
                FieldInitializer::Spread(value) => {
                    if spread_seen || index != 0 {
                        self.error(
                            "a record literal takes at most one spread, written first",
                            value.span,
                        );
                    }
                    spread_seen = true;
                    let value_type = self.infer(value);
                    match self.inference.resolve(&value_type) {
                        Type::AnonymousRecord(fields) => spread_fields = fields,
                        Type::Named {
                            definition,
                            arguments,
                        } => {
                            if let Some(TypeKind::Record(declared)) = self
                                .environment
                                .types
                                .get(&definition)
                                .map(|info| info.kind.clone())
                            {
                                let substitution =
                                    self.definition_substitution(definition, &arguments);
                                spread_fields = declared
                                    .iter()
                                    .map(|(name, field)| (name.clone(), substitution.apply(field)))
                                    .collect();
                            } else {
                                let display = self.names().display(&value_type);
                                self.error(
                                    format!("a record spread takes a record, found {display}"),
                                    value.span,
                                );
                            }
                        }
                        other => {
                            let display = self.names().display(&other);
                            self.error(
                                format!("a record spread takes a record, found {display}"),
                                value.span,
                            );
                        }
                    }
                }
                FieldInitializer::Field { name, value } => {
                    if written
                        .iter()
                        .any(|(candidate, _, _)| candidate == &name.name)
                        || duplicates
                            .iter()
                            .any(|(candidate, _)| candidate == &name.name)
                    {
                        duplicates.push((name.name.clone(), name.span));
                    } else {
                        let value_type = self.infer(value);
                        written.push((name.name.clone(), value_type, name.span));
                    }
                }
            }
        }
        for (name, span) in duplicates {
            self.error(format!("field `{name}` is written twice"), span);
        }
        let mut result: Vec<(String, Type)> = spread_fields
            .iter()
            .filter(|(name, _)| !written.iter().any(|(written, _, _)| written == name))
            .cloned()
            .collect();
        for (name, value_type, _) in written {
            result.push((name, value_type));
        }
        Type::AnonymousRecord(result)
    }

    fn check_field_initializers(
        &mut self,
        expression: &Expression,
        fields: &[FieldInitializer],
        declared: &[(String, Type)],
        type_name: &str,
    ) {
        let mut spread_type: Option<Type> = None;
        let mut spread_seen = false;
        let mut written: Vec<(&str, &Expression)> = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            match field {
                FieldInitializer::Spread(value) => {
                    if spread_seen || index != 0 {
                        self.error(
                            "a record literal takes at most one spread, written first",
                            value.span,
                        );
                    }
                    spread_seen = true;
                    let value_type = self.infer(value);
                    match self.inference.resolve(&value_type) {
                        Type::AnonymousRecord(fields) => {
                            spread_type = Some(Type::AnonymousRecord(fields));
                        }
                        Type::Named {
                            definition,
                            arguments,
                        } => {
                            if matches!(
                                self.environment
                                    .types
                                    .get(&definition)
                                    .map(|info| info.kind.clone()),
                                Some(TypeKind::Record(_))
                            ) {
                                spread_type = Some(Type::Named {
                                    definition,
                                    arguments,
                                });
                            } else {
                                let display = self.names().display(&value_type);
                                self.error(
                                    format!("a record spread takes a record, found {display}"),
                                    value.span,
                                );
                            }
                        }
                        other => {
                            let display = self.names().display(&other);
                            self.error(
                                format!("a record spread takes a record, found {display}"),
                                value.span,
                            );
                        }
                    }
                }
                FieldInitializer::Field { name, value } => {
                    if written.iter().any(|(candidate, _)| *candidate == name.name) {
                        self.error(format!("field `{}` is written twice", name.name), name.span);
                    } else {
                        written.push((&name.name, value));
                    }
                }
            }
        }
        let source_fields = spread_type.as_ref().map(|value| self.record_fields(value));
        for (name, value) in &written {
            match declared.iter().find(|(candidate, _)| candidate == name) {
                Some((_, field_type)) => {
                    self.check(value, field_type);
                }
                None => {
                    self.error(
                        format!("type `{type_name}` has no field `{name}`"),
                        value.span,
                    );
                    self.infer(value);
                }
            }
        }
        for (name, field_type) in declared {
            if written.iter().any(|(written, _)| written == name) {
                continue;
            }
            match source_fields.as_ref().and_then(|fields| {
                fields
                    .iter()
                    .find(|(candidate, _)| candidate == name)
                    .map(|(_, value)| value.clone())
            }) {
                Some(source_type) => {
                    if self.inference.unify(field_type, &source_type).is_err() {
                        let from = self.display(&source_type);
                        let needed = self.display(field_type);
                        self.error(
                            format!(
                                "field `{name}` from the spread has type {from}, but `{type_name}` needs {needed}"
                            ),
                            expression.span,
                        );
                    }
                }
                None => {
                    self.error(
                        format!("missing field `{name}` in `{type_name}`"),
                        expression.span,
                    );
                }
            }
        }
    }

    fn record_fields(&mut self, value: &Type) -> Vec<(String, Type)> {
        match self.inference.resolve(value) {
            Type::AnonymousRecord(fields) => fields,
            Type::Named {
                definition,
                arguments,
            } => match self
                .environment
                .types
                .get(&definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Record(declared)) => {
                    let substitution = self.definition_substitution(definition, &arguments);
                    declared
                        .iter()
                        .map(|(name, field)| (name.clone(), substitution.apply(field)))
                        .collect()
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    pub fn definition_substitution(
        &self,
        definition: crate::resolve::DefinitionId,
        arguments: &[TypeArgument],
    ) -> crate::check::infer::Substitution {
        let parameters: Vec<TypeParameterId> = self
            .environment
            .type_parameters
            .iter()
            .filter(|parameter| parameter.owner == definition)
            .map(|parameter| parameter.id)
            .collect();
        crate::check::infer::Substitution::from_pairs(
            parameters
                .into_iter()
                .zip(arguments.iter().cloned())
                .collect(),
        )
    }
}

fn number_literal(expression: &Expression) -> Option<(&str, Type)> {
    match &expression.kind {
        ExpressionKind::Integer(text) => Some((text.as_str(), Type::Int)),
        ExpressionKind::Float(text) => Some((text.as_str(), Type::Float)),
        ExpressionKind::Decimal(text) => Some((text.as_str(), Type::Decimal)),
        _ => None,
    }
}

fn number_is_zero(text: &str) -> bool {
    let text = text.trim_start_matches('-');
    if text.contains('e') || text.contains('E') {
        return text.parse::<f64>().is_ok_and(|value| value == 0.0);
    }
    text.chars()
        .all(|character| character == '0' || character == '.')
}

fn literal_key(expression: &Expression) -> Option<(String, String)> {
    match &expression.kind {
        ExpressionKind::Integer(text) => {
            let value = integer_value(text);
            Some((format!("int:{value}"), text.clone()))
        }
        ExpressionKind::Decimal(text) => {
            let value = decimal_value(text);
            Some((format!("dec:{value}"), text.clone()))
        }
        ExpressionKind::Boolean(value) => Some((format!("bool:{value}"), value.to_string())),
        ExpressionKind::Unit => Some(("unit".to_string(), "()".to_string())),
        ExpressionKind::String(parts) => {
            let mut text = String::new();
            for part in parts {
                match part {
                    StringPart::Literal(value) => text.push_str(value),
                    StringPart::Interpolation(_) => return None,
                }
            }
            Some((format!("str:{text}"), format!("\"{text}\"")))
        }
        ExpressionKind::Unary {
            operator: UnaryOperator::Negate,
            operand,
        } => {
            let (canonical, display) = literal_key(operand)?;
            let (prefix, value) = canonical.split_once(':')?;
            if prefix != "int" && prefix != "dec" {
                return None;
            }
            let (value, display) = if let Some(value) = canonical.split_once(":-") {
                (
                    value.1.to_string(),
                    display.trim_start_matches('-').to_string(),
                )
            } else if value == "0" {
                ("0".to_string(), "0".to_string())
            } else {
                (format!("-{value}"), format!("-{display}"))
            };
            Some((format!("{prefix}:{value}"), display))
        }
        ExpressionKind::Constructor(identifier) => {
            Some((format!("ctor:{}", identifier.name), identifier.name.clone()))
        }
        ExpressionKind::Call { callee, arguments } => {
            let crate::syntax::ast::Callee::Constructor(identifier) = callee else {
                return None;
            };
            let [argument] = arguments.as_slice() else {
                return None;
            };
            let (canonical, display) = literal_key(argument)?;
            Some((
                format!("ctor:{}({canonical})", identifier.name),
                format!("{}({display})", identifier.name),
            ))
        }
        _ => None,
    }
}

fn integer_value(text: &str) -> String {
    let negative = text.starts_with('-');
    let digits: String = text
        .trim_start_matches('-')
        .chars()
        .filter(|character| *character != '_')
        .collect();
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if negative && digits != "0" {
        format!("-{digits}")
    } else {
        digits.to_string()
    }
}

fn decimal_value(text: &str) -> String {
    let negative = text.starts_with('-');
    let body = text.trim_start_matches('-');
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (body, ""),
    };
    let mut digits: String = format!("{whole}{fraction}");
    let mut exponent = -(fraction.len() as i64);
    digits = digits.trim_start_matches('0').to_string();
    if digits.is_empty() {
        return "0".to_string();
    }
    while digits.ends_with('0') {
        digits.pop();
        exponent += 1;
    }
    let sign = if negative { "-" } else { "" };
    format!("{sign}{digits}e{exponent}")
}

fn conversion_hint(left: &Type, right: &Type) -> String {
    let has_int = *left == Type::Int || *right == Type::Int;
    if has_int && (*left == Type::Float || *right == Type::Float) {
        "convert with Float.from_int".to_string()
    } else if has_int && (*left == Type::Decimal || *right == Type::Decimal) {
        "convert with Decimal.from_int".to_string()
    } else {
        "convert one side".to_string()
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub fn number_literal_type(expression: &Expression) -> Option<Type> {
    number_literal(expression).map(|(_, value_type)| value_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_literal_keys_compare_by_value() {
        assert_eq!(decimal_value("1.0"), decimal_value("1.00"));
        assert_eq!(decimal_value("2.50"), decimal_value("2.5"));
        assert_ne!(decimal_value("0.5"), decimal_value("0.05"));
        assert_eq!(decimal_value("-0.0"), "0");
    }

    #[test]
    fn integer_literal_keys_drop_leading_zeros() {
        assert_eq!(integer_value("007"), "7");
        assert_eq!(integer_value("-007"), "-7");
        assert_eq!(integer_value("-0"), "0");
    }
}
