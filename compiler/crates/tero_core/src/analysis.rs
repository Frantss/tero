use std::collections::{HashMap, HashSet};

use crate::{
    ArgMode, Block, BlockEnd, Call, Callee, Constant, Element, Expr, FailAction, FailExit,
    Function, FunctionId, FunctionKind, GrowOp, InstanceKey, Literal, LocalDecl, LocalId, Operand,
    Ownership, RegionId, ScopeKind, Stmt, TailCall, TextPart, TimeKind, TypeDef, TypeId, TypeKind,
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

pub(crate) fn flat(types: &[TypeDef], ty: TypeId) -> bool {
    match &types[ty.0 as usize].kind {
        TypeKind::Record { fields } => fields.iter().all(|f| is_scalar_type(types, f.ty)),
        TypeKind::Array(item) | TypeKind::Set(item) => is_scalar_type(types, *item),
        TypeKind::Map(k, v) => is_scalar_type(types, *k) && is_scalar_type(types, *v),
        TypeKind::String => true,
        _ => false,
    }
}

fn holds_effects(types: &[TypeDef], ty: TypeId, seen: &mut HashSet<TypeId>) -> bool {
    if !seen.insert(ty) {
        return false;
    }
    match &types[ty.0 as usize].kind {
        TypeKind::Function { .. } | TypeKind::Address(_) => true,
        TypeKind::Record { fields } => fields.iter().any(|f| holds_effects(types, f.ty, seen)),
        TypeKind::Sum { variants } => variants
            .iter()
            .any(|v| v.fields.iter().any(|f| holds_effects(types, f.ty, seen))),
        TypeKind::Union { members } => members.iter().any(|m| holds_effects(types, *m, seen)),
        TypeKind::Array(item) | TypeKind::Set(item) => holds_effects(types, *item, seen),
        TypeKind::Map(key, value) => {
            holds_effects(types, *key, seen) || holds_effects(types, *value, seen)
        }
        _ => false,
    }
}

fn is_string(types: &[TypeDef], ty: TypeId) -> bool {
    matches!(types[ty.0 as usize].kind, TypeKind::String)
}

pub fn recompute_last_use(function: &mut Function, types: &[TypeDef]) {
    mark_uses(function, types, &HashSet::new());
}

fn mark_uses(function: &mut Function, types: &[TypeDef], copies: &HashSet<FunctionId>) {
    let mut analysis = LastUse {
        region_live_out: HashMap::new(),
        pinned: HashSet::new(),
        types,
        locals: &function.locals,
        copies,
        retain_result: false,
    };
    analysis.block(&mut function.body, &mut HashSet::new());
    if !analysis.pinned.is_empty() {
        analysis.block(&mut function.body, &mut HashSet::new());
    }
}

struct LastUse<'a> {
    region_live_out: HashMap<RegionId, HashSet<LocalId>>,
    pinned: HashSet<LocalId>,
    types: &'a [TypeDef],
    locals: &'a [LocalDecl],
    copies: &'a HashSet<FunctionId>,
    retain_result: bool,
}

