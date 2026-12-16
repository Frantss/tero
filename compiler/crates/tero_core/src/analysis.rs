use std::collections::{HashMap, HashSet};

mod frontier;
mod live;
mod parameters;
use live::Live;
use parameters::Demand;

use crate::{
    ArgMode, Block, BlockEnd, Call, Callee, Constant, Element, Expr, FailAction, FailExit,
    Frontier, Function, FunctionId, FunctionKind, GrowOp, InstanceKey, Literal, LocalDecl, LocalId,
    Operand, Ownership, RegionId, ScopeKind, Stmt, TailCall, TextPart, TimeKind, TypeDef, TypeId,
    TypeKind,
};

pub fn is_scalar_type(types: &[TypeDef], ty: TypeId) -> bool {
    match &types[ty.0 as usize].kind {
        TypeKind::Bool
        | TypeKind::Int
        | TypeKind::Float
        | TypeKind::Decimal
        | TypeKind::Unit
        | TypeKind::Never => true,
        TypeKind::Time(kind) => !matches!(kind, TimeKind::ZonedDateTime | TimeKind::TimeZone),
        TypeKind::Sum { variants } => variants.iter().all(|variant| variant.fields.is_empty()),
        _ => false,
    }
}

pub(crate) struct Properties {
    scalar: Vec<bool>,
    flat: Vec<bool>,
    effects: Vec<bool>,
    strings: Vec<bool>,
}

impl Properties {
    pub(crate) fn new(types: &[TypeDef]) -> Self {
        let scalar: Vec<_> = (0..types.len())
            .map(|i| is_scalar_type(types, TypeId(i as u32)))
            .collect();
        let simple = |t: TypeId| scalar[t.0 as usize];
        let mut flat = Vec::with_capacity(types.len());
        let mut strings = Vec::with_capacity(types.len());
        let mut containers = vec![Vec::new(); types.len()];
        let mut queue = Vec::new();
        for (i, ty) in types.iter().enumerate() {
            let mut inside = |child: TypeId| containers[child.0 as usize].push(i);
            strings.push(matches!(ty.kind, TypeKind::String));
            flat.push(match &ty.kind {
                TypeKind::Record { fields } => {
                    for f in fields {
                        inside(f.ty);
                    }
                    fields.iter().all(|f| simple(f.ty))
                }
                TypeKind::Array(t) | TypeKind::Set(t) => {
                    inside(*t);
                    simple(*t)
                }
                TypeKind::Map(k, v) => {
                    inside(*k);
                    inside(*v);
                    simple(*k) && simple(*v)
                }
                TypeKind::String => true,
                TypeKind::Function { .. } | TypeKind::Address(_) => {
                    queue.push(i);
                    false
                }
                TypeKind::Sum { variants } => {
                    for field in variants.iter().flat_map(|v| &v.fields) {
                        inside(field.ty);
                    }
                    false
                }
                TypeKind::Union { members } => {
                    members.iter().copied().for_each(inside);
                    false
                }
                _ => false,
            });
        }
        let mut effects = vec![false; types.len()];
        while let Some(i) = queue.pop() {
            work!(ANALYSIS, 1);
            if !std::mem::replace(&mut effects[i], true) {
                queue.extend(&containers[i]);
            }
        }
        Self {
            scalar,
            flat,
            effects,
            strings,
        }
    }

    pub(crate) fn flat(&self, ty: TypeId) -> bool {
        self.flat[ty.0 as usize]
    }

    fn scalar(&self, ty: TypeId) -> bool {
        self.scalar[ty.0 as usize]
    }
}

fn is_string(types: &[TypeDef], ty: TypeId) -> bool {
    matches!(types[ty.0 as usize].kind, TypeKind::String)
}

pub fn recompute_last_use(function: &mut Function, types: &[TypeDef]) {
    mark_uses(
        function,
        &Properties::new(types),
        &HashSet::new(),
        &mut IndirectEntries::default(),
    );
}

fn mark_uses(
    function: &mut Function,
    types: &Properties,
    copies: &HashSet<FunctionId>,
    entries: &mut IndirectEntries,
) {
    let mut analysis = LastUse {
        entries,
        other_uses: vec![false; function.locals.len()],
        region_live_out: HashMap::new(),
        continuations: Vec::new(),
        pinned: HashSet::new(),
        types,
        locals: &function.locals,
        copies,
        retain_result: false,
    };
    analysis.block(&mut function.body, &mut Live::default());
    if !analysis.pinned.is_empty() {
        analysis.block(&mut function.body, &mut Live::default());
    }
}

struct LastUse<'a> {
    entries: &'a mut IndirectEntries,
    other_uses: Vec<bool>,
    region_live_out: HashMap<RegionId, usize>,
    continuations: Vec<Live>,
    pinned: HashSet<LocalId>,
    types: &'a Properties,
    locals: &'a [LocalDecl],
    copies: &'a HashSet<FunctionId>,
    retain_result: bool,
}

