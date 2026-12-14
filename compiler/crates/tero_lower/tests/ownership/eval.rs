#[path = "eval/expressions.rs"]
mod expressions;
#[path = "eval/generate.rs"]
mod generate;
#[path = "eval/mutate.rs"]
mod mutate;
#[path = "eval/sharing.rs"]
mod sharing;
#[path = "eval/stack.rs"]
mod stack;

use stack::{Kind, Stack, Value};
use std::collections::HashMap;
use tero_core::*;

type Run<T> = Result<T, Fault>;

#[derive(Debug)]
enum Fault {
    Dangling,
    Representation,
    ReleasedLocal,
    OutsideFrame,
    WrongEntry,
    Failure(FailExit, TypeId, Value),
    Jump,
}

#[derive(Clone, Debug)]
struct Binding {
    handler: HandlerId,
    environment: Value,
}

struct Mapper {
    failure: TypeId,
    mapped: TypeId,
    function: FunctionId,
    record: Value,
    evidence: Vec<Binding>,
}

struct Entry {
    id: FunctionId,
    args: Vec<Value>,
    captures: Vec<Value>,
    evidence: Vec<Binding>,
}

struct Frame<'a> {
    function: &'a Function,
    mark: usize,
    locals: Vec<Value>,
    released: Vec<bool>,
    evidence: Vec<Binding>,
    installed: HashMap<RegionId, Binding>,
    pending: Vec<Vec<Mapper>>,
    jump: Option<Entry>,
}

impl<'a> Frame<'a> {
    fn new(function: &'a Function, mark: usize) -> Self {
        Self {
            function,
            mark,
            locals: vec![Value::Num(0); function.locals.len()],
            released: vec![false; function.locals.len()],
            installed: HashMap::new(),
            evidence: vec![],
            pending: vec![],
            jump: None,
        }
    }

    fn binding(&self, reference: EvidenceRef) -> Binding {
        match reference {
            EvidenceRef::Param(i) => self.evidence[i as usize].clone(),
            EvidenceRef::Installed(id) => self.installed[&id].clone(),
        }
    }

    fn bindings(&self, refs: &[EvidenceRef]) -> Vec<Binding> {
        refs.iter().map(|r| self.binding(*r)).collect()
    }
}

struct Vm<'a> {
    program: &'a Program,
    reuse: bool,
    stack: Stack,
    frame: Frame<'a>,
}

fn run(program: &Program, root: FunctionId, reuse: bool) -> Run<i64> {
    let mut vm = Vm {
        program,
        reuse,
        stack: Stack::default(),
        frame: Frame::new(program.function(root), 0),
    };
    vm.invoke(Entry {
        id: root,
        args: vec![],
        captures: vec![],
        evidence: vec![],
    })?
    .number()
}

