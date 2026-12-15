use std::collections::{BTreeSet, HashMap, HashSet};

use std::cmp::Ordering;
use tero_ast::{
    FieldPatterns, Literal, Name, Pattern, PatternKind, RangeBound, TemplatePart, TextPart,
};

use tero_base::{Decimal, Diagnostic, Span, TimeValue, Value, decimal};
use tero_resolve::{DefId, DefKind, Res};
use tero_rules::matching::{self, coverage};
use tero_types::{Binding, Constructor, Place, Projection, TemplatePiece, Test, TypeDefKind};

use super::matrix::{Column, Predicate, Row};
use super::{Context, Domain, project};

pub(super) struct Patterns<'a> {
    pub cx: Context<'a>,
    indices: HashMap<Place, usize>,
    pub columns: Vec<Column>,
    pub templates: Vec<Vec<TemplatePiece>>,
    pub names: Vec<(Place, Span)>,
    pub error: Option<Diagnostic>,
    array_bound: u32,
}

impl<'a> Patterns<'a> {
    pub fn new(cx: Context<'a>, array_bound: u32) -> Self {
        Self {
            cx,
            indices: HashMap::new(),
            columns: vec![],
            templates: vec![],
            names: vec![],
            error: None,
            array_bound,
        }
    }

    fn reject(&mut self, diagnostic: Diagnostic) -> Option<()> {
        self.error = Some(diagnostic);
        None
    }

    fn condition(&mut self, rows: &mut [Row], place: &Place, ty: &Domain, predicate: Predicate) {
        let col = *self.indices.entry(place.clone()).or_insert_with(|| {
            self.columns.push(Column {
                place: place.clone(),
                ty: ty.clone(),
                predicates: vec![],
            });
            self.columns.len() - 1
        });
        let predicates = &mut self.columns[col].predicates;
        let index = predicates.len();
        super::matrix::visit();
        predicates.push(predicate);
        for row in rows {
            row.conditions.push((col, index));
        }
    }

    fn bind(&self, rows: &mut [Row], name: &Name, place: &Place) -> Option<()> {
        let local = *self.cx.input.resolved.binders.get(&name.id)?;
        for row in rows {
            row.bindings.push(Binding {
                local,
                place: place.clone(),
            });
        }
        Some(())
    }

    fn name(&mut self, rows: &mut [Row], name: &Name, ty: &Domain, place: &Place) -> Option<()> {
        if self.cx.sum(ty) {
            self.names.push((place.clone(), name.span));
        }
        self.bind(rows, name, place)
    }

    pub fn conflicting_name(&self) -> Option<Diagnostic> {
        let mut seen = HashSet::new();
        for (place, span) in &self.names {
            if self.indices.contains_key(place) || !seen.insert(place) {
                return Some(Diagnostic::rule(
                    coverage::SOLE_NAME,
                    *span,
                    "list the variants here because another pattern also matches this sum",
                ));
            }
        }
        None
    }

    fn def(&self, name: &Name) -> Option<DefId> {
        match self.cx.input.resolved.res(name.id)? {
            Res::Def(def) => Some(def),
            _ => None,
        }
    }

    fn member(
        &mut self,
        rows: &mut [Row],
        ty: &Domain,
        place: &Place,
        def: DefId,
    ) -> Option<(Domain, Place)> {
        let Domain::Union(members) = ty else {
            return None;
        };
        let i = members
            .iter()
            .position(|t| t.named().is_some_and(|(d, _)| d == def))?;
        self.condition(
            rows,
            place,
            ty,
            Predicate::Is(Constructor::UnionMember(i as u32)),
        );
        Some((
            members[i].clone(),
            project(place, Projection::UnionMember(i as u32)),
        ))
    }

