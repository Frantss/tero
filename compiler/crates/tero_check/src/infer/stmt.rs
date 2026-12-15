use tero_ast::{Block, Body, CheckStmt, Expr, ExprKind, LetStmt, Stmt};

use super::mismatch::Ctx;
use super::{Checker, T};

pub(super) enum Step<'a> {
    Stmt(&'a Stmt),
    Check(&'a CheckStmt),
}

impl Checker<'_> {
    pub(crate) fn block(&mut self, block: &Block, expected: Option<&T>, ctx: Ctx) -> T {
        let steps: Vec<Step> = block.statements.iter().map(Step::Stmt).collect();
        self.steps(&steps, block.span, expected, ctx)
    }

    pub(super) fn steps(
        &mut self,
        steps: &[Step],
        span: tero_base::Span,
        expected: Option<&T>,
        ctx: Ctx,
    ) -> T {
        let count = steps.len();
        let mut result: Option<T> = None;
        let mut last_span = span;
        for (index, step) in steps.iter().enumerate() {
            let last = index + 1 == count;
            let stmt = match step {
                Step::Stmt(stmt) => stmt,
                Step::Check(check) => {
                    self.check_statement(check);
                    last_span = check.span;
                    continue;
                }
            };
            match stmt {
                Stmt::Let(binding) => {
                    self.let_stmt(binding);
                    last_span = binding.span;
                }
                Stmt::With(clause) => {
                    self.with_clause(clause);
                    last_span = clause.span;
                }
                Stmt::Return { value, span } => {
                    last_span = *span;
                    if !last {
                        self.report(
                            tero_rules::bindings::block::r#return::LAST,
                            *span,
                            "`return` can only be the last statement of a block",
                        );
                    }
                    let ty = self.expr(value, expected);
                    if self.is_unit(&ty) {
                        self.report(
                            tero_rules::bindings::block::UNIT,
                            *span,
                            "a block of type Unit ends without `return`",
                        );
                        if last {
                            result = Some(T::Error);
                        }
                    } else if last {
                        let accepted = match expected {
                            Some(expected) if !self.is_error(&ty) => {
                                self.expect(value.span, &ty, expected, ctx, Some(value))
                            }
                            _ => true,
                        };
                        result = Some(if accepted { ty } else { T::Error });
                    }
                }
                Stmt::Fail { value, span } => {
                    last_span = *span;
                    if !last {
                        self.report(
                            tero_rules::failures::fail::UNREACHABLE,
                            *span,
                            "a statement after `fail` can never run: `fail` is the last statement of its block",
                        );
                    }
                    let ty = self.expr(value, None);
                    self.note_failure(ty);
                    if last {
                        result = Some(self.never_t());
                    }
                }
                Stmt::Expr(expr) => {
                    last_span = expr.span;
                    let ty = self.expr_statement(expr, last);
                    if last && !self.is_unit(&ty) {
                        result = Some(ty);
                    }
                }
            }
        }
        match result {
            Some(ty) => ty,
            None => self.valueless_block(expected, last_span, ctx),
        }
    }

    fn valueless_block(&mut self, expected: Option<&T>, span: tero_base::Span, ctx: Ctx) -> T {
        let unit = self.unit_t();
        let Some(expected) = expected else {
            return unit;
        };
        let shown = self.shallow(expected);
        match &shown {
            T::Var(_) => {
                self.vars.unify(&shown, &unit);
                unit
            }
            T::Error => unit,
            _ if self.is_unit(&shown) => unit,
            _ if self.is_never(&shown) => {
                let (rule, what) = match ctx {
                    Ctx::Arm => (
                        tero_rules::matching::arm::TYPE,
                        "this arm block ends without `fail`, so it gives a Unit value where `Never` is expected",
                    ),
                    _ => (
                        tero_rules::functions::body::RETURN_TYPE,
                        "this block ends normally, but its type must be `Never`: end it with `fail`",
                    ),
                };
                self.report(rule, span, what);
                T::Error
            }
            _ => {
                let message = format!(
                    "this block gives no value: end it with `return` of a `{}`",
                    self.show(&shown)
                );
                self.report(tero_rules::bindings::block::VALUE, span, message);
                T::Error
            }
        }
    }

    fn let_stmt(&mut self, binding: &LetStmt) {
        let ty = match &binding.value {
            Body::Expr(value) => self.expr(value, None),
            Body::Block(block) => self.block(block, None, Ctx::Default),
        };
        self.pattern(&binding.pattern, &ty);
    }

    fn expr_statement(&mut self, expr: &Expr, last: bool) -> T {
        let ty = self.expr(expr, None);
        let shown = self.shallow(&ty);
        if matches!(shown, T::Error | T::Var(_)) {
            return self.unit_t();
        }
        let standalone = matches!(
            expr.kind,
            ExprKind::Call(_)
                | ExprKind::Catch { .. }
                | ExprKind::CatchBlock(_)
                | ExprKind::Try { .. }
                | ExprKind::Match(_)
                | ExprKind::With { .. }
                | ExprKind::Fail(_)
                | ExprKind::Transition(_)
                | ExprKind::Reject(_)
        );
        let fine = self.is_unit(&shown) || self.is_never(&shown);
        if standalone && fine {
            return if self.is_never(&shown) {
                shown
            } else {
                self.unit_t()
            };
        }
        if !standalone && last {
            self.report(
                tero_rules::bindings::block::VALUE,
                expr.span,
                "a block gives its value with `return value;`",
            );
            return T::Error;
        }
        let message = format!(
            "this gives a `{}` and can't stand alone: drop it with `let _ = ...;`",
            self.show(&shown)
        );
        self.report(tero_rules::bindings::block::DROP, expr.span, message);
        self.unit_t()
    }
}
