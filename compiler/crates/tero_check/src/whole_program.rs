use std::collections::{HashMap, HashSet};

use tero_ast::visit::{Visit, walk_item};
use tero_ast::{Expr, ExprKind, Item, Stmt};
use tero_base::{BuildMode, Diagnostic, Diagnostics, Origin, Roots, Span};
use tero_resolve::{DefId, DefKind};
use tero_rules::RuleId;
use tero_types::{
    CallTarget, Instance, ObligationKind, ParamObligation, Ty, TyId, TypeDefKind, TypeTable,
    TypedProgram, WithSource,
};

use crate::CheckInput;
use crate::infer::Checker;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let Some(builtins) = typed.builtins else {
        return;
    };
    propagate_obligations(typed);
    let mut checker = Checker::new(input, typed, diagnostics, builtins);
    checker.check_uses();
    checker.check_concrete_obligations();
    checker.compute_reachable();
}

fn params_in(types: &TypeTable, ty: TyId, found: &mut Vec<(DefId, u32)>) {
    match types.get(ty) {
        Ty::Param { owner, index } => {
            if !found.contains(&(*owner, *index)) {
                found.push((*owner, *index));
            }
        }
        Ty::Named { args, .. } => {
            for arg in args {
                params_in(types, *arg, found);
            }
        }
        Ty::Function { params, result } => {
            for param in params {
                params_in(types, *param, found);
            }
            params_in(types, *result, found);
        }
        Ty::Union(members) => {
            for member in members {
                params_in(types, *member, found);
            }
        }
        Ty::FinalSnapshot { .. } | Ty::Error => {}
    }
}

