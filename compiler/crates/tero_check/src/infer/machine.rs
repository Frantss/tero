use tero_ast::{
    Body, Call, Expr, ExprKind, FieldInit, MachineDecl, MatchExpr, StateItem, Transition,
    TransitionTarget,
};
use tero_resolve::{DefId, DefKind, MachineOp, Res};
use tero_types::{CallTarget, FieldRef};

use super::call::CatchSite;
use super::expr::FieldSpec;
use super::mismatch::Ctx;
use super::{Checker, PendingCall, T, local_binder, res_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutcomeSite {
    On,
    After,
    Work,
}

#[derive(Clone, Debug)]
pub(crate) struct MachineScope {
    pub(crate) context: T,
    pub(crate) rejection: T,
    pub(crate) in_initial: bool,
}

impl Checker<'_> {
    pub(crate) fn check_machine(&mut self, def: DefId, decl: &MachineDecl) {
        let Some(info) = self.typed.machines.get(&def).cloned() else {
            return;
        };
        self.begin_body(def);
        for (param, ty) in decl.params.iter().zip(&info.parameters) {
            if let tero_ast::Binder::Name(name) = &param.binder
                && let Some(local) = local_binder(self.input, name.id)
            {
                let ty = self.t_from_ty(*ty, None);
                self.body.locals.insert(local, ty);
            }
        }
        let context = self.t_from_ty(info.context, None);
        let event = self.t_from_ty(info.event, None);
        let rejection = self.t_from_ty(info.rejection, None);
        self.body.machine = Some(MachineScope {
            context: context.clone(),
            rejection,
            in_initial: false,
        });
        if let Some(initial) = &decl.initial {
            if let Some(scope) = self.body.machine.as_mut() {
                scope.in_initial = true;
            }
            self.block(initial, Some(&context), Ctx::Default);
            if let Some(scope) = self.body.machine.as_mut() {
                scope.in_initial = false;
            }
        }
        for state in &decl.states {
            for (field, spec) in state
                .fields
                .iter()
                .zip(self.state_fields(def, &state.name.text))
            {
                if let Some(local) = local_binder(self.input, field.name.id) {
                    self.body.locals.insert(local, spec.ty);
                }
            }
            for item in &state.items {
                match item {
                    StateItem::On(on) => {
                        self.pattern(&on.pattern, &event);
                        self.guard(on.guard.as_ref());
                        self.outcome(&on.outcome, OutcomeSite::On);
                    }
                    StateItem::After(after) => {
                        let duration = self.named(self.b.duration);
                        let ty = self.expr(&after.duration, Some(&duration));
                        self.expect(
                            after.duration.span,
                            &ty,
                            &duration,
                            Ctx::AfterDuration,
                            Some(&after.duration),
                        );
                        self.outcome(&after.outcome, OutcomeSite::After);
                    }
                    StateItem::Work(work) => {
                        let (result, _) = self.catch_call(&work.call, CatchSite::Work, &work.call);
                        for arm in &work.arms {
                            for pattern in &arm.patterns {
                                self.pattern(pattern, &result);
                            }
                            self.guard(arm.guard.as_ref());
                            self.outcome_body(&arm.body, OutcomeSite::Work);
                        }
                    }
                }
            }
        }
        self.body.machine = None;
        self.finish_body();
    }

    fn state_fields(&self, machine: DefId, state: &str) -> Vec<FieldSpec> {
        let Some(index) = self.typed.machines.get(&machine).and_then(|info| {
            info.states
                .iter()
                .position(|candidate| candidate.name == state)
        }) else {
            return Vec::new();
        };
        self.field_specs(machine, &[], Some(index))
            .unwrap_or_default()
    }

    fn guard(&mut self, guard: Option<&Expr>) {
        if let Some(guard) = guard {
            let bool_t = self.bool_t();
            let ty = self.expr(guard, Some(&bool_t));
            self.expect(guard.span, &ty, &bool_t, Ctx::Guard, Some(guard));
        }
    }

    fn outcome_body(&mut self, body: &Body, site: OutcomeSite) {
        match body {
            Body::Expr(value) => self.outcome(value, site),
            Body::Block(block) => self.report(
                tero_rules::machines::target::TYPE,
                block.span,
                "a transition is not a block: give a target, `stay` or `reject`",
            ),
        }
    }

    pub(crate) fn outcome(&mut self, expr: &Expr, site: OutcomeSite) {
        self.typed.machine_outcomes.insert(expr.id);
        match &expr.kind {
            ExprKind::Paren(inner) => self.outcome(inner, site),
            ExprKind::Transition(transition) => self.transition(transition),
            ExprKind::Reject(inner) => {
                if site != OutcomeSite::On {
                    self.report(
                        tero_rules::machines::reject::EVENTS_ONLY,
                        expr.span,
                        "`reject` refuses an event, so it appears only on an `on` line",
                    );
                }
                let Some(rejection) = self
                    .body
                    .machine
                    .as_ref()
                    .map(|scope| scope.rejection.clone())
                else {
                    return;
                };
                let ty = self.expr(inner, Some(&rejection));
                self.expect(inner.span, &ty, &rejection, Ctx::RejectType, Some(inner));
            }
            ExprKind::Match(matched) => self.match_outcome(matched, site),
            _ => {
                self.report(
                    tero_rules::machines::target::TYPE,
                    expr.span,
                    "an outcome is a target, `stay`, `reject` or a `match` of them",
                );
                self.expr(expr, None);
            }
        }
    }

    fn match_outcome(&mut self, matched: &MatchExpr, site: OutcomeSite) {
        let scrutinees: Vec<T> = matched
            .scrutinees
            .iter()
            .map(|scrutinee| self.expr(scrutinee, None))
            .collect();
        for arm in &matched.arms {
            for (pattern, scrutinee) in arm.patterns.iter().zip(&scrutinees) {
                self.pattern(pattern, scrutinee);
            }
            self.guard(arm.guard.as_ref());
            self.outcome_body(&arm.body, site);
        }
    }

    fn transition(&mut self, transition: &Transition) {
        if let TransitionTarget::State { name, fields } = &transition.target {
            let state = match res_of(self.input, name.id) {
                Some(Res::Def(def)) => match self.resolved.defs[def.0 as usize].kind {
                    DefKind::State { machine, index } => Some((machine, index)),
                    _ => None,
                },
                _ => None,
            };
            match state {
                Some((machine, index)) => {
                    let specs = self.field_specs(machine, &[], Some(index as usize));
                    match (specs, fields) {
                        (Some(specs), Some(inits)) => self.field_inits(
                            machine,
                            Some(index),
                            inits,
                            &specs,
                            tero_rules::machines::target::FIELDS,
                            name.span,
                            true,
                        ),
                        (Some(_), None) => self.report(
                            tero_rules::machines::target::FIELDS,
                            name.span,
                            format!("the state `{}` has fields: give them in braces", name.text),
                        ),
                        (None, Some(inits)) => {
                            self.report(
                                tero_rules::machines::target::FIELDS,
                                name.span,
                                format!("the state `{}` has no fields", name.text),
                            );
                            self.values_only(inits);
                        }
                        (None, None) => {}
                    }
                }
                None => {
                    if let Some(inits) = fields {
                        self.values_only(inits);
                    }
                }
            }
        }
        if let Some(set) = &transition.set {
            let context = self
                .body
                .machine
                .as_ref()
                .map(|scope| scope.context.clone());
            let record = context.and_then(|context| match self.shallow(&context) {
                T::Named(def, args) => self.field_specs(def, &args, None).map(|specs| (def, specs)),
                _ => None,
            });
            match record {
                Some((def, specs)) => self.field_inits(
                    def,
                    None,
                    set,
                    &specs,
                    tero_rules::machines::set::FIELDS,
                    transition.span,
                    false,
                ),
                None => {
                    self.report(
                        tero_rules::machines::set::FIELDS,
                        transition.span,
                        "the context of this machine has no fields to set",
                    );
                    self.values_only(set);
                }
            }
        }
    }

    fn values_only(&mut self, inits: &[FieldInit]) {
        self.field_values_only(inits);
    }

    #[allow(clippy::too_many_arguments)]
    fn field_inits(
        &mut self,
        owner: DefId,
        variant: Option<u32>,
        inits: &[FieldInit],
        specs: &[FieldSpec],
        rule: tero_rules::RuleId,
        span: tero_base::Span,
        complete: bool,
    ) {
        let _ = variant;
        let mut given: Vec<&str> = Vec::new();
        for init in inits {
            match init {
                FieldInit::Field { name, value } => {
                    let Some((index, spec)) = specs
                        .iter()
                        .enumerate()
                        .find(|(_, spec)| spec.name == name.text)
                    else {
                        self.report(
                            rule,
                            name.span,
                            format!("there is no field `{}` here", name.text),
                        );
                        if let Some(value) = value {
                            self.expr(value, Some(&T::Error));
                        }
                        continue;
                    };
                    if given.contains(&name.text.as_str()) {
                        self.report(
                            rule,
                            name.span,
                            format!("the field `{}` is given twice", name.text),
                        );
                    }
                    given.push(&name.text);
                    self.typed.fields.insert(
                        name.id,
                        FieldRef {
                            owner,
                            index: index as u32,
                        },
                    );
                    let ty = match value {
                        Some(value) => self.expr(value, Some(&spec.ty)),
                        None => self.name_value(name),
                    };
                    let at = value.as_ref().map_or(name.span, |value| value.span);
                    self.expect(at, &ty, &spec.ty, Ctx::Default, value.as_ref());
                }
                FieldInit::Spread { value, span } => {
                    self.report(rule, *span, "a spread is not allowed here");
                    self.expr(value, Some(&T::Error));
                }
            }
        }
        if complete {
            for spec in specs {
                if !given.contains(&spec.name.as_str()) {
                    self.report(
                        rule,
                        span,
                        format!("the field `{}` is not given", spec.name),
                    );
                }
            }
        }
    }

    pub(crate) fn machine_context(&mut self, span: tero_base::Span) -> T {
        match &self.body.machine {
            Some(scope) if scope.in_initial => {
                self.report(
                    tero_rules::machines::context::NOT_IN_INITIAL,
                    span,
                    "`context` is the value `initial` makes, so `initial` can't read it",
                );
                T::Error
            }
            Some(scope) => scope.context.clone(),
            None => T::Error,
        }
    }

    pub(crate) fn machine_call(
        &mut self,
        expr: &Expr,
        call: &Call,
        machine: DefId,
        op: MachineOp,
    ) -> (T, Vec<T>) {
        let Some(info) = self.typed.machines.get(&machine).cloned() else {
            self.args_untyped(&call.args);
            return (T::Error, Vec::new());
        };
        let state = T::Named(machine, Vec::new());
        let address = T::Named(self.b.address, vec![state.clone()]);
        let snapshot = T::Named(self.b.snapshot, vec![state]);
        let ended = T::Named(self.b.machine_ended, Vec::new());
        let event = self.t_from_ty(info.event, None);
        let rejection = self.t_from_ty(info.rejection, None);
        let can_reject = !self.is_never(&rejection);
        let (params, result, fails) = match op {
            MachineOp::Start => (
                info.parameters
                    .iter()
                    .map(|ty| self.t_from_ty(*ty, None))
                    .collect(),
                address,
                Vec::new(),
            ),
            MachineOp::Send => (vec![address, event], self.unit_t(), vec![ended]),
            MachineOp::Wait => {
                let mut fails = Vec::new();
                if can_reject {
                    fails.push(rejection);
                }
                fails.push(ended);
                (vec![address, event], snapshot, fails)
            }
            MachineOp::Snapshot => (vec![address], snapshot, vec![ended]),
            MachineOp::Done => {
                if !info.states.iter().any(|state| state.is_final) {
                    self.report(
                        tero_rules::machines::done::FINAL_REQUIRED,
                        expr.span,
                        "`done` needs a machine with a final state",
                    );
                }
                if !info.states.iter().any(|state| state.is_final) {
                    self.args_untyped(&call.args);
                    return (T::Error, Vec::new());
                }
                (vec![address], T::Final(machine), Vec::new())
            }
            MachineOp::Run => {
                self.args_untyped(&call.args);
                return (T::Error, Vec::new());
            }
        };
        self.check_arguments(expr, &call.args, &params, None, None);
        self.body.calls.push((
            expr.id,
            PendingCall {
                target: CallTarget::Machine { machine, op },
                type_args: Vec::new(),
                fails: fails.clone(),
                implicit_needs: Vec::new(),
            },
        ));
        (result, fails)
    }

    pub(crate) fn snapshot_field(&self, machine: DefId, name: &str) -> Option<(FieldRef, T)> {
        let owner = self.b.snapshot;
        match name {
            "state" => Some((FieldRef { owner, index: 0 }, T::Named(machine, Vec::new()))),
            "context" => {
                let info = self.typed.machines.get(&machine)?;
                Some((
                    FieldRef { owner, index: 1 },
                    self.t_from_ty(info.context, None),
                ))
            }
            _ => None,
        }
    }
}
