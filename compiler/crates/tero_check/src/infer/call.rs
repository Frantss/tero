use tero_ast::{Call, Expr, ExprKind, HandlerCall, Item, TypeExpr, WithClause};
use tero_base::Span;
use tero_resolve::{DefId, DefKind, LocalId, Res};
use tero_types::{CallTarget, CapRef, CatchError, TyId, UnionError, WithInfo, WithSource};

use super::explicit::Settle;
use super::mismatch::Ctx;
use super::{Checker, PendingCall, PendingCatch, PendingUse, T, VarOrigin, res_of};

/// The order a call reads its arguments in: the values, then the arguments that write type
/// arguments of their own, which need what the other values fix, then the function values.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Values,
    Written,
    Functions,
}

impl Phase {
    pub(super) fn of(arg: &Expr) -> Self {
        match &arg.kind {
            ExprKind::Function { .. } => Self::Functions,
            ExprKind::Call(call) if !call.type_args.is_empty() => Self::Written,
            ExprKind::Record { type_args, .. } | ExprKind::Variant { type_args, .. }
                if !type_args.is_empty() =>
            {
                Self::Written
            }
            _ => Self::Values,
        }
    }
}

pub(super) enum CatchSite<'a> {
    Expression(&'a [TypeExpr]),
    Work,
}

