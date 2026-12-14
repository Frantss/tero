use std::cmp::Ordering;

use tero_ast::{BinaryOp, UnaryOp};
use tero_base::Value;
use tero_base::decimal::{self, DecimalError};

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
        (Value::Array(_) | Value::Map(_) | Value::Set(_), _)
        | (_, Value::Array(_) | Value::Map(_) | Value::Set(_)) => Err(Failure::undecided(
            tero_rules::expressions::comparison::COLLECTIONS,
            "`==` on an array, a map or a set",
        )),
        _ => Ok(None),
    })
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
