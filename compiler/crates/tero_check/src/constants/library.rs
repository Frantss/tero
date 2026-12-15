use std::cmp::Ordering;

use tero_base::{Decimal, Value, decimal, text};
use tero_library::IntrinsicFunction as Fun;

use super::failure::{Failure, Outcome};
use super::machine::{Machine, Shapes};
use super::{ops, time};

const COLLECTION_LIMIT: i64 = 100_000;
const TEXT_LIMIT: usize = 1 << 20;

pub(super) fn some(shapes: Shapes, value: Value) -> Value {
    Value::Variant {
        index: shapes.some,
        fields: vec![value].into(),
    }
}

pub(super) fn none(shapes: Shapes) -> Value {
    Value::Variant {
        index: shapes.none,
        fields: Vec::new().into(),
    }
}

pub(super) fn option(shapes: Shapes, value: Option<Value>) -> Value {
    match value {
        Some(value) => some(shapes, value),
        None => none(shapes),
    }
}

pub(super) fn ordering(shapes: Shapes, order: Ordering) -> Value {
    Value::Variant {
        index: match order {
            Ordering::Less => shapes.less,
            Ordering::Equal => shapes.equal,
            Ordering::Greater => shapes.greater,
        },
        fields: Vec::new().into(),
    }
}

fn string(text: impl Into<String>) -> Value {
    Value::String(text.into())
}

fn clamp_index(index: i64, length: usize) -> usize {
    usize::try_from(index.max(0)).map_or(length, |index| index.min(length))
}

fn is_float_text(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let digits = |at: &mut usize| {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at > start
    };
    if !digits(&mut at) {
        return false;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        if !digits(&mut at) {
            return false;
        }
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if !digits(&mut at) {
            return false;
        }
    }
    at == bytes.len()
}

fn unportable(name: &str) -> Failure {
    Failure::unsupported(format!(
        "`{name}` in a constant: its result can differ between platforms"
    ))
}

fn decimal_or_failure(result: Result<Decimal, decimal::DecimalError>) -> Outcome<Value> {
    result.map(Value::Decimal).map_err(ops::decimal_failure)
}