impl Checker<'_> {
    pub(crate) fn call_typed(
        &mut self,
        expr: &Expr,
        call: &Call,
        expected: Option<&T>,
    ) -> (T, Vec<T>) {
        let res = res_of(self.input, call.name.id);
        if res.is_none() {
            self.body.unknown_calls += 1;
        }
        if let Some(namespace) = &call.namespace
            && let Some(Res::TypeParam { .. }) = res_of(self.input, namespace.name.id)
        {
            self.report(
                tero_rules::types::generic::NOCLASS,
                namespace.name.span,
                format!(
                    "`{}` is a type parameter: generic code can't call behaviour defined per type",
                    namespace.name.text
                ),
            );
            self.args_untyped(&call.args);
            return (T::Error, Vec::new());
        }
        match res {
            Some(Res::Local(local)) => self.call_value(expr, call, local),
            Some(Res::MachineOp(op)) => {
                let machine = call.namespace.as_ref().and_then(|namespace| {
                    match res_of(self.input, namespace.name.id) {
                        Some(Res::Def(def)) => Some(def),
                        _ => None,
                    }
                });
                match machine {
                    Some(machine) => self.machine_call(expr, call, machine, op),
                    None => {
                        self.args_untyped(&call.args);
                        (T::Error, Vec::new())
                    }
                }
            }
            Some(Res::Def(def)) => match self.resolved.defs[def.0 as usize].kind {
                DefKind::Function | DefKind::Operation { .. } => {
                    self.call_declared(expr, call, def, expected)
                }
                _ => {
                    self.args_untyped(&call.args);
                    (T::Error, Vec::new())
                }
            },
            _ => {
                self.args_untyped(&call.args);
                (T::Error, Vec::new())
            }
        }
    }

    pub(crate) fn args_untyped(&mut self, args: &[Expr]) {
        for arg in args {
            self.expr(arg, Some(&T::Error));
        }
    }

    fn call_value(&mut self, expr: &Expr, call: &Call, local: LocalId) -> (T, Vec<T>) {
        let Some(local_ty) = self.body.locals.get(&local).cloned() else {
            self.args_untyped(&call.args);
            return (T::Error, Vec::new());
        };
        let shown = self.shallow(&local_ty);
        let (params, result) = match shown {
            T::Fun(params, result) => (params, *result),
            T::Var(_) => {
                let params: Vec<T> = call
                    .args
                    .iter()
                    .map(|arg| self.fresh(VarOrigin::Other, arg.span))
                    .collect();
                let result = self.fresh(VarOrigin::Other, expr.span);
                let function = T::Fun(params.clone(), Box::new(result.clone()));
                self.vars.unify(&local_ty, &function);
                (params, result)
            }
            T::Error => {
                self.args_untyped(&call.args);
                return (T::Error, Vec::new());
            }
            other => {
                let message = format!(
                    "`{}` is a `{}`, not a function value",
                    call.name.text,
                    self.show(&other)
                );
                self.report(
                    tero_rules::expressions::call::FUNCTION_VALUE,
                    call.name.span,
                    message,
                );
                self.args_untyped(&call.args);
                return (T::Error, Vec::new());
            }
        };
        self.check_arguments(expr, &call.args, &params, None, None);
        self.body.calls.push((
            expr.id,
            PendingCall {
                target: CallTarget::Value(local),
                type_args: Vec::new(),
                fails: Vec::new(),
                implicit_needs: Vec::new(),
            },
        ));
        (result, Vec::new())
    }

    pub(crate) fn check_arguments(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        params: &[T],
        tasks_operation: Option<&str>,
        settle: Option<&Settle>,
    ) {
        self.begin_explicit(settle);
        if args.len() != params.len() {
            if matches!(tasks_operation, Some("all" | "first")) && args.len() + 1 == params.len() {
                self.report(
                    tero_rules::tasks::limit::REQUIRED,
                    expr.span,
                    "`Tasks.all` and `Tasks.first` take a limit on how many runs happen at a time",
                );
                self.args_untyped(args);
                self.end_explicit(settle);
                return;
            }
            self.report_arity(expr.span, args.len(), params.len());
            self.args_untyped(args);
            self.end_explicit(settle);
            return;
        }
        for phase in [Phase::Values, Phase::Written, Phase::Functions] {
            for (arg, param) in args.iter().zip(params) {
                if Phase::of(arg) != phase {
                    continue;
                }
                if tasks_operation == Some("first") && matches!(arg.kind, ExprKind::Function { .. })
                {
                    self.body.function_result_ctx = Some(Ctx::TasksFirstResult);
                }
                let ty = self.expr(arg, Some(param));
                self.body.function_result_ctx = None;
                self.expect(arg.span, &ty, param, Ctx::Default, Some(arg));
            }
        }
        self.end_explicit(settle);
    }

    pub(crate) fn report_arity(&mut self, span: Span, given: usize, needed: usize) {
        self.report(
            tero_rules::expressions::call::POSITIONAL,
            span,
            format!("the call gives {given} argument(s) but {needed} are needed"),
        );
    }

    fn type_arguments(
        &mut self,
        expr: &Expr,
        call: &Call,
        def: DefId,
        count: usize,
    ) -> (Vec<T>, Option<Settle>) {
        let vars: Vec<T> = (0..count)
            .map(|_| self.fresh(VarOrigin::Generic, expr.span))
            .collect();
        if call.type_args.is_empty() {
            return (vars, None);
        }
        let mut converted: Vec<T> = call
            .type_args
            .iter()
            .map(|arg| {
                let ty = self.convert_type(arg);
                self.t_from_ty(ty, None)
            })
            .collect();
        let mut malformed = false;
        if converted.len() != count {
            let name = self.def_name(def).to_string();
            self.report(
                tero_rules::types::generic::args::COMPLETE,
                expr.span,
                format!(
                    "`{name}` takes {count} type argument(s), found {}",
                    converted.len()
                ),
            );
            malformed = true;
            converted.truncate(count);
            while converted.len() < count {
                converted.push(T::Error);
            }
        }
        let settle = Settle::new(vars.clone(), converted, &call.type_args, malformed);
        (vars, Some(settle))
    }

    fn call_declared(
        &mut self,
        expr: &Expr,
        call: &Call,
        def: DefId,
        expected: Option<&T>,
    ) -> (T, Vec<T>) {
        let Some(sig) = self.sig(def) else {
            self.args_untyped(&call.args);
            return (T::Error, Vec::new());
        };
        let kind = self.resolved.defs[def.0 as usize].kind;
        let namespaced = self.resolved.defs[def.0 as usize].namespace.is_some();
        if matches!(kind, DefKind::Function) {
            if call.namespace.is_some() && !namespaced {
                self.report(
                    tero_rules::expressions::call::BARE,
                    expr.span,
                    format!(
                        "`{}` is a free function: call it by its bare name",
                        call.name.text
                    ),
                );
            } else if call.namespace.is_none() && namespaced {
                self.report(
                    tero_rules::expressions::call::QUALIFIED,
                    expr.span,
                    format!("`{}` belongs to a type: qualify the call", call.name.text),
                );
            }
        }
        let (type_args, settle) = self.type_arguments(expr, call, def, sig.type_params as usize);
        let params: Vec<T> = sig
            .params
            .iter()
            .map(|param| self.t_from_ty(*param, Some((def, &type_args))))
            .collect();
        let result = self.t_from_ty(sig.result, Some((def, &type_args)));
        let fails: Vec<T> = sig
            .fails
            .iter()
            .map(|fail| self.t_from_ty(*fail, Some((def, &type_args))))
            .collect();
        if let Some(expected) = expected
            && !self.is_never(expected)
        {
            self.vars.hint(&result, expected);
        }
        let tasks_operation = match kind {
            DefKind::Operation { effect, .. } if effect == self.b.tasks => {
                Some(self.def_name(def).to_string())
            }
            _ => None,
        };
        self.check_arguments(
            expr,
            &call.args,
            &params,
            tasks_operation.as_deref(),
            settle.as_ref(),
        );
        if call.args.len() != params.len() {
            for argument in &type_args {
                self.vars.unify(argument, &T::Error);
            }
        }
        let (target, implicit_needs) = match kind {
            DefKind::Operation { effect, .. } => {
                let tag = call.namespace.as_ref().and_then(|namespace| {
                    namespace
                        .type_args
                        .first()
                        .and_then(|tag| self.tag_def(tag))
                });
                let implicit = self.implicit_needs(effect, &call.name.text);
                (
                    CallTarget::Operation {
                        operation: def,
                        capability: CapRef {
                            capability: effect,
                            tag,
                        },
                    },
                    implicit,
                )
            }
            _ => (CallTarget::Function(def), Vec::new()),
        };
        if sig.type_params > 0 {
            self.body.uses.push(PendingUse {
                def,
                type_args: type_args.clone(),
                site: expr.id,
                span: expr.span,
            });
        }
        self.body.calls.push((
            expr.id,
            PendingCall {
                target,
                type_args,
                fails: fails.clone(),
                implicit_needs,
            },
        ));
        (result, fails)
    }

    fn tag_def(&self, tag: &TypeExpr) -> Option<DefId> {
        match &tag.kind {
            tero_ast::TypeExprKind::Named { name, .. } => match res_of(self.input, name.id) {
                Some(Res::Def(def)) => Some(def),
                _ => None,
            },
            _ => None,
        }
    }

    fn implicit_needs(&self, effect: DefId, operation: &str) -> Vec<CapRef> {
        if effect != self.b.tasks || operation != "within" {
            return Vec::new();
        }
        self.resolved
            .defs
            .iter()
            .find(|def| {
                def.kind == DefKind::Effect
                    && def.name == "Clock"
                    && self.input.graph.modules.iter().any(|module| {
                        module.id == def.module
                            && module.kind
                                == tero_project::ModuleKind::Standard(tero_library::StdModule::Host)
                    })
            })
            .map(|def| {
                vec![CapRef {
                    capability: def.id,
                    tag: None,
                }]
            })
            .unwrap_or_default()
    }

    pub(crate) fn marked_call(&mut self, inner: &Expr, expected: Option<&T>) -> (T, Vec<T>) {
        let (ty, fails) = match &inner.kind {
            ExprKind::Call(call) => self.call_typed(inner, call, expected),
            ExprKind::Catch { failures, call } => {
                self.catch_call(inner, CatchSite::Expression(failures), call)
            }
            _ => (self.expr(inner, expected), Vec::new()),
        };
        self.body.exprs.push((inner.id, ty.clone()));
        (ty, fails)
    }

    pub(crate) fn try_expr(
        &mut self,
        expr: &Expr,
        call: &Expr,
        otherwise: Option<&Expr>,
        expected: Option<&T>,
    ) -> T {
        let unmarked = self.body.unmarked_failures;
        let (ty, fails) = self.marked_call(call, expected);
        if fails.is_empty() && !self.is_error(&ty) && self.body.unmarked_failures == unmarked {
            self.report(
                tero_rules::failures::r#try::EXTRA,
                expr.span,
                "no failure to pass on here: remove `try`",
            );
        }
        match otherwise {
            None => {
                for fail in fails {
                    self.note_failure(fail);
                }
            }
            Some(mapper) => {
                let param = self.failure_union(&fails);
                let result = self.fresh(VarOrigin::Other, mapper.span);
                let expected_mapper = T::Fun(vec![param], Box::new(result));
                let mapper_ty = self.expr(mapper, Some(&expected_mapper));
                if let T::Fun(_, mapped) = self.shallow(&mapper_ty) {
                    self.note_failure(*mapped);
                }
            }
        }
        if let Some(pending) = self
            .body
            .catches
            .iter()
            .find(|(id, _)| *id == call.id)
            .map(|(_, pending)| pending.clone())
        {
            self.body.catches.push((expr.id, pending));
        }
        ty
    }

    fn failure_union(&mut self, fails: &[T]) -> T {
        match fails {
            [] => T::Error,
            [single] => single.clone(),
            many => {
                let ids: Option<Vec<TyId>> = many.iter().map(|fail| self.ty_from_t(fail)).collect();
                match ids {
                    Some(ids) => match self.typed.types.union(&ids) {
                        Ok(union) => self.t_from_ty(union, None),
                        Err(_) => T::Error,
                    },
                    None => T::Error,
                }
            }
        }
    }

    pub(super) fn catch_call(
        &mut self,
        expr: &Expr,
        site: CatchSite<'_>,
        call: &Expr,
    ) -> (T, Vec<T>) {
        let (value, call_fails) = match &call.kind {
            ExprKind::Call(inner) => {
                let result = self.call_typed(call, inner, None);
                self.body.exprs.push((call.id, result.0.clone()));
                result
            }
            _ => (self.expr(call, None), Vec::new()),
        };
        if self.is_error(&value) {
            return (T::Error, Vec::new());
        }
        let fail_ids: Option<Vec<TyId>> =
            call_fails.iter().map(|fail| self.ty_from_t(fail)).collect();
        let Some(fail_ids) = fail_ids else {
            return (T::Error, Vec::new());
        };
        let not_a_sum = fail_ids.iter().any(|id| {
            matches!(self.typed.types.get(*id), tero_types::Ty::Union(_))
                || matches!(self.typed.types.get(*id), tero_types::Ty::Named { def, .. } if *def == self.b.never)
        });
        if not_a_sum {
            return (T::Error, Vec::new());
        }
        let named: Option<Vec<TyId>> = match site {
            CatchSite::Work | CatchSite::Expression([]) => None,
            CatchSite::Expression(failures) => Some(
                failures
                    .iter()
                    .map(|failure| self.convert_type(failure))
                    .collect(),
            ),
        };
        let placeholder = self.error_ty();
        let outcome = crate::failures::catch_result(
            &mut self.typed.types,
            &self.b,
            placeholder,
            &fail_ids,
            named.as_deref(),
        );
        let (handled, rest, error) = match outcome {
            Err(CatchError::NothingToCatch) if matches!(site, CatchSite::Work) => {
                let never = self.typed.types.intern(tero_types::Ty::Named {
                    def: self.b.never,
                    args: Vec::new(),
                });
                (Vec::new(), Vec::new(), never)
            }
            Err(CatchError::NothingToCatch) => {
                self.report(
                    tero_rules::failures::catch::NOTHING,
                    expr.span,
                    "this call can't fail: remove `catch`",
                );
                return (T::Error, Vec::new());
            }
            Err(CatchError::NotFailedWith(_)) => {
                self.report(
                    tero_rules::failures::catch::UNKNOWN,
                    expr.span,
                    "this call can't fail with the type that `catch` names",
                );
                return (T::Error, Vec::new());
            }
            Err(CatchError::Union(UnionError::Duplicate(_))) => {
                self.report(
                    tero_rules::failures::union::IDENTITY,
                    expr.span,
                    "the catch list names the same type more than once",
                );
                return (T::Error, Vec::new());
            }
            Err(CatchError::Union(UnionError::NotASumType(_))) => {
                self.report(
                    tero_rules::failures::union::MEMBERS,
                    expr.span,
                    "a member of a catch list must be a sum type",
                );
                return (T::Error, Vec::new());
            }
            Ok(info) => (info.handled, info.rest, info.error),
        };
        let result = T::Named(
            self.b.result,
            vec![value.clone(), self.t_from_ty(error, None)],
        );
        let remaining = rest.iter().map(|ty| self.t_from_ty(*ty, None)).collect();
        self.body.catches.push((
            expr.id,
            PendingCatch {
                handled,
                rest,
                error,
                value,
            },
        ));
        (result, remaining)
    }

    pub(crate) fn catch_block(&mut self, expr: &Expr, block: &tero_ast::Block) -> T {
        self.body.fail_scopes.push(Vec::new());
        let unknown_before = self.body.unknown_calls;
        let value = self.block(block, None, Ctx::Default);
        let collected = self.body.fail_scopes.pop().unwrap_or_default();
        let mut ids: Vec<TyId> = Vec::new();
        for fail in &collected {
            if let Some(id) = self.ty_from_t(fail)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        if ids.is_empty() && self.body.unknown_calls > unknown_before {
            return T::Error;
        }
        if ids.is_empty() {
            self.report(
                tero_rules::failures::catch::NOTHING,
                expr.span,
                "nothing in this block can fail: remove `catch`",
            );
            return T::Error;
        }
        let error = match self.typed.types.union(&ids) {
            Ok(error) => error,
            Err(_) => {
                self.report(
                    tero_rules::failures::union::MEMBERS,
                    expr.span,
                    "a catch block can only catch sum types",
                );
                return T::Error;
            }
        };
        let error_t = self.t_from_ty(error, None);
        self.body.catches.push((
            expr.id,
            PendingCatch {
                handled: ids,
                rest: Vec::new(),
                error,
                value: value.clone(),
            },
        ));
        T::Named(self.b.result, vec![value, error_t])
    }

    fn item_of(&self, def: DefId) -> Option<&Item> {
        let reference = self.resolved.defs[def.0 as usize].item;
        self.input
            .program
            .files
            .get(reference.file_index as usize)?
            .items
            .get(reference.item_index as usize)
    }

    fn provides_of(&self, def: DefId, depth: u32) -> Vec<CapRef> {
        if depth > 8 {
            return Vec::new();
        }
        match self.item_of(def) {
            Some(Item::Handler(handler)) => match res_of(self.input, handler.capability.id) {
                Some(Res::Def(capability)) => vec![CapRef {
                    capability,
                    tag: None,
                }],
                _ => Vec::new(),
            },
            Some(Item::HandlerGroup(group)) => group
                .installs
                .iter()
                .flat_map(|install| self.clause_provides(install, depth + 1))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn clause_provides(&self, clause: &WithClause, depth: u32) -> Vec<CapRef> {
        match &clause.call {
            HandlerCall::Handler { name, .. } => {
                let Some(Res::Def(def)) = res_of(self.input, name.id) else {
                    return Vec::new();
                };
                let mut provided = self.provides_of(def, depth);
                if let Some(reference) = &clause.for_capability
                    && let Some(tag) = &reference.tag
                    && let Some(Res::Def(tag_def)) = res_of(self.input, tag.id)
                {
                    for capability in &mut provided {
                        capability.tag = Some(tag_def);
                    }
                }
                provided
            }
            HandlerCall::MachineRun { machine } => match res_of(self.input, machine.id) {
                Some(Res::Def(def)) => vec![CapRef {
                    capability: def,
                    tag: None,
                }],
                _ => Vec::new(),
            },
        }
    }

    pub(crate) fn with_clause(&mut self, clause: &WithClause) {
        let provides = self.clause_provides(clause, 0);
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                let Some(Res::Def(def)) = res_of(self.input, name.id) else {
                    for arg in args {
                        self.expr(arg, None);
                    }
                    return;
                };
                let kind = self.resolved.defs[def.0 as usize].kind;
                let Some(sig) = self.sig(def) else {
                    for arg in args {
                        self.expr(arg, None);
                    }
                    return;
                };
                let params: Vec<T> = sig
                    .params
                    .iter()
                    .map(|param| self.t_from_ty(*param, None))
                    .collect();
                if args.len() != params.len() {
                    let message = format!(
                        "`{}` takes {} argument(s), found {}",
                        name.text,
                        params.len(),
                        args.len()
                    );
                    self.report(
                        tero_rules::expressions::call::POSITIONAL,
                        name.span,
                        message,
                    );
                    for arg in args {
                        self.expr(arg, None);
                    }
                } else {
                    for (arg, param) in args.iter().zip(&params) {
                        let ty = self.expr(arg, Some(param));
                        self.expect(arg.span, &ty, param, Ctx::Default, Some(arg));
                    }
                }
                let source = if matches!(kind, DefKind::HandlerGroup) {
                    WithSource::HandlerGroup(def)
                } else {
                    WithSource::Handler(def)
                };
                if clause.marked_try {
                    for fail in &sig.fails {
                        let fail = self.t_from_ty(*fail, None);
                        self.note_failure(fail);
                    }
                }
                self.typed.withs.insert(
                    clause.id,
                    WithInfo {
                        source,
                        provides,
                        setup_fails: sig.fails.clone(),
                    },
                );
            }
            HandlerCall::MachineRun { machine } => {
                if let Some(Res::Def(def)) = res_of(self.input, machine.id) {
                    self.typed.withs.insert(
                        clause.id,
                        WithInfo {
                            source: WithSource::MachineRun(def),
                            provides,
                            setup_fails: Vec::new(),
                        },
                    );
                }
            }
        }
    }
}
