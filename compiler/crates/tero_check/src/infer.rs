mod body;
mod call;
mod expr;
mod finish;
mod index;
mod machine;
mod mismatch;
mod ops;
mod pattern;
mod stmt;
mod ty;
mod typeexpr;
mod util;

use std::collections::{HashMap, HashSet};

use tero_ast::NodeId;
use tero_base::{Diagnostic, Diagnostics, Span};
use tero_project::ModuleId;
use tero_resolve::{DefId, LocalId, Resolved};
use tero_rules::RuleId;
use tero_types::{Builtins, CapRef, ParamObligation, TyId, TypedProgram};

pub(crate) use index::{ItemIndex, is_sum as is_sum_type, local_binder, res_of, resolve_builtins};
pub(crate) use ty::{T, VarOrigin, Vars};

use crate::CheckInput;

#[derive(Clone, Debug)]
pub(crate) struct PendingCall {
    pub(crate) target: tero_types::CallTarget,
    pub(crate) type_args: Vec<T>,
    pub(crate) fails: Vec<T>,
    pub(crate) implicit_needs: Vec<CapRef>,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingCatch {
    pub(crate) handled: Vec<TyId>,
    pub(crate) rest: Vec<TyId>,
    pub(crate) error: TyId,
    pub(crate) value: T,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingUse {
    pub(crate) def: DefId,
    pub(crate) type_args: Vec<T>,
    pub(crate) site: NodeId,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum Deferred {
    Negate { span: Span, ty: T },
    Arithmetic { span: Span, additive: bool, ty: T },
    Division { span: Span, ty: T },
    Ordering { span: Span, ty: T },
    Equality { span: Span, ty: T },
    Printable { span: Span, ty: T },
    MapKey { span: Span, ty: T },
}

#[derive(Clone, Debug)]
pub(crate) struct PendingTypeCheck {
    pub(crate) def: DefId,
    pub(crate) converted: Vec<TyId>,
    pub(crate) spans: Vec<Span>,
    pub(crate) owner: Option<DefId>,
}

#[derive(Debug, Default)]
pub(crate) struct BodyState {
    pub(crate) deferred: Vec<Deferred>,
    pub(crate) owner: Option<DefId>,
    pub(crate) module: Option<ModuleId>,
    pub(crate) exprs: Vec<(NodeId, T)>,
    pub(crate) patterns: Vec<(NodeId, T)>,
    pub(crate) locals: HashMap<LocalId, T>,
    pub(crate) calls: Vec<(NodeId, PendingCall)>,
    pub(crate) catches: Vec<(NodeId, PendingCatch)>,
    pub(crate) uses: Vec<PendingUse>,
    pub(crate) fail_scopes: Vec<Vec<T>>,
    pub(crate) pipe_input: Option<T>,
    pub(crate) lambda_depth: u32,
    pub(crate) function_result_ctx: Option<mismatch::Ctx>,
    pub(crate) machine: Option<machine::MachineScope>,
    pub(crate) unknown_calls: u32,
    pub(crate) unmarked_failures: u32,
    pub(crate) reported_vars: HashSet<u32>,
    pub(crate) reported_spans: Vec<(u8, Span)>,
}

pub(crate) struct Checker<'a> {
    pub(crate) input: &'a CheckInput<'a>,
    pub(crate) resolved: &'a Resolved,
    pub(crate) typed: &'a mut TypedProgram,
    pub(crate) diagnostics: &'a mut Diagnostics,
    pub(crate) b: Builtins,
    pub(crate) items: ItemIndex,
    pub(crate) vars: Vars,
    pub(crate) body: BodyState,
    pub(crate) param_names: HashMap<(DefId, u32), String>,
    pub(crate) declared_obligations: HashMap<DefId, Vec<ParamObligation>>,
    pub(crate) conv_owner: Option<DefId>,
    pub(crate) deferred_type_checks: Option<Vec<PendingTypeCheck>>,
}

impl<'a> Checker<'a> {
    pub(crate) fn new(
        input: &'a CheckInput<'a>,
        typed: &'a mut TypedProgram,
        diagnostics: &'a mut Diagnostics,
        builtins: Builtins,
    ) -> Checker<'a> {
        let mut checker = Checker {
            input,
            resolved: input.resolved,
            typed,
            diagnostics,
            b: builtins,
            items: ItemIndex::build(input),
            vars: Vars::default(),
            body: BodyState::default(),
            param_names: HashMap::new(),
            declared_obligations: HashMap::new(),
            conv_owner: None,
            deferred_type_checks: None,
        };
        checker.register_param_names();
        checker
    }

    pub(crate) fn report(&mut self, rule: RuleId, span: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::rule(rule, span, message));
    }

    pub(crate) fn is_unresolved(&self, ty: &T) -> bool {
        let mut open = Vec::new();
        self.vars.unresolved(ty, &mut open);
        !open.is_empty()
    }

    pub(crate) fn defer(&mut self, check: Deferred) {
        self.body.deferred.push(check);
    }

    pub(crate) fn report_undecided(&mut self, rule: RuleId, span: Span, construct: &str) {
        self.diagnostics
            .push(Diagnostic::undecided(rule, span, construct));
    }
}

pub(crate) fn infer(
    input: &CheckInput,
    typed: &mut TypedProgram,
    diagnostics: &mut Diagnostics,
    constants: &[DefId],
) {
    let Some(builtins) = typed.builtins else {
        return;
    };
    let mut checker = Checker::new(input, typed, diagnostics, builtins);
    for &def in constants {
        checker.infer_constant(def);
    }
    checker.check_all_bodies();
}
