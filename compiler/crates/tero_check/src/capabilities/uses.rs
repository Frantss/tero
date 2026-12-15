use std::collections::{BTreeSet, HashMap};

use tero_ast::{
    Block, Body, CheckArg, CheckStmt, Expr, ExprKind, Item, LetStmt, NodeId, Stmt, TestBody,
    TestStmt, WithClause,
};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::{DefId, MachineOp};
use tero_rules::RuleId;
use tero_types::{BodyFacts, CallTarget, CapRef, WithSource};

use super::index::Ctx;
use super::shape::{Child, Position, children, clause_arguments};

#[derive(Clone, Copy)]
pub(super) enum Origin {
    Direct,
    HandlerNeeds,
    SuiteNeeds,
    MachineRunNeeds,
    FunctionValue(Span),
}

#[derive(Clone, Copy)]
pub(super) struct Use {
    pub cap: CapRef,
    pub span: Span,
    pub origin: Origin,
}

pub(super) struct Collected {
    pub exact: bool,
    pub unused: Vec<(CapRef, Span)>,
    pub uses: Vec<Use>,
    pub function_values: Vec<(NodeId, BodyFacts)>,
    pub regions: HashMap<NodeId, BTreeSet<NodeId>>,
    pub machine_starts: Vec<Span>,
}

impl Default for Collected {
    fn default() -> Collected {
        Collected {
            exact: true,
            unused: Vec::new(),
            uses: Vec::new(),
            function_values: Vec::new(),
            regions: HashMap::new(),
            machine_starts: Vec::new(),
        }
    }
}

struct Provided {
    clause: NodeId,
    frame_depth: usize,
    cap: CapRef,
    span: Span,
    used: bool,
    cleanup_only: bool,
}

struct Frame {
    id: NodeId,
    span: Span,
    uses: BTreeSet<CapRef>,
}

pub(super) struct Collector<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
    provided: Vec<Provided>,
    frames: Vec<Frame>,
    pub collected: Collected,
}

fn forbidden_place(position: Position) -> Option<&'static str> {
    match position {
        Position::Arm | Position::FunctionValue | Position::WithBody | Position::CatchBlock => None,
    }
}

impl<'c, 'a> Collector<'c, 'a> {
    pub fn new(ctx: &'c Ctx<'a>, diagnostics: &'c mut Diagnostics) -> Collector<'c, 'a> {
        Collector {
            ctx,
            diagnostics,
            provided: Vec::new(),
            frames: Vec::new(),
            collected: Collected::default(),
        }
    }

    pub fn block(&mut self, block: &Block, forbidden: Option<&'static str>) {
        let mark = self.provided.len();
        for stmt in &block.statements {
            self.stmt(stmt, forbidden);
        }
        self.end_region(mark);
    }

    pub fn body(&mut self, body: &Body, forbidden: Option<&'static str>) {
        match body {
            Body::Expr(expr) => {
                self.forbid_expression(expr, forbidden);
                self.expr(expr);
            }
            Body::Block(block) => self.block(block, forbidden),
        }
    }

    pub fn let_value(&mut self, binding: &LetStmt, forbidden: Option<&'static str>) {
        match &binding.value {
            Body::Expr(expr) => {
                self.forbid_expression(expr, forbidden);
                self.expr(expr);
            }
            Body::Block(block) => self.block(block, None),
        }
    }

    pub fn test_body(&mut self, body: &TestBody) {
        let mark = self.provided.len();
        for statement in &body.statements {
            match statement {
                TestStmt::Stmt(stmt) => self.stmt(stmt, None),
                TestStmt::Check(check) => {
                    for argument in &check.args {
                        if let CheckArg::Value(value) = argument {
                            self.expr(value);
                        }
                    }
                    self.suite_needs(check);
                }
            }
        }
        self.end_region(mark);
    }

    fn suite_needs(&mut self, check: &CheckStmt) {
        let declared = self
            .ctx
            .resolved_def(check.suite.id)
            .and_then(|def| self.ctx.item_of(self.ctx.def(def)))
            .and_then(|item| match item {
                Item::Suite(suite) => self.ctx.declared_caps(&suite.needs),
                _ => None,
            });
        let Some(declared) = declared else {
            self.collected.exact = false;
            return;
        };
        for (cap, _) in declared {
            self.record(cap, check.span, Origin::SuiteNeeds);
        }
    }

