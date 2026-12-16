use std::collections::HashMap;

use tero_ast::{Binder, HandlerDecl, LetStmt, OperationImpl, PatternKind};
use tero_core::{
    BlockEnd, Expr as CoreExpr, Function, FunctionId, FunctionKind, HandlerId, InstanceKey,
    Literal, Operand, ScopeKind, TypeId, TypeKind,
};
use tero_resolve::{DefId, DefKind, LocalId as SourceLocal};

use crate::builder::BlockBuilder;
use crate::function::FnLower;
use crate::state::{Lowered, Lowering, Subst, internal};

pub struct EnvironmentField {
    pub local: SourceLocal,
    pub name: String,
}

fn handler_needs(l: &mut Lowering, def: DefId) -> Lowered<Vec<tero_core::CapabilityId>> {
    let needs = l.handler_need_set(def)?;
    Ok(l.capability_set(&needs))
}

pub fn evidence_providers(
    capabilities: &[tero_core::CapabilityId],
) -> Vec<(tero_core::CapabilityId, tero_core::EvidenceRef)> {
    capabilities
        .iter()
        .enumerate()
        .map(|(position, capability)| (*capability, tero_core::EvidenceRef::Param(position as u32)))
        .collect()
}

pub fn lower_handler_setup(l: &mut Lowering, handler: HandlerId) -> Lowered<()> {
    let def = l.handlers[handler.0 as usize].def;
    let decl: &HandlerDecl = l.handler_decl(def)?;
    let Some(body) = &decl.body else {
        return internal(format!("handler {} has no body", decl.name.text));
    };
    let needs = handler_needs(l, def)?;
    let id = l.reserve_function(None);
    let source = format!("{}.setup", decl.name.text);
    let mut inner = FnLower::new(l, def, id, source.clone(), Subst::default(), Vec::new());
    inner.providers = evidence_providers(&needs);
    let mut params = Vec::new();
    let mut fields: Vec<EnvironmentField> = Vec::new();
    let mut values: Vec<Operand> = Vec::new();
    for param in &decl.params {
        if let Binder::Name(name) = &param.binder {
            let Some(local) = inner.l.input.resolved.binders.get(&name.id).copied() else {
                return internal("a handler parameter is not resolved");
            };
            let ty = inner.local_type(local)?;
            let core = inner.declare(&name.text, ty, name.span);
            let operand = Operand::Local {
                local: core,
                last_use: false,
            };
            inner.env.insert(local, operand.clone());
            params.push(core);
            fields.push(EnvironmentField {
                local,
                name: name.text.clone(),
            });
            values.push(operand);
        } else if let Binder::Wildcard(span) = &param.binder {
            let ty = {
                let typed = inner.l.input.typed;
                let _ = typed;
                inner.l.unit_type()
            };
            params.push(inner.declare("_", ty, *span));
        }
    }
    let mut builder = BlockBuilder::new(ScopeKind::Source, decl.span);
    for setup in &body.setup {
        inner.setup_let(&mut builder, setup, &mut fields, &mut values)?;
    }
    let environment = environment_type(&mut inner, &decl.name.text, &fields, &values);
    let end_value = if fields.is_empty() {
        CoreExpr::Operand(inner.l.literal_operand(Literal::Unit))
    } else {
        CoreExpr::Record {
            ty: environment,
            fields: values.clone(),
        }
    };
    let block = builder.finish(BlockEnd::Yield(Box::new(end_value)));
    let fails = match inner.l.input.typed.signatures.get(&def) {
        Some(signature) => {
            let fails = signature.fails.clone();
            inner.l.failures_in_order(&fails, &Subst::default())?
        }
        None => Vec::new(),
    };
    let locals = std::mem::take(&mut inner.builder.locals);
    let function_typed = params
        .iter()
        .filter(|param| {
            matches!(
                inner.l.types[locals[param.0 as usize].ty.0 as usize].kind,
                tero_core::TypeKind::Function { .. }
            )
        })
        .count();
    let function = Function {
        name: source.clone(),
        instance: InstanceKey {
            source,
            definition: None,
            type_args: Vec::new(),
            callback_suspends: vec![true; function_typed],
        },
        kind: FunctionKind::HandlerSetup(handler),
        span: decl.span,
        params,
        captures: Vec::new(),
        evidence: needs.clone(),
        result: environment,
        fails,
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    l.handlers[handler.0 as usize].setup = Some(id);
    l.handlers[handler.0 as usize].environment = Some(environment);
    let _ = HashMap::<u8, u8>::new();
    let cleanup = lower_cleanup(l, handler, decl, &needs, environment, &fields)?;
    l.handlers[handler.0 as usize].cleanup = cleanup;
    l.handler_environment.insert(handler, fields);
    Ok(())
}

fn environment_type(
    inner: &mut FnLower,
    name: &str,
    fields: &[EnvironmentField],
    values: &[Operand],
) -> TypeId {
    if fields.is_empty() {
        return inner.l.unit_type();
    }
    let mut definitions = Vec::new();
    for (field, value) in fields.iter().zip(values) {
        let ty = inner.operand_type(value);
        definitions.push(tero_core::FieldDef {
            name: field.name.clone(),
            ty,
        });
    }
    let key = format!(
        "environment {name} {:?}",
        definitions.iter().map(|d| d.ty.0).collect::<Vec<_>>()
    );
    inner.l.structural_type(
        key,
        name,
        TypeKind::Record {
            fields: definitions,
        },
    )
}

impl FnLower<'_, '_> {
    fn setup_let(
        &mut self,
        b: &mut BlockBuilder,
        setup: &LetStmt,
        fields: &mut Vec<EnvironmentField>,
        values: &mut Vec<Operand>,
    ) -> Lowered<()> {
        self.let_statement_public(b, setup)?;
        if let PatternKind::Bind(name) = &setup.pattern.kind
            && let Some(local) = self.l.input.resolved.binders.get(&name.id).copied()
            && let Some(operand) = self.env.get(&local).cloned()
        {
            fields.push(EnvironmentField {
                local,
                name: name.text.clone(),
            });
            values.push(operand);
        }
        Ok(())
    }

    fn bind_environment(
        &mut self,
        b: &mut BlockBuilder,
        environment: TypeId,
        parameter: tero_core::LocalId,
        fields: &[EnvironmentField],
        used: &[SourceLocal],
        span: tero_base::Span,
    ) {
        let TypeKind::Record {
            fields: definitions,
        } = self.l.types[environment.0 as usize].kind.clone()
        else {
            return;
        };
        for (index, field) in fields.iter().enumerate() {
            if !used.contains(&field.local) {
                continue;
            }
            let ty = definitions[index].ty;
            let operand = self.bind(
                b,
                &field.name,
                ty,
                CoreExpr::Field {
                    value: Operand::Local {
                        local: parameter,
                        last_use: false,
                    },
                    ty: environment,
                    field: index as u32,
                },
                span,
            );
            self.env.insert(field.local, operand);
        }
    }
}

fn lower_cleanup(
    l: &mut Lowering,
    handler: HandlerId,
    decl: &HandlerDecl,
    needs: &[tero_core::CapabilityId],
    environment: TypeId,
    fields: &[EnvironmentField],
) -> Lowered<Option<FunctionId>> {
    let Some(body) = decl.body.as_ref().and_then(|body| body.cleanup.as_ref()) else {
        return Ok(None);
    };
    let def = l.handlers[handler.0 as usize].def;
    let id = l.reserve_function(None);
    let source = format!("{}.cleanup", decl.name.text);
    let mut inner = FnLower::new(l, def, id, source.clone(), Subst::default(), Vec::new());
    inner.providers = evidence_providers(needs);
    let unit = inner.l.unit_type();
    let parameter = inner.declare("environment", environment, decl.span);
    let mut builder = BlockBuilder::new(ScopeKind::Source, body.span);
    let used = crate::closures::locals_used_in_block(inner.l.input.resolved, body);
    inner.bind_environment(
        &mut builder,
        environment,
        parameter,
        fields,
        &used,
        body.span,
    );
    let end = inner.statements(&mut builder, &body.statements, false, unit, body.span)?;
    let block = builder.finish(end);
    let locals = std::mem::take(&mut inner.builder.locals);
    let function = Function {
        name: source.clone(),
        instance: InstanceKey {
            source,
            definition: None,
            type_args: Vec::new(),
            callback_suspends: Vec::new(),
        },
        kind: FunctionKind::Cleanup(handler),
        span: body.span,
        params: vec![parameter],
        captures: Vec::new(),
        evidence: needs.to_vec(),
        result: unit,
        fails: Vec::new(),
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    Ok(Some(id))
}

pub fn lower_pending_operations(l: &mut Lowering) -> Lowered<bool> {
    let mut progressed = false;
    let mut index = 0;
    while index < l.handlers.len() {
        let handler = HandlerId(index as u32);
        index += 1;
        if l.handlers[handler.0 as usize].host.is_some() {
            continue;
        }
        let capability = l.handlers[handler.0 as usize].capability;
        let slots = l.capabilities[capability.0 as usize]
            .capability
            .operations
            .len();
        for slot in 0..slots {
            if l.handlers[handler.0 as usize]
                .operations
                .contains_key(&slot)
            {
                continue;
            }
            let function = lower_operation(l, handler, slot)?;
            l.handlers[handler.0 as usize]
                .operations
                .insert(slot, function);
            progressed = true;
        }
    }
    Ok(progressed)
}

fn lower_operation(l: &mut Lowering, handler: HandlerId, slot: usize) -> Lowered<FunctionId> {
    let def = l.handlers[handler.0 as usize].def;
    let capability = l.handlers[handler.0 as usize].capability;
    let decl = l.handler_decl(def)?;
    let signature = l.capabilities[capability.0 as usize].capability.operations[slot].clone();
    let operation_index = signature.declaration_index;
    let Some(body) = &decl.body else {
        return internal("a handler without a body");
    };
    let mut implementation: Option<&OperationImpl> = None;
    for candidate in &body.operations {
        let Some(operation_def) = l
            .input
            .typed
            .operation_impls
            .get(&candidate.name.id)
            .copied()
        else {
            continue;
        };
        if let DefKind::Operation { index, .. } = l.def(operation_def).kind
            && index == operation_index
        {
            implementation = Some(candidate);
        }
    }
    let Some(implementation) = implementation else {
        return internal(format!(
            "handler {} does not implement {}",
            decl.name.text, signature.name
        ));
    };
    let needs = handler_needs(l, def)?;
    let environment = l.handlers[handler.0 as usize]
        .environment
        .expect("environment");
    let fields = l.handler_environment.remove(&handler).unwrap_or_default();
    let id = l.reserve_function(None);
    let source = format!("{}.{}", decl.name.text, signature.name);
    let display = if signature.type_args.is_empty() {
        source.clone()
    } else {
        let labels: Vec<String> = signature
            .type_args
            .iter()
            .map(|t| l.type_label(*t))
            .collect();
        format!("{source}<{}>", labels.join(", "))
    };
    let operation_def = l
        .input
        .typed
        .operation_impls
        .get(&implementation.name.id)
        .copied()
        .unwrap_or(def);
    let mut inner = FnLower::new(
        l,
        def,
        id,
        source.clone(),
        Subst::of(operation_def, signature.type_args.clone()),
        Vec::new(),
    );
    inner.providers = evidence_providers(&needs);
    let mut params = vec![inner.declare("environment", environment, implementation.span)];
    for (binder, ty) in implementation.params.iter().zip(&signature.params) {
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
        params.push(local);
    }
    let mut builder = BlockBuilder::new(ScopeKind::Source, implementation.body.span);
    let used = crate::closures::locals_used_in_block(inner.l.input.resolved, &implementation.body);
    inner.bind_environment(
        &mut builder,
        environment,
        params[0],
        &fields,
        &used,
        implementation.span,
    );
    let end = inner.statements(
        &mut builder,
        &implementation.body.statements,
        false,
        signature.result,
        implementation.body.span,
    )?;
    let block = builder.finish(end);
    let locals = std::mem::take(&mut inner.builder.locals);
    let function = Function {
        name: display,
        instance: InstanceKey {
            source,
            definition: None,
            type_args: signature.type_args.clone(),
            callback_suspends: Vec::new(),
        },
        kind: FunctionKind::Operation {
            handler,
            slot: slot as u32,
        },
        span: implementation.span,
        params,
        captures: Vec::new(),
        evidence: needs,
        result: signature.result,
        fails: signature.fails.clone(),
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    l.handler_environment.insert(handler, fields);
    Ok(id)
}
