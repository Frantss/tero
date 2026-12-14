use tero_base::Span;
use tero_types::{CallInfo, CatchInfo, Instance, ObligationKind, TyId, Use};

use super::{Checker, Deferred, T, VarOrigin};

impl Checker<'_> {
    pub(crate) fn report_unresolved(&mut self, var: u32, fallback: Span) {
        if !self.body.reported_vars.insert(var) {
            return;
        }
        let (origin, span) = self.vars.origin(var);
        let span = if span.is_empty() { fallback } else { span };
        let reported = &mut self.body.reported_spans;
        if reported.contains(&(origin as u8, span)) {
            return;
        }
        reported.push((origin as u8, span));
        match origin {
            VarOrigin::Generic => self.report(
                tero_rules::types::generic::INFER,
                span,
                "the type arguments of this call can't be inferred: write them, as in `Array.empty<Invoice>()`",
            ),
            VarOrigin::Empty => self.report(
                tero_rules::types::collection::empty::LITERAL,
                span,
                "nothing fixes the type of this empty collection: use a typed function such as `Map.empty<String, Decimal>()`",
            ),
            VarOrigin::Variant => self.report(
                tero_rules::types::variant::GENERIC,
                span,
                "nothing fixes the type arguments of this variant: write them after the variant name",
            ),
            VarOrigin::Lambda => self.report(
                tero_rules::expressions::function::INFERENCE_FAILS,
                span,
                "nothing fixes the parameter types of this function value: they come from the context it is written in and from its own body, never from a later use",
            ),
            VarOrigin::Other => self.report(
                tero_rules::types::infer::UNRESOLVED,
                span,
                "inference can't find exactly one type for this expression",
            ),
        }
    }

    fn zonk(&mut self, ty: &T) -> TyId {
        let mut open = Vec::new();
        self.vars.unresolved(ty, &mut open);
        if !open.is_empty() {
            return self.error_ty();
        }
        match self.ty_from_t(ty) {
            Some(id) => id,
            None => self.error_ty(),
        }
    }

    fn collect_unresolved(&mut self, ty: &T, found: &mut Vec<u32>) {
        self.vars.unresolved(ty, found);
    }

    fn run_deferred(&mut self) {
        let deferred = std::mem::take(&mut self.body.deferred);
        for check in deferred {
            match check {
                Deferred::Negate { span, ty } => {
                    self.negate_operand(span, &ty);
                }
                Deferred::Arithmetic { span, additive, ty } => {
                    self.arithmetic_operand(span, additive, &ty);
                }
                Deferred::Division { span, ty } => {
                    self.division_operand(span, &ty);
                }
                Deferred::Ordering { span, ty } => self.check_orderable(span, &ty),
                Deferred::Equality { span, ty } => self.check_comparable(span, &ty),
                Deferred::Printable { span, ty } => self.check_printable(&ty, span),
                Deferred::MapKey { span, ty } => self.check_key(span, &ty),
            }
        }
    }

    fn check_nonzero_arguments(&mut self) {
        let uses = self.body.uses.clone();
        for used in uses {
            let Some(sig) = self.sig(used.def) else {
                continue;
            };
            let mut demanded = std::collections::BTreeSet::new();
            for ty in sig.params.iter().chain(std::iter::once(&sig.result)) {
                self.nonzero_params_in(*ty, used.def, &mut demanded);
            }
            for index in demanded {
                let Some(argument) = used.type_args.get(index as usize) else {
                    continue;
                };
                let shown = self.vars.deep(argument);
                if let T::Param(owner, parameter) = shown {
                    self.note_param_obligations(
                        vec![(owner, parameter)],
                        ObligationKind::NonZeroArgument,
                        tero_rules::types::nonzero::ARGS,
                        used.span,
                    );
                    continue;
                }
                let accepted =
                    matches!(shown, T::Var(_) | T::Error) || self.number_of(&shown).is_some();
                if !accepted {
                    self.report_undecided(
                        tero_rules::types::nonzero::ARGS,
                        used.span,
                        "a NonZero of a type other than Int, Float or Decimal",
                    );
                    break;
                }
            }
        }
    }

    pub(crate) fn finish_body(&mut self) {
        self.run_deferred();
        self.check_nonzero_arguments();
        let mut found: Vec<u32> = Vec::new();
        let exprs = self.body.exprs.clone();
        let patterns = self.body.patterns.clone();
        let locals: Vec<_> = self
            .body
            .locals
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        let calls = self.body.calls.clone();
        let uses = self.body.uses.clone();
        for (_, ty) in &exprs {
            self.collect_unresolved(ty, &mut found);
        }
        for (_, ty) in &patterns {
            self.collect_unresolved(ty, &mut found);
        }
        for (_, ty) in &locals {
            self.collect_unresolved(ty, &mut found);
        }
        for (_, call) in &calls {
            for ty in call.type_args.iter().chain(&call.fails) {
                self.collect_unresolved(ty, &mut found);
            }
        }
        for used in &uses {
            for ty in &used.type_args {
                self.collect_unresolved(ty, &mut found);
            }
        }
        let anchor = self.input.anchor();
        let mut ordered = found.clone();
        ordered.sort_by_key(|var| {
            let (_, span) = self.vars.origin(*var);
            (span.file, span.start, *var)
        });
        let lambda_first = ordered
            .iter()
            .any(|var| self.vars.origin(*var).0 == VarOrigin::Lambda);
        for var in ordered {
            if lambda_first && self.vars.origin(var).0 != VarOrigin::Lambda {
                continue;
            }
            self.report_unresolved(var, anchor);
        }
        for (node, ty) in &exprs {
            let id = self.zonk(ty);
            self.typed.expr_types.insert(*node, id);
        }
        for (node, ty) in &patterns {
            let id = self.zonk(ty);
            self.typed.pattern_types.insert(*node, id);
        }
        for (local, ty) in &locals {
            let id = self.zonk(ty);
            self.typed.local_types.insert(*local, id);
        }
        for (node, call) in &calls {
            let type_args: Vec<TyId> = call.type_args.iter().map(|ty| self.zonk(ty)).collect();
            let fails: Vec<TyId> = call.fails.iter().map(|ty| self.zonk(ty)).collect();
            self.typed.calls.insert(
                *node,
                CallInfo {
                    target: call.target,
                    type_args,
                    fails,
                    implicit_needs: call.implicit_needs.clone(),
                },
            );
        }
        let catches = self.body.catches.clone();
        for (node, pending) in &catches {
            let value = self.zonk(&pending.value);
            let result = self.typed.types.intern(tero_types::Ty::Named {
                def: self.b.result,
                args: vec![value, pending.error],
            });
            self.typed.catches.insert(
                *node,
                CatchInfo {
                    handled: pending.handled.clone(),
                    rest: pending.rest.clone(),
                    error: pending.error,
                    result,
                },
            );
        }
        if let Some(owner) = self.body.owner {
            for used in &uses {
                let type_args: Vec<TyId> = used.type_args.iter().map(|ty| self.zonk(ty)).collect();
                self.typed.uses.push(Use {
                    instance: Instance {
                        def: used.def,
                        type_args,
                    },
                    caller: owner,
                    site: used.site,
                    span: used.span,
                });
            }
        }
        self.body = Default::default();
    }
}
