use std::collections::{HashMap, HashSet};

use crate::{
    ArgMode, Block, BlockEnd, Callee, Element, Expr, FailAction, FailExit, Function, FunctionId,
    LocalDecl, LocalId, Operand, Ownership, RegionId, Stmt, TailCall, TextPart, TimeKind, TypeDef,
    TypeId, TypeKind,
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

fn view_parents(function: &Function, types: &[TypeDef]) -> HashMap<LocalId, LocalId> {
    let mut parents = HashMap::new();
    for (local, origin) in origins(function) {
        if let Origin::View(base) = origin
            && !is_scalar_type(types, function.locals[local.0 as usize].ty)
        {
            parents.insert(local, base);
        }
    }
    parents
}

pub fn recompute_last_use(function: &mut Function, types: &[TypeDef]) {
    let mut analysis = LastUse {
        region_live_out: HashMap::new(),
        parents: view_parents(function, types),
    };
    let mut live = HashSet::new();
    analysis.block(&mut function.body, &mut live);
}

struct LastUse {
    region_live_out: HashMap<RegionId, HashSet<LocalId>>,
    parents: HashMap<LocalId, LocalId>,
}

impl LastUse {
    fn read(&self, operand: &mut Operand, live: &mut HashSet<LocalId>) {
        if let Operand::Local { local, last_use } = operand {
            *last_use = live.insert(*local);
            let mut current = *local;
            while let Some(parent) = self.parents.get(&current) {
                live.insert(*parent);
                current = *parent;
            }
        }
    }

    fn block(&mut self, block: &mut Block, live: &mut HashSet<LocalId>) {
        match &mut block.end {
            BlockEnd::Yield(expr) => self.expr(expr, live),
            BlockEnd::TailCall(tail) => {
                live.clear();
                self.call(&mut tail.call, live);
            }
            BlockEnd::Fail { value, exit, .. } => {
                live.clear();
                if let FailExit::Catch(region) = exit
                    && let Some(after) = self.region_live_out.get(region)
                {
                    live.extend(after.iter().copied());
                }
                self.read(value, live);
            }
            BlockEnd::Unreachable(_) => live.clear(),
        }
        for statement in block.statements.iter_mut().rev() {
            match statement {
                Stmt::Let { value, .. } | Stmt::Do { value, .. } => self.expr(value, live),
            }
        }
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

    fn call(&mut self, call: &mut crate::Call, live: &mut HashSet<LocalId>) {
        for route in &call.on_failure {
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
        for route in call.on_failure.iter_mut().rev() {
            if let FailAction::Map { captures, .. } = &mut route.action {
                for capture in captures.iter_mut().rev() {
                    self.read(capture, live);
                }
            }
        }
        for argument in call.args.iter_mut().rev() {
            self.read(argument, live);
        }
        if let Callee::Closure(operand) = &mut call.callee {
            self.read(operand, live);
        }
    }

    fn expr(&mut self, expr: &mut Expr, live: &mut HashSet<LocalId>) {
        match expr {
            Expr::Operand(operand) => self.read(operand, live),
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
                    self.read(operand, live);
                }
            }
            Expr::Set {
                items: operands, ..
            } => {
                for operand in operands.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
            Expr::InjectUnion { value, .. }
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. }
            | Expr::MatchTemplate { value, .. } => self.read(value, live),
            Expr::Array { items, .. } => {
                for item in items.iter_mut().rev() {
                    match item {
                        Element::Item(operand) | Element::Spread(operand) => {
                            self.read(operand, live)
                        }
                    }
                }
            }
            Expr::Grow { base, args, .. } => {
                for operand in args.iter_mut().rev() {
                    self.read(operand, live);
                }
                self.read(base, live);
            }
            Expr::RecordUpdate { base, fields, .. } => {
                for (_, operand) in fields.iter_mut().rev() {
                    self.read(operand, live);
                }
                self.read(base, live);
            }
            Expr::Map { entries, .. } => {
                for (key, value) in entries.iter_mut().rev() {
                    self.read(value, live);
                    self.read(key, live);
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
                    self.read(operand, live);
                }
            }
            Expr::Call(call) => self.call(call, live),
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
                for route in with.setup_failure.iter_mut().rev() {
                    if let FailAction::Map { captures, .. } = &mut route.action {
                        for capture in captures.iter_mut().rev() {
                            self.read(capture, live);
                        }
                    }
                }
                for operand in with.args.iter_mut().rev() {
                    self.read(operand, live);
                }
            }
            Expr::Catch(catch) => {
                self.region_live_out.insert(catch.region, live.clone());
                self.block(&mut catch.body, live);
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Provenance {
    Owned,
    Borrowed,
    Never,
}

impl Provenance {
    fn join(self, other: Provenance) -> Provenance {
        match (self, other) {
            (Provenance::Never, other) | (other, Provenance::Never) => other,
            (Provenance::Owned, Provenance::Owned) => Provenance::Owned,
            _ => Provenance::Borrowed,
        }
    }
}

pub fn derive_ownership(function: &mut Function, types: &[TypeDef]) {
    let Function {
        params,
        captures,
        locals,
        body,
        ..
    } = function;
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
        } else if decl.ownership == Ownership::Scalar {
            decl.ownership = Ownership::Borrowed;
        }
    }
    let mut deriver = Deriver { locals, types };
    deriver.block(body);
}

struct Deriver<'a> {
    locals: &'a mut Vec<LocalDecl>,
    types: &'a [TypeDef],
}

impl Deriver<'_> {
    fn operand(&self, operand: &Operand) -> Provenance {
        match operand {
            Operand::Local { local, last_use } => match self.locals[local.0 as usize].ownership {
                Ownership::Owned if *last_use => Provenance::Owned,
                _ => Provenance::Borrowed,
            },
            Operand::Literal(_) | Operand::Constant(_) => Provenance::Borrowed,
        }
    }

    fn block(&mut self, block: &Block) -> Provenance {
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    let provenance = self.expr(value);
                    let decl = &mut self.locals[local.0 as usize];
                    decl.ownership = if is_scalar_type(self.types, decl.ty) {
                        Ownership::Scalar
                    } else if provenance == Provenance::Borrowed {
                        Ownership::Borrowed
                    } else {
                        Ownership::Owned
                    };
                }
                Stmt::Do { value, .. } => {
                    self.expr(value);
                }
            }
        }
        match &block.end {
            BlockEnd::Yield(expr) => self.expr(expr),
            _ => Provenance::Never,
        }
    }

    fn expr(&mut self, expr: &Expr) -> Provenance {
        match expr {
            Expr::Operand(operand) => self.operand(operand),
            Expr::Field { .. }
            | Expr::VariantField { .. }
            | Expr::UnionMember { .. }
            | Expr::ArrayItem { .. }
            | Expr::ArraySlice { .. } => Provenance::Borrowed,
            Expr::Switch(switch) => {
                let mut result = Provenance::Never;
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
                Provenance::Owned
            }
            Expr::Undecided { operation, .. } => self.expr(operation),
            _ => Provenance::Owned,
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
    View(LocalId),
    Consuming(LocalId),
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
                        Expr::Field { value, .. }
                        | Expr::VariantField { value, .. }
                        | Expr::UnionMember { value, .. }
                        | Expr::ArrayItem { value, .. }
                        | Expr::ArraySlice { value, .. } => match value {
                            Operand::Local { local, .. } => Origin::View(*local),
                            _ => Origin::Other,
                        },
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

fn view_root(origins: &HashMap<LocalId, Origin>, local: LocalId) -> LocalId {
    let mut current = local;
    while let Some(Origin::View(base)) = origins.get(&current) {
        current = *base;
    }
    current
}

struct ArgumentModes {
    pub modes: Vec<ArgMode>,
    pub demote_parameters: Vec<LocalId>,
    pub aliased_owned: bool,
}

fn argument_modes(
    locals: &[LocalDecl],
    constant_scalars: &[bool],
    origins_of: &HashMap<LocalId, Origin>,
    tail: &TailCall,
) -> ArgumentModes {
    let mut result = ArgumentModes {
        modes: Vec::new(),
        demote_parameters: Vec::new(),
        aliased_owned: false,
    };
    let mut seen_owned: HashSet<LocalId> = HashSet::new();
    for argument in &tail.call.args {
        let mode = match argument {
            Operand::Literal(literal) => {
                if literal_is_scalar(literal) {
                    ArgMode::Scalar
                } else {
                    ArgMode::Borrowed
                }
            }
            Operand::Constant(constant) => {
                if constant_scalars[constant.0 as usize] {
                    ArgMode::Scalar
                } else {
                    ArgMode::Borrowed
                }
            }
            Operand::Local { local, last_use } => {
                let decl = &locals[local.0 as usize];
                match decl.ownership {
                    Ownership::Scalar => ArgMode::Scalar,
                    Ownership::Borrowed => {
                        let root = view_root(origins_of, *local);
                        let root_decl = &locals[root.0 as usize];
                        match origins_of.get(&root) {
                            Some(Origin::Parameter) if root_decl.ownership == Ownership::Owned => {
                                result.demote_parameters.push(root);
                                ArgMode::Borrowed
                            }
                            _ if root != *local && root_decl.ownership == Ownership::Owned => {
                                ArgMode::Fresh
                            }
                            _ => ArgMode::Borrowed,
                        }
                    }
                    Ownership::Owned => {
                        if !*last_use || !seen_owned.insert(*local) {
                            result.aliased_owned = true;
                        }
                        match origins_of.get(local) {
                            Some(Origin::Parameter) => ArgMode::OwnedPassThrough,
                            Some(Origin::Consuming(base)) => ArgMode::Reuses(*base),
                            _ => ArgMode::Fresh,
                        }
                    }
                }
            }
        };
        result.modes.push(mode);
    }
    result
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

fn demote_tail_calls(block: &mut Block, wanted: &mut dyn FnMut(&TailCall) -> bool) {
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => demote_expr(value, wanted),
        }
    }
    if let BlockEnd::Yield(expr) = &mut block.end {
        demote_expr(expr, wanted);
    }
    if let BlockEnd::TailCall(tail) = &block.end
        && wanted(tail)
    {
        let BlockEnd::TailCall(tail) =
            std::mem::replace(&mut block.end, BlockEnd::Unreachable(block.span))
        else {
            unreachable!()
        };
        block.end = BlockEnd::Yield(Box::new(Expr::Call(tail.call)));
    }
}

fn demote_expr(expr: &mut Expr, wanted: &mut dyn FnMut(&TailCall) -> bool) {
    match expr {
        Expr::Switch(switch) => {
            for case in &mut switch.cases {
                demote_tail_calls(&mut case.body, wanted);
            }
            if let Some(default) = &mut switch.default {
                demote_tail_calls(default, wanted);
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            demote_tail_calls(then, wanted);
            demote_tail_calls(otherwise, wanted);
        }
        Expr::Block(block) => demote_tail_calls(block, wanted),
        Expr::With(with) => demote_tail_calls(&mut with.body, wanted),
        Expr::Catch(catch) => demote_tail_calls(&mut catch.body, wanted),
        Expr::Undecided { operation, .. } => demote_expr(operation, wanted),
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

fn accepts_tail_calls(function: &Function) -> bool {
    matches!(function.kind, crate::FunctionKind::Declared)
}

pub fn finalize_ownership(
    functions: &mut [Function],
    types: &[TypeDef],
    constants: &[crate::Constant],
) {
    let constant_scalars: Vec<bool> = constants
        .iter()
        .map(|constant| is_scalar_type(types, constant.ty))
        .collect();
    loop {
        for function in functions.iter_mut() {
            recompute_last_use(function, types);
        }
        assign_tail_groups(functions);
        let mut has_incoming = vec![false; functions.len()];
        for function in functions.iter_mut() {
            each_tail_call(&mut function.body, &mut |tail| {
                if let Callee::Function(target) = &tail.call.callee {
                    has_incoming[target.0 as usize] = true;
                }
            });
        }
        for (index, function) in functions.iter_mut().enumerate() {
            let owned_allowed = has_incoming[index] && accepts_tail_calls(function);
            let params = function.params.clone();
            for param in params {
                let decl = &mut function.locals[param.0 as usize];
                decl.ownership = if is_scalar_type(types, decl.ty) {
                    Ownership::Scalar
                } else if owned_allowed {
                    Ownership::Owned
                } else {
                    Ownership::Borrowed
                };
            }
        }
        loop {
            let mut demotions: Vec<(usize, LocalId)> = Vec::new();
            for index in 0..functions.len() {
                derive_ownership(&mut functions[index], types);
                derive_consumes(&mut functions[index]);
                let origins_of = origins(&functions[index]);
                let mut found: Vec<(FunctionId, Vec<ArgMode>, Vec<LocalId>)> = Vec::new();
                {
                    let Function { locals, body, .. } = &mut functions[index];
                    each_tail_call(body, &mut |tail| {
                        let result = argument_modes(locals, &constant_scalars, &origins_of, tail);
                        tail.arg_modes = result.modes.clone();
                        if let Callee::Function(target) = &tail.call.callee {
                            found.push((*target, result.modes, result.demote_parameters));
                        }
                    });
                }
                for (target, modes, roots) in found {
                    for (position, mode) in modes.iter().enumerate() {
                        let owned_mode = matches!(
                            mode,
                            ArgMode::OwnedPassThrough | ArgMode::Fresh | ArgMode::Reuses(_)
                        );
                        if let Some(parameter) = functions[target.0 as usize].params.get(position) {
                            let decl = &functions[target.0 as usize].locals[parameter.0 as usize];
                            if decl.ownership == Ownership::Owned && !owned_mode {
                                demotions.push((target.0 as usize, *parameter));
                            }
                        }
                    }
                    for root in roots {
                        demotions.push((index, root));
                    }
                }
            }
            let mut changed = false;
            for (index, local) in demotions {
                let decl = &mut functions[index].locals[local.0 as usize];
                if decl.ownership == Ownership::Owned {
                    decl.ownership = Ownership::Borrowed;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut demoted_any = false;
        for function in functions.iter_mut() {
            let origins_of = origins(function);
            let mut aliased: Vec<bool> = Vec::new();
            {
                let Function { locals, body, .. } = &mut *function;
                each_tail_call(body, &mut |tail| {
                    aliased.push(
                        argument_modes(locals, &constant_scalars, &origins_of, tail).aliased_owned,
                    );
                });
            }
            if aliased.iter().any(|flag| *flag) {
                let mut position = 0;
                demote_tail_calls(&mut function.body, &mut |_| {
                    let flag = aliased.get(position).copied().unwrap_or(false);
                    position += 1;
                    flag
                });
                demoted_any = true;
            }
        }
        if !demoted_any {
            break;
        }
    }
}

pub fn rederive(
    function: &mut Function,
    types: &[TypeDef],
    constants: &[crate::Constant],
) -> Vec<String> {
    let constant_scalars: Vec<bool> = constants
        .iter()
        .map(|constant| is_scalar_type(types, constant.ty))
        .collect();
    recompute_last_use(function, types);
    derive_ownership(function, types);
    derive_consumes(function);
    let origins_of = origins(function);
    let mut problems = Vec::new();
    let Function { locals, body, .. } = function;
    each_tail_call(body, &mut |tail| {
        let result = argument_modes(locals, &constant_scalars, &origins_of, tail);
        if result.aliased_owned {
            problems.push("a tail call passes one owned local more than once".to_string());
        }
        if !result.demote_parameters.is_empty() {
            problems.push("a tail call passes a view of an owned parameter".to_string());
        }
        tail.arg_modes = result.modes;
    });
    problems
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
