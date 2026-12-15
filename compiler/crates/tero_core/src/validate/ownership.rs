use std::collections::{HashMap, HashSet};

use super::{Checked, fail};
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Outside,
    Private(ArgMode),
    Uncertain,
    Diverges,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Fact {
    Ended(LocalId),
    Shared(LocalId),
}

#[derive(Default)]
struct Path {
    facts: HashSet<Fact>,
    changes: Vec<Fact>,
}

impl Path {
    fn add(&mut self, fact: Fact) {
        if self.facts.insert(fact) {
            self.changes.push(fact);
        }
    }

    fn merge(&mut self, changes: Vec<Fact>) {
        work!(VALIDATION, changes.len());
        for fact in changes {
            self.add(fact);
        }
    }
}

struct CatchJoin {
    through: usize,
    changes: Vec<Fact>,
}

struct Proof<'a> {
    program: &'a Program,
    scalars: &'a [bool],
    flat: &'a [bool],
    effects: &'a [bool],
    function: &'a Function,
    storage: Vec<Storage>,
    path: Path,
    catches: HashMap<RegionId, CatchJoin>,
    unfinished: HashSet<LocalId>,
    deep_copies: HashSet<LocalId>,
}

pub(super) fn check(
    program: &Program,
    function: &Function,
    scalars: &[bool],
    flat: &[bool],
    effects: &[bool],
    indirect_entry: bool,
    transfer_entry: bool,
) -> Checked {
    let mut proof = Proof {
        program,
        scalars,
        flat,
        effects,
        function,
        storage: vec![Storage::Uncertain; function.locals.len()],
        path: Path::default(),
        catches: HashMap::new(),
        unfinished: HashSet::new(),
        deep_copies: HashSet::new(),
    };
    for id in function.params.iter().chain(&function.captures) {
        proof.storage[id.0 as usize] = match function.locals[id.0 as usize].ownership {
            Ownership::Owned => {
                if (function.kind != FunctionKind::Declared && !transfer_entry)
                    || function.tail_group.is_none()
                {
                    return fail("an owned parameter needs a function in a tail group");
                }
                Storage::Private(ArgMode::OwnedPassThrough)
            }
            Ownership::Borrowed
                if function.kind == FunctionKind::FunctionValue && indirect_entry =>
            {
                Storage::Uncertain
            }
            _ => Storage::Outside,
        };
    }
    if function.instance.source == "$copy" {
        let [param] = function.params.as_slice() else {
            return fail("invalid $copy parameter");
        };
        let local = &function.locals[param.0 as usize];
        if function.kind != FunctionKind::Declared
            || function.tail_group.is_some()
            || local.ty != function.result
            || local.ownership != Ownership::Borrowed
            || function.instance.type_args != [local.ty]
            || !function.evidence.is_empty()
            || !function.fails.is_empty()
            || function.suspends
            || !function.body.statements.is_empty()
            || !matches!(&function.body.end, BlockEnd::Yield(expr)
                if matches!(expr.as_ref(), Expr::Operand(Operand::Local { local, .. }) if local == param))
        {
            return fail("invalid $copy declaration");
        }
    }
    proof.block(&function.body, false)?;
    if !proof.unfinished.is_empty() {
        return fail("missing last_use on a scalar");
    }
    Ok(())
}

