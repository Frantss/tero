use std::collections::{HashMap, HashSet};
use tero_base::{Decimal, NodeId, TimeValue, Value, decimal};

use super::{failure::Outcome, ops};

#[derive(Hash, Eq, PartialEq)]
enum Key {
    Bool(bool),
    Int(i64),
    Float(u64),
    Decimal(Decimal),
    Time(TimeValue),
    String(String),
    Unit,
    Block(Option<u32>, Vec<usize>),
}

#[derive(Default)]
pub(super) struct Keys {
    nodes: HashMap<NodeId, usize>,
    interned: HashMap<Key, usize>,
    roots: HashSet<usize>,
    needs_comparison: bool,
}

impl Keys {
    pub(super) fn duplicate<'a>(
        &mut self,
        key: &Value,
        earlier: impl Iterator<Item = &'a Value>,
    ) -> Outcome<bool> {
        if !self.needs_comparison {
            if let Some(id) = self.intern(key) {
                return Ok(!self.roots.insert(id));
            }
            self.needs_comparison = true;
        }
        for other in earlier {
            if ops::equal(other, key)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn intern(&mut self, root: &Value) -> Option<usize> {
        let mut visits = vec![(root, None)];
        let mut ids = Vec::new();
        while let Some((v, start)) = visits.pop() {
            let key = match v {
                Value::Unit => Key::Unit,
                Value::Bool(x) => Key::Bool(*x),
                Value::Int(x) => Key::Int(*x),
                Value::Float(x) if x.is_nan() => return None,
                Value::Float(x) => Key::Float(if *x == 0.0 { 0 } else { x.to_bits() }),
                Value::Decimal(x) => Key::Decimal(decimal::normalize(*x)),
                Value::Time(x) => Key::Time(x.clone()),
                Value::String(x) => Key::String(x.clone()),
                Value::Record(fields) | Value::Variant { fields, .. } => {
                    let node = v.node_id()?;
                    if let Some(&id) = self.nodes.get(&node) {
                        ids.push(id);
                        continue;
                    }
                    let Some(index) = start else {
                        visits.push((v, Some(ids.len())));
                        visits.extend(fields.iter().rev().map(|child| (child, None)));
                        continue;
                    };
                    let tag = match v {
                        Value::Variant { index, .. } => Some(*index),
                        _ => None,
                    };
                    Key::Block(tag, ids.split_off(index))
                }
                Value::Map(_) | Value::Set(_) | Value::Array(_) => return None,
            };
            let next = self.interned.len();
            let id = *self.interned.entry(key).or_insert(next);
            if let Some(node) = v.node_id() {
                self.nodes.insert(node, id);
            }
            ids.push(id);
        }
        ids.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: usize, leaf: Value) -> Value {
        (0..n).fold(leaf, |v, _| Value::Record(vec![v.clone(), v].into()))
    }

    #[test]
    fn duplicate_detection_interns_each_distinct_node_once() {
        for n in [35, 70] {
            let left = key(n, Value::Float(-0.0));
            let right = key(n, Value::Float(0.0));
            let mut keys = Keys::default();
            assert!(!keys.duplicate(&left, std::iter::empty()).unwrap());
            assert!(
                keys.duplicate(&right, [&left].into_iter()).unwrap(),
                "[types.map.duplicate]"
            );
            assert_eq!(keys.nodes.len(), 2 * n, "[bindings.constant.compile_time]");
            assert_eq!(keys.interned.len(), n + 1, "[expressions.comparison.nan]");
        }
    }
}