impl Vm<'_> {
    fn get(&mut self, operand: &Operand) -> Run<Value> {
        match operand {
            Operand::Local { local, last_use } => {
                let i = local.0 as usize;
                let v = &self.frame.locals[i];
                if !self.reuse {
                    return Ok(v.clone());
                }
                if self.frame.released[i] {
                    return Err(Fault::ReleasedLocal);
                }
                self.frame.released[i] = *last_use;
                Ok(v.clone())
            }
            Operand::Literal(Literal::Int(n)) => Ok(Value::Num(*n)),
            Operand::Literal(Literal::Bool(b)) => Ok(Value::Num(i64::from(*b))),
            Operand::Literal(Literal::Unit) => Ok(Value::Num(0)),
            Operand::Literal(Literal::String(s)) => Ok(Value::Text(s.clone())),
            _ => Err(Fault::Representation),
        }
    }

    fn inputs(&mut self, ops: &[Operand]) -> Run<Vec<Value>> {
        ops.iter().map(|v| self.get(v)).collect()
    }

    fn invoke(&mut self, mut entry: Entry) -> Run<Value> {
        let first = self.program.function(entry.id);
        if first.instance.source == "$copy" {
            return self.stack.independent(&entry.args[0]);
        }
        let mark = self.stack.mark();
        for (param, value) in first.params.iter().zip(&mut entry.args) {
            if self.reuse && first.locals[param.0 as usize].ownership == Ownership::Owned {
                *value = self.stack.independent(value)?;
            }
        }
        let caller = std::mem::replace(&mut self.frame, Frame::new(first, mark));
        let mut outcome = loop {
            let f = self.frame.function;
            for (id, value) in f
                .params
                .iter()
                .chain(&f.captures)
                .zip(entry.args.into_iter().chain(entry.captures))
            {
                self.frame.locals[id.0 as usize] = value;
            }
            self.frame.evidence = entry.evidence;
            let outcome = self.block(&f.body);
            if !matches!(outcome, Err(Fault::Jump)) {
                break outcome;
            }
            entry = self.frame.jump.take().unwrap();
            let mut next = Frame::new(self.program.function(entry.id), mark);
            next.pending = std::mem::take(&mut self.frame.pending);
            self.frame = next;
        };
        while let Some(routes) = self.frame.pending.pop() {
            if let Err(Fault::Failure(FailExit::Function, ty, value)) = &outcome
                && let Some(map) = routes.into_iter().find(|m| m.failure == *ty)
            {
                let captures = self.stack.cell(&map.record)?.fields.clone();
                let mapped = self.invoke(Entry {
                    id: map.function,
                    args: vec![value.clone()],
                    captures,
                    evidence: map.evidence,
                })?;
                outcome = Err(Fault::Failure(FailExit::Function, map.mapped, mapped));
            }
        }
        self.frame = caller;
        if self.reuse
            && let Ok(value) | Err(Fault::Failure(_, _, value)) = &mut outcome
        {
            self.stack.return_value(mark, value)?;
        }
        outcome
    }

    fn tail(&mut self, tail: &TailCall) -> Run<Value> {
        let Callee::Function(id) = tail.call.callee else {
            return Err(Fault::Representation);
        };
        let mut args = self.inputs(&tail.call.args)?;
        let mut maps = Vec::new();
        for route in &tail.call.on_failure {
            if let FailAction::Map {
                mapper,
                captures,
                mapped,
                evidence,
                ..
            } = &route.action
            {
                let fields = self.inputs(captures)?;
                maps.push(Mapper {
                    function: *mapper,
                    failure: route.failure,
                    mapped: *mapped,
                    record: self.stack.pending(fields),
                    evidence: self.frame.bindings(evidence),
                });
            }
        }
        if !maps.is_empty() {
            self.frame.pending.push(maps);
        }
        if self.reuse {
            let group = self.frame.function.tail_group;
            if group.is_none() || group != self.program.function(id).tail_group {
                return Err(Fault::WrongEntry);
            }
            self.transfer(&mut args, &tail.arg_modes)?;
        }
        self.frame.jump = Some(Entry {
            id,
            args,
            captures: vec![],
            evidence: self.frame.bindings(&tail.call.evidence),
        });
        Err(Fault::Jump)
    }

    fn transfer(&mut self, args: &mut [Value], modes: &[ArgMode]) -> Run<()> {
        let mark = self.frame.mark;
        let mut kept = vec![];
        let mut positions = vec![];
        for (index, (arg, mode)) in args.iter().zip(modes).enumerate() {
            let storage = match mode {
                ArgMode::Scalar | ArgMode::Borrowed => continue,
                ArgMode::Fresh | ArgMode::OwnedPassThrough => arg.clone(),
                ArgMode::Reuses(base) => self.frame.locals[base.0 as usize].clone(),
            };
            if storage.address()? < mark {
                return Err(Fault::OutsideFrame);
            }
            kept.push(storage);
            positions.push(index);
        }
        kept.extend(
            self.frame
                .pending
                .iter()
                .flatten()
                .map(|m| m.record.clone()),
        );
        self.stack.compact(mark, &mut kept)?;
        let mut moved = kept.into_iter();
        for i in positions {
            args[i] = moved.next().unwrap();
        }
        for map in self.frame.pending.iter_mut().flatten() {
            map.record = moved.next().unwrap();
        }
        Ok(())
    }

    fn route(&mut self, result: Run<Value>, routes: &[FailRoute]) -> Run<Value> {
        let Err(Fault::Failure(FailExit::Function, ty, value)) = result else {
            return result;
        };
        let route = routes
            .iter()
            .find(|r| r.failure == ty)
            .ok_or(Fault::Representation)?;
        match &route.action {
            FailAction::Exit(exit) => Err(Fault::Failure(*exit, ty, value)),
            FailAction::Map {
                mapper,
                captures,
                evidence,
                mapped,
                exit,
                ..
            } => {
                let captures = self.inputs(captures)?;
                let value = self.invoke(Entry {
                    id: *mapper,
                    args: vec![value],
                    captures,
                    evidence: self.frame.bindings(evidence),
                })?;
                Err(Fault::Failure(*exit, *mapped, value))
            }
        }
    }

    fn call(&mut self, call: &Call) -> Run<Value> {
        let mut args = self.inputs(&call.args)?;
        let mut evidence = self.frame.bindings(&call.evidence);
        let mut captures = vec![];
        let id = match &call.callee {
            Callee::Function(id) => *id,
            Callee::Intrinsic(op) => return self.intrinsic(*op, &args),
            Callee::Closure(op) => {
                let closure = self.get(op)?;
                let cell = self.stack.cell(&closure)?;
                let Kind::Closure(id, refs) = &cell.kind else {
                    return Err(Fault::Representation);
                };
                captures = cell.fields.clone();
                evidence = refs.clone();
                *id
            }
            Callee::Operation {
                handler, operation, ..
            } => {
                let binding = self.frame.binding(*handler);
                let HandlerKind::Defined { operations, .. } =
                    &self.program.handlers[binding.handler.0 as usize].kind
                else {
                    return Err(Fault::Representation);
                };
                args.insert(0, binding.environment);
                operations[*operation as usize]
            }
            _ => return Err(Fault::Representation),
        };
        let result = self.invoke(Entry {
            id,
            args,
            captures,
            evidence,
        });
        self.route(result, &call.on_failure)
    }

    fn with(&mut self, w: &With) -> Run<Value> {
        let HandlerKind::Defined { setup, cleanup, .. } =
            self.program.handlers[w.handler.0 as usize].kind
        else {
            return Err(Fault::Representation);
        };
        let args = self.inputs(&w.args)?;
        let evidence = self.frame.bindings(&w.evidence);
        let result = self.invoke(Entry {
            id: setup,
            args,
            captures: vec![],
            evidence: evidence.clone(),
        });
        let environment = self.route(result, &w.setup_failure)?;
        self.frame.installed.insert(
            w.region,
            Binding {
                handler: w.handler,
                environment: environment.clone(),
            },
        );
        let result = self.block(&w.body);
        self.frame.installed.remove(&w.region);
        if let Some(id) = cleanup {
            self.invoke(Entry {
                id,
                args: vec![environment],
                captures: vec![],
                evidence,
            })?;
        }
        result
    }

    fn block(&mut self, b: &Block) -> Run<Value> {
        for stmt in &b.statements {
            match stmt {
                Stmt::Let { local, value, .. } => {
                    self.frame.locals[local.0 as usize] = self.expr(value)?;
                }
                Stmt::Do { value, .. } => {
                    self.expr(value)?;
                }
            }
        }
        match &b.end {
            BlockEnd::Yield(expr) => self.expr(expr),
            BlockEnd::TailCall(tail) => self.tail(tail),
            BlockEnd::Fail {
                exit,
                failure,
                value,
                ..
            } => Err(Fault::Failure(*exit, *failure, self.get(value)?)),
            BlockEnd::Unreachable(_) => Err(Fault::Representation),
        }
    }
}
