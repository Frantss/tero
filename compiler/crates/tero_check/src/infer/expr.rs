use tero_ast::{
    ArrayItem, Binder, Body, Expr, ExprKind, FieldInit, Literal, MapEntry, Name, Text, TextPart,
    TypeExpr,
};
use tero_base::{Span, TimeValue};
use tero_library::{FieldKind, Intrinsic, IntrinsicType, time_fields};
use tero_resolve::{DefId, DefKind, Res};
use tero_types::{FieldRef, TypeDefKind};

use super::call::CatchSite;
use super::call::Phase;
use super::explicit::Settle;
use super::mismatch::Ctx;
use super::{Checker, Deferred, T, VarOrigin, local_binder, res_of};

#[derive(Clone, Debug)]
pub(crate) struct FieldSpec {
    pub(crate) name: String,
    pub(crate) ty: T,
}

pub(crate) enum FieldLookup {
    Found(FieldRef, T),
    Sum,
    Missing,
    Opaque,
}

#[derive(PartialEq, Eq, Hash)]
enum LiteralKey {
    Int(u64),
    Float(u64),
    Decimal(bool, u128, u8),
    String(String),
    Bool(bool),
    Unit,
    Time(tero_base::TimeValue),
}

fn literal_key(literal: &Literal) -> Option<LiteralKey> {
    Some(match literal {
        Literal::Int { magnitude } => LiteralKey::Int(*magnitude),
        Literal::Float(value) => LiteralKey::Float(value.to_bits()),
        Literal::Decimal(value) => {
            let value = tero_base::decimal::normalize(*value);
            LiteralKey::Decimal(value.negative, value.coefficient, value.scale)
        }
        Literal::String(text) => LiteralKey::String(
            text.parts
                .iter()
                .map(|part| match part {
                    TextPart::Text(piece) => Some(piece.as_str()),
                    TextPart::Interpolation { .. } => None,
                })
                .collect::<Option<String>>()?,
        ),
        Literal::Bool(value) => LiteralKey::Bool(*value),
        Literal::Unit => LiteralKey::Unit,
        Literal::Time(value) => LiteralKey::Time(value.clone()),
    })
}

