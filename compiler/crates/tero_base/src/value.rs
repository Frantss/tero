use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub use tero_num::Decimal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanosecond: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DurationValue {
    pub years: i64,
    pub months: i64,
    pub weeks: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub milliseconds: i64,
    pub microseconds: i64,
    pub nanoseconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TimeValue {
    Instant {
        epoch_nanoseconds: i128,
    },
    ZonedDateTime {
        epoch_nanoseconds: i128,
        offset_seconds: i32,
        zone: String,
    },
    DateTime(CalendarDate, TimeOfDay),
    Date(CalendarDate),
    Time(TimeOfDay),
    YearMonth {
        year: i32,
        month: u8,
    },
    MonthDay {
        month: u8,
        day: u8,
    },
    Duration(DurationValue),
    TimeZone(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSegment {
    pub text: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringPart {
    Text(String),
    Interpolation {
        path: Vec<PathSegment>,
        start: u32,
        end: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringLiteral {
    pub parts: Vec<StringPart>,
    pub multi_line: bool,
}

#[derive(Clone)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    String(String),
    Unit,
    Time(TimeValue),
    Record(Arc<Vec<Value>>),
    Variant { index: u32, fields: Arc<Vec<Value>> },
    Array(Arc<Vec<Value>>),
    Map(Arc<Vec<(Value, Value)>>),
    Set(Arc<Vec<Value>>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct NodeId {
    address: usize,
    kind: std::mem::Discriminant<Value>,
    variant: u32,
}

impl Value {
    pub fn node_id(&self) -> Option<NodeId> {
        let address = match self {
            Self::Record(items)
            | Self::Array(items)
            | Self::Set(items)
            | Self::Variant { fields: items, .. } => Arc::as_ptr(items) as usize,
            Self::Map(entries) => Arc::as_ptr(entries) as usize,
            _ => return None,
        };
        let variant = if let Self::Variant { index, .. } = self {
            *index
        } else {
            0
        };
        Some(NodeId {
            address,
            kind: std::mem::discriminant(self),
            variant,
        })
    }

    pub fn children(&self) -> impl DoubleEndedIterator<Item = &Self> {
        let (items, pairs): (&[Value], &[(Value, Value)]) = match self {
            Self::Record(items)
            | Self::Array(items)
            | Self::Set(items)
            | Self::Variant { fields: items, .. } => (items, &[]),
            Self::Map(entries) => (&[], entries),
            _ => (&[], &[]),
        };
        items.iter().chain(pairs.iter().flat_map(|(k, v)| [k, v]))
    }

    pub fn is_reflexive(&self) -> bool {
        let mut seen = HashSet::new();
        let mut pending = vec![self];
        while let Some(v) = pending.pop() {
            if matches!(v, Value::Float(n) if n.is_nan()) {
                return false;
            }
            if let Some(id) = v.node_id()
                && seen.insert(id)
            {
                pending.extend(v.children());
            }
        }
        true
    }

    pub fn compare_with<E>(
        &self,
        other: &Self,
        mut compare: impl FnMut(&Self, &Self) -> Result<Option<bool>, E>,
    ) -> Result<bool, E> {
        let mut seen = HashSet::new();
        let mut pending = vec![(self, other)];
        while let Some((a, b)) = pending.pop() {
            if let Some(equal) = compare(a, b)? {
                if !equal {
                    return Ok(false);
                }
                continue;
            }
            let equal = match (a, b) {
                (Self::Unit, Self::Unit) => true,
                (Self::Int(x), Self::Int(y)) => x == y,
                (Self::Bool(x), Self::Bool(y)) => x == y,
                (Self::String(x), Self::String(y)) => x == y,
                (Self::Time(x), Self::Time(y)) => x == y,
                (Self::Float(x), Self::Float(y)) => x == y,
                (Self::Decimal(x), Self::Decimal(y)) => x == y,
                _ => {
                    let (Some(x), Some(y)) = (a.node_id(), b.node_id()) else {
                        return Ok(false);
                    };
                    if x.kind != y.kind || x.variant != y.variant {
                        return Ok(false);
                    }
                    if !seen.insert((x, y)) {
                        continue;
                    }
                    let mut left = a.children().rev();
                    let mut right = b.children().rev();
                    loop {
                        match (left.next(), right.next()) {
                            (Some(l), Some(r)) => pending.push((l, r)),
                            (None, None) => break,
                            _ => return Ok(false),
                        }
                    }
                    true
                }
            };
            if !equal {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn drain(&mut self, pending: &mut Vec<Value>) {
        match self {
            Self::Array(items)
            | Self::Set(items)
            | Self::Record(items)
            | Self::Variant { fields: items, .. } => {
                if let Some(values) = Arc::get_mut(items) {
                    pending.append(values);
                }
            }
            Self::Map(entries) => {
                if let Some(entries) = Arc::get_mut(entries) {
                    for (key, value) in entries.drain(..) {
                        pending.extend([key, value]);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Drop for Value {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        self.drain(&mut pending);
        while let Some(mut value) = pending.pop() {
            value.drain(&mut pending);
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.compare_with::<std::convert::Infallible>(other, |_, _| Ok(None))
            .unwrap()
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut ids = HashMap::new();
        let mut stack = vec![Some(self)];
        while let Some(next) = stack.pop() {
            let Some(v) = next else {
                write!(f, "]")?;
                continue;
            };
            if let Some(id) = v.node_id() {
                if let Some(n) = ids.get(&id) {
                    write!(f, "@{n}")?;
                    continue;
                }
                let n = ids.len();
                ids.insert(id, n);
                match v {
                    Value::Array(_) => write!(f, "Array")?,
                    Value::Map(_) => write!(f, "Map")?,
                    Value::Set(_) => write!(f, "Set")?,
                    Value::Record(_) => write!(f, "Record")?,
                    Value::Variant { index, .. } => write!(f, "Variant({index})")?,
                    _ => unreachable!(),
                }
                write!(f, "@{n}[")?;
                stack.push(None);
                stack.extend(v.children().rev().map(Some));
            } else {
                match v {
                    Value::Unit => write!(f, "Unit")?,
                    Value::Bool(x) => write!(f, "Bool({x})")?,
                    Value::Int(x) => write!(f, "Int({x})")?,
                    Value::Float(x) => write!(f, "Float({x:?})")?,
                    Value::Decimal(x) => write!(f, "Decimal({x:?})")?,
                    Value::String(x) => write!(f, "String({x:?})")?,
                    Value::Time(x) => write!(f, "Time({x:?})")?,
                    _ => unreachable!(),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(n: usize, leaf: Value) -> Value {
        (0..n).fold(leaf, |v, _| Value::Record(vec![v.clone(), v].into()))
    }

    #[test]
    fn comparison_visits_node_pairs_once_and_drop_is_iterative() {
        for n in [1024, 100_000] {
            let left = shared(n, Value::Int(7));
            let right = shared(n, Value::Int(7));
            let mut work = 0;
            let equal = left
                .compare_with::<()>(&right, |_, _| {
                    work += 1;
                    Ok(None)
                })
                .unwrap();
            assert!(equal, "[expressions.comparison.equality]");
            assert_eq!(work, 2 * n + 1, "[bindings.constant.form]");
        }
        let nan = shared(70, Value::Float(f64::NAN));
        assert!(!nan.is_reflexive(), "[expressions.comparison.nan]");
        assert_ne!(nan, nan, "[expressions.comparison.nan]");
    }
}
