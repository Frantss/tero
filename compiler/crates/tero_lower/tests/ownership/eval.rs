use std::cell::RefCell;
use std::rc::Rc;

use tero_core::*;

#[derive(Clone, Default, Debug, PartialEq)]
struct Value {
    tag: i64,
    fields: Rc<RefCell<Vec<Value>>>,
}

impl Value {
    fn new(tag: i64, fields: Vec<Self>) -> Self {
        Self {
            tag,
            fields: Rc::new(RefCell::new(fields)),
        }
    }

    fn copy(&self) -> Self {
        Self::new(
            self.tag,
            self.fields.borrow().iter().map(Self::copy).collect(),
        )
    }

    fn field(&self, i: u32) -> Self {
        self.fields.borrow()[i as usize].clone()
    }

    fn matches(&self, test: &CaseTest) -> bool {
        match *test {
            CaseTest::Bool(b) => self.tag == i64::from(b),
            CaseTest::Variant(v) => self.tag == i64::from(v),
            CaseTest::IntRange { low, high } => (low..=high).contains(&self.tag),
            CaseTest::ArrayLength { length, or_more } => {
                let size = self.fields.borrow().len() as u32;
                size == length || (or_more && size > length)
            }
            _ => panic!("{test:?}"),
        }
    }
}

struct Frame<'a> {
    program: &'a Program,
    locals: Vec<Value>,
    reuse: bool,
}

impl Frame<'_> {
    fn get(&self, op: &Operand) -> Value {
        match op {
            Operand::Local { local, .. } => {
                let value = &self.locals[local.0 as usize];
                if self.reuse {
                    value.clone()
                } else {
                    value.copy()
                }
            }
            Operand::Literal(Literal::Int(n)) => Value::new(*n, vec![]),
            _ => panic!("{op:?}"),
        }
    }

    fn inputs(&self, args: &[Operand]) -> Vec<Value> {
        args.iter().map(|arg| self.get(arg)).collect()
    }

    fn call(&self, call: &Call, tail: bool) -> Value {
        let (id, captures) = match &call.callee {
            Callee::Function(f) => (*f, vec![]),
            Callee::Closure(op) => {
                let closure = self.get(op);
                (
                    FunctionId(closure.tag as u32),
                    closure.fields.borrow().clone(),
                )
            }
            other => panic!("{other:?}"),
        };
        let f = self.program.function(id);
        if f.instance.source == "$copy" {
            return self.get(&call.args[0]).copy();
        }
        let mut frame = Self {
            program: self.program,
            locals: vec![Value::default(); f.locals.len()],
            reuse: self.reuse,
        };
        for (id, arg) in f.params.iter().zip(&call.args) {
            let i = id.0 as usize;
            let value = self.get(arg);
            frame.locals[i] = if !tail && f.locals[i].ownership == Ownership::Owned {
                value.copy()
            } else {
                value
            };
        }
        for (id, capture) in f.captures.iter().zip(captures) {
            frame.locals[id.0 as usize] = capture;
        }
        frame.block(&f.body)
    }

    fn block(&mut self, b: &Block) -> Value {
        for stmt in &b.statements {
            let Stmt::Let { local, value, .. } = stmt else {
                panic!("{stmt:?}")
            };
            self.locals[local.0 as usize] = self.expr(value);
        }
        match &b.end {
            BlockEnd::Yield(expr) => self.expr(expr),
            BlockEnd::TailCall(tail) => self.call(&tail.call, true),
            other => panic!("{other:?}"),
        }
    }

    fn expr(&mut self, expr: &Expr) -> Value {
        match expr {
            Expr::Operand(op) => self.get(op),
            Expr::Record { fields, .. } => Value::new(0, self.inputs(fields)),
            Expr::Variant {
                variant, fields, ..
            } => Value::new(i64::from(*variant), self.inputs(fields)),
            Expr::Closure {
                function, captures, ..
            } => Value::new(i64::from(function.0), self.inputs(captures)),
            Expr::Call(call) => self.call(call, false),
            Expr::Array { items, .. } => Value::new(
                0,
                items
                    .iter()
                    .map(|item| {
                        let Element::Item(op) = item else { panic!() };
                        self.get(op)
                    })
                    .collect(),
            ),
            Expr::Field { value, field, .. }
            | Expr::VariantField { value, field, .. }
            | Expr::ArrayItem {
                value,
                index: ArrayIndex::FromFront(field),
                ..
            } => self.get(value).field(*field),
            Expr::RecordUpdate {
                base,
                fields,
                consumes,
                ..
            } => {
                let base = self.get(base);
                let result = if self.reuse && *consumes {
                    base
                } else {
                    base.copy()
                };
                for (field, value) in fields {
                    let v = self.get(value);
                    result.fields.borrow_mut()[*field as usize] = v;
                }
                result
            }
            Expr::Grow {
                base,
                args,
                consumes,
                op: GrowOp::Append,
                ..
            } => {
                let base = self.get(base);
                let result = if self.reuse && *consumes {
                    base
                } else {
                    base.copy()
                };
                result.fields.borrow_mut().extend(self.inputs(args));
                result
            }
            Expr::Prim { op, args, .. } => {
                let a = self.get(&args[0]).tag;
                let b = self.get(&args[1]).tag;
                let n = match op {
                    PrimOp::IntAdd => a + b,
                    PrimOp::GreaterEqual(_) => i64::from(a >= b),
                    _ => panic!("{op:?}"),
                };
                Value::new(n, vec![])
            }
            Expr::Switch(s) => {
                let value = self.get(&s.on);
                let body = s
                    .cases
                    .iter()
                    .find(|c| value.matches(&c.test))
                    .map(|c| &c.body)
                    .or(s.default.as_ref())
                    .unwrap();
                self.block(body)
            }
            Expr::Block(b) => self.block(b),
            _ => panic!("{expr:?}"),
        }
    }
}