impl Proof<'_> {
    fn keeps_nothing(&self, call: &Call) -> bool {
        matches!(call.callee, Callee::Function(_) | Callee::Intrinsic(_))
            && call.evidence.is_empty()
            && call.on_failure.is_empty()
            && self.scalars[call.result.0 as usize]
            && call.args.iter().all(|arg| match arg {
                Operand::Local { local, .. } => {
                    let ty = self.function.locals[local.0 as usize].ty;
                    !self.effects[ty.0 as usize]
                }
                _ => true,
            })
    }

    fn read(&mut self, operand: &Operand, retain: bool) -> Checked<Storage> {
        work!(VALIDATION, 1);
        let Operand::Local { local, last_use } = operand else {
            return Ok(Storage::Outside);
        };
        if self.path.facts.contains(&Fact::Ended(*local)) {
            return fail(format!("read of l{} after last_use", local.0));
        }
        let decl = &self.function.locals[local.0 as usize];
        if *last_use {
            self.path.add(Fact::Ended(*local));
            self.unfinished.remove(local);
            if decl.ownership == Ownership::Owned && self.path.facts.contains(&Fact::Shared(*local))
            {
                return fail(format!("last_use of shared l{}", local.0));
            }
        } else if decl.ownership == Ownership::Scalar {
            self.unfinished.insert(*local);
        }
        if decl.ownership == Ownership::Scalar {
            return Ok(Storage::Outside);
        }
        if retain {
            self.path.add(Fact::Shared(*local));
        }
        Ok(self.storage[local.0 as usize])
    }

    fn store<'a>(&mut self, inputs: impl IntoIterator<Item = &'a Operand>) -> Checked<bool> {
        let mut separate = true;
        for value in inputs {
            separate &= self.stored(value)?;
        }
        Ok(separate)
    }

    fn stored(&mut self, value: &Operand) -> Checked<bool> {
        Ok(match self.read(value, true)? {
            Storage::Outside => true,
            Storage::Private(_) => matches!(value, Operand::Local { last_use: true, .. }),
            Storage::Uncertain | Storage::Diverges => false,
        })
    }

    fn exit(&mut self, exit: FailExit) -> Checked {
        if let FailExit::Catch(region) = exit {
            let Some(catch) = self.catches.get_mut(&region) else {
                return fail("failure targets an inactive catch");
            };
            let delta = &self.path.changes[catch.through..];
            work!(VALIDATION, delta.len());
            catch.changes.extend_from_slice(delta);
            catch.through = self.path.changes.len();
        }
        Ok(())
    }

    fn routes(&mut self, routes: &[FailRoute]) -> Checked {
        for route in routes {
            match &route.action {
                FailAction::Map { captures, exit, .. } => {
                    self.store(captures)?;
                    self.exit(*exit)?;
                }
                FailAction::Exit(exit) => self.exit(*exit)?,
            }
        }
        Ok(())
    }

    fn tail(&mut self, tail: &TailCall) -> Checked {
        if let Callee::Closure(value) = &tail.call.callee {
            self.read(value, false)?;
            for (i, argument) in tail.call.args.iter().enumerate() {
                let storage = self.read(argument, false)?;
                if tail.arg_modes.get(i) == Some(&ArgMode::OwnedPassThrough)
                    && (storage != Storage::Private(ArgMode::OwnedPassThrough)
                        || !matches!(argument, Operand::Local { last_use: true, .. }))
                {
                    return fail("indirect transfer needs the last use of an owned parameter");
                }
            }
            return Ok(());
        }
        let Callee::Function(target) = tail.call.callee else {
            return fail("invalid tail call target");
        };
        let callee = self.program.function(target);
        let mut occurrences: HashMap<LocalId, usize> = HashMap::new();
        let captures = tail
            .call
            .on_failure
            .iter()
            .flat_map(|route| match &route.action {
                FailAction::Map { captures, .. } => captures.as_slice(),
                FailAction::Exit(_) => &[],
            });
        for operand in tail.call.args.iter().chain(captures) {
            if let Operand::Local { local, .. } = operand {
                *occurrences.entry(*local).or_default() += 1;
            }
        }
        for (i, (arg, mode)) in tail.call.args.iter().zip(&tail.arg_modes).enumerate() {
            let param = &callee.locals[callee.params[i].0 as usize];
            let storage = self.read(arg, false)?;
            let expected = match storage {
                _ if param.ownership == Ownership::Scalar => ArgMode::Scalar,
                Storage::Outside => ArgMode::Borrowed,
                Storage::Private(proven)
                    if matches!(arg, Operand::Local { last_use: true, .. }) =>
                {
                    proven
                }
                Storage::Private(ArgMode::OwnedPassThrough)
                    if matches!(arg, Operand::Local { local, last_use: false }
                        if occurrences.get(local) == Some(&1)) =>
                {
                    ArgMode::OwnedPassThrough
                }
                _ => return fail(format!("ownership of tail argument {i} cannot be proven")),
            };
            if expected != *mode {
                return fail(format!(
                    "tail argument {i}: derived {expected:?}, found {mode:?}"
                ));
            }
            match (param.ownership, mode) {
                (Ownership::Borrowed, ArgMode::Borrowed)
                | (Ownership::Scalar, ArgMode::Scalar)
                | (
                    Ownership::Owned,
                    ArgMode::Fresh | ArgMode::OwnedPassThrough | ArgMode::Reuses(_),
                ) => {}
                (Ownership::Owned, _) => {
                    return fail(format!("argument does not fit the owned parameter {i}"));
                }
                _ => return fail(format!("argument does not fit the borrowed parameter {i}")),
            }
        }
        for route in &tail.call.on_failure {
            if let FailAction::Map { captures, .. } = &route.action {
                for capture in captures {
                    let Operand::Local { local, last_use } = capture else {
                        continue;
                    };
                    if self.function.locals[local.0 as usize].ownership == Ownership::Scalar
                        || self.storage[local.0 as usize] == Storage::Outside
                    {
                        continue;
                    }
                    if !*last_use
                        || !self.deep_copies.contains(local)
                        || self.path.facts.contains(&Fact::Shared(*local))
                    {
                        return fail(
                            "a tail mapper capture must be outside the activation or an independent $copy",
                        );
                    }
                }
            }
        }
        self.routes(&tail.call.on_failure)
    }

    fn block(&mut self, block: &Block, retain: bool) -> Checked<Storage> {
        work!(VALIDATION, block.statements.len() + 1);
        for stmt in &block.statements {
            match stmt {
                Stmt::Do { value, .. } => {
                    self.expr(value, false)?;
                }
                Stmt::Let { local, value, .. } => {
                    if let Expr::Call(Call {
                        callee: Callee::Function(id),
                        ..
                    }) = value
                        && self.program.function(*id).instance.source == "$copy"
                    {
                        self.deep_copies.insert(*local);
                    }
                    let decl = &self.function.locals[local.0 as usize];
                    let origin = self.expr(value, decl.ownership != Ownership::Scalar)?;
                    if decl.ownership == Ownership::Owned && !matches!(origin, Storage::Private(_))
                    {
                        return fail(format!("ownership of l{} cannot be proven", local.0));
                    }
                    self.storage[local.0 as usize] = match origin {
                        Storage::Private(_) if decl.ownership != Ownership::Owned => {
                            Storage::Uncertain
                        }
                        other => other,
                    };
                }
            }
        }
        match &block.end {
            BlockEnd::Yield(value) => {
                return Ok(match self.expr(value, retain)? {
                    Storage::Private(ArgMode::Reuses(_)) => Storage::Uncertain,
                    result => result,
                });
            }
            BlockEnd::Fail { value, exit, .. } => {
                self.read(value, true)?;
                self.exit(*exit)?;
            }
            BlockEnd::TailCall(tail) => self.tail(tail)?,
            BlockEnd::Unreachable(_) => {}
        }
        Ok(Storage::Diverges)
    }

    fn branches<'a>(
        &mut self,
        blocks: impl Iterator<Item = &'a Block>,
        retain: bool,
    ) -> Checked<Storage> {
        let mark = self.path.changes.len();
        let mut joined = Vec::new();
        let mut result = Storage::Diverges;
        for block in blocks {
            let value = self.block(block, retain)?;
            for catch in self.catches.values_mut() {
                catch.through = catch.through.min(mark);
            }
            work!(VALIDATION, self.path.changes.len() - mark);
            for fact in self.path.changes.drain(mark..) {
                self.path.facts.remove(&fact);
                if value != Storage::Diverges {
                    joined.push(fact);
                }
            }
            result = match (result, value) {
                (Storage::Diverges, x) | (x, Storage::Diverges) => x,
                (Storage::Outside, Storage::Outside) => Storage::Outside,
                (Storage::Private(_), Storage::Private(_)) => Storage::Private(ArgMode::Fresh),
                _ => Storage::Uncertain,
            };
        }
        self.path.merge(joined);
        Ok(result)
    }

    fn update(&mut self, base: &Operand, ty: TypeId, consumes: bool) -> Checked<Storage> {
        let source = self.read(base, false)?;
        let reuse = match base {
            Operand::Local {
                local,
                last_use: true,
            } if matches!(source, Storage::Private(_)) => Some(*local),
            _ => None,
        };
        if consumes != reuse.is_some() {
            return fail("consumes requires a private last_use base");
        }
        if let Some(local) = reuse {
            return Ok(Storage::Private(ArgMode::Reuses(local)));
        }
        if !self.flat[ty.0 as usize] && source != Storage::Outside {
            if let Operand::Local { local, .. } = base {
                self.path.add(Fact::Shared(*local));
            }
            return Ok(Storage::Uncertain);
        }
        Ok(Storage::Private(ArgMode::Fresh))
    }

    fn expr(&mut self, expr: &Expr, retain: bool) -> Checked<Storage> {
        let mut origin = Storage::Private(ArgMode::Fresh);
        let separate = match expr {
            Expr::Operand(value)
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. } => {
                return Ok(if self.read(value, retain)? == Storage::Outside {
                    Storage::Outside
                } else {
                    Storage::Uncertain
                });
            }
            Expr::InjectUnion { value, .. } | Expr::MatchTemplate { value, .. } => {
                self.read(value, retain)?;
                false
            }
            Expr::TimeField { value, .. } => {
                self.read(value, false)?;
                true
            }
            Expr::Prim { args, .. } | Expr::Check { args, .. } => {
                for arg in args {
                    self.read(arg, false)?;
                }
                false
            }
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => self.store(fields)?,
            Expr::Map { entries, .. } => self.store(entries.iter().flat_map(|(k, v)| [k, v]))?,
            Expr::Array { items, .. } => {
                let mut safe = true;
                for element in items {
                    let (Element::Item(v) | Element::Spread(v)) = element;
                    safe &= self.stored(v)? && matches!(element, Element::Item(_));
                }
                safe
            }
            Expr::Closure {
                captures, evidence, ..
            } => self.store(captures)? && evidence.is_empty(),
            Expr::Grow {
                base,
                args,
                ty,
                consumes,
                op,
            } => {
                origin = self.update(base, *ty, *consumes)?;
                let separate = self.store(args)?;
                let bytes = *op == GrowOp::Concat
                    && matches!(self.program.types[ty.0 as usize].kind, TypeKind::String);
                separate || bytes
            }
            Expr::RecordUpdate {
                base,
                fields,
                ty,
                consumes,
            } => {
                origin = self.update(base, *ty, *consumes)?;
                self.store(fields.iter().map(|(_, v)| v))?
            }
            Expr::Interpolate { parts } => {
                for part in parts {
                    if let TextPart::Value { value, .. } = part {
                        self.read(value, false)?;
                    }
                }
                true
            }
            Expr::Call(call) => {
                if let Callee::Closure(value) = &call.callee {
                    self.read(value, true)?;
                }
                let copy = matches!(call.callee, Callee::Function(id) if self.program.function(id).instance.source == "$copy");
                let keeps_nothing = self.keeps_nothing(call);
                for arg in &call.args {
                    self.read(arg, !copy && !keeps_nothing)?;
                }
                self.routes(&call.on_failure)?;
                copy
            }
            Expr::Switch(s) => {
                self.read(&s.on, false)?;
                return self.branches(s.cases.iter().map(|c| &c.body).chain(&s.default), retain);
            }
            Expr::If {
                condition,
                then,
                otherwise,
                ..
            } => {
                self.read(condition, false)?;
                return self.branches([then, otherwise].into_iter(), retain);
            }
            Expr::Block(b) => return self.block(b, retain),
            Expr::With(w) => {
                self.store(&w.args)?;
                self.routes(&w.setup_failure)?;
                return self.block(&w.body, retain);
            }
            Expr::Catch(c) => {
                self.catches.insert(
                    c.region,
                    CatchJoin {
                        through: self.path.changes.len(),
                        changes: Vec::new(),
                    },
                );
                self.block(&c.body, true)?;
                let exits = self.catches.remove(&c.region).unwrap();
                self.path.merge(exits.changes);
                false
            }
            Expr::Undecided { operation, .. } => return self.expr(operation, retain),
        };
        Ok(if separate { origin } else { Storage::Uncertain })
    }
}