impl LastUse<'_> {
    fn read(&mut self, operand: &mut Operand, live: &mut Live) {
        if let Operand::Local { local, .. } = operand {
            self.other_uses[local.0 as usize] = true;
        }
        self.mark_last_use(operand, live);
    }

    fn mark_last_use(&self, operand: &mut Operand, live: &mut Live) {
        work!(ANALYSIS, 1);
        if let Operand::Local { local, last_use } = operand {
            *last_use = live.insert(&self.continuations, *local) && !self.pinned.contains(local);
        }
    }

    fn retain(&mut self, operand: &mut Operand, live: &mut Live) {
        self.read(operand, live);
        self.pin(operand);
    }

    fn pin(&mut self, operand: &Operand) {
        if let Operand::Local {
            local,
            last_use: false,
        } = operand
            && !self.types.scalar(self.locals[local.0 as usize].ty)
        {
            self.pinned.insert(*local);
        }
    }

    fn projection(&mut self, operand: &mut Operand, live: &mut Live) {
        if self.retain_result {
            self.retain(operand, live);
        } else {
            self.read(operand, live);
        }
    }

    fn block(&mut self, block: &mut Block, live: &mut Live) {
        work!(ANALYSIS, 1 + block.statements.len());
        match &mut block.end {
            BlockEnd::Yield(expr) => self.expr(expr, live, None),
            BlockEnd::TailCall(tail) => {
                *live = Live::default();
                self.call(&mut tail.call, live, true);
            }
            BlockEnd::Fail { value, exit, .. } => {
                *live = Live::default();
                if let FailExit::Catch(region) = exit
                    && let Some(after) = self.region_live_out.get(region)
                {
                    live.include(&self.continuations, *after);
                }
                self.retain(value, live);
            }
            BlockEnd::Unreachable(_) => *live = Live::default(),
        }
        let outer = self.retain_result;
        for statement in block.statements.iter_mut().rev() {
            self.retain_result = match statement {
                Stmt::Let { local, .. } => !self.types.scalar(self.locals[local.0 as usize].ty),
                Stmt::Do { .. } => false,
            };
            match statement {
                Stmt::Let { local, value, .. } => self.expr(value, live, Some(*local)),
                Stmt::Do { value, .. } => self.expr(value, live, None),
            }
        }
        self.retain_result = outer;
    }

    fn branches(&mut self, blocks: Vec<&mut Block>, live: &mut Live) {
        let after = live.save(&mut self.continuations);
        for block in blocks {
            let mut arm = Live::default();
            arm.include(&self.continuations, after);
            self.block(block, &mut arm);
            live.merge(arm);
        }
        live.resume(&mut self.continuations);
    }

    fn routes(&mut self, routes: &mut [crate::FailRoute], live: &mut Live) {
        for route in routes.iter() {
            let exit = match &route.action {
                FailAction::Exit(exit) => exit,
                FailAction::Map { exit, .. } => exit,
            };
            if let FailExit::Catch(region) = exit
                && let Some(after) = self.region_live_out.get(region)
            {
                live.include(&self.continuations, *after);
            }
        }
        for route in routes.iter_mut().rev() {
            if let FailAction::Map {
                mapper, captures, ..
            } = &mut route.action
            {
                self.entries.mappers.insert(*mapper);
                self.entries.ordinary_only.insert(*mapper, false);
                for capture in captures.iter_mut().rev() {
                    self.retain(capture, live);
                }
            }
        }
    }

    fn keeps_nothing(&self, call: &crate::Call) -> bool {
        matches!(call.callee, Callee::Function(_) | Callee::Intrinsic(_))
            && call.evidence.is_empty()
            && call.on_failure.is_empty()
            && self.types.scalar(call.result)
            && call.args.iter().all(|argument| match argument {
                Operand::Local { local, .. } => {
                    !self.types.effects[self.locals[local.0 as usize].ty.0 as usize]
                }
                _ => true,
            })
    }

    fn call(&mut self, call: &mut crate::Call, live: &mut Live, tail: bool) {
        self.routes(&mut call.on_failure, live);
        let reads_only = self.keeps_nothing(call);
        for argument in call.args.iter_mut().rev() {
            if tail
                || reads_only
                || matches!(call.callee, Callee::Function(id) if self.copies.contains(&id))
            {
                self.read(argument, live);
            } else {
                self.retain(argument, live);
            }
        }
        if let Callee::Closure(operand) = &mut call.callee {
            if tail {
                self.retain(operand, live);
            } else {
                self.mark_last_use(operand, live);
                self.pin(operand);
            }
        }
    }

    fn expr(&mut self, expr: &mut Expr, live: &mut Live, binding: Option<LocalId>) {
        match expr {
            Expr::Operand(operand) => self.projection(operand, live),
            Expr::Prim { args, .. } => {
                for operand in args.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
            Expr::TimeField { value, .. } => self.read(value, live),
            Expr::Record {
                fields: operands, ..
            }
            | Expr::Variant {
                fields: operands, ..
            } => {
                for operand in operands.iter_mut().rev() {
                    self.retain(operand, live);
                }
            }
            Expr::Set {
                items: operands, ..
            } => {
                for operand in operands.iter_mut().rev() {
                    self.retain(operand, live);
                }
            }
            Expr::InjectUnion { value, .. }
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. }
            | Expr::MatchTemplate { value, .. } => self.projection(value, live),
            Expr::Array { items, .. } => {
                for item in items.iter_mut().rev() {
                    match item {
                        Element::Item(operand) | Element::Spread(operand) => {
                            self.retain(operand, live)
                        }
                    }
                }
            }
            Expr::Grow { base, args, ty, .. } => {
                for operand in args.iter_mut().rev() {
                    self.retain(operand, live);
                }
                if self.types.flat(*ty) {
                    self.read(base, live);
                } else {
                    self.retain(base, live);
                }
            }
            Expr::RecordUpdate {
                base, fields, ty, ..
            } => {
                for (_, operand) in fields.iter_mut().rev() {
                    self.retain(operand, live);
                }
                if self.types.flat(*ty) {
                    self.read(base, live);
                } else {
                    self.retain(base, live);
                }
            }
            Expr::Map { entries, .. } => {
                for (key, value) in entries.iter_mut().rev() {
                    self.retain(value, live);
                    self.retain(key, live);
                }
            }
            Expr::Interpolate { parts } => {
                for part in parts.iter_mut().rev() {
                    if let TextPart::Value { value, .. } = part {
                        self.read(value, live);
                    }
                }
            }
            Expr::Closure {
                function, captures, ..
            } => {
                work!(ANALYSIS, 1);
                let local_only = binding.is_some_and(|id| !self.other_uses[id.0 as usize]);
                *self.entries.ordinary_only.entry(*function).or_insert(true) &= local_only;
                for operand in captures.iter_mut().rev() {
                    self.retain(operand, live);
                }
            }
            Expr::Call(call) => self.call(call, live, false),
            Expr::Switch(switch) => {
                let mut blocks: Vec<&mut Block> =
                    switch.cases.iter_mut().map(|case| &mut case.body).collect();
                if let Some(default) = &mut switch.default {
                    blocks.push(default);
                }
                self.branches(blocks, live);
                self.read(&mut switch.on, live);
            }
            Expr::If {
                condition,
                then,
                otherwise,
                ..
            } => {
                self.branches(vec![then, otherwise], live);
                self.read(condition, live);
            }
            Expr::Block(block) => self.block(block, live),
            Expr::With(with) => {
                self.block(&mut with.body, live);
                self.routes(&mut with.setup_failure, live);
                for operand in with.args.iter_mut().rev() {
                    self.retain(operand, live);
                }
            }
            Expr::Catch(catch) => {
                let after = live.save(&mut self.continuations);
                self.region_live_out.insert(catch.region, after);
                live.include(&self.continuations, after);
                let outer = self.retain_result;
                self.retain_result = true;
                self.block(&mut catch.body, live);
                self.region_live_out.remove(&catch.region);
                live.resume(&mut self.continuations);
                self.retain_result = outer;
            }
            Expr::Check { args, .. } => {
                for operand in args.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
            Expr::Undecided { operation, .. } => self.expr(operation, live, None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Prov {
    Static,
    Depends(usize),
    Fresh,
    Unknown,
    Never,
}

impl Prov {
    fn allocation(independent: bool) -> Self {
        if independent {
            Self::Fresh
        } else {
            Self::Unknown
        }
    }

    fn join(self, other: Prov, demand: &mut Demand) -> Prov {
        match (self, other) {
            (Prov::Never, other) | (other, Prov::Never) => other,
            (Prov::Static, dependent @ (Prov::Static | Prov::Depends(_)))
            | (dependent @ Prov::Depends(_), Prov::Static) => dependent,
            (Prov::Depends(a), Prov::Depends(b)) => Prov::Depends(demand.either(a, b)),
            (Prov::Fresh, Prov::Fresh) => Prov::Fresh,
            _ => Prov::Unknown,
        }
    }
}

fn derive_ownership(
    function: &mut Function,
    types: &Properties,
    copies: &HashSet<FunctionId>,
    dependencies: &[Option<usize>],
    demand: &mut Demand,
    indirect_entry: bool,
) -> Vec<Prov> {
    let Function {
        params,
        captures,
        locals,
        body,
        ..
    } = function;
    let mut prov = vec![Prov::Static; locals.len()];
    for capture in captures.iter() {
        let decl = &mut locals[capture.0 as usize];
        decl.ownership = if types.scalar(decl.ty) {
            Ownership::Scalar
        } else {
            Ownership::Borrowed
        };
    }
    for param in params.iter() {
        let decl = &mut locals[param.0 as usize];
        if types.scalar(decl.ty) {
            decl.ownership = Ownership::Scalar;
        } else if decl.ownership == Ownership::Owned {
            prov[param.0 as usize] = Prov::Fresh;
        } else {
            decl.ownership = Ownership::Borrowed;
        }
    }
    if function.kind == FunctionKind::FunctionValue && indirect_entry {
        for id in params.iter().chain(captures.iter()) {
            if locals[id.0 as usize].ownership == Ownership::Borrowed {
                prov[id.0 as usize] = Prov::Unknown;
            }
        }
    }
    for (param, node) in params.iter().zip(dependencies) {
        if let Some(node) = node {
            prov[param.0 as usize] = Prov::Depends(*node);
        }
    }
    let mut deriver = Deriver {
        demand,
        locals,
        prov: &mut prov,
        types,
        copies,
    };
    deriver.block(body);
    prov
}

struct Deriver<'a> {
    demand: &'a mut Demand,
    copies: &'a HashSet<FunctionId>,
    locals: &'a mut Vec<LocalDecl>,
    prov: &'a mut Vec<Prov>,
    types: &'a Properties,
}

fn operand_prov(prov: &[Prov], operand: &Operand) -> Prov {
    match operand {
        Operand::Literal(_) | Operand::Constant(_) => Prov::Static,
        Operand::Local { local, last_use } => match prov[local.0 as usize] {
            Prov::Fresh if !*last_use => Prov::Unknown,
            other => other,
        },
    }
}

fn independent_base(prov: &[Prov], types: &Properties, base: &Operand, ty: TypeId) -> bool {
    match operand_prov(prov, base) {
        Prov::Fresh | Prov::Static | Prov::Depends(_) => true,
        Prov::Unknown | Prov::Never => types.flat(ty),
    }
}

fn standalone(prov: &[Prov], locals: &[LocalDecl], types: &Properties, value: &Operand) -> bool {
    match value {
        Operand::Local { local, .. } => {
            types.scalar(locals[local.0 as usize].ty)
                || matches!(prov[local.0 as usize], Prov::Static | Prov::Depends(_))
        }
        _ => true,
    }
}

fn transferable(prov: &[Prov], locals: &[LocalDecl], types: &Properties, value: &Operand) -> bool {
    standalone(prov, locals, types, value)
        || matches!(value, Operand::Local { last_use: true, .. }
            if operand_prov(prov, value) == Prov::Fresh)
}

impl Deriver<'_> {
    fn block(&mut self, block: &Block) -> Prov {
        work!(ANALYSIS, 1 + block.statements.len());
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    let provenance = self.expr(value);
                    self.prov[local.0 as usize] = provenance;
                    let decl = &mut self.locals[local.0 as usize];
                    decl.ownership = if self.types.scalar(decl.ty) {
                        Ownership::Scalar
                    } else if provenance == Prov::Fresh {
                        Ownership::Owned
                    } else {
                        Ownership::Borrowed
                    };
                }
                Stmt::Do { value, .. } => {
                    self.expr(value);
                }
            }
        }
        match &block.end {
            BlockEnd::Yield(expr)
                if matches!(expr.as_ref(), Expr::RecordUpdate { .. } | Expr::Grow { .. }) =>
            {
                Prov::Unknown
            }
            BlockEnd::Yield(expr) => self.expr(expr),
            _ => Prov::Never,
        }
    }

    fn independent_base(&self, base: &Operand, ty: TypeId) -> bool {
        independent_base(self.prov, self.types, base, ty)
    }

    fn standalone(&self, value: &Operand) -> bool {
        standalone(self.prov, self.locals, self.types, value)
    }

    fn transferable(&self, value: &Operand) -> bool {
        transferable(self.prov, self.locals, self.types, value)
    }

    fn expr(&mut self, expr: &Expr) -> Prov {
        match expr {
            Expr::Operand(operand) => {
                if self.standalone(operand) {
                    match operand_prov(self.prov, operand) {
                        p @ Prov::Depends(_) => p,
                        _ => Prov::Static,
                    }
                } else {
                    Prov::Unknown
                }
            }
            Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. } => {
                if let outside @ (Prov::Static | Prov::Depends(_)) = operand_prov(self.prov, value)
                {
                    outside
                } else {
                    Prov::Unknown
                }
            }
            Expr::Switch(switch) => {
                let mut result = Prov::Never;
                for case in &switch.cases {
                    result = result.join(self.block(&case.body), self.demand);
                }
                if let Some(default) = &switch.default {
                    result = result.join(self.block(default), self.demand);
                }
                result
            }
            Expr::If {
                then, otherwise, ..
            } => {
                let first = self.block(then);
                first.join(self.block(otherwise), self.demand)
            }
            Expr::Block(block) => self.block(block),
            Expr::With(with) => self.block(&with.body),
            Expr::Catch(catch) => {
                self.block(&catch.body);
                Prov::Unknown
            }
            Expr::Undecided { operation, .. } => self.expr(operation),
            Expr::Call(call) => Prov::allocation(
                matches!(call.callee, Callee::Function(id) if self.copies.contains(&id)),
            ),
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => {
                Prov::allocation(fields.iter().all(|v| self.transferable(v)))
            }
            Expr::Map { entries, .. } => Prov::allocation(
                entries
                    .iter()
                    .all(|(k, v)| self.transferable(k) && self.transferable(v)),
            ),
            Expr::Array { items, .. } => Prov::allocation(items.iter().all(|elem| match elem {
                Element::Item(v) => self.transferable(v),
                Element::Spread(_) => false,
            })),
            Expr::RecordUpdate {
                base, fields, ty, ..
            } => Prov::allocation(
                self.independent_base(base, *ty)
                    && fields.iter().all(|(_, v)| self.transferable(v)),
            ),
            Expr::Grow {
                base, args, ty, op, ..
            } => {
                let bytes = *op == GrowOp::Concat && self.types.strings[ty.0 as usize];
                Prov::allocation(
                    self.independent_base(base, *ty)
                        && (bytes || args.iter().all(|v| self.transferable(v))),
                )
            }
            Expr::Closure {
                captures, evidence, ..
            } => Prov::allocation(
                evidence.is_empty() && captures.iter().all(|v| self.transferable(v)),
            ),
            Expr::Interpolate { .. } | Expr::TimeField { .. } => Prov::Fresh,
            Expr::InjectUnion { .. }
            | Expr::MatchTemplate { .. }
            | Expr::Prim { .. }
            | Expr::Check { .. } => Prov::Unknown,
        }
    }
}