    pub fn with_clause(&mut self, clause: &WithClause) {
        for argument in clause_arguments(clause) {
            self.expr(argument);
        }
        let Some(info) = self.ctx.typed.withs.get(&clause.id) else {
            self.collected.exact = false;
            return;
        };
        let needs: Vec<CapRef> = match info.source {
            WithSource::Handler(def)
            | WithSource::HandlerGroup(def)
            | WithSource::MachineRun(def) => self
                .ctx
                .signature(def)
                .map(|signature| signature.needs.iter().copied().collect())
                .unwrap_or_default(),
        };
        let origin = match info.source {
            WithSource::MachineRun(_) => Origin::MachineRunNeeds,
            WithSource::Handler(_) | WithSource::HandlerGroup(_) => Origin::HandlerNeeds,
        };
        for cap in needs {
            self.record(cap, clause.span, origin);
        }
        self.provided
            .extend(info.provides.iter().map(|cap| Provided {
                clause: clause.id,
                frame_depth: self.frames.len(),
                cap: *cap,
                span: clause.span,
                used: false,
                cleanup_only: is_cleanup_only(self.ctx, info.source, *cap),
            }));
    }

    /// The regions that end here: a handler that nothing in its region used is reported once the
    /// whole body is known ([capabilities.with.unused]).
    fn end_region(&mut self, mark: usize) {
        for entry in self.provided.split_off(mark) {
            if !entry.used && !entry.cleanup_only {
                self.collected.unused.push((entry.cap, entry.span));
            }
        }
    }

    fn forbid_expression(&mut self, expr: &Expr, forbidden: Option<&'static str>) {
        if let ExprKind::With { clause, .. } = &expr.kind {
            self.forbid(clause, forbidden);
        }
    }

    fn forbid(&mut self, clause: &WithClause, place: Option<&'static str>) {
        if let Some(place) = place {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::with::PLACEMENT,
                clause.span,
                format!("`with` isn't allowed in {place}"),
            ));
        }
    }

    fn stmt(&mut self, stmt: &Stmt, forbidden: Option<&'static str>) {
        match stmt {
            Stmt::Let(binding) => self.let_value(binding, None),
            Stmt::With(clause) => {
                self.forbid(clause, forbidden);
                self.with_clause(clause);
            }
            Stmt::Expr(expr) => {
                self.forbid_expression(expr, forbidden);
                self.expr(expr);
            }
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } => self.expr(value),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::With { clause, body } => {
                let mark = self.provided.len();
                self.with_clause(clause);
                self.block(body, None);
                self.end_region(mark);
            }
            ExprKind::Function { body, .. } => {
                self.frames.push(Frame {
                    id: expr.id,
                    span: expr.span,
                    uses: BTreeSet::new(),
                });
                self.body(body, None);
                let frame = self.frames.pop().expect("a frame was pushed");
                self.collected.function_values.push((
                    expr.id,
                    BodyFacts {
                        uses: frame.uses,
                        fails: BTreeSet::new(),
                        cases: Vec::new(),
                    },
                ));
            }
            _ => {
                if matches!(expr.kind, ExprKind::Call(_)) {
                    self.call(expr);
                }
                for child in children(expr) {
                    match child {
                        Child::Expr(inner) => self.expr(inner),
                        Child::Body(body, position) => self.body(body, forbidden_place(position)),
                        Child::Block(block, position) => {
                            self.block(block, forbidden_place(position))
                        }
                    }
                }
            }
        }
    }

    fn call(&mut self, expr: &Expr) {
        let Some(info) = self.ctx.call(expr.id) else {
            self.collected.exact = false;
            return;
        };
        match info.target {
            CallTarget::Function(def) => {
                if let Some(signature) = self.ctx.signature(def) {
                    for cap in &signature.needs {
                        self.record(*cap, expr.span, Origin::Direct);
                    }
                }
            }
            CallTarget::Operation { capability, .. } => {
                self.record(capability, expr.span, Origin::Direct)
            }
            CallTarget::Machine { machine, op } => {
                let cap = CapRef {
                    capability: machine,
                    tag: None,
                };
                self.record(cap, expr.span, Origin::Direct);
                if op == MachineOp::Start {
                    self.collected.machine_starts.push(expr.span);
                }
            }
            CallTarget::Value(_) => {}
        }
        for cap in &info.implicit_needs {
            self.record(*cap, expr.span, Origin::Direct);
        }
    }

    fn record(&mut self, cap: CapRef, span: Span, origin: Origin) {
        if let Some(entry) = self
            .provided
            .iter_mut()
            .rev()
            .find(|entry| entry.cap == cap)
        {
            entry.used = true;
            for frame in &mut self.frames[entry.frame_depth..] {
                frame.uses.insert(cap);
                self.collected
                    .regions
                    .entry(frame.id)
                    .or_default()
                    .insert(entry.clause);
            }
            return;
        }
        for frame in &mut self.frames {
            frame.uses.insert(cap);
        }
        let origin = match self.frames.first() {
            Some(frame) => Origin::FunctionValue(frame.span),
            None => origin,
        };
        self.collected.uses.push(Use { cap, span, origin });
    }
}