fn run(program: &Program, reuse: bool) -> Value {
    let entry = program.function(program.entry);
    Frame {
        program,
        reuse,
        locals: vec![Value::default(); entry.locals.len()],
    }
    .block(&entry.body)
}

#[test]
fn generated_updates_preserve_value_semantics() {
    for source in ["a", "id(a)", "id(id(a))", "P { x: 3i, y: 4i }"] {
        for (hold, observe) in [
            ("W { inner: $ }", "w.inner.x"),
            (
                "Option.Some { value: $ }",
                "match w { Option.Some { value } => value.x, Option.None => 0i }",
            ),
            ("[$]", "match w { [item] => item.x, _ => 0i }"),
            ("make($)", "w()"),
        ] {
            let before = format!("let w = {};", hold.replace('$', source));
            let straight = super::straight(&before, "a", observe);
            assert_eq!(run(&straight, false), run(&straight, true), "{before}");
            let looping = super::project(&format!(
                "{}
fn step(a: P, items: Array<Int>, i: Int) -> Int {{
  {before}
  let next = P {{ ...a, x: i + 2i }};
  let seen = {observe};
  let more = [...items, seen];
  return match i >= 3i {{
    true => match more {{ [first, _, _, _] => first + seen + next.x, _ => 0i }},
    false => step(next, more, i + 1i),
  }};
}}
fn main() -> ExitCode {{
  return ExitCode.Failure {{ code: step(P {{ x: 1i, y: 2i }}, [], 0i) }};
}}",
                super::TYPES
            ));
            assert_eq!(run(&looping, false), run(&looping, true), "{before}");
        }
    }
}

#[test]
fn the_evaluator_observes_a_forged_overwrite() {
    let mut program = super::straight("let w = make(a);", "a", "w()");
    for stmt in &mut program.functions[0].body.statements {
        if let Stmt::Let {
            value: Expr::RecordUpdate { consumes, .. },
            ..
        } = stmt
        {
            *consumes = true;
        }
    }
    assert_ne!(run(&program, false), run(&program, true));
}

#[test]
fn tail_siblings_remain_independent_after_the_next_iteration() {
    for source in ["a", "id(a)", "previous.inner"] {
        let program = super::project(&format!(
            "{}
fn step(previous: W, a: P, i: Int) -> Int {{
  return match i >= 4i {{
    true => previous.inner.x + a.x,
    false => step(W {{ inner: {source} }}, P {{ ...a, x: i }}, i + 1i),
  }};
}}
fn main() -> ExitCode {{
  let a = P {{ x: 9i, y: 4i }};
  return ExitCode.Failure {{ code: step(W {{ inner: a }}, a, 0i) }};
}}",
            super::TYPES
        ));
        assert_eq!(run(&program, false), run(&program, true), "{source}");
    }
}
