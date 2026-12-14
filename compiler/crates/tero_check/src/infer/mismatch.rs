use tero_ast::{Expr, ExprKind};
use tero_base::Span;
use tero_rules::RuleId;
use tero_types::TypeDefKind;

use super::{Checker, T};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ctx {
    Default,
    Arm,
    Item,
    Spread,
    Guard,
    Divisor,
    FunctionResult,
    TasksFirstResult,
    RejectType,
    AfterDuration,
}

impl Checker<'_> {
    pub(crate) fn expect(
        &mut self,
        span: Span,
        actual: &T,
        expected: &T,
        ctx: Ctx,
        expr: Option<&Expr>,
    ) -> bool {
        if self.is_never(actual) {
            return true;
        }
        if self.vars.unify(actual, expected) {
            return true;
        }
        let rule = self.mismatch_rule(actual, expected, ctx, expr);
        let message = format!(
            "expected `{}`, found `{}`",
            self.show(&self.vars.deep(expected)),
            self.show(&self.vars.deep(actual))
        );
        self.report(rule, span, message);
        false
    }

    fn is_prelude_type(&self, def: tero_resolve::DefId) -> bool {
        self.input.graph.modules.iter().any(|module| {
            module.id == self.resolved.defs[def.0 as usize].module
                && module.kind
                    == tero_project::ModuleKind::Standard(tero_library::StdModule::Prelude)
        })
    }

    fn is_primitive(&self, ty: &T) -> bool {
        matches!(ty, T::Named(def, args) if args.is_empty() && [
            self.b.bool, self.b.int, self.b.float, self.b.decimal, self.b.string, self.b.unit,
        ].contains(def))
    }

    pub(crate) fn uniform_context(&self, first: &mut Option<T>, actual: &T, ctx: Ctx) -> Ctx {
        if self.is_never(actual) || self.is_error(actual) {
            return Ctx::Default;
        }
        let actual = self.vars.deep(actual);
        match first {
            Some(earlier) if self.vars.deep(earlier) != actual => ctx,
            Some(_) => Ctx::Default,
            None => {
                *first = Some(actual);
                Ctx::Default
            }
        }
    }

    pub(crate) fn mismatch_rule(
        &self,
        actual: &T,
        expected: &T,
        ctx: Ctx,
        expr: Option<&Expr>,
    ) -> RuleId {
        match ctx {
            Ctx::Arm => return tero_rules::matching::arm::TYPE,
            Ctx::Item => return tero_rules::types::collection::ITEMS,
            Ctx::Spread => return tero_rules::types::record::spread::TYPE,
            Ctx::Guard => return tero_rules::matching::guard::BOOL,
            Ctx::Divisor => return tero_rules::expressions::arithmetic::DIVISOR,
            Ctx::TasksFirstResult => return tero_rules::tasks::first::RESULT,
            Ctx::RejectType => return tero_rules::machines::reject::TYPE,
            Ctx::AfterDuration => return tero_rules::machines::after::DURATION,
            Ctx::Default | Ctx::FunctionResult => {}
        }
        let actual = self.vars.deep(actual);
        let expected = self.vars.deep(expected);
        if ctx == Ctx::FunctionResult
            && matches!(&expected, T::Named(def, _) if *def == self.b.ordering)
        {
            return tero_rules::prelude::ordering::COMPARE;
        }
        let snapshot_of = |ty: &T| match ty {
            T::Named(def, args) if *def == self.b.snapshot => match args.first() {
                Some(T::Named(machine, _)) => Some(*machine),
                _ => None,
            },
            _ => None,
        };
        match (&actual, &expected) {
            (T::Final(machine), other) | (other, T::Final(machine))
                if snapshot_of(other) == Some(*machine) =>
            {
                return tero_rules::machines::done::TYPE;
            }
            _ => {}
        }
        if let Some(inner) = self.brand_inner(&expected)
            && self.same_type(&inner, &actual)
        {
            return tero_rules::types::brand::DISTINCT;
        }
        if let Some(inner) = self.brand_inner(&actual)
            && self.same_type(&inner, &expected)
        {
            return tero_rules::types::brand::DISTINCT;
        }
        if let T::Named(def, args) = &expected
            && *def == self.b.option
            && args.len() == 1
            && self.same_type(&args[0], &actual)
        {
            return tero_rules::types::option::WRAP;
        }
        let literal = matches!(expr.map(|expr| &expr.kind), Some(ExprKind::Literal(_)));
        if literal && self.is_primitive(&actual) && self.is_primitive(&expected) {
            return tero_rules::types::literal::TYPE;
        }
        if self.number_of(&actual).is_some() && self.number_of(&expected).is_some() {
            return tero_rules::types::conversion::NONE;
        }
        if let (T::Named(left, _), T::Named(right, _)) = (&actual, &expected)
            && left != right
            && self.is_declared_data(*left)
            && self.is_declared_data(*right)
            && !self.is_prelude_type(*left)
            && !self.is_prelude_type(*right)
        {
            return tero_rules::types::NOMINAL;
        }
        tero_rules::types::subtype::NONE
    }

    fn is_declared_data(&self, def: tero_resolve::DefId) -> bool {
        matches!(
            self.typed.type_defs.get(&def).map(|info| &info.kind),
            Some(TypeDefKind::Record(_) | TypeDefKind::Sum(_) | TypeDefKind::Brand(_))
        )
    }

    pub(crate) fn same_type(&self, left: &T, right: &T) -> bool {
        self.vars.deep(left) == self.vars.deep(right)
    }
}
