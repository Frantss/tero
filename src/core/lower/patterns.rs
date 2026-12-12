use crate::check::program::TypeKind;
use crate::check::types::Type;
use crate::core::ir;
use crate::resolve::DefinitionKind;
use crate::syntax::ast;

use super::Lowerer;

impl<'a> Lowerer<'a> {
    pub(super) fn bind_pattern_atom(
        &mut self,
        pattern: &'a ast::Pattern,
        atom: ir::Atom,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Binding(_) => self.bind_name(pattern.id, atom),
            _ => self.bind_irrefutable(pattern, atom, out),
        }
    }

    pub(super) fn bind_irrefutable(
        &mut self,
        pattern: &'a ast::Pattern,
        atom: ir::Atom,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Wildcard | ast::PatternKind::Unit => {}
            ast::PatternKind::Binding(identifier) => {
                let local = self.new_local(identifier.name.clone(), self.type_of(pattern.id));
                out.push(ir::Statement::Let {
                    local: local.clone(),
                    value: ir::Value::Atom(atom),
                });
                self.bind_name(pattern.id, ir::Atom::Local(local.id));
            }
            ast::PatternKind::Constructor { payload, .. } => {
                let definition = self.reference_definition(pattern.id);
                match self.checked.program.definition(definition).kind {
                    DefinitionKind::Variant { .. } => match payload {
                        ast::PatternPayload::None => {}
                        ast::PatternPayload::Positional(subpattern) => {
                            self.bind_field_value(atom, "value", subpattern, out)
                        }
                        ast::PatternPayload::Fields { fields, .. } => {
                            self.bind_fields(fields, atom, out)
                        }
                    },
                    DefinitionKind::Type(_) => match self.type_kind(definition) {
                        TypeKind::Brand(_) => {
                            if let ast::PatternPayload::Positional(subpattern) = payload {
                                self.bind_irrefutable(subpattern, atom, out);
                            }
                        }
                        TypeKind::Record(_) => {
                            if let ast::PatternPayload::Fields { fields, .. } = payload {
                                self.bind_fields(fields, atom, out);
                            }
                        }
                        _ => panic!("a constructor pattern names a variant, a record or a brand"),
                    },
                    _ => panic!("a constructor pattern names a variant, a record or a brand"),
                }
            }
            ast::PatternKind::AnonymousRecord { fields, .. } => self.bind_fields(fields, atom, out),
            _ => panic!("every let pattern is irrefutable"),
        }
    }

    fn bind_fields(
        &mut self,
        fields: &'a [ast::FieldPattern],
        atom: ir::Atom,
        out: &mut Vec<ir::Statement>,
    ) {
        for field in fields {
            self.bind_field_value(atom.clone(), &field.name.name, &field.pattern, out);
        }
    }

    fn bind_field_value(
        &mut self,
        record: ir::Atom,
        field: &str,
        pattern: &'a ast::Pattern,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Binding(identifier) => {
                let local = self.new_local(identifier.name.clone(), self.type_of(pattern.id));
                out.push(ir::Statement::Let {
                    local: local.clone(),
                    value: ir::Value::Field {
                        record,
                        field: field.to_string(),
                    },
                });
                self.bind_name(pattern.id, ir::Atom::Local(local.id));
            }
            _ => {
                let value = ir::Value::Field {
                    record,
                    field: field.to_string(),
                };
                let atom = self.materialize_named(value, pattern.id, "field", out);
                self.bind_irrefutable(pattern, atom, out);
            }
        }
    }

    pub(super) fn match_pattern(
        &mut self,
        pattern: &'a ast::Pattern,
        atom: &ir::Atom,
        checks: bool,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Wildcard | ast::PatternKind::Unit => {}
            ast::PatternKind::Binding(identifier) => {
                let local = self.new_local(identifier.name.clone(), self.type_of(pattern.id));
                out.push(ir::Statement::Let {
                    local: local.clone(),
                    value: ir::Value::Atom(atom.clone()),
                });
                self.bind_name(pattern.id, ir::Atom::Local(local.id));
            }
            ast::PatternKind::Boolean(value) => {
                if checks {
                    let condition = if *value {
                        atom.clone()
                    } else {
                        self.let_temp(
                            out,
                            "test",
                            Type::Bool,
                            ir::Value::Unary {
                                operator: ir::UnaryOperator::Not,
                                operand: atom.clone(),
                            },
                        )
                    };
                    out.push(ir::Statement::Check { condition });
                }
            }
            ast::PatternKind::Integer(text) => {
                if checks {
                    let test = literal_equality(
                        atom,
                        ir::Atom::Int(normalize_integer(text)),
                        ir::Equality::Primitive,
                    );
                    let condition = self.let_temp(out, "test", Type::Bool, test);
                    out.push(ir::Statement::Check { condition });
                }
            }
            ast::PatternKind::Decimal(text) => {
                if checks {
                    let test = literal_equality(atom, decimal_atom(text), ir::Equality::Decimal);
                    let condition = self.let_temp(out, "test", Type::Bool, test);
                    out.push(ir::Statement::Check { condition });
                }
            }
            ast::PatternKind::String(text) => {
                if checks {
                    let test = literal_equality(
                        atom,
                        ir::Atom::String(text.clone()),
                        ir::Equality::Primitive,
                    );
                    let condition = self.let_temp(out, "test", Type::Bool, test);
                    out.push(ir::Statement::Check { condition });
                }
            }
            ast::PatternKind::Constructor { payload, .. } => {
                let definition = self.reference_definition(pattern.id);
                match self.checked.program.definition(definition).kind {
                    DefinitionKind::Variant { index, .. } => {
                        if checks {
                            let test = ir::Value::HasTag {
                                value: atom.clone(),
                                tag: index,
                            };
                            let condition = self.let_temp(out, "test", Type::Bool, test);
                            out.push(ir::Statement::Check { condition });
                        }
                        match payload {
                            ast::PatternPayload::None => {}
                            ast::PatternPayload::Positional(subpattern) => {
                                self.match_field_value(atom, "value", subpattern, checks, out)
                            }
                            ast::PatternPayload::Fields { fields, .. } => {
                                for field in fields {
                                    self.match_field(
                                        atom,
                                        &field.name.name,
                                        &field.pattern,
                                        checks,
                                        out,
                                    );
                                }
                            }
                        }
                    }
                    DefinitionKind::Type(_) => match self.type_kind(definition) {
                        TypeKind::Brand(_) => {
                            if let ast::PatternPayload::Positional(subpattern) = payload {
                                self.match_pattern(subpattern, atom, checks, out);
                            }
                        }
                        TypeKind::Record(_) => {
                            if let ast::PatternPayload::Fields { fields, .. } = payload {
                                for field in fields {
                                    self.match_field(
                                        atom,
                                        &field.name.name,
                                        &field.pattern,
                                        checks,
                                        out,
                                    );
                                }
                            }
                        }
                        _ => panic!("a constructor pattern names a variant, a record or a brand"),
                    },
                    _ => panic!("a constructor pattern names a variant, a record or a brand"),
                }
            }
            ast::PatternKind::AnonymousRecord { fields, .. } => {
                for field in fields {
                    self.match_field(atom, &field.name.name, &field.pattern, checks, out);
                }
            }
            ast::PatternKind::Array { items, rest } => {
                if checks {
                    let length = self.let_temp(
                        out,
                        "length",
                        Type::Int,
                        ir::Value::ArrayLength {
                            array: atom.clone(),
                        },
                    );
                    let operator = if rest.is_none() {
                        ir::BinaryOperator::Equal(ir::Equality::Primitive)
                    } else {
                        ir::BinaryOperator::Compare(
                            ir::Comparison::Primitive,
                            ir::Ordering::GreaterEqual,
                        )
                    };
                    let test = ir::Value::Binary {
                        operator,
                        left: length,
                        right: ir::Atom::Int(items.len().to_string()),
                    };
                    let condition = self.let_temp(out, "test", Type::Bool, test);
                    out.push(ir::Statement::Check { condition });
                }
                for (index, item) in items.iter().enumerate() {
                    let element = ir::Value::ArrayElement {
                        array: atom.clone(),
                        index: index as u32,
                    };
                    match &item.kind {
                        ast::PatternKind::Binding(identifier) => {
                            let local =
                                self.new_local(identifier.name.clone(), self.type_of(item.id));
                            out.push(ir::Statement::Let {
                                local: local.clone(),
                                value: element,
                            });
                            self.bind_name(item.id, ir::Atom::Local(local.id));
                        }
                        _ => {
                            let element = self.materialize_named(element, item.id, "element", out);
                            self.match_pattern(item, &element, checks, out);
                        }
                    }
                }
                if let Some(ast::ArrayRest::Bind(subpattern)) = rest {
                    let rest = ir::Value::ArrayRest {
                        array: atom.clone(),
                        from: items.len() as u32,
                    };
                    let rest = self.materialize_named(rest, subpattern.id, "rest", out);
                    self.match_pattern(subpattern, &rest, checks, out);
                }
            }
        }
    }

    fn match_field(
        &mut self,
        record: &ir::Atom,
        field: &str,
        pattern: &'a ast::Pattern,
        checks: bool,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Binding(identifier) => {
                let local = self.new_local(identifier.name.clone(), self.type_of(pattern.id));
                out.push(ir::Statement::Let {
                    local: local.clone(),
                    value: ir::Value::Field {
                        record: record.clone(),
                        field: field.to_string(),
                    },
                });
                self.bind_name(pattern.id, ir::Atom::Local(local.id));
            }
            _ => {
                let value = ir::Value::Field {
                    record: record.clone(),
                    field: field.to_string(),
                };
                let atom = self.materialize_named(value, pattern.id, "field", out);
                self.match_pattern(pattern, &atom, checks, out);
            }
        }
    }

    fn match_field_value(
        &mut self,
        record: &ir::Atom,
        field: &str,
        pattern: &'a ast::Pattern,
        checks: bool,
        out: &mut Vec<ir::Statement>,
    ) {
        self.match_field(record, field, pattern, checks, out);
    }
}

fn literal_equality(left: &ir::Atom, right: ir::Atom, equality: ir::Equality) -> ir::Value {
    ir::Value::Binary {
        operator: ir::BinaryOperator::Equal(equality),
        left: left.clone(),
        right,
    }
}

pub(super) fn normalize_integer(text: &str) -> String {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    format!("{sign}{digits}")
}

pub(super) fn normalize_float(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let (integer, fraction) = match mantissa.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (mantissa, None),
    };
    let integer = integer.trim_start_matches('0');
    let integer = if integer.is_empty() { "0" } else { integer };
    match fraction {
        Some(fraction) => format!("{sign}{integer}.{fraction}{exponent}"),
        None => format!("{sign}{integer}{exponent}"),
    }
}

pub(super) fn decimal_atom(text: &str) -> ir::Atom {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (integer, fraction) = match rest.split_once('.') {
        Some((integer, fraction)) => (integer, fraction),
        None => (rest, ""),
    };
    let digits = format!("{integer}{fraction}");
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    ir::Atom::Decimal {
        coefficient: format!("{sign}{digits}"),
        exponent: -(fraction.len() as i64),
    }
}
