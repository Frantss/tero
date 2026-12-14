use crate::CheckInput;
use std::collections::{HashMap, HashSet};
use tero_ast::visit::{Visit, walk_expr};
use tero_ast::{Expr, ExprKind, FieldInit, Item, Literal, Name, TextPart};
use tero_base::{Diagnostic, Span};
use tero_resolve::{DefId, DefKind, Res, Resolved};

struct ReferenceFinder<'r> {
    resolved: &'r Resolved,
    found: Vec<(DefId, Span)>,
}

impl ReferenceFinder<'_> {
    fn note(&mut self, name: &Name) {
        if let Some(Res::Def(def)) = self.resolved.res(name.id)
            && self.resolved.def(def).kind == DefKind::Constant
        {
            self.found.push((def, name.span));
        }
    }

    fn note_fields(&mut self, fields: &[FieldInit]) {
        for field in fields {
            if let FieldInit::Field { name, value: None } = field {
                self.note(name);
            }
        }
    }
}

impl Visit for ReferenceFinder<'_> {
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => self.note(name),
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.note(root);
                    }
                }
            }
            ExprKind::Record { fields, .. } => self.note_fields(fields),
            ExprKind::Variant {
                fields: Some(fields),
                ..
            } => self.note_fields(fields),
            _ => {}
        }
    }
}

#[derive(Default)]
pub(crate) struct Dependencies {
    pub order: Vec<DefId>,
    pub cyclic: HashSet<DefId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Dependencies {
    pub(crate) fn new(input: &CheckInput) -> Self {
        let mut plan = Self::default();
        let constants: Vec<DefId> = input
            .resolved
            .defs
            .iter()
            .filter(|def| def.kind == DefKind::Constant)
            .map(|def| def.id)
            .collect();
        let mut dependencies: HashMap<DefId, Vec<(DefId, Span)>> = HashMap::new();
        for def in &constants {
            let reference = input.resolved.def(*def).item;
            if let Some(Item::Constant(decl)) = input
                .program
                .files
                .get(reference.file_index as usize)
                .and_then(|file| file.items.get(reference.item_index as usize))
            {
                let mut finder = ReferenceFinder {
                    resolved: input.resolved,
                    found: Vec::new(),
                };
                walk_expr(&mut finder, &decl.value);
                dependencies.insert(*def, finder.found);
            }
        }
        let mut finished = HashSet::new();
        let mut active = HashMap::new();
        let mut path = Vec::new();

        for root in constants {
            let mut stack = vec![(root, 0)];
            while let Some((def, next)) = stack.pop() {
                if finished.contains(&def) {
                    continue;
                }
                if next == 0 {
                    active.insert(def, path.len());
                    path.push(def);
                }
                let Some(&(target, span)) = dependencies.get(&def).and_then(|deps| deps.get(next))
                else {
                    path.pop();
                    active.remove(&def);
                    finished.insert(def);
                    plan.order.push(def);
                    continue;
                };
                stack.push((def, next + 1));
                if let Some(&start) = active.get(&target) {
                    let cycle = &path[start..];
                    let names: Vec<_> = cycle
                        .iter()
                        .map(|&id| input.resolved.def(id).name.as_str())
                        .collect();
                    plan.diagnostics.push(Diagnostic::rule(
                        tero_rules::bindings::constant::COMPILE_TIME,
                        span,
                        format!(
                            "the constants {} refer to each other in a cycle",
                            names.join(", ")
                        ),
                    ));
                    plan.cyclic.extend(cycle);
                } else {
                    stack.push((target, 0));
                }
            }
        }
        plan
    }
}
