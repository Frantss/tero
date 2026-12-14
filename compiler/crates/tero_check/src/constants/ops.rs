use std::cmp::Ordering;
use std::collections::HashMap;

use tero_ast::{BinaryOp, UnaryOp};
use tero_base::Value;
use tero_base::decimal::{self, DecimalError};
use tero_base::keys::KeyClasses;

use super::failure::{Failure, Outcome};
use super::time;

pub(super) fn decimal_failure(error: DecimalError) -> Failure {
    match error {
        DecimalError::TooLarge => Failure::compile_time(
            "the Decimal result is too large to fit in 28 digits ([types.decimal.precision])",
        ),
        DecimalError::ScaleAboveLimit => Failure::unsupported_for(
            tero_rules::types::decimal::PRECISION,
            "a Decimal result whose scale is above 28",
        ),
        DecimalError::Inexact => Failure::compile_time(
            "the exact Decimal result needs more than 28 significant digits ([types.decimal.precision])",
        ),
        DecimalError::DivisionByZero => Failure::compile_time("division by zero"),
        DecimalError::PlacesOutOfRange => Failure::compile_time(
            "Decimal.round takes places from 0 to 28 ([prelude.decimal.round])",
        ),
    }
}

fn overflow(text: &str) -> Failure {
    Failure::compile_time(format!(
        "{text} is outside the 64-bit Int range ([memory.defect.overflow])"
    ))
}

pub(super) fn unary(op: UnaryOp, value: Value) -> Outcome<Value> {
    match (op, value) {
        (UnaryOp::Negate, Value::Int(number)) => number
            .checked_neg()
            .map(Value::Int)
            .ok_or_else(|| overflow("negating the smallest Int")),
        (UnaryOp::Negate, Value::Float(number)) => Ok(Value::Float(-number)),
        (UnaryOp::Negate, Value::Decimal(number)) => Ok(Value::Decimal(decimal::negate(number))),
        (UnaryOp::Not, Value::Bool(flag)) => Ok(Value::Bool(!flag)),
        _ => Err(Failure::reported()),
    }
}

fn arithmetic(op: BinaryOp, left: Value, right: Value) -> Outcome<Value> {
    match (left, right) {
        (Value::Int(left), Value::Int(right)) => {
            let result = match op {
                BinaryOp::Add => left.checked_add(right),
                BinaryOp::Subtract => left.checked_sub(right),
                BinaryOp::Multiply => left.checked_mul(right),
                _ => left.checked_div(right),
            };
            result
                .map(Value::Int)
                .ok_or_else(|| overflow("the result of the Int operation"))
        }
        (Value::Float(left), Value::Float(right)) => Ok(Value::Float(match op {
            BinaryOp::Add => left + right,
            BinaryOp::Subtract => left - right,
            BinaryOp::Multiply => left * right,
            _ => left / right,
        })),
        (Value::Decimal(left), Value::Decimal(right)) => match op {
            BinaryOp::Add => decimal::add(left, right),
            BinaryOp::Subtract => decimal::subtract(left, right),
            BinaryOp::Multiply => decimal::multiply(left, right),
            _ => decimal::divide(left, right),
        }
        .map(Value::Decimal)
        .map_err(decimal_failure),
        _ => Err(Failure::reported()),
    }
}

pub(super) fn binary(op: BinaryOp, left: Value, right: Value) -> Outcome<Value> {
    match op {
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide => {
            arithmetic(op, left, right)
        }
        BinaryOp::Equal => equal(&left, &right).map(Value::Bool),
        BinaryOp::NotEqual => equal(&left, &right).map(|same| Value::Bool(!same)),
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
            let order = order(&left, &right)?;
            Ok(Value::Bool(match (op, order) {
                (_, None) => false,
                (BinaryOp::Less, Some(order)) => order == Ordering::Less,
                (BinaryOp::LessEqual, Some(order)) => order != Ordering::Greater,
                (BinaryOp::Greater, Some(order)) => order == Ordering::Greater,
                (_, Some(order)) => order != Ordering::Less,
            }))
        }
        BinaryOp::And | BinaryOp::Or => match (op, left, right) {
            (BinaryOp::And, Value::Bool(left), Value::Bool(right)) => {
                Ok(Value::Bool(left && right))
            }
            (_, Value::Bool(left), Value::Bool(right)) => Ok(Value::Bool(left || right)),
            _ => Err(Failure::reported()),
        },
    }
}

