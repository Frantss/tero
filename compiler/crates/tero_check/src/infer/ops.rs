use tero_ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use tero_base::Span;
use tero_types::ObligationKind;

use super::mismatch::Ctx;
use super::{Checker, Deferred, T};

impl Checker<'_> {
    pub(crate) fn unary(
        &mut self,
        expr: &Expr,
        op: UnaryOp,
        operand: &Expr,
        expected: Option<&T>,
    ) -> T {
        match op {
            UnaryOp::Not => {
                let bool_t = self.bool_t();
                let ty = self.expr(operand, Some(&bool_t));
                self.require_bool(operand.span, &ty);
                bool_t
            }
            UnaryOp::Negate => {
                let signed_literal = self.signed_literal_expected(expr, operand, expected);
                let ty = self.expr(operand, signed_literal);
                if signed_literal.is_some() && self.is_def(&self.shallow(&ty), self.b.non_zero) {
                    return ty;
                }
                if self.is_unresolved(&ty) {
                    self.defer(Deferred::Negate {
                        span: expr.span,
                        ty: ty.clone(),
                    });
                    return ty;
                }
                if self.negate_operand(expr.span, &ty) {
                    ty
                } else {
                    T::Error
                }
            }
        }
    }

    /// A `-` written directly before a number literal is part of the literal where a
    /// `NonZero` is expected ([types.nonzero.literal]).
    fn signed_literal_expected<'a>(
        &self,
        expr: &Expr,
        operand: &Expr,
        expected: Option<&'a T>,
    ) -> Option<&'a T> {
        let ExprKind::Literal(literal) = &operand.kind else {
            return None;
        };
        let is_number = matches!(
            literal,
            Literal::Int { .. } | Literal::Float(_) | Literal::Decimal(_)
        );
        let attached = operand.span.start == expr.span.start + 1;
        let expected = expected?;
        (is_number
            && attached
            && matches!(self.shallow(expected), T::Named(def, _) if def == self.b.non_zero))
        .then_some(expected)
    }

    pub(crate) fn negate_operand(&mut self, span: Span, ty: &T) -> bool {
        let shown = self.shallow(ty);
        match &shown {
            T::Var(_) | T::Error => true,
            _ if self.number_of(&shown).is_some() => true,
            _ if self.brand_inner(&shown).is_some() => {
                self.report(
                    tero_rules::expressions::arithmetic::BRAND_LIMITS,
                    span,
                    "unary `-` doesn't apply to a brand",
                );
                false
            }
            _ if self.is_def(&shown, self.b.non_zero) => {
                self.report(
                    tero_rules::expressions::arithmetic::NONZERO,
                    span,
                    "arithmetic doesn't apply to NonZero<T>: read the value with NonZero.value",
                );
                false
            }
            _ => {
                let message = format!(
                    "unary `-` applies to Int, Float and Decimal, not `{}`",
                    self.show(&shown)
                );
                self.report(
                    tero_rules::expressions::arithmetic::OPERATORS,
                    span,
                    message,
                );
                false
            }
        }
    }

    fn require_bool(&mut self, span: Span, ty: &T) {
        let bool_t = self.bool_t();
        if self.is_never(ty) || self.vars.unify(ty, &bool_t) {
            return;
        }
        let message = format!(
            "a logic operator needs Bool operands, found `{}`",
            self.show(&self.vars.deep(ty))
        );
        self.report(tero_rules::expressions::logic::BOOL, span, message);
    }

    pub(crate) fn binary(&mut self, expr: &Expr, op: BinaryOp, left: &Expr, right: &Expr) -> T {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let bool_t = self.bool_t();
                let left_ty = self.expr(left, Some(&bool_t));
                self.require_bool(left.span, &left_ty);
                let right_ty = self.expr(right, Some(&bool_t));
                self.require_bool(right.span, &right_ty);
                bool_t
            }
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                self.arithmetic(expr, op, left, right)
            }
            BinaryOp::Divide => self.division(expr, left, right),
            BinaryOp::Equal | BinaryOp::NotEqual => self.equality(expr, left, right),
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
                self.ordering(expr, left, right)
            }
        }
    }

    fn operands(&mut self, left: &Expr, right: &Expr, rule: tero_rules::RuleId) -> (T, bool) {
        let left_ty = self.expr(left, None);
        let right_ty = self.expr(right, Some(&left_ty));
        if self.is_error(&left_ty) || self.is_error(&right_ty) {
            return (left_ty, false);
        }
        if self.vars.unify(&left_ty, &right_ty) {
            return (left_ty, true);
        }
        let message = format!(
            "the operands have different types, `{}` and `{}`",
            self.show(&self.vars.deep(&left_ty)),
            self.show(&self.vars.deep(&right_ty))
        );
        self.report(rule, right.span, message);
        (left_ty, false)
    }

    fn arithmetic(&mut self, expr: &Expr, op: BinaryOp, left: &Expr, right: &Expr) -> T {
        let (ty, same) = self.operands(left, right, tero_rules::expressions::arithmetic::SAME_TYPE);
        if !same {
            return T::Error;
        }
        let additive = matches!(op, BinaryOp::Add | BinaryOp::Subtract);
        if self.is_unresolved(&ty) {
            self.defer(Deferred::Arithmetic {
                span: expr.span,
                additive,
                ty: ty.clone(),
            });
            return ty;
        }
        if self.arithmetic_operand(expr.span, additive, &ty) {
            ty
        } else {
            T::Error
        }
    }

    pub(crate) fn arithmetic_operand(&mut self, span: Span, additive: bool, ty: &T) -> bool {
        let shown = self.shallow(ty);
        if matches!(shown, T::Var(_) | T::Error) || self.number_of(&shown).is_some() {
            return true;
        }
        if self.is_def(&shown, self.b.non_zero) {
            self.report(
                tero_rules::expressions::arithmetic::NONZERO,
                span,
                "arithmetic doesn't apply to NonZero<T>: read the value with NonZero.value",
            );
            return false;
        }
        if let Some(inner) = self.brand_inner(&shown) {
            if !additive {
                self.report(
                    tero_rules::expressions::arithmetic::BRAND_LIMITS,
                    span,
                    "`*` doesn't apply to brands",
                );
                return false;
            }
            if self.number_of(&inner).is_none() {
                let message = format!(
                    "`+` and `-` on `{}` need a wrapped number, but it wraps `{}`",
                    self.show(&shown),
                    self.show(&inner)
                );
                self.report(
                    tero_rules::expressions::arithmetic::BRAND_INNER,
                    span,
                    message,
                );
                return false;
            }
            return true;
        }
        if self.is_def(&shown, self.b.string) && additive {
            self.report(
                tero_rules::expressions::arithmetic::STRINGS,
                span,
                "`+` doesn't join Strings: use an interpolation",
            );
            return false;
        }
        let message = format!(
            "arithmetic applies to Int, Float and Decimal, not `{}`",
            self.show(&shown)
        );
        self.report(
            tero_rules::expressions::arithmetic::OPERATORS,
            span,
            message,
        );
        false
    }

    fn division(&mut self, expr: &Expr, left: &Expr, right: &Expr) -> T {
        let left_ty = self.expr(left, None);
        if self.is_unresolved(&left_ty) {
            self.defer(Deferred::Division {
                span: expr.span,
                ty: left_ty.clone(),
            });
        }
        let valid = self.division_operand(expr.span, &left_ty);
        let shown = self.shallow(&left_ty);
        if !valid || matches!(shown, T::Error) {
            self.expr(right, None);
            return T::Error;
        }
        let divisor = T::Named(self.b.non_zero, vec![left_ty.clone()]);
        let right_ty = self.expr(right, Some(&divisor));
        self.expect(right.span, &right_ty, &divisor, Ctx::Divisor, Some(right));
        left_ty
    }

    pub(crate) fn division_operand(&mut self, span: Span, ty: &T) -> bool {
        let shown = self.shallow(ty);
        match &shown {
            T::Var(_) | T::Error => true,
            _ if self.number_of(&shown).is_some() => true,
            _ if self.brand_inner(&shown).is_some() => {
                self.report(
                    tero_rules::expressions::arithmetic::BRAND_LIMITS,
                    span,
                    "`/` doesn't apply to brands",
                );
                false
            }
            _ if self.is_def(&shown, self.b.non_zero) => {
                self.report(
                    tero_rules::expressions::arithmetic::NONZERO,
                    span,
                    "arithmetic doesn't apply to NonZero<T>: read the value with NonZero.value",
                );
                false
            }
            _ => {
                let message = format!(
                    "arithmetic applies to Int, Float and Decimal, not `{}`",
                    self.show(&shown)
                );
                self.report(
                    tero_rules::expressions::arithmetic::OPERATORS,
                    span,
                    message,
                );
                false
            }
        }
    }

    fn equality(&mut self, expr: &Expr, left: &Expr, right: &Expr) -> T {
        let (ty, same) = self.operands(left, right, tero_rules::expressions::comparison::SAME_TYPE);
        if same {
            if self.is_unresolved(&ty) {
                self.defer(Deferred::Equality {
                    span: expr.span,
                    ty,
                });
            } else {
                self.check_comparable(expr.span, &ty);
            }
        }
        self.bool_t()
    }

    pub(crate) fn check_comparable(&mut self, span: Span, ty: &T) {
        let shown = self.vars.deep(ty);
        if matches!(shown, T::Fun(..)) {
            self.report(
                tero_rules::expressions::comparison::FUNCTIONS,
                span,
                "function values can't be compared",
            );
            return;
        }
        let dependency = self.dependency(&shown);
        if dependency.address && !dependency.definite {
            let message = if matches!(&shown, T::Named(def, _) if *def == self.b.address) {
                "addresses can't be compared".to_string()
            } else {
                format!(
                    "`{}` holds an address and can't be compared",
                    self.show(&shown)
                )
            };
            self.report(tero_rules::machines::address::EQUALITY, span, message);
            return;
        }
        if dependency.definite {
            let message = format!(
                "`{}` holds a function value and can't be compared",
                self.show(&shown)
            );
            self.report(
                tero_rules::expressions::comparison::FUNCTION_FIELDS,
                span,
                message,
            );
            return;
        }
        let rule = if self.in_prelude_body() {
            tero_rules::prelude::array::EQUALITY
        } else {
            tero_rules::types::generic::EQUALITY
        };
        self.note_param_obligations(
            dependency.params.clone(),
            ObligationKind::NoFunctionInside,
            rule,
            span,
        );
        self.note_param_obligations(
            dependency.params,
            ObligationKind::NoAddressInside,
            tero_rules::machines::address::EQUALITY,
            span,
        );
    }

    fn in_prelude_body(&self) -> bool {
        self.input.graph.modules.iter().any(|module| {
            Some(module.id) == self.body.module
                && module.kind
                    == tero_project::ModuleKind::Standard(tero_library::StdModule::Prelude)
        })
    }

    pub(crate) fn note_param_obligations(
        &mut self,
        params: Vec<(tero_resolve::DefId, u32)>,
        kind: ObligationKind,
        rule: tero_rules::RuleId,
        span: Span,
    ) {
        let saved = self.conv_owner;
        self.conv_owner = self.body.owner;
        self.record_param_obligations(params, kind, rule, span);
        self.conv_owner = saved;
    }

    fn ordering(&mut self, expr: &Expr, left: &Expr, right: &Expr) -> T {
        let (ty, same) = self.operands(left, right, tero_rules::expressions::comparison::SAME_TYPE);
        if same {
            if self.is_unresolved(&ty) {
                self.defer(Deferred::Ordering {
                    span: expr.span,
                    ty,
                });
            } else {
                self.check_orderable(expr.span, &ty);
            }
        }
        self.bool_t()
    }

    pub(crate) fn has_builtin_ordering(&self, ty: &T) -> bool {
        let ordered = |ty: &T| match ty {
            T::Named(def, _) => {
                self.number_of(ty).is_some()
                    || [
                        self.b.string,
                        self.b.instant,
                        self.b.zoned_date_time,
                        self.b.date_time,
                        self.b.date,
                        self.b.time,
                        self.b.year_month,
                        self.b.duration,
                    ]
                    .contains(def)
            }
            _ => false,
        };
        match self.vars.deep(ty) {
            T::Param(..) | T::Var(_) | T::Error => true,
            shown => {
                ordered(&shown)
                    || self
                        .brand_inner(&shown)
                        .is_some_and(|inner| ordered(&inner))
            }
        }
    }

    pub(crate) fn check_orderable(&mut self, span: Span, ty: &T) {
        let shown = self.vars.deep(ty);
        let orderable = match &shown {
            T::Var(_) | T::Error => true,
            T::Named(def, _) => {
                self.number_of(&shown).is_some()
                    || [
                        self.b.string,
                        self.b.instant,
                        self.b.zoned_date_time,
                        self.b.date_time,
                        self.b.date,
                        self.b.time,
                        self.b.year_month,
                        self.b.duration,
                    ]
                    .contains(def)
                    || self.brand_inner(&shown).is_some_and(|inner| {
                        self.number_of(&inner).is_some() || self.is_def(&inner, self.b.string)
                    })
            }
            _ => false,
        };
        if !orderable {
            let message = format!("`{}` has no built-in ordering", self.show(&shown));
            self.report(tero_rules::expressions::comparison::ORDERING, span, message);
        }
    }
}
