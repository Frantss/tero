mod decimal;
mod domain;
mod matrix;
mod pattern;
mod strings;
#[cfg(test)]
mod tests;
mod witness;

use std::collections::HashMap;

use tero_ast::visit::{Visit, walk_expr, walk_program};
use tero_ast::{
    Arm, Body, Expr, ExprKind, Item, LetStmt, NodeId, Pattern, PatternKind, StateItem, StateKind,
    Stmt,
};
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_resolve::{LocalId, Res};
use tero_rules::matching;
use tero_types::{
    Builtins, CallTarget, Decision, DecisionPlan, Place, Projection, Ty, TyId, TypedProgram,
    WithSource,
};

use crate::CheckInput;
use domain::Domain;
use matrix::Row;
use pattern::Patterns;

struct Context<'a> {
    input: &'a CheckInput<'a>,
    typed: &'a TypedProgram,
    b: Builtins,
}

fn project(parent: &Place, projection: Projection) -> Place {
    let mut child = parent.clone();
    child.path.push(projection);
    child
}

struct Pass<'a> {
    input: &'a CheckInput<'a>,
    typed: &'a mut TypedProgram,
    diagnostics: &'a mut Diagnostics,
    final_states: HashMap<LocalId, Vec<u32>>,
    b: Builtins,
}

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let Some(b) = typed.builtins else { return };
    walk_program(
        &mut Pass {
            input,
            typed,
            diagnostics,
            final_states: HashMap::new(),
            b,
        },
        input.program,
    );
}

struct Branch<'a> {
    patterns: &'a [Pattern],
    guard: Option<&'a Expr>,
    span: Span,
}

impl<'a> From<&'a Arm> for Branch<'a> {
    fn from(arm: &'a Arm) -> Self {
        Self {
            patterns: &arm.patterns,
            guard: arm.guard.as_ref(),
            span: arm.span,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Site {
    Match,
    Let,
    On,
    Work,
}

impl Site {
    fn missing(self, span: Span, guarded: bool, value: &str) -> Diagnostic {
        let (rule, message) = match self {
            Self::Let => (
                tero_rules::bindings::r#let::PATTERN,
                format!("this `let` pattern misses `{value}`"),
            ),
            Self::On => (
                tero_rules::machines::on::COVER,
                format!("no unguarded line handles `{value}`"),
            ),
            Self::Work => (
                tero_rules::machines::work::ARMS,
                format!("no unguarded work arm matches `{value}`"),
            ),
            Self::Match if guarded => (
                matching::guard::NO_COVERAGE,
                format!("only guarded arms match `{value}`"),
            ),
            Self::Match => (
                matching::coverage::COMPLETE,
                format!("no arm matches `{value}`"),
            ),
        };
        let at = if self == Self::Match {
            Span::new(span.file, span.start, span.start + 5)
        } else {
            span
        };
        Diagnostic::rule(rule, at, message)
    }

    fn unreachable(self, patterns: &[Pattern]) -> Diagnostic {
        let rule = match self {
            Self::On => tero_rules::machines::on::UNREACHABLE,
            _ => matching::arm::UNREACHABLE,
        };
        let at = patterns[0].span.to(patterns[patterns.len() - 1].span);
        Diagnostic::rule(rule, at, "no possible value reaches this arm")
    }
}

struct ArrayShapes {
    most_before: usize,
    most_after: usize,
}

impl Visit for ArrayShapes {
    fn pattern(&mut self, pattern: &Pattern) {
        if let PatternKind::Array { items, rest } = &pattern.kind {
            let before = rest.as_ref().map_or(items.len(), |rest| rest.position);
            self.most_before = self.most_before.max(before);
            self.most_after = self.most_after.max(items.len() - before);
        }
    }
}

fn array_bound(arms: &[Branch]) -> u32 {
    let mut shapes = ArrayShapes {
        most_before: 0,
        most_after: 0,
    };
    for arm in arms {
        for pattern in arm.patterns {
            tero_ast::visit::walk_pattern(&mut shapes, pattern);
        }
    }
    (shapes.most_before + shapes.most_after) as u32
}

fn ok_pattern(pattern: &Pattern) -> bool {
    match &pattern.kind {
        PatternKind::Variant { variant, .. } => variant.text == "Ok",
        PatternKind::As { pattern, .. } => ok_pattern(pattern),
        PatternKind::Or(alternatives) => alternatives.iter().all(ok_pattern),
        _ => false,
    }
}

struct Guard<'a> {
    typed: &'a TypedProgram,
    effect: Option<Span>,
}

impl Guard<'_> {
    fn handler(&mut self, clause: &tero_ast::WithClause) {
        let Some(info) = self.typed.withs.get(&clause.id) else {
            return;
        };
        let def = match info.source {
            WithSource::Handler(def)
            | WithSource::HandlerGroup(def)
            | WithSource::MachineRun(def) => def,
        };
        if !info.setup_fails.is_empty()
            || self
                .typed
                .signatures
                .get(&def)
                .is_some_and(|sig| !sig.needs.is_empty())
        {
            self.effect.get_or_insert(clause.span);
        }
    }
}

