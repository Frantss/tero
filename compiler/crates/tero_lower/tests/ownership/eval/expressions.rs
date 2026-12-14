use super::*;
use tero_library::IntrinsicFunction as I;

impl Vm<'_> {
    pub(super) fn intrinsic(&mut self, op: I, args: &[Value]) -> Run<Value> {
        Ok(match op {
            I::ArrayLength | I::SetSize => {
                Value::Num(self.stack.cell(&args[0])?.fields.len() as i64)
            }
            I::MapSize => Value::Num((self.stack.cell(&args[0])?.fields.len() / 2) as i64),
            I::MapGet => {
                let found = self
                    .stack
                    .cell(&args[0])?
                    .fields
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .find(|kv| kv[0] == args[1])
                    .map(|kv| kv[1].clone());
                self.stack.alloc(
                    Kind::Variant(u32::from(found.is_none())),
                    found.into_iter().collect(),
                )
            }
            I::SetContains => Value::Num(i64::from(
                self.stack.cell(&args[0])?.fields.contains(&args[1]),
            )),
            I::StringLength => Value::Num(self.stack.text(&args[0])?.chars().count() as i64),
            I::IntAbs => Value::Num(args[0].number()?.abs()),
            _ => return Err(Fault::Representation),
        })
    }

    fn matches(&self, value: &Value, test: &CaseTest) -> Run<bool> {
        Ok(match test {
            CaseTest::Bool(b) => value.number()? == i64::from(*b),
            CaseTest::Variant(tag) => match value {
                Value::Num(n) => *n == i64::from(*tag),
                _ => matches!(self.stack.cell(value)?.kind, Kind::Variant(t) if t == *tag),
            },
            CaseTest::IntRange { low, high } => (*low..=*high).contains(&value.number()?),
            CaseTest::String(s) => self.stack.text(value)? == *s,
            CaseTest::ArrayLength { length, or_more } => {
                let n = self.stack.cell(value)?.fields.len() as u32;
                n == *length || *or_more && n > *length
            }
            _ => return Err(Fault::Representation),
        })
    }

    fn grow(&mut self, base: Value, op: GrowOp, args: Vec<Value>, consumes: bool) -> Run<Value> {
        let is_text = match &base {
            Value::Text(_) => true,
            Value::Address(..) => matches!(self.stack.cell(&base)?.kind, Kind::Text(_)),
            Value::Num(_) => false,
        };
        if op == GrowOp::Concat && is_text {
            let mut text = self.stack.text(&base)?;
            text.push_str(&self.stack.text(&args[0])?);
            return self
                .stack
                .update_text(base, text, self.reuse && consumes, self.frame.mark);
        }
        let mut fields = self.stack.cell(&base)?.fields.clone();
        match op {
            GrowOp::Append => fields.extend(args),
            GrowOp::Prepend => fields.insert(0, args[0].clone()),
            GrowOp::Concat => fields.extend_from_slice(&self.stack.cell(&args[0])?.fields),
            GrowOp::MapInsert => {
                if let Some(pair) = fields
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .find(|pair| pair[0] == args[0])
                {
                    pair[1] = args[1].clone();
                } else {
                    fields.extend(args);
                }
            }
            GrowOp::SetInsert => {
                if !fields.contains(&args[0]) {
                    fields.extend(args);
                }
            }
        }
        self.stack
            .update(base, fields, self.reuse && consumes, self.frame.mark)
    }

    pub(super) fn expr(&mut self, expr: &Expr) -> Run<Value> {
        Ok(match expr {
            Expr::Operand(op) => self.get(op)?,
            Expr::Record { fields, .. } => {
                let fields = self.inputs(fields)?;
                self.stack.alloc(Kind::Record, fields)
            }
            Expr::Variant {
                ty,
                variant,
                fields,
            } => {
                if is_scalar_type(&self.program.types, *ty) {
                    return Ok(Value::Num(i64::from(*variant)));
                }
                let fields = self.inputs(fields)?;
                self.stack.alloc(Kind::Variant(*variant), fields)
            }
            Expr::Closure {
                function,
                captures,
                evidence,
            } => {
                let captures = self.inputs(captures)?;
                self.stack.alloc(
                    Kind::Closure(*function, self.frame.bindings(evidence)),
                    captures,
                )
            }
            Expr::Call(call) => self.call(call)?,
            Expr::Array { items, .. } => {
                let mut fields = Vec::new();
                for item in items {
                    match item {
                        Element::Item(v) => fields.push(self.get(v)?),
                        Element::Spread(v) => {
                            let v = self.get(v)?;
                            fields.extend_from_slice(&self.stack.cell(&v)?.fields);
                        }
                    }
                }
                self.stack.alloc(Kind::Array, fields)
            }
            Expr::Map { entries, .. } => {
                let mut fields = vec![];
                for (k, v) in entries {
                    fields.extend([self.get(k)?, self.get(v)?]);
                }
                self.stack.alloc(Kind::Map, fields)
            }
            Expr::Set { items, .. } => {
                let fields = self.inputs(items)?;
                self.stack.alloc(Kind::Set, fields)
            }
            Expr::Interpolate { parts } => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        TextPart::Text(s) => text.push_str(s),
                        TextPart::Value { value, .. } => {
                            let v = self.get(value)?;
                            text.push_str(&self.stack.text(&v)?);
                        }
                    }
                }
                self.stack.alloc(Kind::Text(text), vec![])
            }
            Expr::Field { value, field, .. }
            | Expr::VariantField { value, field, .. }
            | Expr::ArrayItem {
                value,
                index: ArrayIndex::FromFront(field),
                ..
            } => {
                let value = self.get(value)?;
                self.stack
                    .cell(&value)?
                    .fields
                    .get(*field as usize)
                    .ok_or(Fault::Representation)?
                    .clone()
            }
            Expr::RecordUpdate {
                base,
                fields,
                consumes,
                ..
            } => {
                let base = self.get(base)?;
                let mut result = self.stack.cell(&base)?.fields.clone();
                for (field, v) in fields {
                    result[*field as usize] = self.get(v)?;
                }
                self.stack
                    .update(base, result, self.reuse && *consumes, self.frame.mark)?
            }
            Expr::Grow {
                base,
                args,
                consumes,
                op,
                ..
            } => {
                let base = self.get(base)?;
                let args = self.inputs(args)?;
                self.grow(base, *op, args, *consumes)?
            }
            Expr::Prim { op, args, .. } => {
                let a = self.get(&args[0])?.number()?;
                let b = self.get(&args[1])?.number()?;
                Value::Num(match op {
                    PrimOp::IntAdd => a + b,
                    PrimOp::IntSubtract => a - b,
                    PrimOp::IntMultiply => a * b,
                    PrimOp::GreaterEqual(_) => i64::from(a >= b),
                    PrimOp::Less(_) => i64::from(a < b),
                    PrimOp::Equal(_) => i64::from(a == b),
                    _ => return Err(Fault::Representation),
                })
            }
            Expr::Switch(s) => {
                let value = self.get(&s.on)?;
                for case in &s.cases {
                    if self.matches(&value, &case.test)? {
                        return self.block(&case.body);
                    }
                }
                self.block(s.default.as_ref().ok_or(Fault::Representation)?)?
            }
            Expr::Block(b) => self.block(b)?,
            Expr::With(w) => self.with(w)?,
            Expr::Catch(c) => {
                let (tag, value) = match self.block(&c.body) {
                    Ok(v) => (0, v),
                    Err(Fault::Failure(FailExit::Catch(id), _, v)) if id == c.region => (1, v),
                    Err(e) => return Err(e),
                };
                self.stack.alloc(Kind::Variant(tag), vec![value])
            }
            _ => return Err(Fault::Representation),
        })
    }
}