pub fn derive_consumes(function: &mut Function) {
    let Function { locals, body, .. } = function;
    consumes_block(locals, body);
}

fn consumes_block(locals: &[LocalDecl], block: &mut Block) {
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => consumes_expr(locals, value),
        }
    }
    match &mut block.end {
        BlockEnd::Yield(expr) => consumes_expr(locals, expr),
        BlockEnd::TailCall(_) | BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn consumes_base(locals: &[LocalDecl], base: &Operand) -> bool {
    matches!(
        base,
        Operand::Local { local, last_use: true }
            if locals[local.0 as usize].ownership == Ownership::Owned
    )
}

fn consumes_expr(locals: &[LocalDecl], expr: &mut Expr) {
    match expr {
        Expr::Grow { base, consumes, .. } | Expr::RecordUpdate { base, consumes, .. } => {
            *consumes = consumes_base(locals, base);
        }
        Expr::Switch(switch) => {
            for case in &mut switch.cases {
                consumes_block(locals, &mut case.body);
            }
            if let Some(default) = &mut switch.default {
                consumes_block(locals, default);
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            consumes_block(locals, then);
            consumes_block(locals, otherwise);
        }
        Expr::Block(block) => consumes_block(locals, block),
        Expr::With(with) => consumes_block(locals, &mut with.body),
        Expr::Catch(catch) => consumes_block(locals, &mut catch.body),
        Expr::Undecided { operation, .. } => consumes_expr(locals, operation),
        _ => {}
    }
}

#[derive(Clone, Copy)]
enum Origin {
    Parameter,
    Consuming(LocalId),
    Call(FunctionId),
    Other,
}

fn origins(function: &Function) -> HashMap<LocalId, Origin> {
    let mut map = HashMap::new();
    for param in &function.params {
        map.insert(*param, Origin::Parameter);
    }
    fn walk(block: &Block, map: &mut HashMap<LocalId, Origin>) {
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    let origin = match value {
                        Expr::Grow {
                            base: Operand::Local { local, .. },
                            consumes: true,
                            ..
                        }
                        | Expr::RecordUpdate {
                            base: Operand::Local { local, .. },
                            consumes: true,
                            ..
                        } => Origin::Consuming(*local),
                        Expr::Call(Call {
                            callee: Callee::Function(id),
                            ..
                        }) => Origin::Call(*id),
                        _ => Origin::Other,
                    };
                    map.insert(*local, origin);
                    walk_expr(value, map);
                }
                Stmt::Do { value, .. } => walk_expr(value, map),
            }
        }
        if let BlockEnd::Yield(expr) = &block.end {
            walk_expr(expr, map);
        }
    }
    fn walk_expr(expr: &Expr, map: &mut HashMap<LocalId, Origin>) {
        match expr {
            Expr::Switch(switch) => {
                for case in &switch.cases {
                    walk(&case.body, map);
                }
                if let Some(default) = &switch.default {
                    walk(default, map);
                }
            }
            Expr::If {
                then, otherwise, ..
            } => {
                walk(then, map);
                walk(otherwise, map);
            }
            Expr::Block(block) => walk(block, map),
            Expr::With(with) => walk(&with.body, map),
            Expr::Catch(catch) => walk(&catch.body, map),
            Expr::Undecided { operation, .. } => walk_expr(operation, map),
            _ => {}
        }
    }
    walk(&function.body, &mut map);
    map
}