fn is_cleanup_only(ctx: &Ctx, source: WithSource, cap: CapRef) -> bool {
    match source {
        WithSource::Handler(def) => {
            let operation_free = matches!(
                ctx.item_of(ctx.def(cap.capability)),
                Some(Item::Effect(effect)) if effect.operations.is_empty()
            );
            let has_cleanup = matches!(
                ctx.item_of(ctx.def(def)),
                Some(Item::Handler(handler))
                    if handler.body.as_ref().is_some_and(|body| body.cleanup.is_some())
            );
            operation_free && has_cleanup
        }
        WithSource::HandlerGroup(def) => match ctx.item_of(ctx.def(def)) {
            Some(Item::HandlerGroup(group)) => group.installs.iter().any(|install| {
                ctx.typed.withs.get(&install.id).is_some_and(|info| {
                    info.provides.contains(&cap) && is_cleanup_only(ctx, info.source, cap)
                })
            }),
            _ => false,
        },
        WithSource::MachineRun(_) => false,
    }
}

fn report_unused(ctx: &Ctx, collected: &Collected, diagnostics: &mut Diagnostics) {
    if !collected.exact {
        return;
    }
    for (cap, span) in &collected.unused {
        diagnostics.push(Diagnostic::rule(
            tero_rules::capabilities::with::UNUSED,
            *span,
            format!(
                "nothing in the region of this `with` uses `{}`",
                ctx.display(*cap)
            ),
        ));
    }
}

pub(super) struct Subject<'s> {
    pub name: &'s str,
    pub missing_rule: RuleId,
    pub with_rule: RuleId,
    pub declared: Vec<(CapRef, Span)>,
}

pub(super) fn compare(
    ctx: &Ctx,
    subject: Subject,
    collected: &Collected,
    diagnostics: &mut Diagnostics,
) {
    let uses = collected.uses.as_slice();
    let mut seen: Vec<CapRef> = Vec::new();
    let mut first_uses: Vec<&Use> = Vec::new();
    for used in uses {
        if !seen.contains(&used.cap) {
            seen.push(used.cap);
            first_uses.push(used);
        }
    }
    report_mixed_tags(ctx, &subject, &first_uses, diagnostics);
    let mut missing: Vec<CapRef> = Vec::new();
    for used in &first_uses {
        if subject.declared.iter().any(|(cap, _)| *cap == used.cap) {
            continue;
        }
        missing.push(used.cap);
        let shown = ctx.display(used.cap);
        let direct_rule = if crate::tasks::is_tasks(ctx.typed, used.cap.capability) {
            tero_rules::tasks::capability::NEEDS
        } else if ctx.typed.machines.contains_key(&used.cap.capability) {
            tero_rules::machines::capability::NEEDS
        } else {
            subject.missing_rule
        };
        let (rule, message, label) = match used.origin {
            Origin::Direct => (
                direct_rule,
                format!(
                    "`{}` uses `{shown}` but its `needs` line doesn't list it",
                    subject.name
                ),
                None,
            ),
            Origin::SuiteNeeds => (
                direct_rule,
                format!(
                    "this suite needs `{shown}`, which isn't in place here and isn't in the `needs` line of `{}`",
                    subject.name
                ),
                None,
            ),
            Origin::MachineRunNeeds => (
                tero_rules::machines::capability::RUN_NEEDS,
                format!(
                    "this machine needs `{shown}`, which isn't in place here and isn't in the `needs` line of `{}`",
                    subject.name
                ),
                None,
            ),
            Origin::HandlerNeeds => (
                subject.with_rule,
                format!(
                    "this handler needs `{shown}`, which isn't in place here and isn't in the `needs` line of `{}`",
                    subject.name
                ),
                None,
            ),
            Origin::FunctionValue(function_span) => (
                tero_rules::expressions::function::EFFECTS,
                format!(
                    "a function value in `{}` uses `{shown}`, which its `needs` line doesn't list",
                    subject.name
                ),
                Some(function_span),
            ),
        };
        let mut diagnostic = Diagnostic::rule(rule, used.span, message);
        if let Some(function_span) = label {
            diagnostic = diagnostic.with_label(function_span, "the function value is written here");
        }
        diagnostics.push(diagnostic);
    }
    let mut listed: Vec<CapRef> = Vec::new();
    for (cap, span) in &subject.declared {
        if listed.contains(cap) {
            continue;
        }
        listed.push(*cap);
        let other_tag_missing = missing
            .iter()
            .any(|cap_missing| cap_missing.capability == cap.capability);
        if collected.exact && !seen.contains(cap) && !other_tag_missing {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::needs::USED,
                *span,
                format!(
                    "`{}` lists `{}` but doesn't use it",
                    subject.name,
                    ctx.display(*cap)
                ),
            ));
        }
    }
}