fn propagate_obligations(typed: &mut TypedProgram) {
    loop {
        let mut changed = false;
        let uses = typed.uses.clone();
        for used in &uses {
            crate::work::work!(OBLIGATIONS);
            let Some(callee) = typed.param_obligations.get(&used.instance.def).cloned() else {
                continue;
            };
            for obligation in callee {
                let Some(ty) = used
                    .instance
                    .type_args
                    .get(obligation.param as usize)
                    .copied()
                else {
                    continue;
                };
                let mut params = Vec::new();
                match obligation.kind {
                    ObligationKind::SumType | ObligationKind::BuiltinOrdering => {
                        if let Ty::Param { owner, index } = typed.types.get(ty) {
                            params.push((*owner, *index));
                        }
                    }
                    _ => params_in(&typed.types, ty, &mut params),
                }
                for (owner, index) in params {
                    let list = typed.param_obligations.entry(owner).or_default();
                    if !list
                        .iter()
                        .any(|existing| existing.kind == obligation.kind && existing.param == index)
                    {
                        list.push(ParamObligation {
                            kind: obligation.kind,
                            param: index,
                            rule: obligation.rule,
                            span: obligation.span,
                        });
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn reaches<N: Copy + Eq + std::hash::Hash>(
    successors: &HashMap<N, Vec<N>>,
    start: N,
    goal: N,
) -> bool {
    let mut visited: HashSet<N> = HashSet::new();
    let mut pending = vec![start];
    while let Some(node) = pending.pop() {
        if node == goal {
            return true;
        }
        if visited.insert(node) {
            pending.extend(successors.get(&node).into_iter().flatten().copied());
        }
    }
    false
}

fn subst_ty(types: &mut TypeTable, ty: TyId, owner: DefId, args: &[TyId]) -> TyId {
    match types.get(ty).clone() {
        Ty::Param {
            owner: found,
            index,
        } if found == owner && (index as usize) < args.len() => args[index as usize],
        Ty::Named { def, args: inner } => {
            let inner = inner
                .iter()
                .map(|arg| subst_ty(types, *arg, owner, args))
                .collect();
            types.intern(Ty::Named { def, args: inner })
        }
        Ty::Function { params, result } => {
            let params = params
                .iter()
                .map(|param| subst_ty(types, *param, owner, args))
                .collect();
            let result = subst_ty(types, result, owner, args);
            types.intern(Ty::Function { params, result })
        }
        Ty::Union(members) => {
            let members: Vec<TyId> = members
                .iter()
                .map(|member| subst_ty(types, *member, owner, args))
                .collect();
            types.union(&members).unwrap_or(ty)
        }
        _ => ty,
    }
}

struct Callees<'t> {
    typed: &'t TypedProgram,
    calls: Vec<(DefId, Vec<TyId>, Span)>,
    handlers: Vec<DefId>,
}

impl Callees<'_> {
    fn with(&mut self, clause: &tero_ast::WithClause) {
        if let Some(info) = self.typed.withs.get(&clause.id) {
            match info.source {
                WithSource::Handler(def) | WithSource::HandlerGroup(def) => self.handlers.push(def),
                WithSource::MachineRun(_) => {}
            }
        }
    }
}

impl Visit for Callees<'_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::With(clause) = stmt {
            self.with(clause);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call(_) => {
                if let Some(info) = self.typed.calls.get(&expr.id)
                    && let CallTarget::Function(def) = info.target
                {
                    self.calls.push((def, info.type_args.clone(), expr.span));
                }
            }
            ExprKind::With { clause, .. } => self.with(clause),
            _ => {}
        }
    }
}

impl Checker<'_> {
    fn dependency_of(&self, ty: TyId) -> bool {
        let t = self.t_from_ty(ty, None);
        self.dependency(&t).definite
    }

    fn address_dependency_of(&self, ty: TyId) -> bool {
        let t = self.t_from_ty(ty, None);
        self.dependency(&t).address
    }

    pub(crate) fn check_uses(&mut self) {
        let uses = self.typed.uses.clone();
        let mut reported: HashSet<(RuleId, Span)> = HashSet::new();
        for used in &uses {
            let Some(obligations) = self
                .typed
                .param_obligations
                .get(&used.instance.def)
                .cloned()
            else {
                continue;
            };
            for obligation in obligations {
                let Some(ty) = used
                    .instance
                    .type_args
                    .get(obligation.param as usize)
                    .copied()
                else {
                    continue;
                };
                let module = Some(self.resolved.defs[used.caller.0 as usize].module);
                self.check_obligation(
                    obligation.kind,
                    ty,
                    obligation.rule,
                    (used.span, module),
                    &mut reported,
                );
            }
        }
    }

    pub(crate) fn check_concrete_obligations(&mut self) {
        let obligations = self.typed.obligations.clone();
        let mut reported: HashSet<(RuleId, Span)> = HashSet::new();
        for obligation in obligations {
            let module = Some(self.resolved.defs[obligation.owner.0 as usize].module);
            self.check_obligation(
                obligation.kind,
                obligation.ty,
                obligation.rule,
                (obligation.span, module),
                &mut reported,
            );
        }
    }

    fn holds_foreign_opaque(
        &self,
        ty: &crate::infer::T,
        module: tero_project::ModuleId,
        seen: &mut Vec<crate::infer::T>,
    ) -> bool {
        use crate::infer::T;
        match ty {
            T::Named(def, args) => {
                if seen.contains(ty) {
                    return false;
                }
                seen.push(ty.clone());
                let Some(info) = self.typed.type_defs.get(def) else {
                    return false;
                };
                if info.opaque && self.resolved.defs[def.0 as usize].module != module {
                    return true;
                }
                let mut parts: Vec<T> = args.clone();
                match &info.kind {
                    TypeDefKind::Record(fields) => parts.extend(
                        fields
                            .iter()
                            .map(|field| self.t_from_ty(field.ty, Some((*def, args)))),
                    ),
                    TypeDefKind::Brand(inner) => {
                        parts.push(self.t_from_ty(*inner, Some((*def, args))))
                    }
                    TypeDefKind::Sum(variants) => {
                        for variant in variants {
                            parts.extend(
                                variant
                                    .fields
                                    .iter()
                                    .flatten()
                                    .map(|field| self.t_from_ty(field.ty, Some((*def, args)))),
                            );
                        }
                    }
                    TypeDefKind::Intrinsic => {}
                }
                parts
                    .iter()
                    .any(|part| self.holds_foreign_opaque(part, module, seen))
            }
            T::Fun(params, result) => {
                params
                    .iter()
                    .any(|param| self.holds_foreign_opaque(param, module, seen))
                    || self.holds_foreign_opaque(result, module, seen)
            }
            T::Union(members) => members
                .iter()
                .any(|member| self.holds_foreign_opaque(member, module, seen)),
            _ => false,
        }
    }

    fn check_obligation(
        &mut self,
        kind: ObligationKind,
        ty: TyId,
        rule: RuleId,
        site: (Span, Option<tero_project::ModuleId>),
        reported: &mut HashSet<(RuleId, Span)>,
    ) {
        let (span, module) = site;
        let mut open = Vec::new();
        params_in(&self.typed.types, ty, &mut open);
        match kind {
            ObligationKind::NoFunctionInside => {
                if self.dependency_of(ty) && reported.insert((rule, span)) {
                    let shown = self.show(&self.t_from_ty(ty, None));
                    self.report(
                        rule,
                        span,
                        format!("the type argument `{shown}` holds a function value"),
                    );
                }
            }
            ObligationKind::NoAddressInside => {
                if self.address_dependency_of(ty) && reported.insert((rule, span)) {
                    let shown = self.show(&self.t_from_ty(ty, None));
                    self.report(
                        rule,
                        span,
                        format!("the type argument `{shown}` holds an address"),
                    );
                }
            }
            ObligationKind::SumType => {
                if matches!(self.typed.types.get(ty), Ty::Param { .. } | Ty::Error) {
                    return;
                }
                if crate::infer::is_sum_type(self.typed, ty) {
                    return;
                }
                if !reported.insert((rule, span)) {
                    return;
                }
                let union_or_never = matches!(self.typed.types.get(ty), Ty::Union(_))
                    || matches!(self.typed.types.get(ty), Ty::Named { def, .. } if *def == self.b.never);
                if union_or_never {
                    self.report(
                        tero_rules::failures::generic::UNION,
                        span,
                        "a failure type parameter is filled with a sum type: a union or Never can't fill it",
                    );
                } else {
                    let shown = self.show(&self.t_from_ty(ty, None));
                    self.report(
                        rule,
                        span,
                        format!(
                            "a failure type parameter must be filled with a sum type, not `{shown}`"
                        ),
                    );
                }
            }
            ObligationKind::Generatable => {
                if self.dependency_of(ty) && reported.insert((rule, span)) {
                    let shown = self.show(&self.t_from_ty(ty, None));
                    self.report(
                        rule,
                        span,
                        format!("`{shown}` holds a function value and can't be generated"),
                    );
                }
            }
            ObligationKind::NonZeroArgument => {
                let argument = self.t_from_ty(ty, None);
                let accepted = matches!(
                    argument,
                    crate::infer::T::Param(..) | crate::infer::T::Error
                ) || self.int_or_decimal(&argument);
                if !accepted && reported.insert((rule, span)) {
                    self.report(rule, span, "NonZero<T> takes Int or Decimal for T");
                }
            }
            ObligationKind::BuiltinOrdering => {
                let argument = self.t_from_ty(ty, None);
                if !self.has_builtin_ordering(&argument) && reported.insert((rule, span)) {
                    let shown = self.show(&argument);
                    self.report(rule, span, format!("`{shown}` has no built-in ordering"));
                }
            }
            ObligationKind::NoForeignOpaque => {
                let Some(module) = module else { return };
                let t = self.t_from_ty(ty, None);
                if self.holds_foreign_opaque(&t, module, &mut Vec::new())
                    && reported.insert((rule, span))
                {
                    let shown = self.show(&t);
                    self.report(
                        rule,
                        span,
                        format!("`{shown}` holds an opaque type of another module"),
                    );
                }
            }
        }
    }

    fn growing_call_sites(&self) -> HashSet<Span> {
        type Parameter = (DefId, u32);
        let mut flows: Vec<(Parameter, Parameter, Option<Span>)> = Vec::new();
        for (file_index, file) in self.input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let Some(caller) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                let mut callees = Callees {
                    typed: self.typed,
                    calls: Vec::new(),
                    handlers: Vec::new(),
                };
                walk_item(&mut callees, item);
                for (callee, type_args, span) in callees.calls {
                    for (position, argument) in type_args.iter().enumerate() {
                        let mut params = Vec::new();
                        params_in(&self.typed.types, *argument, &mut params);
                        let bare = matches!(self.typed.types.get(*argument), Ty::Param { .. });
                        for (owner, index) in params {
                            if owner == caller {
                                flows.push((
                                    (caller, index),
                                    (callee, position as u32),
                                    (!bare).then_some(span),
                                ));
                            }
                        }
                    }
                }
            }
        }
        let mut successors: HashMap<Parameter, Vec<Parameter>> = HashMap::new();
        for (from, to, _) in &flows {
            successors.entry(*from).or_default().push(*to);
        }
        flows
            .into_iter()
            .filter_map(|(from, to, growth)| growth.filter(|_| reaches(&successors, to, from)))
            .collect()
    }

    pub(crate) fn compute_reachable(&mut self) {
        let mut roots: Vec<DefId> = Vec::new();
        if let Some(main) = self.resolved.main {
            roots.push(main);
        }
        if matches!(self.input.mode, BuildMode::Tests { .. }) {
            for def in &self.resolved.defs {
                if matches!(def.kind, DefKind::Test | DefKind::Suite) {
                    roots.push(def.id);
                }
            }
        }
        let growing = self.growing_call_sites();
        let mut reachable: Vec<Instance> = Vec::new();
        let mut seen: HashSet<Instance> = HashSet::new();
        let mut reported: HashSet<Span> = HashSet::new();
        for root in roots {
            let instance = Instance {
                def: root,
                type_args: Vec::new(),
            };
            self.explore(instance, &growing, &mut reachable, &mut seen, &mut reported);
        }
        if self.input.roots == Roots::Every {
            self.explore_every_declaration(&growing, &mut reachable, &mut seen, &mut reported);
        }
        self.typed.reachable = reachable;
    }

    fn explore_every_declaration(
        &mut self,
        growing: &HashSet<Span>,
        reachable: &mut Vec<Instance>,
        seen: &mut HashSet<Instance>,
        reported: &mut HashSet<Span>,
    ) {
        let mut plain: Vec<DefId> = Vec::new();
        let mut generic: Vec<(DefId, u32)> = Vec::new();
        for def in &self.resolved.defs {
            if !matches!(
                def.kind,
                DefKind::Function | DefKind::Handler | DefKind::HandlerGroup
            ) || self.input.sources.get(def.file).origin != Origin::User
            {
                continue;
            }
            let item = self
                .input
                .program
                .files
                .get(def.item.file_index as usize)
                .and_then(|file| file.items.get(def.item.item_index as usize));
            let has_body = match item {
                Some(Item::Function(function)) => function.body.is_some(),
                Some(Item::Handler(handler)) => handler.body.is_some(),
                Some(Item::HandlerGroup(_)) => true,
                _ => false,
            };
            if !has_body {
                continue;
            }
            match self.typed.signatures.get(&def.id) {
                Some(signature) if signature.type_params > 0 => {
                    generic.push((def.id, signature.type_params));
                }
                _ => plain.push(def.id),
            }
        }
        let mut instantiated: HashSet<DefId> = HashSet::new();
        let mut counted = 0;
        for def in plain {
            let instance = Instance {
                def,
                type_args: Vec::new(),
            };
            self.explore(instance, growing, reachable, seen, reported);
        }
        for (def, count) in generic {
            for instance in &reachable[counted..] {
                instantiated.insert(instance.def);
            }
            counted = reachable.len();
            if instantiated.contains(&def) {
                continue;
            }
            let type_args = self.representative_arguments(def, count);
            let instance = Instance { def, type_args };
            self.explore(instance, growing, reachable, seen, reported);
        }
    }

    fn representative_arguments(&mut self, def: DefId, count: u32) -> Vec<TyId> {
        let sum = self.intern_named(self.b.ordering);
        let any = self.intern_named(self.b.int);
        (0..count)
            .map(|index| {
                let needs_sum = self
                    .typed
                    .param_obligations
                    .get(&def)
                    .is_some_and(|obligations| {
                        obligations.iter().any(|obligation| {
                            obligation.param == index && obligation.kind == ObligationKind::SumType
                        })
                    });
                if needs_sum { sum } else { any }
            })
            .collect()
    }

    fn intern_named(&mut self, def: DefId) -> TyId {
        self.typed.types.intern(Ty::Named {
            def,
            args: Vec::new(),
        })
    }

    fn explore(
        &mut self,
        instance: Instance,
        growing: &HashSet<Span>,
        reachable: &mut Vec<Instance>,
        seen: &mut HashSet<Instance>,
        reported: &mut HashSet<Span>,
    ) {
        if !seen.insert(instance.clone()) {
            return;
        }
        reachable.push(instance.clone());
        let reference = self.resolved.defs[instance.def.0 as usize].item;
        let Some(item) = self
            .input
            .program
            .files
            .get(reference.file_index as usize)
            .and_then(|file| file.items.get(reference.item_index as usize))
        else {
            return;
        };
        if !matches!(
            item,
            Item::Function(_)
                | Item::Handler(_)
                | Item::HandlerGroup(_)
                | Item::Test(_)
                | Item::Suite(_)
        ) {
            return;
        }
        let mut callees = Callees {
            typed: self.typed,
            calls: Vec::new(),
            handlers: Vec::new(),
        };
        walk_item(&mut callees, item);
        if let Item::HandlerGroup(group) = item {
            for install in &group.installs {
                callees.with(install);
            }
        }
        let calls = callees.calls;
        let handlers = callees.handlers;
        for (callee, type_args, span) in calls {
            let args: Vec<TyId> = type_args
                .iter()
                .map(|ty| {
                    subst_ty(
                        &mut self.typed.types,
                        *ty,
                        instance.def,
                        &instance.type_args,
                    )
                })
                .collect();
            let next = Instance {
                def: callee,
                type_args: args,
            };
            if growing.contains(&span) {
                if reported.insert(span) {
                    self.diagnostics.push(Diagnostic::unsupported(
                        tero_rules::modules::program::SPECIALISE,
                        span,
                        "a generic function that needs ever larger instances of itself",
                    ));
                }
                continue;
            }
            self.explore(next, growing, reachable, seen, reported);
        }
        for handler in handlers {
            self.explore(
                Instance {
                    def: handler,
                    type_args: Vec::new(),
                },
                growing,
                reachable,
                seen,
                reported,
            );
        }
    }
}
