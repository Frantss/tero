use tero_ast::{FieldPatterns, Literal, Pattern, PatternKind, RangeBound, TextPart};
use tero_base::Value;
use tero_resolve::{DefKind, Res};
use tero_types::FieldInfo;

use super::failure::{Failure, Outcome};
use super::machine::{Env, Machine, Rt};

impl<'a> Machine<'a> {
    pub(super) fn matches(
        &mut self,
        pattern: &'a Pattern,
        value: &Value,
        env: &mut Env<'a>,
    ) -> Outcome<bool> {
        match &pattern.kind {
            PatternKind::Wildcard => Ok(true),
            PatternKind::Bind(name) => {
                self.bind(name, Rt::Value(value.clone()), env);
                Ok(true)
            }
            PatternKind::Literal {
                value: literal,
                negative,
            } => Ok(literal_matches(literal, *negative, value)?),
            PatternKind::Range { low, high } => Ok(match value {
                Value::Int(number) => {
                    let number = i128::from(*number);
                    let within =
                        |bound: &Option<RangeBound>, keep: fn(i128, i128) -> bool| match bound {
                            Some(RangeBound::Int(bound)) => keep(number, *bound),
                            Some(RangeBound::Decimal(_)) => false,
                            None => true,
                        };
                    within(low, |number, low| number >= low)
                        && within(high, |number, high| number <= high)
                }
                _ => {
                    return Err(Failure::unsupported(
                        "a Decimal range pattern in a constant",
                    ));
                }
            }),
            PatternKind::Variant {
                variant, fields, ..
            } => {
                let Some(Res::Def(def)) = self.resolved.res(variant.id) else {
                    return Err(Failure::reported());
                };
                let DefKind::Variant { parent, index } = self.resolved.def(def).kind else {
                    return Err(Failure::reported());
                };
                let Value::Variant {
                    index: found,
                    fields: values,
                } = value
                else {
                    return Ok(false);
                };
                if *found != index {
                    return Ok(false);
                }
                match fields {
                    Some(patterns) => {
                        let infos = self.field_infos(parent, Some(index))?;
                        self.field_patterns(patterns, &infos, values, env)
                    }
                    None => Ok(true),
                }
            }
            PatternKind::Record { type_name, fields } => {
                let Some(Res::Def(def)) = self.resolved.res(type_name.id) else {
                    return Err(Failure::reported());
                };
                let infos = self.field_infos(def, None)?;
                match value {
                    Value::Record(values) => self.field_patterns(fields, &infos, values, env),
                    _ => Ok(false),
                }
            }
            PatternKind::Array { items, rest } => {
                let Value::Array(values) = value else {
                    return Ok(false);
                };
                let fits = if rest.is_some() {
                    values.len() >= items.len()
                } else {
                    values.len() == items.len()
                };
                if !fits {
                    return Ok(false);
                }
                for (item, element) in items.iter().zip(values.iter()) {
                    if !self.matches(item, element, env)? {
                        return Ok(false);
                    }
                }
                if let Some(rest) = rest {
                    let remaining = values[items.len()..].to_vec();
                    self.bind(rest, Rt::Value(Value::Array(remaining.into())), env);
                }
                Ok(true)
            }
            PatternKind::Template(_) => {
                Err(Failure::unsupported("a template pattern in a constant"))
            }
            PatternKind::Type(_) => Err(Failure::unsupported("a type pattern in a constant")),
            PatternKind::Or(alternatives) => {
                for alternative in alternatives {
                    if self.matches(alternative, value, env)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            PatternKind::As { pattern, name } => {
                if !self.matches(pattern, value, env)? {
                    return Ok(false);
                }
                self.bind(name, Rt::Value(value.clone()), env);
                Ok(true)
            }
        }
    }

    fn field_patterns(
        &mut self,
        patterns: &'a FieldPatterns,
        infos: &[FieldInfo],
        values: &[Value],
        env: &mut Env<'a>,
    ) -> Outcome<bool> {
        for field in &patterns.fields {
            let index = infos
                .iter()
                .position(|info| info.name == field.name.text)
                .ok_or_else(Failure::reported)?;
            let Some(value) = values.get(index) else {
                return Err(Failure::reported());
            };
            match &field.pattern {
                Some(pattern) => {
                    if !self.matches(pattern, value, env)? {
                        return Ok(false);
                    }
                }
                None => self.bind(&field.name, Rt::Value(value.clone()), env),
            }
        }
        Ok(true)
    }
}

fn literal_matches(literal: &Literal, negative: bool, value: &Value) -> Outcome<bool> {
    Ok(match (literal, value) {
        (Literal::Int { magnitude }, Value::Int(number)) => {
            let wanted = i128::from(*magnitude) * if negative { -1 } else { 1 };
            i128::from(*number) == wanted
        }
        (Literal::Bool(wanted), Value::Bool(found)) => wanted == found,
        (Literal::Unit, Value::Unit) => true,
        (Literal::String(literal_text), Value::String(found)) => {
            let mut wanted = String::new();
            for part in &literal_text.parts {
                if let TextPart::Text(piece) = part {
                    wanted.push_str(piece);
                }
            }
            &wanted == found
        }
        (Literal::Time(wanted), Value::Time(found)) => wanted == found,
        (Literal::Float(_) | Literal::Decimal(_), _) => {
            return Err(Failure::unsupported(
                "a Float or Decimal literal as a pattern",
            ));
        }
        _ => false,
    })
}
