use std::cmp::Ordering;

use tero_ast::{
    Binder, CheckArg, CheckStmt, Item, Pattern, PatternKind, RangeBound, TestStmt, TypeExpr,
};
use tero_base::decimal;
use tero_resolve::{DefId, DefKind, Res};

use super::mismatch::Ctx;
use super::stmt::Step;
use super::{BodyState, Checker, T, local_binder, res_of};

impl Checker<'_> {
    pub(crate) fn begin_body(&mut self, owner: DefId) {
        self.body = BodyState {
            owner: Some(owner),
            module: Some(self.resolved.defs[owner.0 as usize].module),
            fail_scopes: vec![Vec::new()],
            ..BodyState::default()
        };
    }

    pub(crate) fn check_all_bodies(&mut self) {
        let input = self.input;
        for (file_index, file) in input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let Some(def) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                match item {
                    Item::Function(decl) => {
                        let Some(block) = &decl.body else { continue };
                        let Some(sig) = self.sig(def) else { continue };
                        self.begin_body(def);
                        for (param, ty) in decl.params.iter().zip(&sig.params) {
                            if let Binder::Name(name) = &param.binder
                                && let Some(local) = local_binder(input, name.id)
                            {
                                let ty = self.t_from_ty(*ty, None);
                                self.body.locals.insert(local, ty);
                            }
                        }
                        let result = self.t_from_ty(sig.result, None);
                        self.block(block, Some(&result), Ctx::Default);
                        self.finish_body();
                    }
                    Item::Constant(_) => {}
                    Item::Handler(decl) => {
                        if decl.body.is_some() {
                            self.check_handler(def, decl);
                        }
                    }
                    Item::HandlerGroup(group) => {
                        self.begin_body(def);
                        self.bind_params(&group.params, def);
                        for install in &group.installs {
                            self.with_clause(install);
                        }
                        self.finish_body();
                    }
                    Item::Test(test) => {
                        self.begin_body(def);
                        self.test_body(&test.body);
                        self.finish_body();
                    }
                    Item::Suite(suite) => {
                        for case in &suite.cases {
                            self.begin_body(def);
                            self.bind_params(&suite.params, def);
                            self.test_body(&case.body);
                            self.finish_body();
                        }
                    }
                    Item::Machine(decl) => self.check_machine(def, decl),
                    Item::Type(_) | Item::Effect(_) => {}
                }
            }
        }
        let obligations = std::mem::take(&mut self.declared_obligations);
        for (def, list) in obligations {
            let existing = self.typed.param_obligations.entry(def).or_default();
            for obligation in list {
                if !existing
                    .iter()
                    .any(|found| found.kind == obligation.kind && found.param == obligation.param)
                {
                    existing.push(obligation);
                }
            }
        }
    }

    fn test_body(&mut self, body: &tero_ast::TestBody) {
        let steps: Vec<Step> = body
            .statements
            .iter()
            .map(|statement| match statement {
                TestStmt::Stmt(stmt) => Step::Stmt(stmt),
                TestStmt::Check(check) => Step::Check(check),
            })
            .collect();
        let unit = self.unit_t();
        self.steps(&steps, body.span, Some(&unit), Ctx::Default);
    }

    pub(super) fn check_statement(&mut self, check: &CheckStmt) {
        let sig = match res_of(self.input, check.suite.id) {
            Some(Res::Def(def)) if self.resolved.defs[def.0 as usize].kind == DefKind::Suite => {
                self.sig(def)
            }
            _ => None,
        };
        let Some(sig) = sig else {
            self.check_arguments_untyped(check);
            return;
        };
        if check.args.len() != sig.params.len() {
            self.report_arity(check.span, check.args.len(), sig.params.len());
            self.check_arguments_untyped(check);
            return;
        }
        for (argument, param) in check.args.iter().zip(&sig.params) {
            let param = self.t_from_ty(*param, None);
            match argument {
                CheckArg::Value(value) => {
                    let ty = self.expr(value, Some(&param));
                    self.expect(value.span, &ty, &param, Ctx::Default, Some(value));
                }
                CheckArg::GeneratedRange { pattern } => {
                    self.pattern(pattern, &param);
                    self.generated_range_is_not_empty(pattern);
                }
                CheckArg::GeneratedType(expr) => {
                    let generated = self.generated_type(expr);
                    self.expect(expr.span, &generated, &param, Ctx::Default, None);
                }
            }
        }
    }

    fn check_arguments_untyped(&mut self, check: &CheckStmt) {
        for argument in &check.args {
            match argument {
                CheckArg::Value(value) => {
                    self.expr(value, Some(&T::Error));
                }
                CheckArg::GeneratedRange { .. } => {}
                CheckArg::GeneratedType(expr) => {
                    self.generated_type(expr);
                }
            }
        }
    }

    fn generated_range_is_not_empty(&mut self, pattern: &Pattern) {
        let PatternKind::Range { low, high } = &pattern.kind else {
            return;
        };
        let empty = match (low, high) {
            (Some(RangeBound::Int(low)), Some(RangeBound::Int(high))) => low > high,
            (Some(RangeBound::Decimal(low)), Some(RangeBound::Decimal(high))) => {
                decimal::compare(*low, *high) == Ordering::Greater
            }
            _ => false,
        };
        if empty {
            self.report(
                tero_rules::matching::range::EMPTY,
                pattern.span,
                "this range has its lower bound above its upper bound, so it matches nothing"
                    .to_string(),
            );
        }
    }

    fn generated_type(&mut self, expr: &TypeExpr) -> T {
        let ty = self.convert_type(expr);
        let generated = self.t_from_ty(ty, None);
        let dependency = self.dependency(&generated);
        let opaque = dependency.opaque || dependency.hidden.opaque;
        if dependency.definite || dependency.hidden.definite || opaque {
            let shown = self.show(&generated);
            let reason = if opaque {
                "holds an opaque type"
            } else {
                "holds a function value"
            };
            self.report(
                tero_rules::host::test::GENERATION,
                expr.span,
                format!("`{shown}` {reason} and can't be generated"),
            );
        }
        generated
    }

    fn bind_params(&mut self, params: &[tero_ast::Param], owner: DefId) {
        let Some(sig) = self.sig(owner) else { return };
        for (param, ty) in params.iter().zip(&sig.params) {
            if let Binder::Name(name) = &param.binder
                && let Some(local) = local_binder(self.input, name.id)
            {
                let ty = self.t_from_ty(*ty, None);
                self.body.locals.insert(local, ty);
            }
        }
    }

    fn check_handler(&mut self, def: DefId, decl: &tero_ast::HandlerDecl) {
        let Some(body) = &decl.body else { return };
        self.begin_body(def);
        self.bind_params(&decl.params, def);
        for setup in &body.setup {
            let ty = match &setup.value {
                tero_ast::Body::Expr(value) => self.expr(value, None),
                tero_ast::Body::Block(block) => self.block(block, None, Ctx::Default),
            };
            self.pattern(&setup.pattern, &ty);
        }
        let capability = match res_of(self.input, decl.capability.id) {
            Some(tero_resolve::Res::Def(capability)) => Some(capability),
            _ => None,
        };
        for operation in &body.operations {
            let Some(capability) = capability else {
                continue;
            };
            let Some(op) = self.resolved.member(capability, &operation.name.text) else {
                continue;
            };
            if !matches!(
                self.resolved.defs[op.0 as usize].kind,
                DefKind::Operation { .. }
            ) {
                continue;
            }
            self.typed.operation_impls.insert(operation.name.id, op);
            let Some(sig) = self.sig(op) else { continue };
            for (binder, ty) in operation.params.iter().zip(&sig.params) {
                if let Binder::Name(name) = binder
                    && let Some(local) = local_binder(self.input, name.id)
                {
                    let ty = self.t_from_ty(*ty, None);
                    self.body.locals.insert(local, ty);
                }
            }
            let result = self.t_from_ty(sig.result, None);
            self.block(&operation.body, Some(&result), Ctx::Default);
        }
        if let Some(cleanup) = &body.cleanup {
            let unit = self.unit_t();
            self.block(cleanup, Some(&unit), Ctx::Default);
        }
        self.finish_body();
    }

    pub(crate) fn constant_type(&mut self, def: DefId) -> T {
        if let Some(ty) = self.typed.constant_types.get(&def).copied() {
            return self.t_from_ty(ty, None);
        }
        T::Error
    }

    pub(crate) fn infer_constant(&mut self, def: DefId) {
        let reference = self.resolved.defs[def.0 as usize].item;
        let Some(Item::Constant(decl)) = self
            .input
            .program
            .files
            .get(reference.file_index as usize)
            .and_then(|file| file.items.get(reference.item_index as usize))
        else {
            return;
        };
        self.begin_body(def);
        let ty = self.expr(&decl.value, None);
        let ty_id = self.ty_from_t(&ty);
        self.finish_body();
        if let Some(ty_id) = ty_id {
            self.typed.constant_types.insert(def, ty_id);
        }
    }
}
