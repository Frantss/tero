use tero_ast::visit::{Visit, walk_block, walk_expr};
use tero_ast::{Body, Expr, ExprKind, Item, MachineDecl, StateItem, StateKind};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::{DefId, DefKind, Res};
use tero_types::{CallTarget, MachineInfo, Ty, TyId, TypeDefKind, TypedProgram};

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    for (file_index, file) in input.program.files.iter().enumerate() {
        if !input.is_user_file(file.file) {
            continue;
        }
        for (item_index, item) in file.items.iter().enumerate() {
            match item {
                Item::Machine(decl) => {
                    let def = input.resolved.defs.iter().find(|def| {
                        def.kind == DefKind::Machine
                            && def.item.file_index as usize == file_index
                            && def.item.item_index as usize == item_index
                    });
                    let Some(def) = def else { continue };
                    let Some(info) = typed.machines.get(&def.id) else {
                        continue;
                    };
                    Machine {
                        own: def.id,
                        input,
                        typed,
                        diagnostics,
                        decl,
                        info,
                    }
                    .check();
                }
                Item::Handler(handler) if handler.body.is_some() => {
                    if let Some(Res::Def(implemented)) = input.resolved.res(handler.capability.id)
                        && typed.machines.contains_key(&implemented)
                    {
                        diagnostics.push(Diagnostic::undecided(
                            tero_rules::machines::capability::FAKE_FORM,
                            handler.capability.span,
                            "a handler for a machine",
                        ));
                    }
                }
                _ => {}
            }
        }
    }
}

struct Targets(Vec<String>);

impl Visit for Targets {
    fn expr(&mut self, expr: &Expr) {
        if let ExprKind::Transition(transition) = &expr.kind
            && let tero_ast::TransitionTarget::State { name, .. } = &transition.target
        {
            self.0.push(name.text.clone());
        }
    }
}

struct Machine<'a> {
    own: DefId,
    input: &'a CheckInput<'a>,
    typed: &'a TypedProgram,
    diagnostics: &'a mut Diagnostics,
    decl: &'a MachineDecl,
    info: &'a MachineInfo,
}