impl Visit for Guard<'_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::With(clause) = stmt {
            self.handler(clause)
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if self.effect.is_some() {
            return;
        }
        if let ExprKind::With { clause, .. } = &expr.kind {
            self.handler(clause)
        }
        if let Some(call) = self.typed.calls.get(&expr.id) {
            let uses = match call.target {
                CallTarget::Operation { .. } | CallTarget::Machine { .. } => true,
                CallTarget::Function(def) => self
                    .typed
                    .signatures
                    .get(&def)
                    .is_some_and(|sig| !sig.needs.is_empty()),
                CallTarget::Value(_) => false,
            };
            if uses || !call.fails.is_empty() || !call.implicit_needs.is_empty() {
                self.effect = Some(expr.span);
            }
        }
    }
}

impl Pass<'_> {
    fn finals(&self, expr: &Expr) -> Option<Vec<u32>> {
        if let ExprKind::Paren(inner) = &expr.kind {
            return self.finals(inner);
        }
        if let ExprKind::Name(name) = &expr.kind
            && let Some(Res::Local(local)) = self.input.resolved.res(name.id)
        {
            return self.final_states.get(&local).cloned();
        }
        let ExprKind::Field { base, field } = &expr.kind else {
            return None;
        };
        if field.text != "state" {
            return None;
        }
        let Ty::FinalSnapshot { machine } =
            self.typed.types.get(*self.typed.expr_types.get(&base.id)?)
        else {
            return None;
        };
        let item = self.input.resolved.def(*machine).item;
        let Item::Machine(decl) =
            &self.input.program.files[item.file_index as usize].items[item.item_index as usize]
        else {
            return None;
        };
        Some(
            decl.states
                .iter()
                .enumerate()
                .filter(|(_, state)| state.kind == StateKind::Final)
                .map(|(i, _)| i as u32)
                .collect(),
        )
    }

    fn binding(&mut self, binding: &LetStmt) {
        let pattern = &binding.pattern;
        if matches!(pattern.kind, PatternKind::Wildcard) {
            return;
        }
        let value = match &binding.value {
            Body::Expr(expr) => Some(expr.as_ref()),
            Body::Block(block) => match block.statements.last() {
                Some(Stmt::Return { value, .. }) => Some(value),
                _ => None,
            },
        };
        let finals = value.and_then(|expr| self.finals(expr));
        if let PatternKind::Bind(name) = &pattern.kind {
            if let Some(indices) = finals
                && let Some(local) = self.input.resolved.binders.get(&name.id)
            {
                self.final_states.insert(*local, indices);
            }
            return;
        }
        let ty = match value {
            Some(expr) => self.typed.expr_types.get(&expr.id),
            None => self.typed.pattern_types.get(&pattern.id),
        };
        let Some(&ty) = ty else { return };
        let branch = Branch {
            patterns: std::slice::from_ref(pattern),
            guard: None,
            span: pattern.span,
        };
        self.analyse(
            Site::Let,
            pattern.id,
            pattern.span,
            vec![ty],
            &[branch],
            &[finals],
        );
    }

    fn analyse(
        &mut self,
        site: Site,
        id: NodeId,
        span: Span,
        scrutinees: Vec<TyId>,
        arms: &[Branch],
        finals: &[Option<Vec<u32>>],
    ) {
        if self.diagnostics.iter().any(|d| {
            d.span.file == span.file && span.start <= d.span.start && d.span.end <= span.end
        }) {
            return;
        }
        let cx = Context {
            input: self.input,
            typed: self.typed,
            b: self.b,
        };
        let Some(roots) = scrutinees
            .iter()
            .map(|ty| cx.domain(*ty))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let nonfailing_work = site == Site::Work
            && self
                .typed
                .catches
                .get(&id)
                .is_some_and(|info| info.handled.is_empty());
        let mut patterns = Patterns::new(cx, array_bound(arms));
        let mut rows = vec![];
        for (index, arm) in arms.iter().enumerate() {
            if arm.patterns.len() != roots.len() {
                let at = arm
                    .patterns
                    .get(roots.len())
                    .or_else(|| arm.patterns.last())
                    .map_or(arm.span, |p| p.span);
                self.diagnostics.push(Diagnostic::rule(
                    matching::several::COUNT,
                    at,
                    format!(
                        "expected {} pattern{} in this arm, found {}",
                        roots.len(),
                        if roots.len() == 1 { "" } else { "s" },
                        arm.patterns.len()
                    ),
                ));
                return;
            }
            if nonfailing_work && (index != 0 || !ok_pattern(&arm.patterns[0])) {
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::machines::work::CANT_FAIL,
                    arm.patterns[0].span,
                    "this work call can't fail: give it a single `Result.Ok` arm",
                ));
                return;
            }
            let mut alternatives = vec![Row {
                arm: index as u32,
                guarded: arm.guard.is_some(),
                ..Row::default()
            }];
            for (i, (p, ty)) in arm.patterns.iter().zip(&roots).enumerate() {
                let place = Place {
                    scrutinee: i as u32,
                    path: vec![],
                };
                if patterns.pattern(&mut alternatives, p, ty, &place).is_none() {
                    if let Some(error) = patterns.error {
                        self.diagnostics.push(error)
                    }
                    return;
                }
            }
            if let Some(expr) = arm.guard {
                let mut guard = Guard {
                    typed: self.typed,
                    effect: None,
                };
                walk_expr(&mut guard, expr);
                if let Some(at) = guard.effect {
                    self.diagnostics.push(Diagnostic::rule(matching::guard::EFFECTS, at, "a guard cannot call an operation or a function that needs a capability or can fail"));
                    return;
                }
            }
            rows.extend(alternatives);
        }
        if let Some(error) = patterns.conflicting_name() {
            self.diagnostics.push(error);
            return;
        }
        let cx = &patterns.cx;
        let mut tree = Decision::Unreachable;
        if roots.iter().enumerate().all(|(i, root)| {
            cx.inhabited(root)
                && finals
                    .get(i)
                    .and_then(Option::as_ref)
                    .is_none_or(|v| !v.is_empty())
        }) {
            let cells: Vec<_> = patterns
                .columns
                .iter()
                .map(|col| {
                    let allowed = if col.place.path.is_empty() {
                        finals
                            .get(col.place.scrutinee as usize)
                            .and_then(Option::as_deref)
                    } else {
                        None
                    };
                    col.partition(cx, &patterns.templates, allowed)
                })
                .collect();
            let solution = matrix::solve(&patterns.columns, &cells, &rows, arms.len());
            if let Some(i) = solution.useful.iter().position(|used| !used) {
                self.diagnostics.push(site.unreachable(arms[i].patterns));
                return;
            }
            if let Some((guarded, choices)) = solution.missing {
                let missing = witness::render(cx, &roots, &patterns.columns, &cells, &choices);
                self.diagnostics.push(site.missing(span, guarded, &missing));
                return;
            }
            tree = solution.tree;
        }
        let plan = DecisionPlan {
            scrutinees,
            arms: arms.len() as u32,
            templates: patterns.templates,
            tree,
        };
        self.typed.matches.insert(id, plan);
    }
}

