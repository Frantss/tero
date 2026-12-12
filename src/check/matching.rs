use crate::span::Span;
use crate::syntax::ast::{Expression, FieldPattern, Identifier, MatchArm, Pattern, PatternKind};

use super::body::BodyChecker;
use super::declarations::{OK, is_result_constructor};
use super::exhaustiveness::{find_uncovered, shape_of};
use super::types::Type;

impl BodyChecker<'_, '_> {
    pub fn infer_match(&mut self, span: Span, scrutinee: &Expression, arms: &[MatchArm]) -> Type {
        let errors_before = self.state.diagnostics.len();
        let scrutinee_type = self.infer_expression(scrutinee);
        let mut result_type: Option<Type> = None;
        for arm in arms {
            let mark = self.locals_mark();
            self.check_pattern(&arm.pattern, &scrutinee_type);
            if let Some(guard) = &arm.guard {
                let guard_type = self.infer_expression(guard);
                self.coerce(&Type::Bool, &guard_type, guard.span);
            }
            let body_type = self.infer_expression(&arm.body);
            self.release_locals(mark);
            if self.resolve(&body_type) == Type::Never {
                continue;
            }
            match &result_type {
                Some(existing) => {
                    let existing = existing.clone();
                    self.coerce(&existing, &body_type, arm.body.span);
                }
                None => result_type = Some(body_type),
            }
        }
        if self.state.diagnostics.len() == errors_before {
            self.check_exhaustive(span, &scrutinee_type, arms);
        }
        result_type.unwrap_or(Type::Never)
    }

    fn check_exhaustive(&mut self, span: Span, scrutinee_type: &Type, arms: &[MatchArm]) {
        let column_type = self.resolve(scrutinee_type);
        let rows = arms
            .iter()
            .filter(|arm| arm.guard.is_none())
            .map(|arm| vec![shape_of(self.declarations, &arm.pattern)])
            .collect();
        if let Some(witness) = find_uncovered(self.declarations, rows, vec![column_type]) {
            self.error(
                format!("non-exhaustive match: `{}` is not covered", witness[0]),
                span,
            );
        }
    }

    pub fn check_pattern(&mut self, pattern: &Pattern, expected: &Type) {
        self.record_type(pattern.id, pattern.span, expected.clone());
        match &pattern.kind {
            PatternKind::Wildcard => {}
            PatternKind::Binding(name) => {
                self.declare_local(name, pattern.span, pattern.id, expected.clone(), "variable");
            }
            PatternKind::Integer(_) => self.expect_pattern_type(expected, Type::Int, pattern.span),
            PatternKind::Text(_) => self.expect_pattern_type(expected, Type::Text, pattern.span),
            PatternKind::Boolean(_) => self.expect_pattern_type(expected, Type::Bool, pattern.span),
            PatternKind::Unit => self.expect_pattern_type(expected, Type::Unit, pattern.span),
            PatternKind::Constructor {
                constructor,
                fields,
                rest,
            } => {
                self.check_constructor_pattern(pattern.span, expected, constructor, fields, *rest);
            }
            PatternKind::Positional {
                constructor,
                argument,
            } => {
                self.check_positional_pattern(pattern.span, expected, constructor, argument);
            }
        }
    }

    fn expect_pattern_type(&mut self, expected: &Type, found: Type, span: Span) {
        if self.resolve(expected) != Type::Never {
            self.coerce(expected, &found, span);
        }
    }

    fn check_constructor_pattern(
        &mut self,
        span: Span,
        expected: &Type,
        constructor: &Identifier,
        fields: &[FieldPattern],
        rest: bool,
    ) {
        let declarations = self.declarations;
        let Some(definition) = declarations.constructors.get(&constructor.name) else {
            self.error(
                format!("unknown constructor `{}`", constructor.name),
                constructor.span,
            );
            return;
        };
        if is_result_constructor(&constructor.name) {
            self.error(
                format!(
                    "`{0}` takes one pattern: write `{0}(pattern)`",
                    constructor.name
                ),
                constructor.span,
            );
            return;
        }
        let constructed = Type::Named(definition.info.type_name.clone());
        self.expect_pattern_type(expected, constructed, span);
        let mut mentioned: Vec<&str> = Vec::new();
        for field in fields {
            let name = field.name.name.as_str();
            let Some(index) = definition
                .info
                .fields
                .iter()
                .position(|candidate| candidate == name)
            else {
                self.error(
                    format!("type `{}` has no field `{name}`", constructor.name),
                    field.name.span,
                );
                continue;
            };
            if mentioned.contains(&name) {
                self.error(format!("`{name}` is declared twice"), field.name.span);
                continue;
            }
            mentioned.push(name);
            self.check_pattern(&field.pattern, &definition.field_types[index]);
        }
        if rest {
            return;
        }
        for field in &definition.info.fields {
            if !mentioned.contains(&field.as_str()) {
                self.error(
                    format!(
                        "pattern for `{}` does not mention field `{field}`; add it or `..`",
                        constructor.name
                    ),
                    span,
                );
            }
        }
    }

    fn check_positional_pattern(
        &mut self,
        span: Span,
        expected: &Type,
        constructor: &Identifier,
        argument: &Pattern,
    ) {
        if !is_result_constructor(&constructor.name) {
            self.error(
                format!("unknown constructor `{}`", constructor.name),
                constructor.span,
            );
            return;
        }
        let value_type = self.fresh_variable();
        let error_type = self.fresh_variable();
        let result = Type::Result(Box::new(value_type.clone()), Box::new(error_type.clone()));
        self.expect_pattern_type(expected, result, span);
        let payload_type = if constructor.name == OK {
            value_type
        } else {
            error_type
        };
        self.check_pattern(argument, &payload_type);
    }
}