impl Checker<'_> {
    pub(crate) fn expr(&mut self, expr: &Expr, expected: Option<&T>) -> T {
        let ty = self.expr_kind(expr, expected);
        self.body.exprs.push((expr.id, ty.clone()));
        ty
    }

    fn expr_kind(&mut self, expr: &Expr, expected: Option<&T>) -> T {
        match &expr.kind {
            ExprKind::Literal(literal) => self.literal(expr, literal, expected),
            ExprKind::Name(name) => self.name_value(name),
            ExprKind::Placeholder => self.body.pipe_input.take().unwrap_or(T::Error),
            ExprKind::Paren(inner) => self.expr(inner, expected),
            ExprKind::Unary { op, operand } => self.unary(expr, *op, operand, expected),
            ExprKind::Binary {
                op, left, right, ..
            } => self.binary(expr, *op, left, right),
            ExprKind::Pipe { head, steps } => self.pipe(head, steps),
            ExprKind::Call(call) => {
                let (value, fails) = self.call_typed(expr, call, expected);
                if !fails.is_empty() {
                    self.body.unmarked_failures += 1;
                }
                value
            }
            ExprKind::Field { base, field } => self.field_read(base, field),
            ExprKind::Record {
                type_name,
                type_args,
                fields,
            } => self.record_value(expr, type_name, type_args, fields, expected),
            ExprKind::Variant {
                type_name,
                type_args,
                variant,
                fields,
            } => self.variant_value(
                expr,
                type_name,
                type_args,
                variant,
                fields.as_deref(),
                expected,
            ),
            ExprKind::Array(items) => self.array_value(expr, items, expected),
            ExprKind::Map(entries) => self.map_value(expr, entries, expected),
            ExprKind::Set(items) => self.set_value(expr, items, expected),
            ExprKind::Function { params, body } => self.function_value(params, body, expected),
            ExprKind::Match(matched) => self.match_expr(matched, expected),
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body, expected, Ctx::Default)
            }
            ExprKind::Fail(value) => {
                let ty = self.expr(value, None);
                self.note_failure(ty);
                self.never_t()
            }
            ExprKind::Try { call, otherwise } => {
                self.try_expr(expr, call, otherwise.as_deref(), expected)
            }
            ExprKind::Catch { failures, call } => {
                self.catch_call(expr, CatchSite::Expression(failures), call)
                    .0
            }
            ExprKind::CatchBlock(block) => self.catch_block(expr, block),
            ExprKind::Transition(_) | ExprKind::Reject(_) => T::Error,
        }
    }

    fn pipe(&mut self, head: &Expr, steps: &[Expr]) -> T {
        let outer_input = self.body.pipe_input.take();
        let mut current = self.expr(head, None);
        for step in steps {
            self.body.pipe_input = Some(current.clone());
            current = self.expr(step, None);
            self.body.pipe_input = None;
        }
        self.body.pipe_input = outer_input;
        current
    }

    fn literal(&mut self, expr: &Expr, literal: &Literal, expected: Option<&T>) -> T {
        let (base, zero) = match literal {
            Literal::Int { magnitude } => (self.int_t(), *magnitude == 0),
            Literal::Float(value) => (self.named(self.b.float), *value == 0.0),
            Literal::Decimal(value) => {
                if !tero_base::decimal::is_valid(*value) {
                    self.report(
                        tero_rules::types::decimal::PRECISION,
                        expr.span,
                        "a Decimal literal has at most 28 decimal places and 28 significant digits",
                    );
                }
                (self.named(self.b.decimal), value.coefficient == 0)
            }
            Literal::String(text) => return self.text_value(text),
            Literal::Bool(_) => return self.bool_t(),
            Literal::Unit => return self.unit_t(),
            Literal::Time(value) => return self.named(self.time_def(value)),
        };
        if let Some(expected) = expected
            && let T::Named(def, args) = self.shallow(expected)
            && def == self.b.non_zero
            && args.len() == 1
            && self.vars.unify(&args[0], &base)
        {
            if zero {
                self.report(
                    tero_rules::types::nonzero::LITERAL,
                    expr.span,
                    "a zero literal can't stand where a NonZero is expected",
                );
            }
            return T::Named(def, vec![base]);
        }
        base
    }

    pub(crate) fn time_def(&self, value: &TimeValue) -> DefId {
        match value {
            TimeValue::Instant { .. } => self.b.instant,
            TimeValue::ZonedDateTime { .. } => self.b.zoned_date_time,
            TimeValue::DateTime(..) => self.b.date_time,
            TimeValue::Date(_) => self.b.date,
            TimeValue::Time(_) => self.b.time,
            TimeValue::YearMonth { .. } => self.b.year_month,
            TimeValue::MonthDay { .. } => self.b.month_day,
            TimeValue::Duration(_) => self.b.duration,
            TimeValue::TimeZone(_) => self.b.time_zone,
        }
    }

    fn text_value(&mut self, text: &Text) -> T {
        for part in &text.parts {
            if let TextPart::Interpolation { root, fields, span } = part {
                self.interpolation(root, fields, *span);
            }
        }
        self.string_t()
    }

    fn interpolation(&mut self, root: &Name, fields: &[Name], span: Span) {
        let mut ty = self.name_value(root);
        for field in fields {
            if self.is_error(&ty) {
                return;
            }
            ty = match self.field_of(&ty, &field.text) {
                FieldLookup::Found(reference, field_ty) => {
                    self.typed.fields.insert(field.id, reference);
                    field_ty
                }
                _ => {
                    self.report_missing_field(&ty, field);
                    return;
                }
            };
        }
        self.check_printable(&ty, span);
    }

    pub(crate) fn check_printable(&mut self, ty: &T, span: Span) {
        let shown = self.shallow(ty);
        let kind = match &shown {
            T::Error => return,
            T::Var(_) => {
                self.defer(Deferred::Printable {
                    span,
                    ty: shown.clone(),
                });
                return;
            }
            T::Named(def, _) => {
                if self.number_of(&shown).is_some()
                    || [self.b.string, self.b.bool].contains(def)
                    || self.is_time_type(*def)
                {
                    return;
                }
                if [self.b.unit, self.b.never].contains(def) {
                    Some(tero_rules::lexical::interpolation::NOT_PRINTABLE)
                } else if let Some(inner) = self.brand_inner(&shown) {
                    return self.check_printable(&inner, span);
                } else {
                    match self.typed.type_defs.get(def).map(|info| &info.kind) {
                        Some(TypeDefKind::Record(_)) => None,
                        _ => Some(tero_rules::expressions::interpolation::OTHER_TYPES),
                    }
                }
            }
            T::Fun(..) | T::Union(_) => Some(tero_rules::expressions::interpolation::OTHER_TYPES),
            _ => None,
        };
        let rule = kind.unwrap_or(tero_rules::lexical::interpolation::PRINTABLE);
        let message = format!(
            "a value of type `{}` can't be interpolated",
            self.show(&shown)
        );
        self.report(rule, span, message);
    }

    pub(crate) fn name_value(&mut self, name: &Name) -> T {
        match res_of(self.input, name.id) {
            Some(Res::Local(local)) => self.body.locals.get(&local).cloned().unwrap_or(T::Error),
            Some(Res::Def(def)) => match self.resolved.defs[def.0 as usize].kind {
                DefKind::Constant => self.constant_type(def),
                DefKind::Function => {
                    self.report(
                        tero_rules::expressions::call::FUNCTION_VALUE,
                        name.span,
                        format!("`{}` is a declared function, not a value", name.text),
                    );
                    T::Error
                }
                _ => T::Error,
            },
            Some(Res::Context) => self.machine_context(name.span),
            _ => T::Error,
        }
    }

    pub(crate) fn field_of(&self, base: &T, name: &str) -> FieldLookup {
        let shown = self.shallow(base);
        if let T::Final(machine) = shown {
            return match self.snapshot_field(machine, name) {
                Some((reference, ty)) => FieldLookup::Found(reference, ty),
                None => FieldLookup::Missing,
            };
        }
        let T::Named(def, args) = shown else {
            return FieldLookup::Missing;
        };
        if def == self.b.snapshot
            && let Some(T::Named(machine, _)) = args.first().map(|arg| self.shallow(arg))
        {
            return match self.snapshot_field(machine, name) {
                Some((reference, ty)) => FieldLookup::Found(reference, ty),
                None => FieldLookup::Missing,
            };
        }
        if [self.b.snapshot, self.b.machine, self.b.address].contains(&def) {
            return FieldLookup::Opaque;
        }
        let Some(info) = self.typed.type_defs.get(&def) else {
            return FieldLookup::Missing;
        };
        match &info.kind {
            TypeDefKind::Record(fields) => fields
                .iter()
                .enumerate()
                .find(|(_, field)| field.name == name)
                .map(|(index, field)| {
                    FieldLookup::Found(
                        FieldRef {
                            owner: def,
                            index: index as u32,
                        },
                        self.t_from_ty(field.ty, Some((def, &args))),
                    )
                })
                .unwrap_or(FieldLookup::Missing),
            TypeDefKind::Brand(inner) if name == "value" => FieldLookup::Found(
                FieldRef {
                    owner: def,
                    index: 0,
                },
                self.t_from_ty(*inner, Some((def, &args))),
            ),
            TypeDefKind::Brand(_) => FieldLookup::Missing,
            TypeDefKind::Sum(_) => FieldLookup::Sum,
            TypeDefKind::Intrinsic => self.time_field(def, name),
        }
    }

    fn time_field(&self, def: DefId, name: &str) -> FieldLookup {
        let Some(Intrinsic::Type(intrinsic)) = self.resolved.defs[def.0 as usize].intrinsic else {
            return FieldLookup::Missing;
        };
        let _: IntrinsicType = intrinsic;
        time_fields(intrinsic)
            .iter()
            .enumerate()
            .find(|(_, field)| field.name == name)
            .map(|(index, field)| {
                let ty = match field.kind {
                    FieldKind::Int => self.int_t(),
                    FieldKind::Bool => self.bool_t(),
                    FieldKind::String => self.string_t(),
                    FieldKind::TimeZone => self.named(self.b.time_zone),
                };
                FieldLookup::Found(
                    FieldRef {
                        owner: def,
                        index: index as u32,
                    },
                    ty,
                )
            })
            .unwrap_or(FieldLookup::Missing)
    }

    pub(crate) fn report_missing_field(&mut self, base: &T, field: &Name) {
        match self.field_of(base, &field.text) {
            FieldLookup::Opaque => {}
            FieldLookup::Sum => self.report(
                tero_rules::expressions::field::SUM,
                field.span,
                format!(
                    "`{}` is a sum type: read a variant's fields with `match`",
                    self.show(&self.vars.deep(base))
                ),
            ),
            _ => {
                let message = format!(
                    "`{}` has no field `{}`",
                    self.show(&self.vars.deep(base)),
                    field.text
                );
                self.report(tero_rules::expressions::field::RECORD, field.span, message);
            }
        }
    }

    fn field_read(&mut self, base: &Expr, field: &Name) -> T {
        let base_ty = self.expr(base, None);
        self.force_explicit(&base_ty);
        let shown = self.shallow(&base_ty);
        match &shown {
            T::Error => T::Error,
            T::Var(var) => {
                self.report_unresolved(*var, base.span);
                T::Error
            }
            _ => match self.field_of(&shown, &field.text) {
                FieldLookup::Found(reference, ty) => {
                    self.typed.fields.insert(field.id, reference);
                    ty
                }
                FieldLookup::Opaque => T::Error,
                _ => {
                    self.report_missing_field(&shown, field);
                    T::Error
                }
            },
        }
    }

    pub(crate) fn field_specs(
        &self,
        def: DefId,
        args: &[T],
        variant: Option<usize>,
    ) -> Option<Vec<FieldSpec>> {
        let info = self.typed.type_defs.get(&def)?;
        let infos = match (&info.kind, variant) {
            (TypeDefKind::Record(fields), None) => fields.clone(),
            (TypeDefKind::Brand(inner), None) => vec![tero_types::FieldInfo {
                name: "value".to_string(),
                ty: *inner,
            }],
            (TypeDefKind::Sum(variants), Some(index)) => variants.get(index)?.fields.clone()?,
            _ => return None,
        };
        Some(
            infos
                .iter()
                .map(|field| FieldSpec {
                    name: field.name.clone(),
                    ty: self.t_from_ty(field.ty, Some((def, args))),
                })
                .collect(),
        )
    }

    pub(crate) fn fresh_args(&mut self, def: DefId, origin: VarOrigin, span: Span) -> Vec<T> {
        let count = self.typed.type_defs.get(&def).map_or(0, |info| info.params);
        (0..count).map(|_| self.fresh(origin, span)).collect()
    }

    fn record_value(
        &mut self,
        expr: &Expr,
        type_name: &Name,
        type_args: &[TypeExpr],
        fields: &[FieldInit],
        expected: Option<&T>,
    ) -> T {
        let Some(Res::Def(def)) = res_of(self.input, type_name.id) else {
            self.field_values_only(fields);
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
            self.field_values_only(fields);
            return T::Error;
        }
        let args = self.fresh_args(def, VarOrigin::Other, expr.span);
        let settle = self.written_arguments(type_args, &args, &type_name.text, expr.span);
        let record_t = T::Named(def, args.clone());
        if let Some(expected) = expected {
            self.vars.hint(&record_t, expected);
        }
        let Some(info) = self.type_info(def) else {
            self.field_values_only(fields);
            return T::Error;
        };
        let Some(specs) = self.field_specs(def, &args, None) else {
            let rule = if matches!(info.kind, TypeDefKind::Sum(_)) {
                tero_rules::types::variant::QUALIFIED
            } else if self.is_time_type(def) {
                tero_rules::prelude::time::FIELDS
            } else {
                tero_rules::types::record::BUILD
            };
            self.report(
                rule,
                type_name.span,
                format!("`{}` can't be built with a record value", type_name.text),
            );
            self.field_values_only(fields);
            return T::Error;
        };
        let spread = fields
            .iter()
            .any(|field| matches!(field, FieldInit::Spread { .. }));
        let foreign = self.body.module != Some(self.resolved.defs[def.0 as usize].module);
        if info.opaque && foreign {
            let rule = if spread {
                tero_rules::types::opaque::SPREAD
            } else {
                tero_rules::types::opaque::BUILD
            };
            self.report(
                rule,
                expr.span,
                format!(
                    "`{}` is opaque: only its own module builds its values",
                    type_name.text
                ),
            );
        }
        self.build_fields(def, &specs, fields, &record_t, expr.span, settle.as_ref());
        record_t
    }

    pub(crate) fn field_values_only(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field {
                    value: Some(value), ..
                }
                | FieldInit::Spread { value, .. } => {
                    self.expr(value, None);
                }
                FieldInit::Field { .. } => {}
            }
        }
    }

    pub(crate) fn build_fields(
        &mut self,
        owner: DefId,
        specs: &[FieldSpec],
        inits: &[FieldInit],
        record_t: &T,
        span: Span,
        settle: Option<&Settle>,
    ) {
        self.begin_explicit(settle);
        let mut given: Vec<&str> = Vec::new();
        let mut spread = false;
        let mut unknown_field = false;
        let brand = matches!(
            self.typed.type_defs.get(&owner).map(|info| &info.kind),
            Some(TypeDefKind::Brand(_))
        );
        let (unknown_rule, missing_rule) = if brand {
            (
                tero_rules::types::brand::BUILD,
                tero_rules::types::brand::BUILD,
            )
        } else {
            (
                tero_rules::types::record::BUILD,
                tero_rules::types::record::COMPLETE,
            )
        };
        for phase in [Phase::Values, Phase::Written, Phase::Functions] {
            for init in inits {
                let field_phase = match init {
                    FieldInit::Field {
                        value: Some(value), ..
                    } => Phase::of(value),
                    _ => Phase::Values,
                };
                if field_phase != phase {
                    continue;
                }
                match init {
                    FieldInit::Spread { value, .. } => {
                        spread = true;
                        let ty = self.expr(value, Some(record_t));
                        self.expect(value.span, &ty, record_t, Ctx::Spread, Some(value));
                    }
                    FieldInit::Field { name, value } => {
                        let found = specs
                            .iter()
                            .enumerate()
                            .find(|(_, spec)| spec.name == name.text);
                        let expected = found.map(|(_, spec)| spec.ty.clone());
                        if let Some((index, _)) = found {
                            self.typed.fields.insert(
                                name.id,
                                FieldRef {
                                    owner,
                                    index: index as u32,
                                },
                            );
                        }
                        if given.contains(&name.text.as_str()) {
                            self.report(
                                tero_rules::types::record::field::DUPLICATE,
                                name.span,
                                format!("the field `{}` is given twice", name.text),
                            );
                        }
                        given.push(&name.text);
                        let (ty, value_span, literal): (T, Span, Option<&Expr>) = match value {
                            Some(value) => {
                                if let ExprKind::Name(source) = &value.kind
                                    && source.text == name.text
                                {
                                    self.report(
                                        tero_rules::types::record::SHORTHAND,
                                        value.span,
                                        format!(
                                            "write `{{ {} }}` instead of `{}: {}`",
                                            name.text, name.text, name.text
                                        ),
                                    );
                                }
                                (self.expr(value, expected.as_ref()), value.span, Some(value))
                            }
                            None => (self.name_value(name), name.span, None),
                        };
                        match &expected {
                            Some(expected) => {
                                self.expect(value_span, &ty, expected, Ctx::Default, literal);
                            }
                            None => {
                                unknown_field = true;
                                self.report(
                                    unknown_rule,
                                    name.span,
                                    format!("there is no field `{}` here", name.text),
                                );
                            }
                        }
                    }
                }
            }
        }
        self.end_explicit(settle);
        if spread && !unknown_field && !brand {
            let covered = specs.iter().all(|spec| given.contains(&spec.name.as_str()));
            if covered && !specs.is_empty() {
                self.report(
                    tero_rules::types::record::spread::FORM,
                    span,
                    "the spread gives no field: every field is written, so the spread copies nothing",
                );
            }
        }
        if !spread && !unknown_field {
            let missing: Vec<&str> = specs
                .iter()
                .map(|spec| spec.name.as_str())
                .filter(|name| !given.contains(name))
                .collect();
            if !missing.is_empty() {
                self.report(
                    missing_rule,
                    span,
                    format!("missing field(s): {}", missing.join(", ")),
                );
            }
        }
    }

    fn variant_value(
        &mut self,
        expr: &Expr,
        type_name: &Name,
        type_args: &[TypeExpr],
        variant: &Name,
        fields: Option<&[FieldInit]>,
        expected: Option<&T>,
    ) -> T {
        let (Some(Res::Def(parent)), Some(Res::Def(variant_def))) = (
            res_of(self.input, type_name.id),
            res_of(self.input, variant.id),
        ) else {
            if let Some(fields) = fields {
                self.field_values_only(fields);
            }
            return T::Error;
        };
        let (DefKind::Variant { index, .. } | DefKind::State { index, .. }) =
            self.resolved.defs[variant_def.0 as usize].kind
        else {
            return T::Error;
        };
        let args = self.fresh_args(parent, VarOrigin::Variant, expr.span);
        let settle = self.written_arguments(type_args, &args, &type_name.text, expr.span);
        let value_t = T::Named(parent, args.clone());
        if let Some(expected) = expected {
            self.vars.hint(&value_t, expected);
        }
        if self.type_info(parent).is_some_and(|info| info.opaque)
            && self.body.module != Some(self.resolved.defs[parent.0 as usize].module)
        {
            self.report(
                tero_rules::types::opaque::BUILD,
                expr.span,
                format!(
                    "`{}` is opaque: only its own module builds its variants",
                    type_name.text
                ),
            );
        }
        let specs = self.field_specs(parent, &args, Some(index as usize));
        match (specs, fields) {
            (None, None) => self.settle_explicit(settle.as_ref()),
            (None, Some(inits)) => {
                self.settle_explicit(settle.as_ref());
                self.report(
                    tero_rules::types::variant::NOFIELDS,
                    expr.span,
                    format!(
                        "the variant `{}` has no fields: write it without braces",
                        variant.text
                    ),
                );
                self.field_values_only(inits);
            }
            (Some(_), None) => {
                self.settle_explicit(settle.as_ref());
                self.report(
                    tero_rules::types::variant::BUILD,
                    expr.span,
                    format!(
                        "the variant `{}` has fields: give them in braces",
                        variant.text
                    ),
                );
            }
            (Some(specs), Some(inits)) => {
                self.build_fields(
                    variant_def,
                    &specs,
                    inits,
                    &value_t,
                    expr.span,
                    settle.as_ref(),
                );
            }
        }
        value_t
    }

    fn element_of(
        &mut self,
        expected: Option<&T>,
        def: DefId,
        count: usize,
        span: Span,
        empty: bool,
    ) -> Vec<T> {
        let origin = if empty {
            VarOrigin::Empty
        } else {
            VarOrigin::Other
        };
        let args: Vec<T> = (0..count).map(|_| self.fresh(origin, span)).collect();
        let whole = T::Named(def, args.clone());
        if let Some(expected) = expected {
            self.vars.hint(&whole, expected);
        }
        args
    }

    fn array_value(&mut self, expr: &Expr, items: &[ArrayItem], expected: Option<&T>) -> T {
        let args = self.element_of(expected, self.b.array, 1, expr.span, items.is_empty());
        let item_ty = args[0].clone();
        let whole = T::Named(self.b.array, args);
        let mut first_item = None;
        for item in items {
            match item {
                ArrayItem::Item(value) => {
                    let ty = self.expr(value, Some(&item_ty));
                    let ctx = self.uniform_context(&mut first_item, &ty, Ctx::Item);
                    self.expect(value.span, &ty, &item_ty, ctx, Some(value));
                }
                ArrayItem::Spread { value, .. } => {
                    let ty = self.expr(value, Some(&whole));
                    self.expect(value.span, &ty, &whole, Ctx::Item, Some(value));
                }
            }
        }
        whole
    }

    pub(crate) fn check_key(&mut self, span: Span, key: &T) {
        if self.is_unresolved(key) {
            self.defer(Deferred::MapKey {
                span,
                ty: key.clone(),
            });
            return;
        }
        let dependency = self.dependency(key);
        if dependency.definite {
            self.report(
                tero_rules::types::map::KEY,
                span,
                "a type that holds a function value can't be a map key or a set item",
            );
        } else if dependency.address {
            self.report(
                tero_rules::machines::address::EQUALITY,
                span,
                "a type that holds an address can't be a map key or a set item",
            );
        }
        self.note_param_obligations(
            dependency.params.clone(),
            tero_types::ObligationKind::NoFunctionInside,
            tero_rules::types::map::KEY,
            span,
        );
        self.note_param_obligations(
            dependency.params,
            tero_types::ObligationKind::NoAddressInside,
            tero_rules::machines::address::EQUALITY,
            span,
        );
    }

    fn literal_duplicates<'e>(&mut self, keys: impl Iterator<Item = &'e Expr>) {
        let mut seen: std::collections::HashSet<LiteralKey> = std::collections::HashSet::new();
        for key in keys {
            let mut current = key;
            while let ExprKind::Paren(inner) = &current.kind {
                current = inner;
            }
            let ExprKind::Literal(literal) = &current.kind else {
                continue;
            };
            crate::work::work!(LITERALS);
            let Some(value) = literal_key(literal) else {
                continue;
            };
            if !seen.insert(value) {
                self.report(
                    tero_rules::types::map::DUPLICATE,
                    key.span,
                    "this literal key or item is already written in the value",
                );
            }
        }
    }

    fn map_value(&mut self, expr: &Expr, entries: &[MapEntry], expected: Option<&T>) -> T {
        let args = self.element_of(expected, self.b.map, 2, expr.span, entries.is_empty());
        let (key_ty, value_ty) = (args[0].clone(), args[1].clone());
        let (mut first_key, mut first_value) = (None, None);
        for entry in entries {
            let key = self.expr(&entry.key, Some(&key_ty));
            let key_ctx = self.uniform_context(&mut first_key, &key, Ctx::Item);
            self.expect(entry.key.span, &key, &key_ty, key_ctx, Some(&entry.key));
            let value = self.expr(&entry.value, Some(&value_ty));
            let value_ctx = self.uniform_context(&mut first_value, &value, Ctx::Item);
            self.expect(
                entry.value.span,
                &value,
                &value_ty,
                value_ctx,
                Some(&entry.value),
            );
        }
        if !entries.is_empty() {
            self.check_key(expr.span, &key_ty);
        }
        self.literal_duplicates(entries.iter().map(|entry| &entry.key));
        T::Named(self.b.map, args)
    }

    fn set_value(&mut self, expr: &Expr, items: &[Expr], expected: Option<&T>) -> T {
        let args = self.element_of(expected, self.b.set, 1, expr.span, items.is_empty());
        let item_ty = args[0].clone();
        let mut first_item = None;
        for item in items {
            let ty = self.expr(item, Some(&item_ty));
            let ctx = self.uniform_context(&mut first_item, &ty, Ctx::Item);
            self.expect(item.span, &ty, &item_ty, ctx, Some(item));
        }
        if !items.is_empty() {
            self.check_key(expr.span, &item_ty);
        }
        self.literal_duplicates(items.iter());
        T::Named(self.b.set, args)
    }

    fn function_value(&mut self, params: &[Binder], body: &Body, expected: Option<&T>) -> T {
        let expected_fn = expected.and_then(|ty| match self.shallow(ty) {
            T::Fun(expected_params, result) if expected_params.len() == params.len() => {
                Some((expected_params, *result))
            }
            _ => None,
        });
        let erroneous = expected.is_some_and(|ty| self.is_error(ty));
        let (param_types, result) = match expected_fn {
            Some(found) => found,
            None if erroneous => (vec![T::Error; params.len()], T::Error),
            None => {
                let first_span = params.first().map(|binder| match binder {
                    Binder::Name(name) => name.span,
                    Binder::Wildcard(span) => *span,
                });
                let types: Vec<T> = params
                    .iter()
                    .map(|_| {
                        let span = first_span.unwrap_or_else(|| self.input.anchor());
                        self.fresh(VarOrigin::Lambda, span)
                    })
                    .collect();
                let span = match body {
                    Body::Expr(value) => value.span,
                    Body::Block(block) => block.span,
                };
                (types, self.fresh(VarOrigin::Other, span))
            }
        };
        for (binder, ty) in params.iter().zip(&param_types) {
            if let Binder::Name(name) = binder
                && let Some(local) = local_binder(self.input, name.id)
            {
                self.body.locals.insert(local, ty.clone());
            }
        }
        let result_ctx = self
            .body
            .function_result_ctx
            .take()
            .unwrap_or(Ctx::FunctionResult);
        self.body.lambda_depth += 1;
        self.body.fail_scopes.push(Vec::new());
        match body {
            Body::Expr(value) => {
                let ty = self.expr(value, Some(&result));
                self.expect(value.span, &ty, &result, result_ctx, Some(value));
            }
            Body::Block(block) => {
                self.block(block, Some(&result), result_ctx);
            }
        }
        self.body.fail_scopes.pop();
        self.body.lambda_depth -= 1;
        self.fix_parameter_types(params, &param_types);
        T::Fun(param_types, Box::new(result))
    }

    /// A function value's parameter types are fixed where the function value ends: they come from
    /// the context it is written in and from its own body, never from a later use
    /// ([expressions.function.inference_fails]).
    fn fix_parameter_types(&mut self, params: &[Binder], types: &[T]) {
        for (binder, ty) in params.iter().zip(types) {
            let mut open = Vec::new();
            self.vars.unresolved(ty, &mut open);
            for var in &open {
                self.force_explicit(&T::Var(*var));
            }
            open.clear();
            self.vars.unresolved(ty, &mut open);
            let span = match binder {
                Binder::Name(name) => name.span,
                Binder::Wildcard(span) => *span,
            };
            for var in open {
                self.report_unresolved(var, span);
            }
        }
    }

    pub(crate) fn note_failure(&mut self, ty: T) {
        if let Some(scope) = self.body.fail_scopes.last_mut() {
            scope.push(ty);
        }
    }
}
