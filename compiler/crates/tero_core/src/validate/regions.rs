use std::collections::HashMap;

use super::{Checked, fail};
use crate::*;

pub(super) fn carriers(program: &Program, include_addresses: bool) -> Vec<bool> {
    let mut holds = vec![false; program.types.len()];
    let mut parents = vec![Vec::new(); holds.len()];
    let mut work = Vec::new();
    for (i, ty) in program.types.iter().enumerate() {
        let mut edge = |child: TypeId| parents[child.0 as usize].push(i);
        match &ty.kind {
            TypeKind::Function { .. } => work.push(i),
            TypeKind::Address(_) if include_addresses => work.push(i),
            TypeKind::Array(t) | TypeKind::Set(t) => edge(*t),
            TypeKind::Map(k, v) => {
                edge(*k);
                edge(*v);
            }
            TypeKind::Union { members } => members.iter().copied().for_each(edge),
            TypeKind::Record { fields } => fields.iter().for_each(|f| edge(f.ty)),
            TypeKind::Sum { variants } => variants
                .iter()
                .flat_map(|v| &v.fields)
                .for_each(|f| edge(f.ty)),
            _ => {}
        }
    }
    while let Some(i) = work.pop() {
        work!(VALIDATION, 1);
        if !holds[i] {
            holds[i] = true;
            work.extend(&parents[i]);
        }
    }
    holds
}

pub(super) fn check(function: &Function, carriers: &[bool]) -> Checked {
    Regions {
        function,
        carriers,
        values: vec![0; function.locals.len()],
        installed: HashMap::new(),
        caught: HashMap::new(),
    }
    .block(&function.body)?;
    Ok(())
}

struct Regions<'a> {
    function: &'a Function,
    carriers: &'a [bool],
    values: Vec<usize>,
    installed: HashMap<RegionId, usize>,
    caught: HashMap<RegionId, usize>,
}

