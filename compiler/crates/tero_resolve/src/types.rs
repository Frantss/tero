use std::collections::HashMap;
use std::collections::hash_map::Entry;

use tero_ast::{CapabilityRef, Name, SignatureLines, TypeExpr, TypeExprKind};
use tero_rules::names;

use crate::names::is_pascal;
use crate::walker::{GenericScope, Usage, Walker};
use crate::{DefId, Res};

impl Walker<'_, '_> {
    pub(crate) fn type_expr(&mut self, expr: &TypeExpr) {
        match &expr.kind {
            TypeExprKind::Named { name, args } => {
                self.top_name(name, Usage::TypeName);
                self.type_exprs(args);
            }
            TypeExprKind::Function { params, result } => {
                self.type_exprs(params);
                self.type_expr(result);
            }
            TypeExprKind::Union(members) => self.type_exprs(members),
        }
    }

    pub(crate) fn type_exprs(&mut self, exprs: &[TypeExpr]) {
        for expr in exprs {
            self.type_expr(expr);
        }
    }

    pub(crate) fn capability_ref(&mut self, reference: &CapabilityRef) {
        self.top_name(&reference.name, Usage::TypeName);
        if let Some(tag) = &reference.tag {
            self.top_name(tag, Usage::TypeName);
        }
    }

    pub(crate) fn capability_refs(&mut self, references: &[CapabilityRef]) {
        for reference in references {
            self.capability_ref(reference);
        }
    }

    pub(crate) fn signature_lines(&mut self, lines: &SignatureLines) {
        if let Some(needs) = &lines.needs {
            self.capability_refs(needs);
        }
        if let Some(fails) = &lines.fails {
            self.type_exprs(fails);
        }
    }

    pub(crate) fn generic_params(&mut self, params: &[Name], owner: DefId) {
        for (index, param) in params.iter().enumerate() {
            if !is_pascal(&param.text) {
                self.report(
                    names::case::TYPE_PARAMETER,
                    param.span,
                    format!("the type parameter `{}` must be PascalCase", param.text),
                );
            }
            self.r.out.names.insert(
                param.id,
                Res::TypeParam {
                    owner,
                    index: index as u32,
                },
            );
            self.generics.push(GenericScope {
                name: param.text.clone(),
                owner,
                index: index as u32,
            });
        }
    }

    pub(crate) fn release_generics(&mut self, count: usize) {
        let keep = self.generics.len().saturating_sub(count);
        self.generics.truncate(keep);
    }

    pub(crate) fn case_pascal(&mut self, name: &Name, kind: &str) {
        if !is_pascal(&name.text) {
            self.report(
                names::case::PASCAL,
                name.span,
                format!("the {kind} name `{}` must be PascalCase", name.text),
            );
        }
    }

    pub(crate) fn case_snake(&mut self, name: &Name, kind: &str) {
        if !crate::names::is_snake(&name.text) {
            self.report(
                names::case::SNAKE,
                name.span,
                format!("the {kind} name `{}` must be snake_case", name.text),
            );
        }
    }

    pub(crate) fn distinct(&mut self, items: &[&Name], what: &str) {
        let mut first_seen: HashMap<&str, &Name> = HashMap::new();
        for name in items {
            match first_seen.entry(name.text.as_str()) {
                Entry::Occupied(first) => self.r.report_with_label(
                    names::space::MEMBER_UNIQUE,
                    name.span,
                    format!("{what} `{}` is declared twice", name.text),
                    first.get().span,
                    "first declared here",
                ),
                Entry::Vacant(slot) => {
                    slot.insert(name);
                }
            }
        }
    }
}
