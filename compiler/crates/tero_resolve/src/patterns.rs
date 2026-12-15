use std::collections::HashSet;

use tero_ast::{FieldPatterns, Name, Pattern, PatternKind, TemplatePart};
use tero_rules::types;

use crate::walker::{BindKinds, OrGroup, Usage, Walker};
use crate::{DefKind, LocalKind, Res};

pub(crate) fn binder_names(pattern: &Pattern, into: &mut HashSet<String>) {
    match &pattern.kind {
        PatternKind::Wildcard
        | PatternKind::Literal { .. }
        | PatternKind::Range { .. }
        | PatternKind::Type(_) => {}
        PatternKind::Bind(name) => {
            into.insert(name.text.clone());
        }
        PatternKind::Variant { fields, .. } => {
            if let Some(fields) = fields {
                field_binder_names(fields, into);
            }
        }
        PatternKind::Record { fields, .. } => field_binder_names(fields, into),
        PatternKind::Array { items, rest } => {
            for item in items {
                binder_names(item, into);
            }
            if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                into.insert(name.text.clone());
            }
        }
        PatternKind::Template(template) => {
            for part in &template.parts {
                if let TemplatePart::Placeholder(name) = part {
                    into.insert(name.text.clone());
                }
            }
        }
        PatternKind::Or(alternatives) => {
            for alternative in alternatives {
                binder_names(alternative, into);
            }
        }
        PatternKind::As { pattern, name } => {
            binder_names(pattern, into);
            into.insert(name.text.clone());
        }
    }
}

fn field_binder_names(fields: &FieldPatterns, into: &mut HashSet<String>) {
    for field in &fields.fields {
        match &field.pattern {
            Some(pattern) => binder_names(pattern, into),
            None => {
                into.insert(field.name.text.clone());
            }
        }
    }
}

impl Walker<'_, '_> {
    pub(crate) fn pattern_top(&mut self, pattern: &Pattern, kinds: BindKinds) {
        let first = self.local_count();
        if !self.pattern(pattern, kinds, true) {
            self.quiet_from(first);
        }
    }

    fn bind(&mut self, name: &Name, kind: LocalKind) {
        let reusable = self.or_groups.iter().rev().find_map(|group| {
            group
                .bound
                .get(&name.text)
                .filter(|(_, alternative)| *alternative < group.alternative)
                .map(|(local, _)| *local)
        });
        if let Some(local) = reusable {
            self.r.out.binders.insert(name.id, local);
            return;
        }
        let local = self.declare(name, kind);
        for group in &mut self.or_groups {
            let alternative = group.alternative;
            group
                .bound
                .entry(name.text.clone())
                .or_insert((local, alternative));
        }
    }

    fn pattern(&mut self, pattern: &Pattern, kinds: BindKinds, top: bool) -> bool {
        let kind = if top { kinds.top } else { kinds.nested };
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Literal { .. } | PatternKind::Range { .. } => true,
            PatternKind::Bind(name) => {
                self.bind(name, kind);
                true
            }
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => {
                let mut ok = self.variant_reference(type_name, variant);
                if let Some(fields) = fields {
                    ok &= self.field_patterns(fields, kinds);
                }
                ok
            }
            PatternKind::Record { type_name, fields } => {
                let mut ok = self.record_type(type_name);
                ok &= self.field_patterns(fields, kinds);
                ok
            }
            PatternKind::Array { items, rest } => {
                let mut ok = true;
                let split = rest.as_ref().map_or(items.len(), |rest| rest.position);
                for item in &items[..split] {
                    ok &= self.pattern(item, kinds, false);
                }
                if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                    self.bind(name, kinds.nested);
                }
                for item in &items[split..] {
                    ok &= self.pattern(item, kinds, false);
                }
                ok
            }
            PatternKind::Template(template) => {
                for part in &template.parts {
                    if let TemplatePart::Placeholder(name) = part {
                        self.bind(name, kinds.nested);
                    }
                }
                true
            }
            PatternKind::Type(name) => self.top_name(name, Usage::RecordType).is_some(),
            PatternKind::Or(alternatives) => self.or_pattern(alternatives, kinds),
            PatternKind::As { pattern, name } => {
                let ok = self.pattern(pattern, kinds, false);
                self.bind(name, kinds.nested);
                ok
            }
        }
    }

    fn or_pattern(&mut self, alternatives: &[Pattern], kinds: BindKinds) -> bool {
        self.or_groups.push(OrGroup {
            alternative: 0,
            bound: Default::default(),
        });
        let mut ok = true;
        let mut shared: Option<HashSet<String>> = None;
        for (index, alternative) in alternatives.iter().enumerate() {
            if let Some(group) = self.or_groups.last_mut() {
                group.alternative = index;
            }
            ok &= self.pattern(alternative, kinds, false);
            let mut names = HashSet::new();
            binder_names(alternative, &mut names);
            match &shared {
                Some(first) if *first != names => ok = false,
                Some(_) => {}
                None => shared = Some(names),
            }
        }
        self.or_groups.pop();
        ok
    }

    fn field_patterns(&mut self, fields: &FieldPatterns, kinds: BindKinds) -> bool {
        let mut ok = true;
        for field in &fields.fields {
            match &field.pattern {
                Some(pattern) => ok &= self.pattern(pattern, kinds, false),
                None => self.bind(&field.name, kinds.nested),
            }
        }
        ok
    }

    pub(crate) fn record_type(&mut self, type_name: &Name) -> bool {
        self.top_name(type_name, Usage::RecordType).is_some()
    }

    pub(crate) fn variant_reference(&mut self, type_name: &Name, variant: &Name) -> bool {
        let Some(owner) = self.top_name(type_name, Usage::TypeName) else {
            return false;
        };
        let owner_kind = self.r.def(owner).kind;
        let member = match owner_kind {
            DefKind::Type | DefKind::Machine => self
                .r
                .out
                .members
                .get(&(owner, variant.text.clone()))
                .copied(),
            _ => None,
        };
        match member {
            Some(member)
                if matches!(
                    self.r.def(member).kind,
                    DefKind::Variant { .. } | DefKind::State { .. }
                ) =>
            {
                self.r.out.names.insert(variant.id, Res::Def(member));
                true
            }
            _ => {
                self.report(
                    types::variant::QUALIFIED,
                    variant.span,
                    format!(
                        "`{}` has no variant or state named `{}`",
                        type_name.text, variant.text
                    ),
                );
                false
            }
        }
    }
}