impl LastUse<'_> {
    fn read(&self, operand: &mut Operand, live: &mut HashSet<LocalId>) {
        if let Operand::Local { local, last_use } = operand {
            *last_use = live.insert(*local) && !self.pinned.contains(local);
        }
    }

    fn retain(&mut self, operand: &mut Operand, live: &mut HashSet<LocalId>) {
        self.read(operand, live);
        if let Operand::Local {
            local,
            last_use: false,
        } = operand
            && !is_scalar_type(self.types, self.locals[local.0 as usize].ty)
        {
            self.pinned.insert(*local);
        }
    }

    fn projection(&mut self, operand: &mut Operand, live: &mut HashSet<LocalId>) {
        if self.retain_result {
            self.retain(operand, live);
        } else {
            self.read(operand, live);
        }
    }

    fn block(&mut self, block: &mut Block, live: &mut HashSet<LocalId>) {
        match &mut block.end {
            BlockEnd::Yield(expr) => self.expr(expr, live),
            BlockEnd::TailCall(tail) => {
                live.clear();
                self.call(&mut tail.call, live, true);
            }
            BlockEnd::Fail { value, exit, .. } => {
                live.clear();
                if let FailExit::Catch(region) = exit
                    && let Some(after) = self.region_live_out.get(region)
                {
                    live.extend(after.iter().copied());
                }
                self.retain(value, live);
            }
            BlockEnd::Unreachable(_) => live.clear(),
        }
        let outer = self.retain_result;
        for statement in block.statements.iter_mut().rev() {
            self.retain_result = match statement {
                Stmt::Let { local, .. } => {
                    !is_scalar_type(self.types, self.locals[local.0 as usize].ty)
                }
                Stmt::Do { .. } => false,
            };
            match statement {
                Stmt::Let { value, .. } | Stmt::Do { value, .. } => self.expr(value, live),
            }
        }
        self.retain_result = outer;
    }

    fn branches(&mut self, blocks: Vec<&mut Block>, live: &mut HashSet<LocalId>) {
        let after = live.clone();
        let mut union = HashSet::new();
        for block in blocks {
            let mut branch_live = after.clone();
            self.block(block, &mut branch_live);
            union.extend(branch_live);
        }
        *live = union;
    }

    fn routes(&mut self, routes: &mut [crate::FailRoute], live: &mut HashSet<LocalId>) {
        for route in routes.iter() {
            let exit = match &route.action {
                FailAction::Exit(exit) => exit,
                FailAction::Map { exit, .. } => exit,
            };
            if let FailExit::Catch(region) = exit
                && let Some(after) = self.region_live_out.get(region)
            {
                live.extend(after.iter().copied());
            }
        }
        for route in routes.iter_mut().rev() {
            if let FailAction::Map { captures, .. } = &mut route.action {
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
            && is_scalar_type(self.types, call.result)
            && call.args.iter().all(|argument| match argument {
                Operand::Local { local, .. } => !holds_effects(
                    self.types,
                    self.locals[local.0 as usize].ty,
                    &mut HashSet::new(),
                ),
                _ => true,
            })
    }

    fn call(&mut self, call: &mut crate::Call, live: &mut HashSet<LocalId>, tail: bool) {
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
            self.retain(operand, live);
        }
    }

    fn expr(&mut self, expr: &mut Expr, live: &mut HashSet<LocalId>) {
        match expr {
            Expr::Operand(operand) => self.projection(operand, live),
            Expr::Prim { args, .. } => {
                for operand in args.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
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
                if flat(self.types, *ty) {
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
                if flat(self.types, *ty) {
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
            Expr::Closure { captures, .. } => {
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
                self.region_live_out.insert(catch.region, live.clone());
                let outer = self.retain_result;
                self.retain_result = true;
                self.block(&mut catch.body, live);
                self.retain_result = outer;
            }
            Expr::Check { args, .. } => {
                for operand in args.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
            Expr::Undecided { operation, .. } => self.expr(operation, live),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Prov {
    Static,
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

    fn join(self, other: Prov) -> Prov {
        match (self, other) {
            (Prov::Never, other) | (other, Prov::Never) => other,
            (Prov::Static, Prov::Static) => Prov::Static,
            (Prov::Fresh, Prov::Fresh) => Prov::Fresh,
            _ => Prov::Unknown,
        }
    }
}

fn derive_ownership(
    function: &mut Function,
    types: &[TypeDef],
    copies: &HashSet<FunctionId>,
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
        decl.ownership = if is_scalar_type(types, decl.ty) {
            Ownership::Scalar
        } else {
            Ownership::Borrowed
        };
    }
    for param in params.iter() {
        let decl = &mut locals[param.0 as usize];
        if is_scalar_type(types, decl.ty) {
            decl.ownership = Ownership::Scalar;
        } else if decl.ownership == Ownership::Owned {
            prov[param.0 as usize] = Prov::Fresh;
        } else {
            decl.ownership = Ownership::Borrowed;
        }
    }
    let mut deriver = Deriver {
        locals,
        prov: &mut prov,
        types,
        copies,
    };
    deriver.block(body);
    prov
}

struct Deriver<'a> {
    copies: &'a HashSet<FunctionId>,
    locals: &'a mut Vec<LocalDecl>,
    prov: &'a mut Vec<Prov>,
    types: &'a [TypeDef],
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

impl Deriver<'_> {
    fn block(&mut self, block: &Block) -> Prov {
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    let provenance = self.expr(value);
                    self.prov[local.0 as usize] = provenance;
                    let decl = &mut self.locals[local.0 as usize];
                    decl.ownership = if is_scalar_type(self.types, decl.ty) {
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
        match operand_prov(self.prov, base) {
            Prov::Fresh | Prov::Static => true,
            Prov::Unknown | Prov::Never => flat(self.types, ty),
        }
    }

    fn standalone(&self, value: &Operand) -> bool {
        match value {
            Operand::Local { local, .. } => {
                is_scalar_type(self.types, self.locals[local.0 as usize].ty)
                    || self.prov[local.0 as usize] == Prov::Static
            }
            _ => true,
        }
    }

    fn expr(&mut self, expr: &Expr) -> Prov {
        match expr {
            Expr::Operand(operand) => {
                if self.standalone(operand) {
                    Prov::Static
                } else {
                    Prov::Unknown
                }
            }
            Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. } => {
                if operand_prov(self.prov, value) == Prov::Static {
                    Prov::Static
                } else {
                    Prov::Unknown
                }
            }
            Expr::Switch(switch) => {
                let mut result = Prov::Never;
                for case in &switch.cases {
                    result = result.join(self.block(&case.body));
                }
                if let Some(default) = &switch.default {
                    result = result.join(self.block(default));
                }
                result
            }
            Expr::If {
                then, otherwise, ..
            } => {
                let first = self.block(then);
                first.join(self.block(otherwise))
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
                Prov::allocation(fields.iter().all(|v| self.standalone(v)))
            }
            Expr::Map { entries, .. } => Prov::allocation(
                entries
                    .iter()
                    .all(|(k, v)| self.standalone(k) && self.standalone(v)),
            ),
            Expr::Array { items, .. } => Prov::allocation(items.iter().all(|elem| match elem {
                Element::Item(v) => self.standalone(v),
                Element::Spread(_) => false,
            })),
            Expr::RecordUpdate {
                base, fields, ty, ..
            } => Prov::allocation(
                self.independent_base(base, *ty) && fields.iter().all(|(_, v)| self.standalone(v)),
            ),
            Expr::Grow {
                base, args, ty, op, ..
            } => {
                let bytes = *op == GrowOp::Concat && is_string(self.types, *ty);
                Prov::allocation(
                    self.independent_base(base, *ty)
                        && (bytes || args.iter().all(|v| self.standalone(v))),
                )
            }
            Expr::Closure {
                captures, evidence, ..
            } => {
                Prov::allocation(evidence.is_empty() && captures.iter().all(|v| self.standalone(v)))
            }
            Expr::Interpolate { .. } => Prov::Fresh,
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

fn each_tail_call(block: &mut Block, visit: &mut dyn FnMut(&mut TailCall)) {
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => each_tail_call_expr(value, visit),
        }
    }
    match &mut block.end {
        BlockEnd::Yield(expr) => each_tail_call_expr(expr, visit),
        BlockEnd::TailCall(tail) => visit(tail),
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn each_tail_call_expr(expr: &mut Expr, visit: &mut dyn FnMut(&mut TailCall)) {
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
    let mut in_edge = vec![false; count];
    for index in 0..count {
        let mut targets = Vec::new();
        each_tail_call(&mut functions[index].body, &mut |tail| {
            if let Callee::Function(target) = &tail.call.callee {
                targets.push(target.0 as usize);
            }
        });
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
    function: &Function,
    prov: &[Prov],
    constant_scalars: &[bool],
    origins_of: &HashMap<LocalId, Origin>,
    occurrences: &HashMap<LocalId, usize>,
    argument: &Operand,
) -> Option<ArgMode> {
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
            let decl = &function.locals[local.0 as usize];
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

fn constant_scalars(types: &[TypeDef], constants: &[Constant]) -> Vec<bool> {
    constants
        .iter()
        .map(|constant| is_scalar_type(types, constant.ty))
        .collect()
}

#[derive(Clone, Copy)]
enum CopySite {
    Argument(usize),
    Capture(usize, usize),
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
        }
    }
}

struct TailArguments {
    capture_copies: Vec<CopySite>,
    target: FunctionId,
    modes: Vec<Option<ArgMode>>,
}

fn tail_arguments(
    function: &mut Function,
    scalars: &[bool],
    types: &[TypeDef],
    copies: &HashSet<FunctionId>,
) -> Vec<TailArguments> {
    let prov = derive_ownership(function, types, copies);
    derive_consumes(function);
    let origins_of = origins(function);
    let mut found = Vec::new();
    let snapshot = function.clone();
    each_tail_call(&mut function.body, &mut |tail| {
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
            .map(|argument| {
                arg_mode(
                    &snapshot,
                    &prov,
                    scalars,
                    &origins_of,
                    &occurrences,
                    argument,
                )
            })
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
                    let outside = snapshot.locals[local.0 as usize].ownership == Ownership::Scalar
                        || prov[local.0 as usize] == Prov::Static;
                    let copied = *last_use
                        && matches!(origins_of.get(local), Some(Origin::Call(id)) if copies.contains(id));
                    if !outside && !copied {
                        capture_copies.push(CopySite::Capture(route, i));
                    }
                }
            }
            found.push(TailArguments {
                capture_copies,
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
    let scalars = constant_scalars(types, constants);
    loop {
        settle_ownership(functions, types, constants, &scalars);
        if !consume_strings(functions, types) {
            break;
        }
    }
}

fn settle_ownership(
    functions: &mut Vec<Function>,
    types: &[TypeDef],
    constants: &[Constant],
    scalars: &[bool],
) {
    loop {
        let copies: HashSet<_> = functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.instance.source == "$copy")
            .map(|(i, _)| FunctionId(i as u32))
            .collect();
        for function in functions.iter_mut() {
            mark_uses(function, types, &copies);
        }
        assign_tail_groups(functions);
        for function in functions.iter_mut() {
            let params = function.params.clone();
            for param in params {
                let decl = &mut function.locals[param.0 as usize];
                decl.ownership = if is_scalar_type(types, decl.ty) {
                    Ownership::Scalar
                } else {
                    Ownership::Borrowed
                };
            }
        }
        let mut needs_copy: Vec<Vec<Vec<CopySite>>> = Vec::new();
        loop {
            let mut flips: Vec<(usize, LocalId)> = Vec::new();
            needs_copy.clear();
            for index in 0..functions.len() {
                let found = tail_arguments(&mut functions[index], scalars, types, &copies);
                let mut per_call = Vec::new();
                for call in found {
                    let target = &functions[call.target.0 as usize];
                    let mut copies = call.capture_copies;
                    for (position, mode) in call.modes.iter().enumerate() {
                        let Some(param) = target.params.get(position) else {
                            continue;
                        };
                        let decl = &target.locals[param.0 as usize];
                        if decl.ownership == Ownership::Scalar {
                            continue;
                        }
                        let owned = decl.ownership == Ownership::Owned;
                        let can_own = accepts_tail_calls(target);
                        match mode {
                            None => {
                                if can_own && !owned {
                                    flips.push((call.target.0 as usize, *param));
                                }
                                copies.push(CopySite::Argument(position));
                            }
                            Some(ArgMode::Borrowed) if owned => {
                                copies.push(CopySite::Argument(position))
                            }
                            Some(
                                ArgMode::OwnedPassThrough | ArgMode::Fresh | ArgMode::Reuses(_),
                            ) if !owned && can_own => {
                                flips.push((call.target.0 as usize, *param));
                            }
                            _ => {}
                        }
                    }
                    per_call.push(copies);
                }
                needs_copy.push(per_call);
            }
            let mut changed = false;
            for (index, local) in flips {
                let decl = &mut functions[index].locals[local.0 as usize];
                if decl.ownership != Ownership::Owned {
                    decl.ownership = Ownership::Owned;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        if needs_copy.iter().flatten().all(|copies| copies.is_empty()) {
            break;
        }
        insert_copies(functions, types, constants, &needs_copy);
    }
}

fn operand_type(
    locals: &[LocalDecl],
    types: &[TypeDef],
    constants: &[Constant],
    operand: &Operand,
) -> Option<TypeId> {
    match operand {
        Operand::Local { local, .. } => Some(locals[local.0 as usize].ty),
        Operand::Constant(constant) => Some(constants[constant.0 as usize].ty),
        Operand::Literal(literal) => {
            let wanted = |kind: &TypeKind| match (literal, kind) {
                (Literal::String(_), TypeKind::String) => true,
                (Literal::Time(value), TypeKind::Time(time)) => {
                    matches!(
                        (value, time),
                        (
                            tero_base::TimeValue::ZonedDateTime { .. },
                            TimeKind::ZonedDateTime
                        ) | (tero_base::TimeValue::TimeZone(_), TimeKind::TimeZone)
                    )
                }
                _ => false,
            };
            types
                .iter()
                .position(|definition| wanted(&definition.kind))
                .map(|index| TypeId(index as u32))
        }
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

fn insert_copies(
    functions: &mut Vec<Function>,
    types: &[TypeDef],
    constants: &[Constant],
    plans: &[Vec<Vec<CopySite>>],
) {
    let mut copy_ids: HashMap<TypeId, FunctionId> = HashMap::new();
    for (index, function) in functions.iter().enumerate() {
        if function.instance.source == "$copy" {
            copy_ids.insert(function.instance.type_args[0], FunctionId(index as u32));
        }
    }
    for (index, per_call) in plans.iter().enumerate() {
        let mut wanted: Vec<(TypeId, tero_base::Span)> = Vec::new();
        let mut position = 0;
        let function = functions[index].clone();
        let mut probe = function.clone();
        each_tail_call(&mut probe.body, &mut |tail| {
            if let Some(copies) = per_call.get(position) {
                for argument in copies {
                    if let Some(ty) =
                        operand_type(&function.locals, types, constants, argument.operand(tail))
                    {
                        wanted.push((ty, tail.call.span));
                    }
                }
            }
            position += 1;
        });
        for (ty, span) in wanted {
            if let std::collections::hash_map::Entry::Vacant(slot) = copy_ids.entry(ty) {
                functions.push(copy_function(ty, types, span));
                slot.insert(FunctionId((functions.len() - 1) as u32));
            }
        }
    }
    for (index, per_call) in plans.iter().enumerate() {
        let function = &mut functions[index];
        let Function { locals, body, .. } = function;
        let reference = locals.clone();
        let mut queue: std::collections::VecDeque<&Vec<CopySite>> = per_call.iter().collect();
        copy_in_block(
            body, locals, &reference, types, constants, &copy_ids, &mut queue,
        );
    }
}

fn copy_in_block(
    block: &mut Block,
    locals: &mut Vec<LocalDecl>,
    reference: &[LocalDecl],
    types: &[TypeDef],
    constants: &[Constant],
    copy_ids: &HashMap<TypeId, FunctionId>,
    queue: &mut std::collections::VecDeque<&Vec<CopySite>>,
) {
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => {
                copy_in_expr(value, locals, reference, types, constants, copy_ids, queue)
            }
        }
    }
    match &mut block.end {
        BlockEnd::Yield(expr) => {
            copy_in_expr(expr, locals, reference, types, constants, copy_ids, queue)
        }
        BlockEnd::TailCall(tail) => {
            let copies = queue.pop_front().cloned().unwrap_or_default();
            for position in copies {
                let argument = position.operand(tail).clone();
                let Some(ty) = operand_type(reference, types, constants, &argument) else {
                    continue;
                };
                let Some(function) = copy_ids.get(&ty) else {
                    continue;
                };
                let local = LocalId(locals.len() as u32);
                locals.push(LocalDecl {
                    name: "_copy".to_string(),
                    ty,
                    ownership: Ownership::Owned,
                    span: tail.call.span,
                });
                block.statements.push(Stmt::Let {
                    local,
                    value: Expr::Call(Call {
                        callee: Callee::Function(*function),
                        args: vec![argument],
                        evidence: Vec::new(),
                        result: ty,
                        on_failure: Vec::new(),
                        suspends: false,
                        defects: Vec::new(),
                        span: tail.call.span,
                    }),
                    span: tail.call.span,
                });
                *position.operand(tail) = Operand::Local {
                    local,
                    last_use: false,
                };
            }
        }
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn copy_in_expr(
    expr: &mut Expr,
    locals: &mut Vec<LocalDecl>,
    reference: &[LocalDecl],
    types: &[TypeDef],
    constants: &[Constant],
    copy_ids: &HashMap<TypeId, FunctionId>,
    queue: &mut std::collections::VecDeque<&Vec<CopySite>>,
) {
    match expr {
        Expr::Switch(switch) => {
            for case in &mut switch.cases {
                copy_in_block(
                    &mut case.body,
                    locals,
                    reference,
                    types,
                    constants,
                    copy_ids,
                    queue,
                );
            }
            if let Some(default) = &mut switch.default {
                copy_in_block(
                    default, locals, reference, types, constants, copy_ids, queue,
                );
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            copy_in_block(then, locals, reference, types, constants, copy_ids, queue);
            copy_in_block(
                otherwise, locals, reference, types, constants, copy_ids, queue,
            );
        }
        Expr::Block(block) => {
            copy_in_block(block, locals, reference, types, constants, copy_ids, queue)
        }
        Expr::With(with) => copy_in_block(
            &mut with.body,
            locals,
            reference,
            types,
            constants,
            copy_ids,
            queue,
        ),
        Expr::Catch(catch) => copy_in_block(
            &mut catch.body,
            locals,
            reference,
            types,
            constants,
            copy_ids,
            queue,
        ),
        Expr::Undecided { operation, .. } => copy_in_expr(
            operation, locals, reference, types, constants, copy_ids, queue,
        ),
        _ => {}
    }
}

pub fn rederive(function: &mut Function, types: &[TypeDef], constants: &[Constant]) -> Vec<String> {
    recompute_last_use(function, types);
    let scalars = constant_scalars(types, constants);
    let found = tail_arguments(function, &scalars, types, &HashSet::new());
    let mut problems = Vec::new();
    for call in found {
        if !call.capture_copies.is_empty() || call.modes.iter().any(|mode| mode.is_none()) {
            problems.push(
                "a tail call passes a value whose ownership cannot be proven (a join of owned and borrowed, a view of a live value, or an owned local read twice)"
                    .to_string(),
            );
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
    let mut index = 0;
    while index < block.statements.len() {
        let rewritten = match &mut block.statements[index] {
            Stmt::Let { value, span, .. } => {
                changed |= concat_expr(locals, types, value);
                concat_interpolation(locals, types, value, *span)
            }
            Stmt::Do { value, .. } => {
                changed |= concat_expr(locals, types, value);
                None
            }
        };
        if let Some(inserted) = rewritten {
            changed = true;
            if let Some(statement) = inserted {
                block.statements.insert(index, statement);
                index += 1;
            }
        }
        index += 1;
    }
    let span = block.span;
    if let BlockEnd::Yield(expr) = &mut block.end {
        changed |= concat_expr(locals, types, expr);
        if let Some(inserted) = concat_interpolation(locals, types, expr, span) {
            changed = true;
            block.statements.extend(inserted);
        }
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
) -> Option<Option<Stmt>> {
    let Expr::Interpolate { parts } = expr else {
        return None;
    };
    let [
        TextPart::Value {
            value:
                Operand::Local {
                    local,
                    last_use: true,
                },
            ty,
        },
        rest @ ..,
    ] = parts.as_slice()
    else {
        return None;
    };
    let decl = &locals[local.0 as usize];
    if rest.is_empty()
        || !is_string(types, *ty)
        || !is_string(types, decl.ty)
        || decl.ownership != Ownership::Owned
    {
        return None;
    }
    let base = Operand::Local {
        local: *local,
        last_use: true,
    };
    let string = *ty;
    let (argument, statement) = match rest {
        [TextPart::Text(text)] => (Operand::Literal(Literal::String(text.clone())), None),
        [TextPart::Value { value, ty }] if is_string(types, *ty) => (value.clone(), None),
        _ => {
            let temporary = LocalId(locals.len() as u32);
            locals.push(LocalDecl {
                name: "_text".to_string(),
                ty: string,
                ownership: Ownership::Owned,
                span,
            });
            let value = Expr::Interpolate {
                parts: rest.to_vec(),
            };
            (
                Operand::Local {
                    local: temporary,
                    last_use: true,
                },
                Some(Stmt::Let {
                    local: temporary,
                    value,
                    span,
                }),
            )
        }
    };
    *expr = Expr::Grow {
        op: GrowOp::Concat,
        ty: string,
        base,
        args: vec![argument],
        consumes: true,
    };
    Some(statement)
}
