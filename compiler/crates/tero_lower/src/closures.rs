use tero_ast::{
    Binder, Body, Expr, ExprKind, FieldInit, Literal, TextPart,
    visit::{Visit, walk_expr},
};
use tero_core::{
    CapabilityId, EvidenceRef, Function, FunctionKind, InstanceKey, Operand, ScopeKind, TypeId,
    TypeKind,
};
use tero_resolve::{LocalId as SourceLocal, Res};

use crate::builder::BlockBuilder;
use crate::function::FnLower;
use crate::state::{ClosureInfo, Lowered, internal};

pub struct ClosureParts {
    pub function: tero_core::FunctionId,
    pub captures: Vec<Operand>,
    pub evidence: Vec<EvidenceRef>,
}

struct Uses<'r> {
    resolved: &'r tero_resolve::Resolved,
    found: Vec<SourceLocal>,
}

impl Uses<'_> {
    fn note(&mut self, name: &tero_ast::Name) {
        if let Some(Res::Local(local)) = self.resolved.res(name.id)
            && !self.found.contains(&local)
        {
            self.found.push(local);
        }
    }
}

impl Visit for Uses<'_> {
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => self.note(name),
            ExprKind::Call(call) if call.namespace.is_none() => self.note(&call.name),
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.note(root);
                    }
                }
            }
            ExprKind::Record { fields, .. } => self.shorthand(fields),
            ExprKind::Variant {
                fields: Some(fields),
                ..
            } => self.shorthand(fields),
            _ => {}
        }
    }
}

impl Uses<'_> {
    fn shorthand(&mut self, fields: &[FieldInit]) {
        for field in fields {
            if let FieldInit::Field { name, value: None } = field {
                self.note(name);
            }
        }
    }
}

impl FnLower<'_, '_> {
    fn free_locals(&self, e: &Expr) -> Vec<SourceLocal> {
        let mut uses = Uses {
            resolved: self.l.input.resolved,
            found: Vec::new(),
        };
        walk_expr(&mut uses, e);
        uses.found
            .into_iter()
            .filter(|local| {
                let span = self.l.input.resolved.local(*local).span;
                let inside = span.file == e.span.file
                    && span.start >= e.span.start
                    && span.end <= e.span.end;
                !inside && self.env.contains_key(local)
            })
            .collect()
    }

    pub fn function_value(
        &mut self,
        e: &Expr,
        params: &[Binder],
        body: &Body,
        _b: &mut BlockBuilder,
    ) -> Lowered<ClosureParts> {
        let function_type = self.expr_type(e.id)?;
        let TypeKind::Function {
            params: param_types,
            result,
        } = self.l.types[function_type.0 as usize].kind.clone()
        else {
            return internal("a function value without a function type");
        };
        let mut captured = Vec::new();
        for source in self.free_locals(e) {
            let outer = self.env[&source].clone();
            let (ty, name) = match &outer {
                Operand::Local { local, .. } => {
                    let decl = &self.builder.locals[local.0 as usize];
                    (Some(decl.ty), decl.name.clone())
                }
                _ => (None, String::new()),
            };
            captured.push((source, outer, ty, name));
        }
        let uses = self
            .l
            .input
            .typed
            .function_values
            .get(&e.id)
            .map(|facts| facts.uses.clone())
            .unwrap_or_default();
        let capabilities: Vec<CapabilityId> = self.l.capability_set(&uses);
        let mut evidence = Vec::new();
        for capability in &capabilities {
            evidence.push(self.provider(*capability)?);
        }
        let id = self.l.reserve_function(None);
        let index = self.closure_count;
        self.closure_count += 1;
        let source = format!("{}#{}.closure{}", self.source, self.self_id.0, index);
        let name = format!("{}.closure{}", strip_instance_marks(&self.source), index);
        let function_typed = param_types
            .iter()
            .filter(|ty| matches!(self.l.types[ty.0 as usize].kind, TypeKind::Function { .. }))
            .count();
        let subst = self.subst.clone();
        let owner = self.owner;
        let mut inner = FnLower::new(
            self.l,
            owner,
            id,
            source.clone(),
            subst,
            vec![true; function_typed],
        );
        inner.providers = capabilities
            .iter()
            .enumerate()
            .map(|(position, capability)| (*capability, EvidenceRef::Param(position as u32)))
            .collect();
        let mut param_locals = Vec::new();
        let mut callback_position = 0;
        for (binder, ty) in params.iter().zip(&param_types) {
            let (text, span) = match binder {
                Binder::Name(name) => (name.text.clone(), name.span),
                Binder::Wildcard(span) => ("_".to_string(), *span),
            };
            let local = inner.declare(&text, *ty, span);
            if let Binder::Name(name) = binder
                && let Some(source_local) = inner.l.input.resolved.binders.get(&name.id).copied()
            {
                inner.env.insert(
                    source_local,
                    Operand::Local {
                        local,
                        last_use: false,
                    },
                );
            }
            if matches!(inner.l.types[ty.0 as usize].kind, TypeKind::Function { .. }) {
                inner.callback_params.insert(local, callback_position);
                callback_position += 1;
            }
            param_locals.push(local);
        }
        let mut capture_locals = Vec::new();
        let mut capture_operands = Vec::new();
        for (source_local, outer, ty, name) in captured {
            match (outer.clone(), ty) {
                (Operand::Local { .. }, Some(ty)) => {
                    let local = inner.declare(&name, ty, e.span);
                    inner.env.insert(
                        source_local,
                        Operand::Local {
                            local,
                            last_use: false,
                        },
                    );
                    capture_locals.push(local);
                    capture_operands.push(outer);
                }
                _ => {
                    inner.env.insert(source_local, outer);
                }
            }
        }
        inner.tail_failures = Some(Vec::new());
        let block = match body {
            Body::Expr(expression) => {
                let mut builder = BlockBuilder::new(ScopeKind::Source, expression.span);
                let end = inner.tail_end(expression, &mut builder)?;
                builder.finish(end)
            }
            Body::Block(block) => inner.lower_block(block, ScopeKind::Source, true, result)?,
        };
        let locals = std::mem::take(&mut inner.builder.locals);
        let function = Function {
            name,
            instance: InstanceKey {
                source,
                definition: None,
                type_args: Vec::new(),
                callback_suspends: vec![true; function_typed],
            },
            kind: FunctionKind::FunctionValue,
            span: e.span,
            params: param_locals,
            captures: capture_locals,
            evidence: capabilities,
            result,
            fails: Vec::new(),
            suspends: false,
            tail_group: None,
            locals,
            body: block,
        };
        let signature = self.l.signature_key(function_type);
        self.l.functions[id.0 as usize] = Some(function);
        self.l.closures.insert(
            id,
            ClosureInfo {
                node: e.id,
                signature,
            },
        );
        let _ = TypeId(0);
        Ok(ClosureParts {
            function: id,
            captures: capture_operands,
            evidence,
        })
    }
}

pub fn locals_used_in_block(
    resolved: &tero_resolve::Resolved,
    block: &tero_ast::Block,
) -> Vec<SourceLocal> {
    let mut uses = Uses {
        resolved,
        found: Vec::new(),
    };
    tero_ast::visit::walk_block(&mut uses, block);
    uses.found
}

fn strip_instance_marks(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '#' {
            while chars.peek().is_some_and(|next| next.is_ascii_digit()) {
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}