impl Regions<'_> {
    fn depth(&self, reference: &EvidenceRef) -> usize {
        work!(VALIDATION, 1);
        match reference {
            EvidenceRef::Param(_) => 0,
            EvidenceRef::Installed(id) => self.installed[id],
        }
    }

    fn evidence(&self, refs: &[EvidenceRef]) -> usize {
        refs.iter().map(|r| self.depth(r)).max().unwrap_or_default()
    }

    fn value(&self, op: &Operand) -> usize {
        work!(VALIDATION, 1);
        match op {
            Operand::Local { local, .. } => self.values[local.0 as usize],
            _ => 0,
        }
    }

    fn inputs(&self, args: &[Operand]) -> usize {
        args.iter().map(|v| self.value(v)).max().unwrap_or_default()
    }

    fn filter(&self, ty: TypeId, depth: usize) -> usize {
        if self.carriers[ty.0 as usize] {
            depth
        } else {
            0
        }
    }

    fn escape(&self, depth: usize) -> Checked {
        if depth > self.installed.len() {
            return fail(format!(
                "[{}] a function value leaves the region of its handler",
                tero_rules::capabilities::with::REGION
            ));
        }
        Ok(())
    }

    fn failure(&mut self, exit: FailExit, ty: TypeId, depth: usize) -> Checked {
        let depth = self.filter(ty, depth);
        match exit {
            FailExit::Function if depth > 0 => fail(format!(
                "[{}] a failure carries a handler out of its region",
                tero_rules::capabilities::with::REGION
            )),
            FailExit::Function => Ok(()),
            FailExit::Catch(id) => {
                let caught = self.caught.entry(id).or_default();
                *caught = depth.max(*caught);
                Ok(())
            }
        }
    }

    fn routes(&mut self, routes: &[FailRoute], depth: usize) -> Checked {
        for route in routes {
            match &route.action {
                FailAction::Exit(exit) => self.failure(*exit, route.failure, depth)?,
                FailAction::Map {
                    captures,
                    evidence,
                    exit,
                    mapped,
                    ..
                } => {
                    let input = self.filter(route.failure, depth);
                    self.failure(
                        *exit,
                        *mapped,
                        input
                            .max(self.inputs(captures))
                            .max(self.evidence(evidence)),
                    )?;
                }
            }
        }
        Ok(())
    }

    fn block(&mut self, block: &Block) -> Checked<usize> {
        work!(VALIDATION, block.statements.len() + 1);
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    let depth = self.expr(value)?;
                    let i = local.0 as usize;
                    self.values[i] = self.filter(self.function.locals[i].ty, depth);
                }
                Stmt::Do { value, .. } => {
                    self.expr(value)?;
                }
            }
        }
        match &block.end {
            BlockEnd::Yield(value) => self.expr(value),
            BlockEnd::Fail {
                exit,
                value,
                failure,
                ..
            } => {
                self.failure(*exit, *failure, self.value(value))?;
                Ok(0)
            }
            BlockEnd::Unreachable(_) | BlockEnd::TailCall(_) => Ok(0),
        }
    }

    fn expr(&mut self, expr: &Expr) -> Checked<usize> {
        Ok(match expr {
            Expr::Closure {
                captures, evidence, ..
            } => self.inputs(captures).max(self.evidence(evidence)),
            Expr::Call(call) => {
                let callee = match &call.callee {
                    Callee::Operation { handler, .. } | Callee::Machine { handler, .. } => {
                        self.depth(handler)
                    }
                    Callee::Closure(op) => self.value(op),
                    _ => 0,
                };
                let depth = callee
                    .max(self.inputs(&call.args))
                    .max(self.evidence(&call.evidence));
                self.routes(&call.on_failure, depth)?;
                self.filter(call.result, depth)
            }
            Expr::With(w) => {
                self.routes(
                    &w.setup_failure,
                    self.inputs(&w.args).max(self.evidence(&w.evidence)),
                )?;
                self.installed.insert(w.region, self.installed.len() + 1);
                let body = self.block(&w.body)?;
                self.installed.remove(&w.region);
                let result = self.filter(w.result, body);
                self.escape(result)?;
                result
            }
            Expr::Catch(c) => {
                let body = self.block(&c.body)?;
                let caught = self.caught.remove(&c.region).unwrap_or_default();
                let result = self.filter(c.result, body.max(caught));
                self.escape(result)?;
                result
            }
            Expr::Block(b) => self.block(b)?,
            Expr::If {
                then, otherwise, ..
            } => self.block(then)?.max(self.block(otherwise)?),
            Expr::Switch(s) => {
                let mut depth = 0;
                for b in s.cases.iter().map(|c| &c.body).chain(&s.default) {
                    depth = depth.max(self.block(b)?);
                }
                depth
            }
            Expr::Operand(v)
            | Expr::Field { value: v, .. }
            | Expr::VariantField { value: v, .. }
            | Expr::UnionMember { value: v, .. }
            | Expr::InjectUnion { value: v, .. }
            | Expr::ArraySlice { value: v, .. }
            | Expr::ArrayItem { value: v, .. } => self.value(v),
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => self.inputs(fields),
            Expr::RecordUpdate { base, fields, .. } => fields
                .iter()
                .fold(self.value(base), |d, (_, v)| d.max(self.value(v))),
            Expr::Grow { base, args, .. } => self.value(base).max(self.inputs(args)),
            Expr::Array { items, .. } => items
                .iter()
                .map(|item| match item {
                    Element::Item(v) | Element::Spread(v) => self.value(v),
                })
                .max()
                .unwrap_or_default(),
            Expr::Map { entries, .. } => entries
                .iter()
                .map(|(k, v)| self.value(k).max(self.value(v)))
                .max()
                .unwrap_or_default(),
            Expr::Undecided { operation, .. } => self.expr(operation)?,
            Expr::Prim { .. }
            | Expr::TimeField { .. }
            | Expr::Interpolate { .. }
            | Expr::MatchTemplate { .. }
            | Expr::Check { .. } => 0,
        })
    }
}
