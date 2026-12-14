use crate::{Decimal, NodeId, TimeValue, Value, decimal};
use std::collections::HashMap;

#[derive(Hash, Eq, PartialEq)]
pub enum Key {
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
pub struct KeyClasses {
    nodes: HashMap<NodeId, Option<usize>>,
    reflexive: Vec<bool>,
    interned: HashMap<Key, usize>,
}

impl KeyClasses {
    pub fn is_reflexive(&self, id: usize) -> bool {
        self.reflexive[id]
    }

    pub fn into_keys(self) -> Vec<Key> {
        let mut keys: Vec<_> = (0..self.interned.len()).map(|_| Key::Unit).collect();
        for (key, id) in self.interned {
            keys[id] = key;
        }
        keys
    }

    pub fn intern(&mut self, root: &Value) -> Option<usize> {
        let mut visits = vec![(root, None)];
        let mut ids = Vec::new();
        while let Some((v, start)) = visits.pop() {
            let key = match v {
                Value::Unit => Key::Unit,
                Value::Bool(x) => Key::Bool(*x),
                Value::Int(x) => Key::Int(*x),
                Value::Float(x) => Key::Float(if *x == 0.0 { 0 } else { x.to_bits() }),
                Value::Decimal(x) => Key::Decimal(decimal::normalize(*x)),
                Value::Time(x) => Key::Time(x.clone()),
                Value::String(x) => Key::String(x.clone()),
                Value::Record(fields) | Value::Variant { fields, .. } => {
                    let node = v.node_id()?;
                    let Some(index) = start else {
                        if let Some(&id) = self.nodes.get(&node) {
                            ids.push(id?);
                            continue;
                        }
                        self.nodes.insert(node, None);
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
            let id = *self.interned.entry(key).or_insert_with_key(|key| {
                let reflexive = match key {
                    Key::Float(n) => !f64::from_bits(*n).is_nan(),
                    Key::Block(_, children) => children.iter().all(|&id| self.reflexive[id]),
                    _ => true,
                };
                self.reflexive.push(reflexive);
                next
            });
            if let Some(node) = v.node_id() {
                self.nodes.insert(node, Some(id));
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
            let mut keys = KeyClasses::default();
            let id = keys.intern(&left).unwrap();
            assert_eq!(keys.intern(&right), Some(id), "[types.map.duplicate]");
            assert_eq!(keys.nodes.len(), 2 * n, "[bindings.constant.compile_time]");
            assert_eq!(keys.interned.len(), n + 1, "[expressions.comparison.nan]");
        }
    }
}