pub(super) fn call(machine: &mut Machine, function: Fun, args: Vec<Value>) -> Outcome<Value> {
    let shapes = machine.shapes;
    if let Some(result) = time::call(shapes, function, &args) {
        return result;
    }
    match (function, args.as_slice()) {
        (Fun::NeverUnreachable, [Value::String(reason)]) => Err(Failure::compile_time(format!(
            "Never.unreachable in a constant ([memory.defect.explicit]): {reason}"
        ))),
        (Fun::IntToString, [Value::Int(number)]) => Ok(string(text::int_text(*number).as_str())),
        (Fun::IntParse, [Value::String(text)]) => {
            let digits = text.strip_prefix('-').unwrap_or(text);
            let valid = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
            Ok(option(
                shapes,
                valid
                    .then(|| text.parse::<i64>().ok().map(Value::Int))
                    .flatten(),
            ))
        }
        (Fun::IntAbs, [Value::Int(number)]) => {
            number.checked_abs().map(Value::Int).ok_or_else(|| {
                Failure::compile_time("Int.abs of the smallest Int ([prelude.int.defects])")
            })
        }
        (Fun::IntRemainder, [Value::Int(value), Value::Int(divisor)]) if *divisor != 0 => Ok(
            Value::Int((i128::from(*value) % i128::from(*divisor)) as i64),
        ),
        (Fun::IntSum, [Value::Array(items)]) => {
            let mut total: i64 = 0;
            for item in items.iter() {
                let Value::Int(number) = item else {
                    return Err(Failure::reported());
                };
                total = total.checked_add(*number).ok_or_else(|| {
                    Failure::compile_time(
                        "Int.sum is outside the 64-bit Int range ([prelude.int.defects])",
                    )
                })?;
            }
            Ok(Value::Int(total))
        }
        (Fun::IntToFloat, [Value::Int(number)]) => Ok(Value::Float(*number as f64)),
        (Fun::IntToDecimal, [Value::Int(number)]) => Ok(Value::Decimal(decimal::from_int(*number))),

        (Fun::FloatToString, [Value::Float(number)]) => text::float_text(*number)
            .map(|written| string(written.as_str()))
            .map_err(|_| {
                Failure::unsupported_for(
                    tero_rules::lexical::interpolation::TEXT,
                    "the text of NaN or an infinity",
                )
            }),
        (Fun::FloatParse, [Value::String(text)]) => {
            let parsed = is_float_text(text)
                .then(|| text.parse::<f64>().ok())
                .flatten()
                .filter(|number| number.is_finite());
            Ok(option(shapes, parsed.map(Value::Float)))
        }
        (Fun::FloatAbs, [Value::Float(number)]) => Ok(Value::Float(number.abs())),
        (Fun::FloatSign, [Value::Float(number)]) => {
            Ok(Value::Float(if number.is_nan() || *number == 0.0 {
                *number
            } else {
                number.signum()
            }))
        }
        (Fun::FloatMin, [Value::Float(left), Value::Float(right)]) => {
            Ok(Value::Float(if left.is_nan() || right.is_nan() {
                f64::NAN
            } else {
                left.min(*right)
            }))
        }
        (Fun::FloatMax, [Value::Float(left), Value::Float(right)]) => {
            Ok(Value::Float(if left.is_nan() || right.is_nan() {
                f64::NAN
            } else {
                left.max(*right)
            }))
        }
        (Fun::FloatCompare, [Value::Float(left), Value::Float(right)]) => {
            Ok(ordering(shapes, left.total_cmp(right)))
        }
        (Fun::FloatFloor, [Value::Float(number)]) => Ok(Value::Float(number.floor())),
        (Fun::FloatCeil, [Value::Float(number)]) => Ok(Value::Float(number.ceil())),
        (Fun::FloatTruncate, [Value::Float(number)]) => Ok(Value::Float(number.trunc())),
        (Fun::FloatRound, [Value::Float(number)]) => Ok(Value::Float(number.round())),
        (Fun::FloatToInt, [Value::Float(number)]) => {
            let whole = number.is_finite()
                && number.fract() == 0.0
                && *number >= -9_223_372_036_854_775_808.0
                && *number < 9_223_372_036_854_775_808.0;
            Ok(option(shapes, whole.then_some(Value::Int(*number as i64))))
        }
        (Fun::FloatSqrt, [Value::Float(number)]) => Ok(Value::Float(number.sqrt())),
        (Fun::FloatExp, _) => Err(unportable("Float.exp")),
        (Fun::FloatLn, _) => Err(unportable("Float.ln")),
        (Fun::FloatPower, _) => Err(unportable("Float.power")),

        (Fun::StringLength, [Value::String(text)]) => Ok(Value::Int(text.chars().count() as i64)),
        (Fun::StringCodePoints, [Value::String(text)]) => Ok(Value::Array(
            text.chars()
                .map(|point| string(point.to_string()))
                .collect::<Vec<_>>()
                .into(),
        )),
        (Fun::StringSlice, [Value::String(text), Value::Int(start), Value::Int(end)]) => {
            let points: Vec<char> = text.chars().collect();
            let start = clamp_index(*start, points.len());
            let end = clamp_index(*end, points.len());
            Ok(string(if end <= start {
                String::new()
            } else {
                points[start..end].iter().collect::<String>()
            }))
        }
        (Fun::StringContains, [Value::String(text), Value::String(part)]) => {
            Ok(Value::Bool(text.contains(part.as_str())))
        }
        (Fun::StringStartsWith, [Value::String(text), Value::String(prefix)]) => {
            Ok(Value::Bool(text.starts_with(prefix.as_str())))
        }
        (Fun::StringEndsWith, [Value::String(text), Value::String(suffix)]) => {
            Ok(Value::Bool(text.ends_with(suffix.as_str())))
        }
        (Fun::StringSplit, [Value::String(text), Value::String(separator)]) => Ok(Value::Array(
            if separator.is_empty() {
                text.chars()
                    .map(|point| string(point.to_string()))
                    .collect::<Vec<_>>()
            } else {
                text.split(separator.as_str()).map(string).collect()
            }
            .into(),
        )),
        (Fun::StringJoin, [Value::Array(items), Value::String(separator)]) => {
            let mut parts = Vec::with_capacity(items.len());
            for item in items.iter() {
                let Value::String(part) = item else {
                    return Err(Failure::reported());
                };
                parts.push(part.as_str());
            }
            Ok(string(parts.join(separator)))
        }
        (Fun::StringTrim, [Value::String(text)]) => Ok(string(text.trim())),
        (Fun::StringTrimStart, [Value::String(text)]) => Ok(string(text.trim_start())),
        (Fun::StringTrimEnd, [Value::String(text)]) => Ok(string(text.trim_end())),
        (Fun::StringToUpper, [Value::String(text)]) if text.is_ascii() => {
            Ok(string(text.to_ascii_uppercase()))
        }
        (Fun::StringToLower, [Value::String(text)]) if text.is_ascii() => {
            Ok(string(text.to_ascii_lowercase()))
        }
        (Fun::StringToUpper | Fun::StringToLower, _) => Err(Failure::unsupported(
            "a case mapping of non-ASCII text in a constant",
        )),
        (
            Fun::StringReplace,
            [
                Value::String(text),
                Value::String(part),
                Value::String(with),
            ],
        ) => {
            if part.is_empty() {
                let mut out = String::new();
                for point in text.chars() {
                    out.push_str(with);
                    out.push(point);
                }
                out.push_str(with);
                Ok(string(out))
            } else {
                Ok(string(text.replace(part.as_str(), with)))
            }
        }
        (Fun::StringRepeat, [Value::String(text), Value::Int(count)]) => {
            if *count <= 0 {
                return Ok(string(""));
            }
            let total = usize::try_from(*count)
                .ok()
                .and_then(|count| text.len().checked_mul(count));
            match total {
                Some(total) if total <= TEXT_LIMIT => Ok(string(text.repeat(*count as usize))),
                _ => Err(Failure::unsupported(
                    "a repeated text this long in a constant",
                )),
            }
        }

        (Fun::DecimalToString, [Value::Decimal(number)]) => {
            Ok(string(decimal::text(*number).as_str()))
        }
        (Fun::DecimalParse, [Value::String(text)]) => Ok(option(
            shapes,
            decimal::parse(text.as_bytes()).map(Value::Decimal),
        )),
        (Fun::DecimalRound, [Value::Decimal(number), Value::Int(places)]) => decimal_or_failure(
            decimal::round(*number, *places, decimal::Rounding::HalfEven),
        ),
        (Fun::DecimalFloor, [Value::Decimal(number)]) => {
            Ok(Value::Decimal(decimal::floor(*number)))
        }
        (Fun::DecimalCeil, [Value::Decimal(number)]) => Ok(Value::Decimal(decimal::ceil(*number))),
        (Fun::DecimalTruncate, [Value::Decimal(number)]) => {
            Ok(Value::Decimal(decimal::truncate(*number)))
        }
        (Fun::DecimalToInt, [Value::Decimal(number)]) => {
            Ok(option(shapes, decimal::to_int(*number).map(Value::Int)))
        }
        (Fun::DecimalSum, [Value::Array(items)]) => {
            let mut numbers = Vec::with_capacity(items.len());
            for item in items.iter() {
                let Value::Decimal(number) = item else {
                    return Err(Failure::reported());
                };
                numbers.push(*number);
            }
            let Some((first, rest)) = numbers.split_first() else {
                return Ok(Value::Decimal(Decimal {
                    negative: false,
                    coefficient: 0,
                    scale: 1,
                }));
            };
            let mut total = *first;
            for number in rest {
                total = decimal::add(total, *number).map_err(ops::decimal_failure)?;
            }
            Ok(Value::Decimal(total))
        }

        (Fun::ArrayEmpty, []) => Ok(Value::Array(Vec::new().into())),
        (Fun::ArrayRange, [Value::Int(start), Value::Int(end)]) => {
            if end <= start {
                return Ok(Value::Array(Vec::new().into()));
            }
            if i128::from(*end) - i128::from(*start) > i128::from(COLLECTION_LIMIT) {
                return Err(Failure::unsupported("an array this long in a constant"));
            }
            Ok(Value::Array(
                (*start..*end).map(Value::Int).collect::<Vec<_>>().into(),
            ))
        }
        (Fun::ArrayRepeat, [item, Value::Int(count)]) => {
            if *count <= 0 {
                return Ok(Value::Array(Vec::new().into()));
            }
            if *count > COLLECTION_LIMIT {
                return Err(Failure::unsupported("an array this long in a constant"));
            }
            Ok(Value::Array(vec![item.clone(); *count as usize].into()))
        }
        (Fun::ArrayLength, [Value::Array(items)]) => Ok(Value::Int(items.len() as i64)),
        (Fun::ArrayGet, [Value::Array(items), Value::Int(index)]) => Ok(option(
            shapes,
            usize::try_from(*index)
                .ok()
                .and_then(|index| items.get(index))
                .cloned(),
        )),
        (Fun::ArrayReverse, [Value::Array(items)]) => Ok(Value::Array(
            items.iter().rev().cloned().collect::<Vec<_>>().into(),
        )),
        (Fun::ArrayAppend, [Value::Array(items), item]) => {
            let mut grown = items.to_vec();
            grown.push(item.clone());
            Ok(Value::Array(grown.into()))
        }
        (Fun::ArrayConcat, [Value::Array(items), Value::Array(more)]) => Ok(Value::Array(
            items
                .iter()
                .chain(more.iter())
                .cloned()
                .collect::<Vec<_>>()
                .into(),
        )),
        (Fun::ArraySlice, [Value::Array(items), Value::Int(start), Value::Int(end)]) => {
            let start = clamp_index(*start, items.len());
            let end = clamp_index(*end, items.len());
            Ok(Value::Array(
                if end <= start {
                    Vec::new()
                } else {
                    items[start..end].to_vec()
                }
                .into(),
            ))
        }

        (Fun::SetEmpty, []) => Ok(Value::Set(Vec::new().into())),
        (Fun::SetToArray, [Value::Set(items)]) => Ok(Value::Array(items.clone())),
        (Fun::SetSize, [Value::Set(items)]) => Ok(Value::Int(items.len() as i64)),
        (Fun::SetContains, [Value::Set(items), item]) => {
            Ok(Value::Bool(position(items, item)?.is_some()))
        }
        (Fun::SetInsert, [Value::Set(items), item]) => {
            let mut grown = items.to_vec();
            if position(items, item)?.is_none() {
                grown.push(item.clone());
            }
            Ok(Value::Set(grown.into()))
        }
        (Fun::SetRemove, [Value::Set(items), item]) => {
            let mut kept = items.to_vec();
            if let Some(at) = position(items, item)? {
                kept.remove(at);
            }
            Ok(Value::Set(kept.into()))
        }

        (Fun::MapEmpty, []) => Ok(Value::Map(Vec::new().into())),
        (Fun::MapSize, [Value::Map(entries)]) => Ok(Value::Int(entries.len() as i64)),
        (Fun::MapGet, [Value::Map(entries), key]) => {
            let found = key_position(entries, key)?.map(|at| entries[at].1.clone());
            Ok(option(shapes, found))
        }
        (Fun::MapInsert, [Value::Map(entries), key, value]) => {
            let mut grown = entries.to_vec();
            match key_position(entries, key)? {
                Some(at) => grown[at].1 = value.clone(),
                None => grown.push((key.clone(), value.clone())),
            }
            Ok(Value::Map(grown.into()))
        }
        (Fun::MapRemove, [Value::Map(entries), key]) => {
            let mut kept = entries.to_vec();
            if let Some(at) = key_position(entries, key)? {
                kept.remove(at);
            }
            Ok(Value::Map(kept.into()))
        }
        (Fun::MapEntries, [Value::Map(entries)]) => Ok(Value::Array(
            entries
                .iter()
                .map(|(key, value)| Value::Record(vec![key.clone(), value.clone()].into()))
                .collect::<Vec<_>>()
                .into(),
        )),

        (Fun::NonZeroFrom, [value]) => {
            let zero = match value {
                Value::Int(number) => *number == 0,
                Value::Float(number) => *number == 0.0,
                Value::Decimal(number) => number.coefficient == 0,
                _ => return Err(Failure::reported()),
            };
            Ok(option(shapes, (!zero).then(|| value.clone())))
        }
        (Fun::NonZeroValue, [value]) => Ok(value.clone()),

        _ => Err(Failure::unsupported(format!(
            "the library function {function:?} in a constant"
        ))),
    }
}

fn position(items: &[Value], wanted: &Value) -> Outcome<Option<usize>> {
    for (at, item) in items.iter().enumerate() {
        if ops::equal(item, wanted)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

fn key_position(entries: &[(Value, Value)], wanted: &Value) -> Outcome<Option<usize>> {
    for (at, (key, _)) in entries.iter().enumerate() {
        if ops::equal(key, wanted)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}