    pub fn pattern(
        &mut self,
        rows: &mut Vec<Row>,
        p: &Pattern,
        ty: &Domain,
        place: &Place,
    ) -> Option<()> {
        let span = p.span;
        match &p.kind {
            PatternKind::Wildcard => {
                if self.cx.sum(ty) {
                    return self.reject(Diagnostic::rule(
                        coverage::NO_WILDCARD_VARIANTS,
                        span,
                        "list the variants of this sum instead of `_`",
                    ));
                }
            }
            PatternKind::Bind(name) => self.name(rows, name, ty, place)?,
            PatternKind::Literal { value, negative } => {
                let predicate = match value {
                    Literal::Bool(b) => Predicate::Is(Constructor::Bool(*b)),
                    Literal::Int { magnitude } => {
                        let n = if *negative {
                            -(*magnitude as i128)
                        } else {
                            *magnitude as i128
                        };
                        Predicate::Test(Test::Equal(Value::Int(n as i64)))
                    }
                    Literal::String(text) => {
                        let literal = text
                            .parts
                            .iter()
                            .filter_map(|part| match part {
                                TextPart::Text(t) => Some(t.as_str()),
                                _ => None,
                            })
                            .collect();
                        Predicate::Test(Test::Equal(Value::String(literal)))
                    }
                    Literal::Unit => Predicate::Test(Test::Equal(Value::Unit)),
                    Literal::Time(value) => {
                        let def = match value {
                            TimeValue::Date(_) => self.cx.b.date,
                            TimeValue::Time(_) => self.cx.b.time,
                            TimeValue::DateTime(..) => self.cx.b.date_time,
                            TimeValue::Instant { .. } => self.cx.b.instant,
                            _ => return None,
                        };
                        if ty.named().is_none_or(|(d, _)| d != def) {
                            return self.reject(Diagnostic::rule(
                                tero_rules::types::literal::TYPE,
                                span,
                                "this time literal has a different type from the matched value",
                            ));
                        }
                        Predicate::Time(value.clone(), span)
                    }
                    Literal::Float(_) => {
                        return self.reject(Diagnostic::rule(
                            matching::literal::FLOAT,
                            span,
                            "a Float literal is not a pattern: binary rounding and NaN make Float equality misleading",
                        ));
                    }
                    Literal::Decimal(number) => {
                        let number = if *negative {
                            decimal::negate(*number)
                        } else {
                            *number
                        };
                        Predicate::Test(Test::DecimalRange {
                            low: number,
                            high: number,
                        })
                    }
                };
                self.condition(rows, place, ty, predicate);
            }
            PatternKind::Range { low, high } => {
                if matches!(low.or(*high), Some(RangeBound::Decimal(_))) {
                    let bound = |bound: &Option<RangeBound>, open: Decimal| match bound {
                        Some(RangeBound::Decimal(number)) => *number,
                        _ => open,
                    };
                    let (low, high) = (bound(low, decimal::MIN), bound(high, decimal::MAX));
                    if decimal::compare(low, high) == Ordering::Greater {
                        return self.reject(Diagnostic::rule(
                            matching::range::EMPTY,
                            span,
                            "this range has its lower bound above its upper bound, so it matches nothing",
                        ));
                    }
                    self.condition(
                        rows,
                        place,
                        ty,
                        Predicate::Test(Test::DecimalRange { low, high }),
                    );
                    return Some(());
                }
                let int = |bound: &Option<RangeBound>, open: i64| match bound {
                    Some(RangeBound::Int(n)) => *n as i64,
                    _ => open,
                };
                let (low, high) = (int(low, i64::MIN), int(high, i64::MAX));
                if low > high {
                    return self.reject(Diagnostic::rule(
                        matching::range::EMPTY,
                        span,
                        "this range has its lower bound above its upper bound, so it matches nothing",
                    ));
                }
                self.condition(
                    rows,
                    place,
                    ty,
                    Predicate::Test(Test::IntRange { low, high }),
                );
            }
            PatternKind::Type(name) => {
                let def = self.def(name)?;
                if self.member(rows, ty, place, def).is_none() {
                    return self.reject(Diagnostic::rule(
                        matching::r#type::PATTERN,
                        span,
                        format!("`{}` must name a member of a failure union here", name.text),
                    ));
                }
            }
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => {
                let def = self.def(type_name)?;
                let (owner, target) = if matches!(ty, Domain::Union(_)) {
                    self.member(rows, ty, place, def)?
                } else {
                    (ty.clone(), place.clone())
                };
                if owner.named()?.0 != def {
                    return None;
                }
                let TypeDefKind::Sum(variants) = self.cx.kind(def)? else {
                    return None;
                };
                let index = match self.cx.input.resolved.def(self.def(variant)?).kind {
                    DefKind::Variant { index, .. } | DefKind::State { index, .. } => index,
                    _ => return None,
                };
                let variant = variants.get(index as usize)?;
                self.condition(
                    rows,
                    &target,
                    &owner,
                    Predicate::Is(Constructor::Variant(index)),
                );
                match (&variant.fields, fields) {
                    (None, Some(_)) => {
                        return self.reject(Diagnostic::rule(
                            matching::variant::NO_FIELDS,
                            span,
                            format!(
                                "`{}.{}` has no fields: write its name without braces",
                                type_name.text, variant.name
                            ),
                        ));
                    }
                    (Some(_), None) => {
                        return self.reject(Diagnostic::rule(
                            matching::variant::BRACES,
                            span,
                            format!(
                                "`{}.{}` has fields: write braces, as in `{}.{} {{ ... }}`",
                                type_name.text, variant.name, type_name.text, variant.name
                            ),
                        ));
                    }
                    (Some(declared), Some(fields)) => {
                        if def == self.cx.b.result
                            && variant.name == "Err"
                            && self.cx.input.is_user_file(span.file)
                        {
                            let error = fields.fields.iter().find(|f| f.name.text == "error");
                            let ignored = error
                                .and_then(|field| field.pattern.as_ref())
                                .filter(|p| matches!(p.kind, PatternKind::Wildcard));
                            if error.is_none() || ignored.is_some() {
                                return self.reject(Diagnostic::rule(coverage::IGNORED_FIELDS, ignored.map_or(span, |p| p.span), "match the failure or bind and use `error` in this `Result.Err` arm"));
                            }
                        }
                        self.fields(rows, fields, &owner, &target, Some(index), (declared, span))?;
                    }
                    (None, None) => {}
                }
            }
            PatternKind::Record { type_name, fields } => {
                let def = self.def(type_name)?;
                match self.cx.kind(def)? {
                    TypeDefKind::Brand(inner) => {
                        let field_ty = self.cx.domain(*inner)?;
                        for field in &fields.fields {
                            let sub = project(place, Projection::BrandValue);
                            match &field.pattern {
                                Some(pattern) => self.pattern(rows, pattern, &field_ty, &sub)?,
                                None => self.name(rows, &field.name, &field_ty, &sub)?,
                            }
                        }
                        if fields.fields.is_empty() && !fields.rest {
                            return self.reject(Diagnostic::rule(
                                matching::record::ALL_FIELDS,
                                span,
                                "list `value` here or add `...` to ignore it",
                            ));
                        }
                    }
                    TypeDefKind::Record(declared) => {
                        self.fields(rows, fields, ty, place, None, (declared, span))?
                    }
                    _ => {
                        return self.reject(Diagnostic::rule(
                            matching::pattern::KINDS,
                            span,
                            format!("`{}` is not a record", type_name.text),
                        ));
                    }
                }
            }
            PatternKind::Array { items, rest } => {
                let item = ty.named()?.1.first()?;
                let Some(rest) = rest else {
                    return self.array(rows, ty, place, item, (items, false), None);
                };
                let (before, after) = rest.split(items);
                let rest = rest
                    .name
                    .as_ref()
                    .map(|name| (name, before.len(), after.len()));
                if after.is_empty() {
                    return self.array(rows, ty, place, item, (before, true), rest);
                }
                let shortest = (before.len() + after.len()) as u32;
                let original = std::mem::take(rows);
                for length in shortest..self.array_bound {
                    let mut branch = original.clone();
                    let behind = (0..after.len())
                        .map(|i| Projection::ArrayItem(length - after.len() as u32 + i as u32));
                    self.array_rows(
                        &mut branch,
                        ty,
                        place,
                        item,
                        (length, false),
                        before,
                        after.iter().zip(behind),
                        rest,
                    )?;
                    rows.extend(branch);
                }
                let mut branch = original;
                let from_end = (0..after.len())
                    .map(|i| Projection::ArrayItemFromEnd((after.len() - 1 - i) as u32));
                let bound = (self.array_bound, true);
                self.array_rows(
                    &mut branch,
                    ty,
                    place,
                    item,
                    bound,
                    before,
                    after.iter().zip(from_end),
                    rest,
                )?;
                rows.extend(branch);
            }
            PatternKind::Template(text) => {
                if !text
                    .parts
                    .iter()
                    .any(|part| matches!(part, TemplatePart::Text(s) if !s.is_empty()))
                {
                    return self.reject(Diagnostic::rule(
                        matching::template::ALONE,
                        span,
                        "a template with only a placeholder is a name pattern in disguise: write the name",
                    ));
                }
                let template = self.templates.len() as u32;
                let mut pieces = Vec::new();
                let mut capture = 0;
                for part in &text.parts {
                    match part {
                        TemplatePart::Text(t) => pieces.push(TemplatePiece::Text(t.clone())),
                        TemplatePart::Placeholder(name) => {
                            pieces.push(TemplatePiece::Capture);
                            self.bind(
                                rows,
                                name,
                                &project(place, Projection::TemplateCapture { template, capture }),
                            )?;
                            capture += 1;
                        }
                    }
                }
                self.templates.push(pieces);
                self.condition(rows, place, ty, Predicate::Test(Test::Template(template)));
            }
            PatternKind::Or(alternatives) => {
                let original = std::mem::take(rows);
                let mut expected = None;
                for alt in alternatives {
                    let mut branch = original.clone();
                    self.pattern(&mut branch, alt, ty, place)?;
                    let names: BTreeSet<_> =
                        branch.first()?.bindings.iter().map(|b| b.local).collect();
                    if expected.get_or_insert_with(|| names.clone()) != &names {
                        return self.reject(Diagnostic::rule(
                            matching::or::SAME_NAMES,
                            alt.span,
                            "bind the same names here as in the first alternative",
                        ));
                    }
                    rows.extend(branch);
                }
            }
            PatternKind::As { pattern, name } => {
                self.pattern(rows, pattern, ty, place)?;
                let mut target = place.clone();
                if matches!(ty, Domain::Union(_)) {
                    let member = |row: &Row| {
                        row.conditions.iter().find_map(|&(col, index)| {
                            let column = &self.columns[col];
                            match &column.predicates[index] {
                                Predicate::Is(Constructor::UnionMember(i))
                                    if column.place == *place =>
                                {
                                    Some(*i)
                                }
                                _ => None,
                            }
                        })
                    };
                    if let Some(i) = member(rows.first()?)
                        && rows.iter().all(|row| member(row) == Some(i))
                    {
                        target = project(place, Projection::UnionMember(i));
                    }
                }
                self.bind(rows, name, &target)?;
            }
        }
        Some(())
    }