pub(super) fn equal(left: &Value, right: &Value) -> Outcome<bool> {
    left.compare_with(right, |a, b| match (a, b) {
        (Value::Decimal(x), Value::Decimal(y)) => Ok(Some(decimal::equals(*x, *y))),
        (Value::Set(left), Value::Set(right)) => Ok(Some(same_members(
            left.iter().map(|item| (item, None)).collect(),
            right.iter().map(|item| (item, None)).collect(),
        )?)),
        (Value::Map(left), Value::Map(right)) => Ok(Some(same_members(
            left.iter().map(|(key, value)| (key, Some(value))).collect(),
            right
                .iter()
                .map(|(key, value)| (key, Some(value)))
                .collect(),
        )?)),
        _ => Ok(None),
    })
}

#[cfg(test)]
static FALLBACK_PAIRS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

type Member<'a> = (&'a Value, Option<&'a Value>);

fn same_members(left: Vec<Member<'_>>, right: Vec<Member<'_>>) -> Outcome<bool> {
    if left.len() != right.len() {
        return Ok(false);
    }
    let mut classes = KeyClasses::default();
    let mut table: HashMap<usize, Option<&Value>> = HashMap::new();
    let mut indexed = true;
    for (key, value) in &right {
        match classes.intern(key) {
            Some(id) => {
                if classes.is_reflexive(id) {
                    table.insert(id, *value);
                }
            }
            None => {
                indexed = false;
                break;
            }
        }
    }
    let mut found = Vec::with_capacity(left.len());
    if indexed {
        for (key, value) in &left {
            let Some(id) = classes.intern(key) else {
                indexed = false;
                break;
            };
            let Some(&other) = table.get(&id).filter(|_| classes.is_reflexive(id)) else {
                return Ok(false);
            };
            found.push((other, *value));
        }
    }
    if indexed {
        for (other, value) in found {
            if let (Some(other), Some(value)) = (other, value)
                && !equal(other, value)?
            {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    for (key, value) in &left {
        let mut matched = false;
        for (other_key, other_value) in &right {
            #[cfg(test)]
            FALLBACK_PAIRS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if equal(key, other_key)? {
                matched = match (value, other_value) {
                    (Some(value), Some(other)) => equal(value, other)?,
                    _ => true,
                };
                break;
            }
        }
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn order(left: &Value, right: &Value) -> Outcome<Option<Ordering>> {
    Ok(match (left, right) {
        (Value::Int(left), Value::Int(right)) => Some(left.cmp(right)),
        (Value::Float(left), Value::Float(right)) => left.partial_cmp(right),
        (Value::Decimal(left), Value::Decimal(right)) => Some(decimal::compare(*left, *right)),
        (Value::String(left), Value::String(right)) => Some(left.cmp(right)),
        (Value::Time(left), Value::Time(right)) => Some(time::order(left, right)?),
        _ => return Err(Failure::reported()),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;

    use super::*;

    fn ints(range: impl Iterator<Item = i64>) -> Vec<Value> {
        range.map(Value::Int).collect()
    }

    #[test]
    fn equal_sets_and_maps_of_scalars_compare_with_work_that_grows_with_their_size() {
        for size in [1_000i64, 100_000] {
            let before = FALLBACK_PAIRS.load(Relaxed);
            let forward = Value::Set(Arc::new(ints(0..size)));
            let backward = Value::Set(Arc::new(ints((0..size).rev())));
            assert!(equal(&forward, &backward).unwrap(), "{size}");
            let rows = |order: Vec<i64>| {
                Value::Map(Arc::new(
                    order
                        .into_iter()
                        .map(|key| (Value::Int(key), Value::Int(key * 2)))
                        .collect(),
                ))
            };
            let first = rows((0..size).collect());
            let second = rows((0..size).rev().collect());
            assert!(equal(&first, &second).unwrap(), "{size}");
            assert_eq!(
                FALLBACK_PAIRS.load(Relaxed),
                before,
                "[expressions.comparison.collections] {size} items need no pairwise search"
            );
        }
    }

    #[test]
    fn sets_that_differ_in_one_item_are_unequal() {
        let left = Value::Set(Arc::new(ints(0..100)));
        let right = Value::Set(Arc::new(ints((1..101).rev())));
        assert!(!equal(&left, &right).unwrap());
    }
}
