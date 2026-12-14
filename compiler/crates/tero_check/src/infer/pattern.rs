use tero_ast::{Body, Literal, MatchExpr, Name, Pattern, PatternKind, TemplatePart};
use tero_resolve::{DefId, DefKind, Res};
use tero_types::FieldRef;

use super::expr::FieldSpec;
use super::mismatch::Ctx;
use super::{Checker, T, VarOrigin, local_binder, res_of};

impl Checker<'_> {
    pub(crate) fn match_expr(&mut self, matched: &MatchExpr, expected: Option<&T>) -> T {
        let scrutinees: Vec<T> = matched
            .scrutinees
            .iter()
            .map(|scrutinee| self.expr(scrutinee, None))
            .collect();
        let result = match expected {
            Some(expected) => expected.clone(),
            None => self.fresh(VarOrigin::Other, matched.span),
        };
        let mut produced = false;
        for arm in &matched.arms {
            for (pattern, scrutinee) in arm.patterns.iter().zip(&scrutinees) {
                self.pattern(pattern, scrutinee);
            }
            if let Some(guard) = &arm.guard {
                let bool_t = self.bool_t();
                let ty = self.expr(guard, Some(&bool_t));
                self.expect(guard.span, &ty, &bool_t, Ctx::Guard, Some(guard));
            }
            let ty = match &arm.body {
                Body::Expr(value) => {
                    let ty = self.expr(value, Some(&result));
                    self.expect(value.span, &ty, &result, Ctx::Arm, Some(value));
                    ty
                }
                Body::Block(block) => self.block(block, Some(&result), Ctx::Arm),
            };
            if !self.is_never(&ty) {
                produced = true;
            }
        }
        if !produced && !matched.arms.is_empty() {
            let never = self.never_t();
            self.vars.unify(&result, &never);
        }
        result
    }

    pub(crate) fn certainly_refutable(&self, pattern: &Pattern) -> bool {
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Bind(_) => false,
            PatternKind::Literal { value, .. } => !matches!(value, Literal::Unit),
            PatternKind::Range { .. } | PatternKind::Template(_) | PatternKind::Type(_) => true,
            PatternKind::Array { items, rest } => !(items.is_empty() && rest.is_some()),
            PatternKind::Variant {
                type_name, fields, ..
            } => {
                let several = match res_of(self.input, type_name.id) {
                    Some(Res::Def(parent)) => matches!(
                        self.typed.type_defs.get(&parent).map(|info| &info.kind),
                        Some(tero_types::TypeDefKind::Sum(variants)) if variants.len() > 1
                    ),
                    _ => false,
                };
                several
                    || fields
                        .as_ref()
                        .is_some_and(|fields| self.fields_refutable(fields))
            }
            PatternKind::Record { fields, .. } => self.fields_refutable(fields),
            PatternKind::Or(_) => false,
            PatternKind::As { pattern, .. } => self.certainly_refutable(pattern),
        }
    }

    fn fields_refutable(&self, fields: &tero_ast::FieldPatterns) -> bool {
        fields.fields.iter().any(|field| {
            field
                .pattern
                .as_ref()
                .is_some_and(|pattern| self.certainly_refutable(pattern))
        })
    }

    pub(crate) fn bind_local(&mut self, name: &Name, ty: &T) {
        let Some(local) = local_binder(self.input, name.id) else {
            return;
        };
        match self.body.locals.get(&local).cloned() {
            Some(existing) => {
                if !self.vars.unify(&existing, ty) {
                    self.report(
                        tero_rules::matching::or::SAME_NAMES,
                        name.span,
                        format!("`{}` has different types in the alternatives", name.text),
                    );
                }
            }
            None => {
                self.body.locals.insert(local, ty.clone());
            }
        }
    }

    pub(crate) fn pattern(&mut self, pattern: &Pattern, scrutinee: &T) -> T {
        let ty = self.pattern_kind(pattern, scrutinee);
        self.body.patterns.push((pattern.id, ty.clone()));
        ty
    }

    fn pattern_kind(&mut self, pattern: &Pattern, scrutinee: &T) -> T {
        match &pattern.kind {
            PatternKind::Wildcard => scrutinee.clone(),
            PatternKind::Bind(name) => {
                self.bind_local(name, scrutinee);
                scrutinee.clone()
            }
            PatternKind::Literal { value, .. } => {
                let ty = match value {
                    Literal::Int { .. } => self.int_t(),
                    Literal::Float(_) => self.named(self.b.float),
                    Literal::Decimal(_) => self.named(self.b.decimal),
                    Literal::String(_) => self.string_t(),
                    Literal::Bool(_) => self.bool_t(),
                    Literal::Unit => self.unit_t(),
                    Literal::Time(value) => self.named(self.time_def(value)),
                };
                self.expect(pattern.span, &ty, scrutinee, Ctx::Default, None);
                ty
            }
            PatternKind::Range { .. } => {
                let ty = self.int_t();
                self.expect(pattern.span, &ty, scrutinee, Ctx::Default, None);
                ty
            }
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => self.variant_pattern(pattern, type_name, variant, fields.as_ref(), scrutinee),
            PatternKind::Record { type_name, fields } => {
                self.record_pattern(pattern, type_name, fields, scrutinee)
            }
            PatternKind::Array { items, rest } => {
                let item = self.fresh(VarOrigin::Other, pattern.span);
                let array = self.array_t(item.clone());
                self.expect(pattern.span, &array, scrutinee, Ctx::Default, None);
                for sub in items {
                    self.pattern(sub, &item);
                }
                if let Some(rest) = rest {
                    self.bind_local(rest, &array);
                }
                array
            }
            PatternKind::Template(template) => {
                let string = self.string_t();
                self.expect(pattern.span, &string, scrutinee, Ctx::Default, None);
                for part in &template.parts {
                    if let TemplatePart::Placeholder(name) = part {
                        self.bind_local(name, &string);
                    }
                }
                string
            }
            PatternKind::Type(name) => match res_of(self.input, name.id) {
                Some(Res::Def(def)) => {
                    let member = match self.shallow(scrutinee) {
                        T::Union(members) => members
                            .into_iter()
                            .find(|member| matches!(member, T::Named(found, _) if *found == def)),
                        _ => None,
                    };
                    match member {
                        Some(member) => member,
                        None => {
                            let args = self.fresh_args(def, VarOrigin::Other, pattern.span);
                            T::Named(def, args)
                        }
                    }
                }
                _ => T::Error,
            },
            PatternKind::Or(alternatives) => {
                let types: Vec<T> = alternatives
                    .iter()
                    .map(|alternative| self.pattern(alternative, scrutinee))
                    .collect();
                match types.split_first() {
                    Some((first, rest)) if rest.iter().all(|ty| self.same_type(first, ty)) => {
                        first.clone()
                    }
                    Some(_) => scrutinee.clone(),
                    None => T::Error,
                }
            }
            PatternKind::As {
                pattern: inner,
                name,
            } => {
                let ty = self.pattern(inner, scrutinee);
                self.bind_local(name, &ty);
                ty
            }
        }
    }

    fn target_for(&mut self, parent: DefId, scrutinee: &T, span: tero_base::Span) -> (T, T) {
        let args = self.fresh_args(parent, VarOrigin::Other, span);
        let own = T::Named(parent, args);
        let target = match self.shallow(scrutinee) {
            T::Union(members) => members
                .into_iter()
                .find(|member| matches!(member, T::Named(found, _) if *found == parent))
                .unwrap_or_else(|| scrutinee.clone()),
            _ => scrutinee.clone(),
        };
        (own, target)
    }

    fn variant_pattern(
        &mut self,
        pattern: &Pattern,
        type_name: &Name,
        variant: &Name,
        fields: Option<&tero_ast::FieldPatterns>,
        scrutinee: &T,
    ) -> T {
        let (Some(Res::Def(parent)), Some(Res::Def(variant_def))) = (
            res_of(self.input, type_name.id),
            res_of(self.input, variant.id),
        ) else {
            return T::Error;
        };
        let DefKind::Variant { index, .. } = self.resolved.defs[variant_def.0 as usize].kind else {
            return T::Error;
        };
        let (own, target) = self.target_for(parent, scrutinee, pattern.span);
        let ok = self.expect(pattern.span, &own, &target, Ctx::Default, None);
        let T::Named(_, args) = self.shallow(&own) else {
            return T::Error;
        };
        let specs = self.field_specs(parent, &args, Some(index as usize));
        if let (Some(fields), Some(specs)) = (fields, specs) {
            self.field_patterns(variant_def, &specs, fields, ok);
        }
        self.shallow(&own)
    }

    fn record_pattern(
        &mut self,
        pattern: &Pattern,
        type_name: &Name,
        fields: &tero_ast::FieldPatterns,
        scrutinee: &T,
    ) -> T {
        let Some(Res::Def(def)) = res_of(self.input, type_name.id) else {
            return T::Error;
        };
        if matches!(
            self.resolved.defs[def.0 as usize].kind,
            DefKind::Variant { .. }
        ) {
            self.report(
                tero_rules::types::variant::QUALIFIED,
                type_name.span,
                format!(
                    "`{}` is a variant: write it as `Type.{}`",
                    type_name.text, type_name.text
                ),
            );
            return T::Error;
        }
        let args = self.fresh_args(def, VarOrigin::Other, pattern.span);
        let own = T::Named(def, args.clone());
        let ok = self.expect(pattern.span, &own, scrutinee, Ctx::Default, None);
        if let Some(specs) = self.field_specs(def, &args, None) {
            self.field_patterns(def, &specs, fields, ok);
        }
        own
    }

    fn field_patterns(
        &mut self,
        owner: DefId,
        specs: &[FieldSpec],
        fields: &tero_ast::FieldPatterns,
        ok: bool,
    ) {
        for field in &fields.fields {
            let found = specs
                .iter()
                .enumerate()
                .find(|(_, spec)| spec.name == field.name.text);
            let Some((index, spec)) = found else {
                if ok {
                    self.report(
                        tero_rules::expressions::field::RECORD,
                        field.name.span,
                        format!("there is no field `{}` here", field.name.text),
                    );
                }
                continue;
            };
            self.typed.fields.insert(
                field.name.id,
                FieldRef {
                    owner,
                    index: index as u32,
                },
            );
            match &field.pattern {
                Some(sub) => {
                    self.pattern(sub, &spec.ty);
                }
                None => self.bind_local(&field.name, &spec.ty),
            }
        }
    }
}
