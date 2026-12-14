use super::{Binding, Fault, Run};
use std::collections::HashMap;
use tero_core::FunctionId;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(i64),
    Text(String),
    Address(usize, u64),
}

impl Value {
    pub fn number(&self) -> Run<i64> {
        if let Self::Num(n) = self {
            Ok(*n)
        } else {
            Err(Fault::Representation)
        }
    }

    pub fn address(&self) -> Run<usize> {
        if let Self::Address(i, _) = self {
            Ok(*i)
        } else {
            Err(Fault::Representation)
        }
    }

    fn relocate(&mut self, mark: usize, destinations: &[Option<usize>]) {
        if let Self::Address(i, _) = self
            && *i >= mark
            && let Some(&Some(dest)) = destinations.get(*i - mark)
        {
            *i = dest;
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Record,
    Variant(u32),
    Array,
    Map,
    Set,
    Text(String),
    Closure(FunctionId, Vec<Binding>),
    Pending(Vec<usize>),
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub kind: Kind,
    pub fields: Vec<Value>,
    generation: u64,
    copied: bool,
}

#[derive(Default)]
pub struct Stack {
    data: Vec<Cell>,
    serial: u64,
}

impl Stack {
    pub fn mark(&self) -> usize {
        self.data.len()
    }

    pub fn alloc(&mut self, kind: Kind, fields: Vec<Value>) -> Value {
        self.serial += 1;
        let value = Value::Address(self.mark(), self.serial);
        self.data.push(Cell {
            kind,
            fields,
            generation: self.serial,
            copied: false,
        });
        value
    }

    pub fn cell(&self, value: &Value) -> Run<&Cell> {
        let Value::Address(index, generation) = value else {
            return Err(Fault::Representation);
        };
        self.data
            .get(*index)
            .filter(|c| c.generation == *generation)
            .ok_or(Fault::Dangling)
    }

    pub fn text(&self, value: &Value) -> Run<String> {
        match value {
            Value::Text(s) => Ok(s.clone()),
            Value::Num(n) => Ok(n.to_string()),
            _ => match &self.cell(value)?.kind {
                Kind::Text(s) => Ok(s.clone()),
                _ => Err(Fault::Representation),
            },
        }
    }

    fn copy(&mut self, value: &Value, floor: usize) -> Run<Value> {
        self.copy_part(value, floor, &mut HashMap::new())
    }

    fn copy_part(
        &mut self,
        value: &Value,
        floor: usize,
        forwarded: &mut HashMap<usize, Value>,
    ) -> Run<Value> {
        match value {
            Value::Address(i, _) if *i >= floor => {
                let cell = self.cell(value)?;
                if let Some(copy) = forwarded.get(i) {
                    return Ok(copy.clone());
                }
                let cell = cell.clone();
                let fields = cell
                    .fields
                    .iter()
                    .map(|v| self.copy_part(v, floor, forwarded))
                    .collect::<Run<_>>()?;
                let copy = self.alloc(cell.kind, fields);
                forwarded.insert(*i, copy.clone());
                Ok(copy)
            }
            _ => Ok(value.clone()),
        }
    }

    pub fn independent(&mut self, value: &Value) -> Run<Value> {
        let copy = match value {
            Value::Text(s) => self.alloc(Kind::Text(s.clone()), vec![]),
            _ => self.copy(value, 0)?,
        };
        self.data[copy.address()?].copied = true;
        Ok(copy)
    }

    pub fn update(
        &mut self,
        base: Value,
        fields: Vec<Value>,
        consumes: bool,
        mark: usize,
    ) -> Run<Value> {
        let i = base.address()?;
        let kind = self.cell(&base)?.kind.clone();
        if consumes && i >= mark {
            self.data[i].fields = fields;
            Ok(base)
        } else {
            Ok(self.alloc(kind, fields))
        }
    }

    pub fn update_text(
        &mut self,
        base: Value,
        text: String,
        consumes: bool,
        mark: usize,
    ) -> Run<Value> {
        if let Value::Address(i, _) = base {
            self.cell(&base)?;
            if consumes && i >= mark {
                self.data[i].kind = Kind::Text(text);
                return Ok(base);
            }
        }
        Ok(self.alloc(Kind::Text(text), vec![]))
    }

    pub fn return_value(&mut self, mark: usize, value: &mut Value) -> Run<()> {
        if let Value::Address(i, _) = &*value
            && *i >= mark
        {
            let cell = self.cell(value)?;
            if *i == mark
                && cell
                    .fields
                    .iter()
                    .all(|v| !matches!(v, Value::Address(j, _) if *j >= mark))
            {
                self.data.truncate(mark + 1);
                return Ok(());
            }
            *value = self.copy(value, mark)?;
        }
        self.compact(mark, std::slice::from_mut(value))
    }

    pub fn pending(&mut self, fields: Vec<Value>) -> Value {
        let owned = fields
            .iter()
            .enumerate()
            .filter_map(|(i, v)| self.cell(v).is_ok_and(|cell| cell.copied).then_some(i))
            .collect();
        self.alloc(Kind::Pending(owned), fields)
    }

    pub fn compact(&mut self, mark: usize, roots: &mut [Value]) -> Run<()> {
        let mut live = vec![false; self.mark() - mark];
        let mut pending = roots.to_vec();
        while let Some(value) = pending.pop() {
            let Value::Address(i, _) = value else {
                continue;
            };
            let cell = self.cell(&value)?;
            if i < mark || std::mem::replace(&mut live[i - mark], true) {
                continue;
            }
            if let Kind::Pending(indices) = &cell.kind {
                pending.extend(indices.iter().map(|&i| cell.fields[i].clone()));
            } else {
                pending.extend_from_slice(&cell.fields);
            }
        }
        let mut dest = Vec::with_capacity(live.len());
        let mut next = mark;
        for keep in live {
            dest.push(keep.then_some(next));
            next += usize::from(keep);
        }
        for (from, to) in dest.iter().enumerate() {
            if let Some(to) = *to {
                self.data.swap(mark + from, to);
                for child in &mut self.data[to].fields {
                    child.relocate(mark, &dest);
                }
            }
        }
        self.data.truncate(next);
        for root in roots {
            root.relocate(mark, &dest);
        }
        Ok(())
    }
}