impl Machine<'_> {
    fn check(&mut self) {
        self.types();
        self.initial();
        self.states();
        self.reachability();
        self.purity();
        self.needs();
    }

    /// Every state must be reachable from the start state through the targets of `on` lines,
    /// `after` lines and work arms ([machines.state.unreachable]). `stay` and `reject` reach
    /// nothing new. The walk visits each state and each target once.
    fn reachability(&mut self) {
        let states = &self.decl.states;
        let Some(start) = states
            .iter()
            .position(|state| state.kind == StateKind::Start)
        else {
            return;
        };
        let index: std::collections::HashMap<&str, usize> = states
            .iter()
            .enumerate()
            .map(|(position, state)| (state.name.text.as_str(), position))
            .collect();
        let mut seen = vec![false; states.len()];
        seen[start] = true;
        let mut pending = vec![start];
        while let Some(current) = pending.pop() {
            crate::work::work!(MACHINES);
            let mut targets = Targets(Vec::new());
            for item in &states[current].items {
                match item {
                    StateItem::On(on) => walk_expr(&mut targets, &on.outcome),
                    StateItem::After(after) => walk_expr(&mut targets, &after.outcome),
                    StateItem::Work(work) => {
                        for arm in &work.arms {
                            match &arm.body {
                                Body::Expr(value) => walk_expr(&mut targets, value),
                                Body::Block(block) => walk_block(&mut targets, block),
                            }
                        }
                    }
                }
            }
            for name in targets.0 {
                crate::work::work!(MACHINES);
                if let Some(&next) = index.get(name.as_str())
                    && !seen[next]
                {
                    seen[next] = true;
                    pending.push(next);
                }
            }
        }
        let unreachable: Vec<(Span, String)> = states
            .iter()
            .zip(&seen)
            .filter(|(_, reached)| !**reached)
            .map(|(state, _)| (state.name.span, state.name.text.clone()))
            .collect();
        for (span, name) in unreachable {
            self.report(
                tero_rules::machines::state::UNREACHABLE,
                span,
                &format!("no transition from the start state leads to the state `{name}`"),
            );
        }
    }

    fn is_named(&self, ty: TyId, def: DefId) -> bool {
        matches!(self.typed.types.get(ty), Ty::Named { def: found, .. } if *found == def)
    }

    fn types(&mut self) {
        let Some(builtins) = self.typed.builtins else {
            return;
        };
        let sum = |ty: TyId| {
            matches!(
                self.typed.types.get(ty),
                Ty::Named { def, .. }
                    if matches!(
                        self.typed.type_defs.get(def).map(|info| &info.kind),
                        Some(TypeDefKind::Sum(_))
                    )
            )
        };
        let context = self.info.context;
        let record = matches!(
            self.typed.types.get(context),
            Ty::Named { def, .. }
                if matches!(
                    self.typed.type_defs.get(def).map(|info| &info.kind),
                    Some(TypeDefKind::Record(_))
                )
        );
        if !record
            && !self.is_named(context, builtins.unit)
            && *self.typed.types.get(context) != Ty::Error
        {
            self.report(
                tero_rules::machines::decl::CONTEXT_TYPE,
                self.decl.context.span,
                "the context of a machine is a record type or Unit",
            );
        }
        if !sum(self.info.event) && *self.typed.types.get(self.info.event) != Ty::Error {
            self.report(
                tero_rules::machines::decl::EVENT_TYPE,
                self.decl.event.span,
                "the event type of a machine is a sum type",
            );
        }
        if !sum(self.info.rejection)
            && !self.is_named(self.info.rejection, builtins.never)
            && *self.typed.types.get(self.info.rejection) != Ty::Error
        {
            self.report(
                tero_rules::machines::decl::REJECTION_TYPE,
                self.decl.rejection.span,
                "the rejection type of a machine is a sum type or Never",
            );
        }
    }

    fn report(&mut self, rule: tero_rules::RuleId, span: Span, message: &str) {
        self.diagnostics.push(Diagnostic::rule(rule, span, message));
    }

    fn initial(&mut self) {
        let Some(builtins) = self.typed.builtins else {
            return;
        };
        let unit_context = self.is_named(self.info.context, builtins.unit);
        match &self.decl.initial {
            None if !self.decl.params.is_empty() && unit_context => self.report(
                tero_rules::machines::initial::UNIT,
                self.decl.name.span,
                "a machine whose context is Unit has no parameters: they are read only in `initial`, and it has none",
            ),
            None if !self.decl.params.is_empty() => self.report(
                tero_rules::machines::initial::REQUIRED,
                self.decl.name.span,
                "a machine with parameters has an `initial` block",
            ),
            None if !unit_context && *self.typed.types.get(self.info.context) != Ty::Error => self
                .report(
                    tero_rules::machines::initial::CONTEXT_REQUIRED,
                    self.decl.name.span,
                    "a machine whose context isn't Unit has an `initial` block",
                ),
            Some(block) if unit_context => self.report(
                tero_rules::machines::initial::UNIT,
                block.span,
                "a machine whose context is Unit has no `initial` block",
            ),
            _ => {}
        }
    }

    fn states(&mut self) {
        let starts = self
            .decl
            .states
            .iter()
            .filter(|state| state.kind == StateKind::Start)
            .count();
        if starts != 1 {
            self.report(
                tero_rules::machines::state::START_ONE,
                self.decl.name.span,
                "a machine has exactly one start state",
            );
        }
        for state in &self.decl.states {
            if state.kind != StateKind::Final
                && !state
                    .items
                    .iter()
                    .any(|item| matches!(item, StateItem::On(_)))
            {
                self.report(
                    tero_rules::machines::on::COVER,
                    state.name.span,
                    "a state that isn't final handles every event, so it has `on` lines",
                );
            }
            let mut works = 0;
            for item in &state.items {
                crate::work::work!(MACHINES);
                match item {
                    StateItem::Work(work) => {
                        works += 1;
                        if works >= 2 {
                            self.report(
                                tero_rules::machines::work::COUNT,
                                work.span,
                                "a state has at most one `work` item",
                            );
                        }
                        if self.call_of(&work.call).is_some_and(
                            |target| matches!(target, CallTarget::Machine { machine, .. } if machine == self.own),
                        ) {
                            self.report(
                                tero_rules::machines::work::MACHINES,
                                work.call.span,
                                "work never calls an operation of its own machine",
                            );
                        }
                    }
                    StateItem::After(_) | StateItem::On(_) => {}
                }
            }
        }
    }

    fn call_of(&self, expr: &Expr) -> Option<CallTarget> {
        self.typed.calls.get(&expr.id).map(|info| info.target)
    }

    fn purity(&mut self) {
        let mut finder = Impure {
            typed: self.typed,
            found: Vec::new(),
        };
        if let Some(initial) = &self.decl.initial {
            walk_block(&mut finder, initial);
        }
        for state in &self.decl.states {
            for item in &state.items {
                match item {
                    StateItem::On(on) => {
                        if let Some(guard) = &on.guard {
                            walk_expr(&mut finder, guard);
                        }
                        walk_expr(&mut finder, &on.outcome);
                    }
                    StateItem::After(after) => {
                        walk_expr(&mut finder, &after.duration);
                        walk_expr(&mut finder, &after.outcome);
                    }
                    StateItem::Work(work) => {
                        let ExprKind::Call(call) = &work.call.kind else {
                            continue;
                        };
                        for argument in &call.args {
                            walk_expr(&mut finder, argument);
                        }
                        for arm in &work.arms {
                            if let Some(guard) = &arm.guard {
                                walk_expr(&mut finder, guard);
                            }
                            match &arm.body {
                                Body::Expr(value) => walk_expr(&mut finder, value),
                                Body::Block(block) => walk_block(&mut finder, block),
                            }
                        }
                    }
                }
            }
        }
        for span in finder.found {
            self.report(
                tero_rules::machines::transition::PURE,
                span,
                "a transition uses no capabilities: only the call after `work catch` does",
            );
        }
    }

    fn needs(&mut self) {
        let mut used: Vec<DefId> = Vec::new();
        let mut first_use: Vec<(DefId, Span)> = Vec::new();
        let mut note = |def: DefId, span: Span, used: &mut Vec<DefId>| {
            if !used.contains(&def) {
                used.push(def);
                first_use.push((def, span));
            }
        };
        for state in &self.decl.states {
            for item in &state.items {
                match item {
                    StateItem::Work(work) => {
                        let Some(info) = self.typed.calls.get(&work.call.id) else {
                            continue;
                        };
                        match info.target {
                            CallTarget::Operation { capability, .. } => {
                                note(capability.capability, work.call.span, &mut used)
                            }
                            CallTarget::Function(def) => {
                                if let Some(signature) = self.typed.signatures.get(&def) {
                                    for cap in &signature.needs {
                                        note(cap.capability, work.call.span, &mut used);
                                    }
                                }
                            }
                            CallTarget::Machine { machine, .. } => {
                                if machine != self.own {
                                    note(machine, work.call.span, &mut used)
                                }
                            }
                            CallTarget::Value(_) => {}
                        }
                        for cap in &info.implicit_needs {
                            note(cap.capability, work.call.span, &mut used);
                        }
                    }
                    StateItem::After(after) => {
                        if let Some(clock) = self.clock() {
                            note(clock, after.span, &mut used);
                        }
                    }
                    StateItem::On(_) => {}
                }
            }
        }
        let declared: Vec<(DefId, Span)> = self
            .decl
            .needs
            .iter()
            .flatten()
            .filter_map(
                |reference| match self.input.resolved.res(reference.name.id) {
                    Some(Res::Def(def)) => Some((def, reference.span)),
                    _ => None,
                },
            )
            .collect();
        for (listed, span) in &declared {
            if *listed == self.own {
                self.report(
                    tero_rules::machines::work::MACHINES,
                    *span,
                    "a machine doesn't list its own machine in its needs line",
                );
            }
        }
        for (def, span) in first_use {
            if !declared.iter().any(|(listed, _)| *listed == def) {
                self.report(
                    tero_rules::machines::decl::NEEDS_EXACT,
                    span,
                    "this work or timer uses a capability that the `needs` line of the machine doesn't list",
                );
            }
        }
        for (def, span) in &declared {
            if *def != self.own && !used.contains(def) {
                self.report(
                    tero_rules::machines::decl::NEEDS_EXACT,
                    *span,
                    "no work or timer of this machine uses this capability",
                );
            }
        }
    }

    fn clock(&self) -> Option<DefId> {
        self.input
            .resolved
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
            .map(|def| def.id)
    }
}

struct Impure<'a> {
    typed: &'a TypedProgram,
    found: Vec<Span>,
}

impl Visit for Impure<'_> {
    fn expr(&mut self, expr: &Expr) {
        crate::work::work!(MACHINES);
        let Some(info) = self.typed.calls.get(&expr.id) else {
            return;
        };
        let uses = match info.target {
            CallTarget::Operation { .. } | CallTarget::Machine { .. } => true,
            CallTarget::Function(def) => self
                .typed
                .signatures
                .get(&def)
                .is_some_and(|signature| !signature.needs.is_empty()),
            CallTarget::Value(_) => false,
        };
        if uses || !info.implicit_needs.is_empty() {
            self.found.push(expr.span);
        }
    }
}