    #[allow(clippy::too_many_arguments)]
    fn array(
        &mut self,
        rows: &mut Vec<Row>,
        ty: &Domain,
        place: &Place,
        item: &Domain,
        (before, or_more): (&[Pattern], bool),
        rest: Option<(&Name, usize, usize)>,
    ) -> Option<()> {
        let length = before.len() as u32;
        self.array_rows(
            rows,
            ty,
            place,
            item,
            (length, or_more),
            before,
            std::iter::empty(),
            rest,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn array_rows<'p>(
        &mut self,
        rows: &mut Vec<Row>,
        ty: &Domain,
        place: &Place,
        item: &Domain,
        (length, or_more): (u32, bool),
        before: &[Pattern],
        after: impl Iterator<Item = (&'p Pattern, Projection)>,
        rest: Option<(&Name, usize, usize)>,
    ) -> Option<()> {
        self.condition(
            rows,
            place,
            ty,
            Predicate::Is(Constructor::ArrayLength { length, or_more }),
        );
        for (i, pattern) in before.iter().enumerate() {
            self.pattern(
                rows,
                pattern,
                item,
                &project(place, Projection::ArrayItem(i as u32)),
            )?;
        }
        for (pattern, projection) in after {
            self.pattern(rows, pattern, item, &project(place, projection))?;
        }
        if let Some((name, skip_front, skip_back)) = rest {
            let slice = Projection::ArrayRest {
                skip_front: skip_front as u32,
                skip_back: skip_back as u32,
            };
            self.bind(rows, name, &project(place, slice))?;
        }
        Some(())
    }

    fn fields(
        &mut self,
        rows: &mut Vec<Row>,
        fields: &FieldPatterns,
        ty: &Domain,
        place: &Place,
        variant: Option<u32>,
        declaration: (&[tero_types::FieldInfo], Span),
    ) -> Option<()> {
        let (declared, span) = declaration;
        let types = self.cx.fields(ty, declared)?;
        let mut listed = BTreeSet::new();
        for field in &fields.fields {
            let i = self.cx.typed.fields.get(&field.name.id)?.index;
            listed.insert(i);
            let projection = match variant {
                Some(variant) => Projection::VariantField { variant, field: i },
                None => Projection::Field(i),
            };
            let sub = project(place, projection);
            let field_ty = types.get(i as usize)?;
            match &field.pattern {
                Some(pattern) => self.pattern(rows, pattern, field_ty, &sub)?,
                None => self.name(rows, &field.name, field_ty, &sub)?,
            }
        }
        if !fields.rest
            && let Some((_, missing)) = declared
                .iter()
                .enumerate()
                .find(|(i, _)| !listed.contains(&(*i as u32)))
        {
            return self.reject(Diagnostic::rule(
                matching::record::ALL_FIELDS,
                span,
                format!(
                    "list `{}` here or add `...` to ignore the remaining fields",
                    missing.name
                ),
            ));
        }
        Some(())
    }
}
