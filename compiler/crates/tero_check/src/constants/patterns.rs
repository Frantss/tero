use std::cmp::Ordering;

use tero_ast::{FieldPatterns, Literal, Pattern, PatternKind, RangeBound, TextPart};
use tero_base::{Value, decimal};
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
            PatternKind::Range { low, high } => Ok(range_matches(low, high, value)),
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
                let (before, after) = rest
                    .as_ref()
                    .map_or((items.as_slice(), &[][..]), |rest| rest.split(items));
                let (head, middle, tail) = split_array(values, before.len(), after.len());
                let paired = before.iter().zip(head).chain(after.iter().zip(tail));
                for (item, element) in paired {
                    if !self.matches(item, element, env)? {
                        return Ok(false);
                    }
                }
                if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                    self.bind(name, Rt::Value(Value::Array(middle.to_vec().into())), env);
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
        (Literal::Decimal(literal), Value::Decimal(number)) => {
            let wanted = if negative {
                decimal::negate(*literal)
            } else {
                *literal
            };
            decimal::equals(wanted, *number)
        }
        (Literal::Float(_), _) => {
            return Err(Failure::unsupported("a Float literal as a pattern"));
        }
        _ => false,
    })
}

fn split_array(values: &[Value], before: usize, after: usize) -> (&[Value], &[Value], &[Value]) {
    let (head, rest) = values.split_at(before);
    let (middle, tail) = rest.split_at(rest.len() - after);
    (head, middle, tail)
}

fn range_matches(low: &Option<RangeBound>, high: &Option<RangeBound>, value: &Value) -> bool {
    let order = |bound: &RangeBound| match (bound, value) {
        (RangeBound::Int(bound), Value::Int(number)) => Some(i128::from(*number).cmp(bound)),
        (RangeBound::Decimal(bound), Value::Decimal(number)) => {
            Some(decimal::compare(*number, *bound))
        }
        _ => None,
    };
    let holds = |bound: &Option<RangeBound>, keep: fn(Ordering) -> bool| {
        bound
            .as_ref()
            .is_none_or(|bound| order(bound).is_some_and(keep))
    };
    holds(low, Ordering::is_ge) && holds(high, Ordering::is_le)
}

#[cfg(test)]
mod tests {
    use tero_base::Decimal;

    use super::*;

    fn number(negative: bool, coefficient: u128, scale: u8) -> Decimal {
        Decimal {
            negative,
            coefficient,
            scale,
        }
    }

    #[test]
    fn a_decimal_literal_matches_a_decimal_of_equal_value_at_any_scale() {
        let literal = Literal::Decimal(number(false, 25, 1));
        let matches = |negative, value| literal_matches(&literal, negative, &value).ok().unwrap();
        assert!(matches(false, Value::Decimal(number(false, 250, 2))));
        assert!(!matches(false, Value::Decimal(number(true, 25, 1))));
        assert!(matches(true, Value::Decimal(number(true, 250, 2))));
        assert!(!matches(false, Value::Int(2)));
        let zero = Literal::Decimal(number(false, 0, 1));
        assert!(
            literal_matches(&zero, true, &Value::Decimal(number(false, 0, 3)))
                .ok()
                .unwrap()
        );
    }

    #[test]
    fn an_array_splits_into_the_items_before_between_and_after_its_rest() {
        let ints = |from: i64, to: i64| (from..to).map(Value::Int).collect::<Vec<_>>();
        let values = ints(0, 5);
        let (head, middle, tail) = split_array(&values, 1, 1);
        assert_eq!(
            (head, middle, tail),
            (&ints(0, 1)[..], &ints(1, 4)[..], &ints(4, 5)[..])
        );
        let (head, middle, tail) = split_array(&values, 0, 2);
        assert_eq!(
            (head, middle, tail),
            (&[][..], &ints(0, 3)[..], &ints(3, 5)[..])
        );
        let (head, middle, tail) = split_array(&values, 2, 3);
        assert_eq!(
            (head, middle, tail),
            (&ints(0, 2)[..], &[][..], &ints(2, 5)[..])
        );
        let (head, middle, tail) = split_array(&values, 5, 0);
        assert_eq!((head, middle, tail), (&values[..], &[][..], &[][..]));
    }

    #[test]
    fn a_decimal_range_includes_its_bounds_by_value() {
        let bound = |negative, coefficient, scale| {
            Some(RangeBound::Decimal(number(negative, coefficient, scale)))
        };
        let (low, high) = (bound(true, 15, 1), bound(false, 200, 2));
        let inside = |value: Decimal| range_matches(&low, &high, &Value::Decimal(value));
        assert!(inside(number(true, 150, 2)));
        assert!(inside(number(false, 0, 0)));
        assert!(inside(number(false, 2, 0)));
        assert!(!inside(number(true, 1501, 3)));
        assert!(!inside(number(false, 2001, 3)));
        assert!(range_matches(
            &None,
            &high,
            &Value::Decimal(number(true, 99, 0))
        ));
        assert!(range_matches(
            &low,
            &None,
            &Value::Decimal(number(false, 99, 0))
        ));
        assert!(!range_matches(&low, &high, &Value::Int(0)));
        let ints = (Some(RangeBound::Int(1)), Some(RangeBound::Int(3)));
        assert!(range_matches(&ints.0, &ints.1, &Value::Int(3)));
        assert!(!range_matches(&ints.0, &ints.1, &Value::Int(4)));
    }
}