fn mixed_pair(caps: &[CapRef]) -> Option<CapRef> {
    caps.iter().copied().find(|cap| {
        cap.tag.is_some()
            && caps
                .iter()
                .any(|other| other.capability == cap.capability && other.tag.is_none())
    })
}

fn report_mixed_tags(
    ctx: &Ctx,
    subject: &Subject,
    first_uses: &[&Use],
    diagnostics: &mut Diagnostics,
) {
    let declared: Vec<CapRef> = subject.declared.iter().map(|(cap, _)| *cap).collect();
    if let Some(cap) = mixed_pair(&declared) {
        let span = subject
            .declared
            .iter()
            .find(|(candidate, _)| *candidate == cap)
            .map(|(_, span)| *span)
            .expect("the capability comes from the declared list");
        diagnostics.push(Diagnostic::rule(
            tero_rules::capabilities::tag::MIXED,
            span,
            format!(
                "a `needs` line lists `{}` with and without a tag: a capability is one or the other",
                ctx.def(cap.capability).name
            ),
        ));
        return;
    }
    let used: Vec<CapRef> = first_uses.iter().map(|used| used.cap).collect();
    if let Some(cap) = mixed_pair(&used) {
        let span = first_uses
            .iter()
            .find(|used| used.cap == cap)
            .map(|used| used.span)
            .expect("the capability comes from the used list");
        diagnostics.push(Diagnostic::rule(
            tero_rules::capabilities::tag::MIXED,
            span,
            format!(
                "a body uses `{}` with and without a tag: a capability is one or the other",
                ctx.def(cap.capability).name
            ),
        ));
    }
}

#[derive(Default)]
pub(super) struct Results {
    pub bodies: Vec<(DefId, BTreeSet<CapRef>)>,
    pub function_values: Vec<(NodeId, BodyFacts)>,
    pub regions: HashMap<NodeId, BTreeSet<NodeId>>,
}

impl Results {
    fn add(&mut self, def: DefId, collected: Collected) {
        let uses = collected.uses.iter().map(|used| used.cap).collect();
        self.bodies.push((def, uses));
        self.function_values.extend(collected.function_values);
        self.regions.extend(collected.regions);
    }
}