impl Visit for Pass<'_> {
    fn expr(&mut self, expr: &Expr) {
        if let ExprKind::Match(m) = &expr.kind {
            debug_assert!(crate::is_match(crate::Construct::Expr(expr)));
            let Some(types) = m
                .scrutinees
                .iter()
                .map(|e| self.typed.expr_types.get(&e.id).copied())
                .collect::<Option<Vec<_>>>()
            else {
                return;
            };
            let finals: Vec<_> = m.scrutinees.iter().map(|e| self.finals(e)).collect();
            let arms: Vec<_> = m.arms.iter().map(Branch::from).collect();
            self.analyse(Site::Match, expr.id, m.span, types, &arms, &finals);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Let(binding) = stmt {
            self.binding(binding)
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Handler(handler) => {
                if let Some(body) = &handler.body {
                    for binding in &body.setup {
                        self.binding(binding)
                    }
                }
            }
            Item::Machine(machine) => {
                for state in &machine.states {
                    let mut lines = vec![];
                    for item in &state.items {
                        match item {
                            StateItem::On(line) => lines.push(Branch {
                                patterns: std::slice::from_ref(&line.pattern),
                                guard: line.guard.as_ref(),
                                span: line.span,
                            }),
                            StateItem::Work(work) => {
                                let arms: Vec<_> = work.arms.iter().map(Branch::from).collect();
                                if let Some(ty) = self
                                    .typed
                                    .catches
                                    .get(&work.call.id)
                                    .map(|info| info.result)
                                    .or_else(|| {
                                        arms.first()?.patterns.first().and_then(|p| {
                                            self.typed.pattern_types.get(&p.id).copied()
                                        })
                                    })
                                {
                                    self.analyse(
                                        Site::Work,
                                        work.call.id,
                                        work.span,
                                        vec![ty],
                                        &arms,
                                        &[],
                                    );
                                }
                            }
                            StateItem::After(_) => {}
                        }
                    }
                    if let Some(first) = lines.first()
                        && let Some(&ty) = self.typed.pattern_types.get(&first.patterns[0].id)
                    {
                        let id = first.patterns[0].id;
                        self.analyse(Site::On, id, state.span, vec![ty], &lines, &[]);
                        if let Some(plan) = self.typed.matches.get(&id).cloned() {
                            for line in lines.iter().skip(1) {
                                self.typed.matches.insert(line.patterns[0].id, plan.clone());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
