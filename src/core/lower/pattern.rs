use crate::check::types::Type;
use crate::core::ir::{Atom, Statement, Value};
use crate::syntax::ast::{BinaryOperator, Identifier, Pattern, PatternKind};

use super::Lowerer;

impl Lowerer<'_> {
    pub(super) fn lower_pattern(
        &mut self,
        pattern: &Pattern,
        value: Atom,
        out: &mut Vec<Statement>,
    ) {
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Unit => {}
            PatternKind::Binding(name) => {
                let local = self.bind(pattern.id, name);
                out.push(Statement::Let {
                    local,
                    value: Value::Atom(value),
                });
            }
            PatternKind::Integer(number) => {
                self.check_equal(value, Atom::Integer(*number), out);
            }
            PatternKind::Text(text) => {
                self.check_equal(value, Atom::Text(text.clone()), out);
            }
            PatternKind::Boolean(true) => out.push(Statement::Check { condition: value }),
            PatternKind::Boolean(false) => {
                self.check_equal(value, Atom::Boolean(false), out);
            }
            PatternKind::Constructor {
                constructor,
                fields,
                ..
            } => {
                self.check_tag(constructor, &value, out);
                for field in fields {
                    self.lower_field_pattern(&value, &field.name.name, &field.pattern, out);
                }
            }
            PatternKind::Positional {
                constructor,
                argument,
            } => {
                self.check_tag(constructor, &value, out);
                let field = self.checked.constructors[&constructor.name].fields[0].clone();
                self.lower_field_pattern(&value, &field, argument, out);
            }
        }
    }

    fn lower_field_pattern(
        &mut self,
        record: &Atom,
        field: &str,
        pattern: &Pattern,
        out: &mut Vec<Statement>,
    ) {
        let value = Value::Field {
            record: record.clone(),
            field: field.to_string(),
        };
        match &pattern.kind {
            PatternKind::Wildcard => {}
            PatternKind::Binding(name) => {
                let local = self.bind(pattern.id, name);
                out.push(Statement::Let { local, value });
            }
            _ => {
                let field_atom = self.push_value(out, field, self.type_of(pattern.id), value);
                self.lower_pattern(pattern, field_atom, out);
            }
        }
    }

    fn check_tag(&mut self, constructor: &Identifier, value: &Atom, out: &mut Vec<Statement>) {
        let Some(tag) = self.checked.constructors[&constructor.name].tag.clone() else {
            return;
        };
        let condition = self.push_value(
            out,
            "test",
            Type::Bool,
            Value::HasTag {
                value: value.clone(),
                tag,
            },
        );
        out.push(Statement::Check { condition });
    }

    fn check_equal(&mut self, value: Atom, expected: Atom, out: &mut Vec<Statement>) {
        let condition = self.push_value(
            out,
            "test",
            Type::Bool,
            Value::Binary {
                operator: BinaryOperator::Equal,
                left: value,
                right: expected,
            },
        );
        out.push(Statement::Check { condition });
    }
}