pub(super) fn analyse(ctx: &Ctx, diagnostics: &mut Diagnostics) -> Results {
    let mut results = Results::default();
    for site in ctx.sites() {
        let Some(def) = site.def else { continue };
        let name = ctx.def(def).name.as_str();
        match site.item {
            Item::Function(function) => {
                let Some(body) = &function.body else { continue };
                let mut collector = Collector::new(ctx, diagnostics);
                collector.block(body, None);
                let collected = std::mem::take(&mut collector.collected);
                let main = ctx.is_main(ctx.def(def));
                let declared = ctx.declared_caps(&function.lines.needs);
                match declared {
                    Some(_) if main && function.lines.needs.is_some() => {}
                    Some(declared) => compare(
                        ctx,
                        Subject {
                            name,
                            missing_rule: tero_rules::capabilities::needs::COMPLETE,
                            with_rule: tero_rules::capabilities::with::HANDLER_NEEDS,
                            declared,
                        },
                        &collected,
                        diagnostics,
                    ),
                    None => {}
                }
                report_unused(ctx, &collected, diagnostics);
                results.add(def, collected);
            }
            Item::Handler(handler) => {
                let Some(body) = &handler.body else { continue };
                let mut collector = Collector::new(ctx, diagnostics);
                for setup in &body.setup {
                    collector.let_value(setup, Some("handler setup"));
                }
                let setup_starts = std::mem::take(&mut collector.collected.machine_starts);
                for operation in &body.operations {
                    collector.block(&operation.body, None);
                }
                if let Some(cleanup) = &body.cleanup {
                    collector.block(cleanup, None);
                }
                let mut collected = std::mem::take(&mut collector.collected);
                for span in setup_starts {
                    diagnostics.push(Diagnostic::rule(
                        tero_rules::capabilities::handler::MACHINE_IN_SETUP,
                        span,
                        "handler setup doesn't start a machine: the code that puts the handler in place does",
                    ));
                }
                let implemented = ctx.resolved_def(handler.capability.id);
                if let Some(mut declared) = ctx.declared_caps(&handler.lines.needs) {
                    if let Some(effect) = implemented {
                        declared.retain(|(cap, span)| {
                            if cap.capability == effect {
                                diagnostics.push(Diagnostic::rule(
                                    tero_rules::capabilities::handler::NOT_SELF,
                                    *span,
                                    format!("handler `{name}` needs the capability it implements"),
                                ));
                                false
                            } else {
                                true
                            }
                        });
                        let own = collected
                            .uses
                            .iter()
                            .position(|used| used.cap.capability == effect);
                        if let Some(position) = own {
                            if !declared_own_reported(&handler.lines.needs, ctx, effect) {
                                diagnostics.push(Diagnostic::rule(
                                    tero_rules::capabilities::handler::NOT_SELF,
                                    collected.uses[position].span,
                                    format!("handler `{name}` uses the capability it implements"),
                                ));
                            }
                            collected.uses.retain(|used| used.cap.capability != effect);
                        }
                    }
                    compare(
                        ctx,
                        Subject {
                            name,
                            missing_rule: tero_rules::capabilities::handler::NEEDS,
                            with_rule: tero_rules::capabilities::handler::NEEDS,
                            declared,
                        },
                        &collected,
                        diagnostics,
                    );
                }
                report_unused(ctx, &collected, diagnostics);
                results.add(def, collected);
            }
            Item::HandlerGroup(group) => {
                let mut collector = Collector::new(ctx, diagnostics);
                for clause in &group.installs {
                    collector.with_clause(clause);
                }
                let collected = std::mem::take(&mut collector.collected);
                if let Some(declared) = ctx.declared_caps(&group.lines.needs) {
                    compare(
                        ctx,
                        Subject {
                            name,
                            missing_rule: tero_rules::capabilities::group::NEEDS,
                            with_rule: tero_rules::capabilities::group::NEEDS,
                            declared,
                        },
                        &collected,
                        diagnostics,
                    );
                }
                results.add(def, collected);
            }
            Item::Test(test) => {
                let mut collector = Collector::new(ctx, diagnostics);
                collector.test_body(&test.body);
                let collected = std::mem::take(&mut collector.collected);
                let test_name = format!("test \"{}\"", test.name);
                compare(
                    ctx,
                    Subject {
                        name: &test_name,
                        missing_rule: tero_rules::capabilities::needs::COMPLETE,
                        with_rule: tero_rules::capabilities::with::HANDLER_NEEDS,
                        declared: Vec::new(),
                    },
                    &collected,
                    diagnostics,
                );
                report_unused(ctx, &collected, diagnostics);
                results.add(def, collected);
            }
            Item::Suite(suite) => {
                let mut collector = Collector::new(ctx, diagnostics);
                for case in &suite.cases {
                    collector.test_body(&case.body);
                }
                let collected = std::mem::take(&mut collector.collected);
                let suite_name = format!("suite {name}");
                if let Some(declared) = ctx.declared_caps(&suite.needs) {
                    compare(
                        ctx,
                        Subject {
                            name: &suite_name,
                            missing_rule: tero_rules::capabilities::needs::COMPLETE,
                            with_rule: tero_rules::capabilities::with::HANDLER_NEEDS,
                            declared,
                        },
                        &collected,
                        diagnostics,
                    );
                }
                report_unused(ctx, &collected, diagnostics);
                results.add(def, collected);
            }
            _ => {}
        }
    }
    results
}

fn declared_own_reported(
    lines: &Option<Vec<tero_ast::CapabilityRef>>,
    ctx: &Ctx,
    effect: DefId,
) -> bool {
    lines
        .as_deref()
        .unwrap_or_default()
        .iter()
        .any(|reference| {
            ctx.cap_ref(reference)
                .is_some_and(|cap| cap.capability == effect)
        })
}
