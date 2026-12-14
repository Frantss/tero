use tero_ast::{CapabilityRef, TypeExpr, TypeExprKind};
use tero_resolve::{DefKind, Res};
use tero_types::{CapRef, ObligationKind, ParamObligation, Ty, TyId};

use super::{Checker, PendingTypeCheck, res_of};

impl Checker<'_> {
    pub(crate) fn convert_type(&mut self, expr: &TypeExpr) -> TyId {
        self.convert(expr, false)
    }

    fn convert(&mut self, expr: &TypeExpr, union_allowed: bool) -> TyId {
        match &expr.kind {
            TypeExprKind::Named { name, args } => self.convert_named(expr, name, args),
            TypeExprKind::Function { params, result } => {
                let params: Vec<TyId> = params
                    .iter()
                    .map(|param| self.convert(param, false))
                    .collect();
                let result = self.convert(result, false);
                self.typed.types.intern(Ty::Function { params, result })
            }
            TypeExprKind::Union(members) => {
                if !union_allowed {
                    self.report(
                        tero_rules::failures::union::WHERE,
                        expr.span,
                        "a union of failure types stands only as the error type of a Result and in a catch list",
                    );
                }
                self.convert_union(expr, members)
            }
        }
    }

    pub(crate) fn convert_union(&mut self, expr: &TypeExpr, members: &[TypeExpr]) -> TyId {
        let mut ids = Vec::new();
        let mut valid = true;
        for member in members {
            let id = self.convert(member, false);
            if !super::index::is_sum(self.typed, id) {
                if !matches!(self.typed.types.get(id), Ty::Error) {
                    self.report(
                        tero_rules::failures::union::MEMBERS,
                        member.span,
                        "a member of a union must be a sum type",
                    );
                }
                valid = false;
            } else if ids.contains(&id) {
                self.report(
                    tero_rules::failures::union::IDENTITY,
                    member.span,
                    "this union names the same type more than once",
                );
                valid = false;
            }
            ids.push(id);
        }
        if !valid {
            return self.error_ty();
        }
        match self.typed.types.union(&ids) {
            Ok(id) => id,
            Err(_) => {
                self.report(
                    tero_rules::failures::union::MEMBERS,
                    expr.span,
                    "a member of a union must be a sum type",
                );
                self.error_ty()
            }
        }
    }

    fn convert_named(&mut self, expr: &TypeExpr, name: &tero_ast::Name, args: &[TypeExpr]) -> TyId {
        let Some(res) = res_of(self.input, name.id) else {
            return self.error_ty();
        };
        match res {
            Res::TypeParam { owner, index } => {
                if !args.is_empty() {
                    self.report(
                        tero_rules::types::generic::args::COMPLETE,
                        expr.span,
                        format!("the type parameter `{}` takes no type arguments", name.text),
                    );
                }
                self.typed.types.intern(Ty::Param { owner, index })
            }
            Res::Def(def) => match self.resolved.defs[def.0 as usize].kind {
                DefKind::Type => self.convert_generic(expr, name, def, args),
                DefKind::Machine => self.typed.types.intern(Ty::Named {
                    def,
                    args: Vec::new(),
                }),
                _ => self.error_ty(),
            },
            _ => self.error_ty(),
        }
    }

    fn convert_generic(
        &mut self,
        expr: &TypeExpr,
        name: &tero_ast::Name,
        def: tero_resolve::DefId,
        args: &[TypeExpr],
    ) -> TyId {
        let Some(info) = self.typed.type_defs.get(&def) else {
            return self.error_ty();
        };
        let arity = info.params as usize;
        if args.len() != arity {
            let message = if args.is_empty() {
                format!(
                    "`{}` is generic and needs {arity} type argument(s) here",
                    name.text
                )
            } else {
                format!(
                    "`{}` takes {arity} type argument(s), found {}",
                    name.text,
                    args.len()
                )
            };
            self.report(
                tero_rules::types::generic::args::COMPLETE,
                expr.span,
                message,
            );
            for arg in args {
                self.convert(arg, false);
            }
            return self.error_ty();
        }
        let converted: Vec<TyId> = args
            .iter()
            .enumerate()
            .map(|(index, arg)| self.convert(arg, def == self.b.result && index == 1))
            .collect();
        self.check_type_args(def, &converted, args);
        if def == self.b.final_snapshot {
            return match self.typed.types.get(converted[0]).clone() {
                Ty::Named { def: machine, .. }
                    if self.resolved.defs[machine.0 as usize].kind == DefKind::Machine =>
                {
                    self.typed.types.intern(Ty::FinalSnapshot { machine })
                }
                Ty::Error => self.error_ty(),
                _ => {
                    self.report(
                        tero_rules::machines::done::TYPE,
                        args[0].span,
                        "`FinalSnapshot` takes a machine",
                    );
                    self.error_ty()
                }
            };
        }
        self.typed.types.intern(Ty::Named {
            def,
            args: converted,
        })
    }

    fn check_type_args(&mut self, def: tero_resolve::DefId, converted: &[TyId], args: &[TypeExpr]) {
        let spans: Vec<tero_base::Span> = args.iter().map(|arg| arg.span).collect();
        if let Some(pending) = &mut self.deferred_type_checks {
            pending.push(PendingTypeCheck {
                def,
                converted: converted.to_vec(),
                spans,
                owner: self.conv_owner,
            });
            return;
        }
        self.run_type_check(def, converted, &spans);
    }

    pub(crate) fn run_deferred_type_checks(&mut self) {
        let pending = self.deferred_type_checks.take().unwrap_or_default();
        let saved = self.conv_owner;
        for check in pending {
            self.conv_owner = check.owner;
            self.run_type_check(check.def, &check.converted, &check.spans);
        }
        self.conv_owner = saved;
    }

    fn run_type_check(
        &mut self,
        def: tero_resolve::DefId,
        converted: &[TyId],
        spans: &[tero_base::Span],
    ) {
        if def == self.b.non_zero {
            let argument = self.t_from_ty(converted[0], None);
            let accepted = self.number_of(&argument).is_some()
                || matches!(argument, super::T::Param(..) | super::T::Error);
            if !accepted {
                self.report_undecided(
                    tero_rules::types::nonzero::ARGS,
                    spans[0],
                    "a NonZero of a type other than Int, Float or Decimal",
                );
            }
        }
        for index in self.nonzero_params_of(def) {
            let (Some(argument), Some(span)) =
                (converted.get(index as usize), spans.get(index as usize))
            else {
                continue;
            };
            let argument = self.t_from_ty(*argument, None);
            let accepted = self.number_of(&argument).is_some()
                || matches!(argument, super::T::Param(..) | super::T::Error);
            if !accepted {
                self.report_undecided(
                    tero_rules::types::nonzero::ARGS,
                    *span,
                    "a NonZero of a type other than Int, Float or Decimal",
                );
            }
        }
        if def == self.b.map || def == self.b.set {
            let key = self.t_from_ty(converted[0], None);
            let dependency = self.dependency(&key);
            if dependency.definite {
                self.report(
                    tero_rules::types::map::KEY,
                    spans[0],
                    "a type that holds a function value can't be a map key or a set item",
                );
            } else if dependency.address {
                self.report(
                    tero_rules::machines::address::EQUALITY,
                    spans[0],
                    "a type that holds an address can't be a map key or a set item",
                );
            }
            self.record_param_obligations(
                dependency.params.clone(),
                ObligationKind::NoFunctionInside,
                tero_rules::types::map::KEY,
                spans[0],
            );
            self.record_param_obligations(
                dependency.params,
                ObligationKind::NoAddressInside,
                tero_rules::machines::address::EQUALITY,
                spans[0],
            );
        }
    }

    pub(crate) fn record_param_obligations(
        &mut self,
        params: Vec<(tero_resolve::DefId, u32)>,
        kind: ObligationKind,
        rule: tero_rules::RuleId,
        span: tero_base::Span,
    ) {
        let Some(owner) = self.conv_owner else {
            return;
        };
        for (param_owner, param) in params {
            if param_owner != owner {
                continue;
            }
            let list = self.declared_obligations.entry(owner).or_default();
            if !list
                .iter()
                .any(|existing| existing.kind == kind && existing.param == param)
            {
                list.push(ParamObligation {
                    kind,
                    param,
                    rule,
                    span,
                });
            }
        }
    }

    pub(crate) fn capability_ref(&mut self, reference: &CapabilityRef) -> Option<CapRef> {
        let Some(Res::Def(capability)) = res_of(self.input, reference.name.id) else {
            return None;
        };
        let tag = match &reference.tag {
            Some(tag) => match res_of(self.input, tag.id) {
                Some(Res::Def(def)) => Some(def),
                _ => None,
            },
            None => None,
        };
        Some(CapRef { capability, tag })
    }
}