fn literal_is_scalar(literal: &crate::Literal) -> bool {
    match literal {
        crate::Literal::Bool(_)
        | crate::Literal::Int(_)
        | crate::Literal::Float(_)
        | crate::Literal::Decimal(_)
        | crate::Literal::Unit => true,
        crate::Literal::String(_) => false,
        crate::Literal::Time(value) => !matches!(
            value,
            tero_base::TimeValue::ZonedDateTime { .. } | tero_base::TimeValue::TimeZone(_)
        ),
    }
}

fn each_tail_call(block: &mut Block, visit: &mut dyn FnMut(&mut TailCall, &mut Vec<Stmt>)) {
    work!(ANALYSIS, 1);
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => each_tail_call_expr(value, visit),
        }
    }
    match &mut block.end {
        BlockEnd::Yield(expr) => each_tail_call_expr(expr, visit),
        BlockEnd::TailCall(tail) => visit(tail, &mut block.statements),
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn each_tail_call_expr(expr: &mut Expr, visit: &mut dyn FnMut(&mut TailCall, &mut Vec<Stmt>)) {
    match expr {
        Expr::Switch(switch) => {
            for case in &mut switch.cases {
                each_tail_call(&mut case.body, visit);
            }
            if let Some(default) = &mut switch.default {
                each_tail_call(default, visit);
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            each_tail_call(then, visit);
            each_tail_call(otherwise, visit);
        }
        Expr::Block(block) => each_tail_call(block, visit),
        Expr::With(with) => each_tail_call(&mut with.body, visit),
        Expr::Catch(catch) => each_tail_call(&mut catch.body, visit),
        Expr::Undecided { operation, .. } => each_tail_call_expr(operation, visit),
        _ => {}
    }
}

pub fn assign_tail_groups(functions: &mut [Function]) {
    group_calls(functions);
}

#[derive(Default)]
struct IndirectEntries {
    signatures: HashSet<(TypeId, usize)>,
    ordinary_only: HashMap<FunctionId, bool>,
    mappers: HashSet<FunctionId>,
}

impl IndirectEntries {
    fn accepts(&self, index: usize, function: &Function) -> bool {
        self.signatures
            .contains(&(function.result, function.params.len()))
            && self.ordinary_only.get(&FunctionId(index as u32)) != Some(&true)
    }
}

fn group_calls(functions: &mut [Function]) -> IndirectEntries {
    let mut entries = IndirectEntries::default();
    let count = functions.len();
    let mut parent: Vec<usize> = (0..count).collect();
    fn find(parent: &mut [usize], node: usize) -> usize {
        let mut root = node;
        while parent[root] != root {
            root = parent[root];
        }
        let mut current = node;
        while parent[current] != root {
            let next = parent[current];
            parent[current] = root;
            current = next;
        }
        root
    }
    let mut indirect = HashMap::new();
    let mut in_edge = vec![false; count];
    for index in 0..count {
        let mut targets = Vec::new();
        each_tail_call(
            &mut functions[index].body,
            &mut |tail, _| match tail.call.callee {
                Callee::Function(target) => targets.push(target.0 as usize),
                Callee::Closure(_) => {
                    entries
                        .signatures
                        .insert((tail.call.result, tail.call.args.len()));
                    targets.push(*indirect.entry(tail.call.result).or_insert(index))
                }
                _ => {}
            },
        );
        for target in targets {
            in_edge[index] = true;
            in_edge[target] = true;
            let a = find(&mut parent, index);
            let b = find(&mut parent, target);
            if a != b {
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    for (index, function) in functions.iter().enumerate() {
        if function.kind == FunctionKind::FunctionValue
            && let Some(&caller) = indirect.get(&function.result)
        {
            in_edge[index] = true;
            let a = find(&mut parent, caller);
            let b = find(&mut parent, index);
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut numbers: HashMap<usize, u32> = HashMap::new();
    for index in 0..count {
        if !in_edge[index] {
            functions[index].tail_group = None;
            continue;
        }
        let root = find(&mut parent, index);
        let next = numbers.len() as u32;
        let number = *numbers.entry(root).or_insert(next);
        functions[index].tail_group = Some(number);
    }
    entries
}

pub fn for_each_call(block: &mut Block, visit: &mut dyn FnMut(&mut crate::Call)) {
    fn expr(expression: &mut Expr, visit: &mut dyn FnMut(&mut crate::Call)) {
        match expression {
            Expr::Call(call) => visit(call),
            Expr::Switch(switch) => {
                for case in &mut switch.cases {
                    for_each_call(&mut case.body, visit);
                }
                if let Some(default) = &mut switch.default {
                    for_each_call(default, visit);
                }
            }
            Expr::If {
                then, otherwise, ..
            } => {
                for_each_call(then, visit);
                for_each_call(otherwise, visit);
            }
            Expr::Block(block) => for_each_call(block, visit),
            Expr::With(with) => for_each_call(&mut with.body, visit),
            Expr::Catch(catch) => for_each_call(&mut catch.body, visit),
            Expr::Undecided { operation, .. } => expr(operation, visit),
            _ => {}
        }
    }
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => expr(value, visit),
        }
    }
    match &mut block.end {
        BlockEnd::Yield(value) => expr(value, visit),
        BlockEnd::TailCall(tail) => visit(&mut tail.call),
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn arg_mode(
    locals: &[LocalDecl],
    prov: &[Prov],
    constant_scalars: &[bool],
    origins_of: &HashMap<LocalId, Origin>,
    occurrences: &HashMap<LocalId, usize>,
    argument: &Operand,
) -> Option<ArgMode> {
    work!(ANALYSIS, 1);
    match argument {
        Operand::Literal(literal) => Some(if literal_is_scalar(literal) {
            ArgMode::Scalar
        } else {
            ArgMode::Borrowed
        }),
        Operand::Constant(constant) => Some(if constant_scalars[constant.0 as usize] {
            ArgMode::Scalar
        } else {
            ArgMode::Borrowed
        }),
        Operand::Local { local, .. } => {
            let decl = &locals[local.0 as usize];
            if decl.ownership == Ownership::Scalar {
                return Some(ArgMode::Scalar);
            }
            if matches!(
                argument,
                Operand::Local {
                    last_use: false,
                    ..
                }
            ) && decl.ownership == Ownership::Owned
                && matches!(origins_of.get(local), Some(Origin::Parameter))
                && occurrences.get(local) == Some(&1)
            {
                return Some(ArgMode::OwnedPassThrough);
            }
            match operand_prov(prov, argument) {
                Prov::Static => Some(ArgMode::Borrowed),
                Prov::Depends(_) => unreachable!(),
                Prov::Fresh => Some(match origins_of.get(local) {
                    Some(Origin::Parameter) => ArgMode::OwnedPassThrough,
                    Some(Origin::Consuming(base)) => ArgMode::Reuses(*base),
                    _ => ArgMode::Fresh,
                }),
                Prov::Unknown | Prov::Never => None,
            }
        }
    }
}

pub fn mode_fits(mode: ArgMode, owned_parameter: bool) -> bool {
    match mode {
        ArgMode::Scalar => true,
        ArgMode::Borrowed => !owned_parameter,
        ArgMode::OwnedPassThrough | ArgMode::Fresh | ArgMode::Reuses(_) => owned_parameter,
    }
}

fn accepts_tail_calls(function: &Function) -> bool {
    matches!(function.kind, FunctionKind::Declared)
}

fn constant_scalars(types: &Properties, constants: &[Constant]) -> Vec<bool> {
    constants
        .iter()
        .map(|constant| types.scalar(constant.ty))
        .collect()
}

#[derive(Clone, Copy)]
enum CopySite {
    Argument(usize),
    Capture(usize, usize),
    Element(usize, usize),
}

impl CopySite {
    fn operand(self, tail: &mut TailCall) -> &mut Operand {
        match self {
            Self::Argument(i) => &mut tail.call.args[i],
            Self::Capture(route, i) => {
                let FailAction::Map { captures, .. } = &mut tail.call.on_failure[route].action
                else {
                    unreachable!()
                };
                &mut captures[i]
            }
            Self::Element(..) => unreachable!(),
        }
    }
}

fn element_operands(expr: &mut Expr) -> Vec<&mut Operand> {
    match expr {
        Expr::Record { fields, .. }
        | Expr::Variant { fields, .. }
        | Expr::Set { items: fields, .. }
        | Expr::Grow { args: fields, .. }
        | Expr::Closure {
            captures: fields, ..
        } => fields.iter_mut().collect(),
        Expr::Map { entries, .. } => entries.iter_mut().flat_map(|(k, v)| [k, v]).collect(),
        Expr::Array { items, .. } => items
            .iter_mut()
            .map(|(Element::Item(v) | Element::Spread(v))| v)
            .collect(),
        Expr::RecordUpdate { fields, .. } => fields.iter_mut().map(|(_, v)| v).collect(),
        _ => Vec::new(),
    }
}

struct Elements<'a> {
    prov: &'a [Prov],
    locals: &'a [LocalDecl],
    types: &'a Properties,
}

impl Elements<'_> {
    fn copies(
        &self,
        statements: &[Stmt],
        local: LocalId,
        sites: &mut Vec<(CopySite, TypeId)>,
    ) -> bool {
        work!(ANALYSIS, 1);
        let Some(index) = statements
            .iter()
            .position(|s| matches!(s, Stmt::Let { local: l, .. } if *l == local))
        else {
            return false;
        };
        let Stmt::Let { value, .. } = &statements[index] else {
            return false;
        };
        let operands: Vec<&Operand> = match value {
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => fields.iter().collect(),
            Expr::Map { entries, .. } => entries.iter().flat_map(|(k, v)| [k, v]).collect(),
            Expr::Array { items, .. } => {
                let mut operands = Vec::new();
                for item in items {
                    match item {
                        Element::Item(v) => operands.push(v),
                        Element::Spread(_) => return false,
                    }
                }
                operands
            }
            Expr::Closure {
                captures, evidence, ..
            } if evidence.is_empty() => captures.iter().collect(),
            Expr::Grow {
                base, args, ty, op, ..
            } if independent_base(self.prov, self.types, base, *ty)
                && !(*op == GrowOp::Concat && self.types.strings[ty.0 as usize]) =>
            {
                args.iter().collect()
            }
            Expr::RecordUpdate {
                base, fields, ty, ..
            } if independent_base(self.prov, self.types, base, *ty) => {
                fields.iter().map(|(_, v)| v).collect()
            }
            _ => return false,
        };
        let start = sites.len();
        for (position, operand) in operands.into_iter().enumerate() {
            if transferable(self.prov, self.locals, self.types, operand) {
                continue;
            }
            let Operand::Local {
                local: inner,
                last_use,
            } = operand
            else {
                continue;
            };
            if *last_use && self.copies(&statements[..index], *inner, sites) {
                continue;
            }
            sites.push((
                CopySite::Element(index, position),
                self.locals[inner.0 as usize].ty,
            ));
        }
        sites.len() > start
    }
}

struct TailArguments {
    capture_copies: Vec<(CopySite, TypeId)>,
    element_copies: Vec<Option<Vec<(CopySite, TypeId)>>>,
    target: FunctionId,
    modes: Vec<Option<ArgMode>>,
}

fn tail_arguments(
    function: &mut Function,
    scalars: &[bool],
    types: &Properties,
    copies: &HashSet<FunctionId>,
    indirect_entry: bool,
    transfers: &HashMap<(TypeId, usize), usize>,
) -> Vec<TailArguments> {
    work!(ANALYSIS, function.locals.len() + 1);
    let prov = derive_ownership(
        function,
        types,
        copies,
        &[],
        &mut Demand::default(),
        indirect_entry,
    );
    derive_consumes(function);
    let origins_of = origins(function);
    let mut found = Vec::new();
    let locals = &function.locals;
    each_tail_call(&mut function.body, &mut |tail, statements| {
        if matches!(tail.call.callee, Callee::Closure(_)) {
            tail.arg_modes.clear();
            let arity = tail.call.args.len();
            if let Some(&position) = transfers.get(&(tail.call.result, arity)) {
                tail.arg_modes.resize(arity, ArgMode::Scalar);
                tail.arg_modes[position] = ArgMode::OwnedPassThrough;
            }
            return;
        }
        let elements = Elements {
            prov: &prov,
            locals,
            types,
        };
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
        let modes: Vec<Option<ArgMode>> = tail
            .call
            .args
            .iter()
            .map(|argument| arg_mode(locals, &prov, scalars, &origins_of, &occurrences, argument))
            .collect();
        tail.arg_modes = modes
            .iter()
            .copied()
            .collect::<Option<_>>()
            .unwrap_or_default();
        if let Callee::Function(target) = &tail.call.callee {
            let mut capture_copies = Vec::new();
            for (route, failure) in tail.call.on_failure.iter().enumerate() {
                let FailAction::Map { captures, .. } = &failure.action else {
                    continue;
                };
                for (i, capture) in captures.iter().enumerate() {
                    let Operand::Local { local, last_use } = capture else {
                        continue;
                    };
                    let outside = locals[local.0 as usize].ownership == Ownership::Scalar
                        || prov[local.0 as usize] == Prov::Static;
                    let copied = *last_use
                        && matches!(origins_of.get(local), Some(Origin::Call(id)) if copies.contains(id));
                    if !outside && !copied {
                        capture_copies
                            .push((CopySite::Capture(route, i), locals[local.0 as usize].ty));
                    }
                }
            }
            let element_copies = tail
                .call
                .args
                .iter()
                .zip(&modes)
                .map(|(argument, mode)| match (argument, mode) {
                    (Operand::Local { local, .. }, None) => {
                        let mut sites = Vec::new();
                        (elements.copies(statements, *local, &mut sites) && sites.len() == 1)
                            .then_some(sites)
                    }
                    _ => None,
                })
                .collect();
            found.push(TailArguments {
                capture_copies,
                element_copies,
                target: *target,
                modes,
            });
        }
    });
    found
}

pub fn finalize_ownership(
    functions: &mut Vec<Function>,
    types: &[TypeDef],
    constants: &[Constant],
) {
    let props = Properties::new(types);
    let scalars = constant_scalars(&props, constants);
    loop {
        settle_ownership(functions, types, &scalars, &props);
        if !consume_strings(functions, types) {
            break;
        }
    }
    let copies: HashSet<_> = functions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.instance.source == "$copy")
        .map(|(i, _)| FunctionId(i as u32))
        .collect();
    for function in functions.iter_mut() {
        frontier::assign_frontiers(function, types, &props, &copies);
    }
}

type CopyPlan = Vec<Vec<(CopySite, TypeId)>>;

fn copy_plans(
    functions: &mut [Function],
    types: &[TypeDef],
    props: &Properties,
    scalars: &[bool],
) -> Vec<CopyPlan> {
    let copies: HashSet<_> = functions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.instance.source == "$copy")
        .map(|(i, _)| FunctionId(i as u32))
        .collect();
    let mut entries = group_calls(functions);
    for function in functions.iter_mut() {
        mark_uses(function, props, &copies, &mut entries);
    }
    parameters::assign(functions, props, &copies, &entries);
    let transfers = parameters::transfers(functions, types, props, &entries);
    let mut needs_copy = Vec::with_capacity(functions.len());
    for index in 0..functions.len() {
        let indirect_entry = entries.accepts(index, &functions[index]);
        let found = tail_arguments(
            &mut functions[index],
            scalars,
            props,
            &copies,
            indirect_entry,
            &transfers,
        );
        let mut per_call = Vec::new();
        for call in found {
            let target = &functions[call.target.0 as usize];
            let mut sites = call.capture_copies;
            for (position, (mode, param)) in call.modes.iter().zip(&target.params).enumerate() {
                let ownership = target.locals[param.0 as usize].ownership;
                if ownership == Ownership::Owned
                    && let Some(elements) = &call.element_copies[position]
                {
                    sites.extend(elements.iter().copied());
                } else if ownership != Ownership::Scalar
                    && (mode.is_none()
                        || (*mode == Some(ArgMode::Borrowed) && ownership == Ownership::Owned))
                {
                    sites.push((
                        CopySite::Argument(position),
                        target.locals[param.0 as usize].ty,
                    ));
                }
            }
            per_call.push(sites);
        }
        needs_copy.push(per_call);
    }
    needs_copy
}

fn settle_ownership(
    functions: &mut Vec<Function>,
    types: &[TypeDef],
    scalars: &[bool],
    props: &Properties,
) {
    loop {
        let needs_copy = copy_plans(functions, types, props, scalars);
        if needs_copy.iter().flatten().all(|copies| copies.is_empty()) {
            break;
        }
        insert_copies(functions, types, &needs_copy);
    }
}

fn copy_function(ty: TypeId, types: &[TypeDef], span: tero_base::Span) -> Function {
    let function_typed = usize::from(matches!(
        types[ty.0 as usize].kind,
        TypeKind::Function { .. }
    ));
    Function {
        name: format!("copy<{}>", types[ty.0 as usize].name),
        instance: InstanceKey {
            source: "$copy".to_string(),
            definition: None,
            type_args: vec![ty],
            callback_suspends: vec![true; function_typed],
        },
        kind: FunctionKind::Declared,
        span,
        params: vec![LocalId(0)],
        captures: Vec::new(),
        evidence: Vec::new(),
        result: ty,
        fails: Vec::new(),
        suspends: false,
        tail_group: None,
        locals: vec![LocalDecl {
            name: "value".to_string(),
            ty,
            ownership: Ownership::Borrowed,
            span,
        }],
        body: Block {
            scope: ScopeKind::Source,
            statements: Vec::new(),
            end: BlockEnd::Yield(Box::new(Expr::Operand(Operand::Local {
                local: LocalId(0),
                last_use: true,
            }))),
            span,
        },
    }
}

fn insert_copies(functions: &mut Vec<Function>, types: &[TypeDef], plans: &[CopyPlan]) {
    let mut copy_ids: HashMap<TypeId, FunctionId> = HashMap::new();
    for (index, function) in functions.iter().enumerate() {
        if function.instance.source == "$copy" {
            copy_ids.insert(function.instance.type_args[0], FunctionId(index as u32));
        }
    }
    let mut added = Vec::new();
    let offset = functions.len();
    for (function, calls) in functions.iter_mut().zip(plans) {
        let mut plan = calls.iter();
        let Function { locals, body, .. } = function;
        each_tail_call(body, &mut |tail, statements| {
            if matches!(tail.call.callee, Callee::Closure(_)) {
                return;
            }
            let span = tail.call.span;
            let mut copy = |ty: TypeId, argument: Operand, locals: &mut Vec<LocalDecl>| {
                let function = *copy_ids.entry(ty).or_insert_with(|| {
                    let id = FunctionId((offset + added.len()) as u32);
                    added.push(copy_function(ty, types, span));
                    id
                });
                let local = LocalId(locals.len() as u32);
                locals.push(LocalDecl {
                    name: "_copy".to_string(),
                    ty,
                    ownership: Ownership::Owned,
                    span,
                });
                let statement = Stmt::Let {
                    local,
                    value: Expr::Call(Call {
                        callee: Callee::Function(function),
                        args: vec![argument],
                        evidence: Vec::new(),
                        type_args: Vec::new(),
                        result: ty,
                        on_failure: Vec::new(),
                        suspends: false,
                        defects: Vec::new(),
                        span,
                    }),
                    span,
                };
                (
                    statement,
                    Operand::Local {
                        local,
                        last_use: false,
                    },
                )
            };
            let mut elements = Vec::new();
            for &(site, ty) in plan.next().unwrap() {
                if let CopySite::Element(index, position) = site {
                    elements.push((index, position, ty));
                    continue;
                }
                let (statement, copied) = copy(ty, site.operand(tail).clone(), locals);
                statements.push(statement);
                *site.operand(tail) = copied;
            }
            elements.sort_by_key(|&(index, position, _)| std::cmp::Reverse((index, position)));
            elements.dedup_by_key(|&mut (index, position, _)| (index, position));
            let mut pending = elements.into_iter().peekable();
            while let Some((index, position, ty)) = pending.next() {
                let mut copies = Vec::new();
                let mut next = Some((position, ty));
                while let Some((position, ty)) = next {
                    let Stmt::Let { value, .. } = &mut statements[index] else {
                        unreachable!()
                    };
                    let operand = element_operands(value).swap_remove(position);
                    let (statement, copied) = copy(ty, operand.clone(), locals);
                    *operand = copied;
                    copies.push(statement);
                    next = pending
                        .next_if(|&(at, _, _)| at == index)
                        .map(|(_, position, ty)| (position, ty));
                }
                statements.splice(index..index, copies);
            }
        });
    }
    functions.extend(added);
}

pub fn rederive(program: &mut crate::Program) -> Vec<String> {
    let props = Properties::new(&program.types);
    let scalars = constant_scalars(&props, &program.constants);
    let plans = copy_plans(&mut program.functions, &program.types, &props, &scalars);
    let mut problems = Vec::new();
    for (function, plan) in program.functions.iter().zip(plans) {
        for sites in plan {
            if !sites.is_empty() {
                problems.push(format!(
                    "{}: a tail call passes a value whose ownership cannot be proven",
                    function.name
                ));
            }
        }
    }
    problems
}

fn consume_strings(functions: &mut [Function], types: &[TypeDef]) -> bool {
    let mut changed = false;
    for function in functions.iter_mut() {
        let Function { locals, body, .. } = function;
        changed |= concat_block(locals, types, body);
    }
    changed
}

fn concat_block(locals: &mut Vec<LocalDecl>, types: &[TypeDef], block: &mut Block) -> bool {
    let mut changed = false;
    let mut insertions = Vec::new();
    for (index, stmt) in block.statements.iter_mut().enumerate() {
        let (value, span) = match stmt {
            Stmt::Let { value, span, .. } => (value, Some(*span)),
            Stmt::Do { value, .. } => (value, None),
        };
        changed |= concat_expr(locals, types, value);
        if let Some(span) = span {
            changed |= concat_interpolation(locals, types, value, span, &mut insertions, index);
        }
    }
    if let BlockEnd::Yield(expr) = &mut block.end {
        changed |= concat_expr(locals, types, expr);
        changed |= concat_interpolation(
            locals,
            types,
            expr,
            block.span,
            &mut insertions,
            block.statements.len(),
        );
    }
    if !insertions.is_empty() {
        let mut statements = Vec::with_capacity(block.statements.len() + insertions.len());
        let mut pending = insertions.into_iter().peekable();
        for (i, stmt) in block.statements.drain(..).enumerate() {
            while pending.peek().is_some_and(|(at, _)| *at == i) {
                statements.push(pending.next().unwrap().1);
            }
            statements.push(stmt);
        }
        statements.extend(pending.map(|(_, stmt)| stmt));
        block.statements = statements;
    }
    changed
}

fn concat_expr(locals: &mut Vec<LocalDecl>, types: &[TypeDef], expr: &mut Expr) -> bool {
    match expr {
        Expr::Switch(switch) => {
            let mut changed = false;
            for case in &mut switch.cases {
                changed |= concat_block(locals, types, &mut case.body);
            }
            if let Some(default) = &mut switch.default {
                changed |= concat_block(locals, types, default);
            }
            changed
        }
        Expr::If {
            then, otherwise, ..
        } => {
            let first = concat_block(locals, types, then);
            concat_block(locals, types, otherwise) | first
        }
        Expr::Block(block) => concat_block(locals, types, block),
        Expr::With(with) => concat_block(locals, types, &mut with.body),
        Expr::Catch(catch) => concat_block(locals, types, &mut catch.body),
        Expr::Undecided { operation, .. } => concat_expr(locals, types, operation),
        _ => false,
    }
}

fn concat_interpolation(
    locals: &mut Vec<LocalDecl>,
    types: &[TypeDef],
    expr: &mut Expr,
    span: tero_base::Span,
    insertions: &mut Vec<(usize, Stmt)>,
    index: usize,
) -> bool {
    let Expr::Interpolate { parts } = expr else {
        return false;
    };
    let mut rest = parts.as_slice();
    let mut bases = Vec::new();
    while let [
        TextPart::Value {
            value:
                base @ Operand::Local {
                    local,
                    last_use: true,
                },
            ty,
        },
        next @ ..,
    ] = rest
    {
        let decl = &locals[local.0 as usize];
        if next.is_empty()
            || !is_string(types, *ty)
            || !is_string(types, decl.ty)
            || decl.ownership != Ownership::Owned
        {
            break;
        }
        bases.push((base.clone(), *ty));
        rest = next;
    }
    if bases.is_empty() {
        return false;
    }
    let mut temporary = |value, ty| {
        let local = LocalId(locals.len() as u32);
        locals.push(LocalDecl {
            name: "_text".to_string(),
            ty,
            ownership: Ownership::Owned,
            span,
        });
        insertions.push((index, Stmt::Let { local, value, span }));
        Operand::Local {
            local,
            last_use: true,
        }
    };
    let mut suffix = match rest {
        [TextPart::Text(text)] => Operand::Literal(Literal::String(text.clone())),
        [TextPart::Value { value, ty }] if is_string(types, *ty) => value.clone(),
        _ => temporary(
            Expr::Interpolate {
                parts: rest.to_vec(),
            },
            bases.last().unwrap().1,
        ),
    };
    while let Some((base, ty)) = bases.pop() {
        let grow = Expr::Grow {
            op: GrowOp::Concat,
            ty,
            base,
            args: vec![suffix],
            consumes: true,
        };
        if bases.is_empty() {
            *expr = grow;
            return true;
        }
        suffix = temporary(grow, ty);
    }
    unreachable!()
}
