use std::collections::HashMap;
use std::rc::Rc;

use tero_ast::{
    Arm, Binder, Body, Expr, ExprKind, FieldInit, Item, MachineDecl, StateDecl, StateItem,
    Transition, TransitionTarget,
};
use tero_base::Span;
use tero_core::{
    Block, BlockEnd, CapabilityId, Expr as CoreExpr, FailExit, FieldDef, Function, FunctionId,
    FunctionKind, InstanceKey, LocalId as CoreLocal, Machine, MachineId, MachineState, Operand,
    ScopeKind, Timer, TypeId, TypeKind, VariantDef, Work,
};
use tero_resolve::{DefId, Res};
use tero_types::CapRef;

use crate::builder::BlockBuilder;
use crate::function::FnLower;
use crate::handlers::evidence_providers;
use crate::state::{Lowered, Lowering, Subst, internal};

pub struct StateShape {
    pub index: u32,
    pub fields_type: TypeId,
    pub field_names: Vec<String>,
}

pub struct MachineShape {
    pub context_type: TypeId,
    pub context_fields: Vec<String>,
    pub context_field_types: Vec<TypeId>,
    pub outcome: TypeId,
    pub states: HashMap<DefId, StateShape>,
    pub state_count: u32,
    pub parameters: Vec<(u32, tero_resolve::LocalId, String, TypeId)>,
    pub parameters_type: TypeId,
}

#[derive(Clone)]
pub struct MachineBody {
    pub shape: Rc<MachineShape>,
    pub context: Option<Operand>,
}

pub fn lower_pending_machines(l: &mut Lowering) -> Lowered<bool> {
    let mut progressed = false;
    while let Some(id) = l.pending_machines.pop_front() {
        progressed = true;
        lower_machine(l, id)?;
    }
    Ok(progressed)
}

fn record_type(l: &mut Lowering, key: String, name: &str, fields: Vec<FieldDef>) -> TypeId {
    l.structural_type(key, name, TypeKind::Record { fields })
}

struct Callback<'c> {
    kind: FunctionKind,
    name: String,
    params: &'c [(&'c str, TypeId)],
    result: TypeId,
    span: Span,
}

fn callback<'l, 'a>(
    l: &'l mut Lowering<'a>,
    def: DefId,
    needs: &[CapabilityId],
    shape: &Rc<MachineShape>,
    spec: Callback<'_>,
    body: impl FnOnce(&mut FnLower<'l, 'a>, &[CoreLocal]) -> Lowered<Block>,
) -> Lowered<FunctionId> {
    let id = l.reserve_function(None);
    let mut inner = FnLower::new(l, def, id, spec.name.clone(), Subst::default(), Vec::new());
    inner.providers = evidence_providers(needs);
    inner.machine = Some(MachineBody {
        shape: shape.clone(),
        context: None,
    });
    let params: Vec<CoreLocal> = spec
        .params
        .iter()
        .map(|(name, ty)| inner.declare(name, *ty, spec.span))
        .collect();
    let block = body(&mut inner, &params)?;
    let locals = std::mem::take(&mut inner.builder.locals);
    let function = Function {
        name: spec.name.clone(),
        instance: InstanceKey {
            source: spec.name,
            definition: None,
            type_args: Vec::new(),
            callback_suspends: Vec::new(),
        },
        kind: spec.kind,
        span: spec.span,
        params,
        captures: Vec::new(),
        evidence: needs.to_vec(),
        result: spec.result,
        fails: Vec::new(),
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    inner.l.functions[id.0 as usize] = Some(function);
    Ok(id)
}

fn local_operand(local: CoreLocal) -> Operand {
    Operand::Local {
        local,
        last_use: false,
    }
}

fn lower_machine(l: &mut Lowering, id: MachineId) -> Lowered<()> {
    let def = l.machines[id.0 as usize].def;
    let Item::Machine(decl) = l.item(def) else {
        return internal("a machine definition is not a machine");
    };
    let typed = l.input.typed;
    let Some(info) = typed.machines.get(&def) else {
        return internal("a machine has no information");
    };
    let Some(signature) = typed.signatures.get(&def) else {
        return internal("a machine has no signature");
    };
    let subst = Subst::default();
    let needs = l.capability_set(&signature.needs);
    let capability = l.capability(CapRef {
        capability: def,
        tag: None,
    });
    let name = decl.name.text.clone();
    let mut parameter_fields = Vec::new();
    for (param, ty) in decl.params.iter().zip(&info.parameters) {
        let field_name = match &param.binder {
            Binder::Name(name) => name.text.clone(),
            Binder::Wildcard(_) => "_".to_string(),
        };
        parameter_fields.push(FieldDef {
            name: field_name,
            ty: l.ty(*ty, &subst)?,
        });
    }
    let parameters = record_type(
        l,
        format!("machine parameters {}", def.0),
        &format!("{name}Parameters"),
        parameter_fields,
    );
    let context = l.ty(info.context, &subst)?;
    let event = l.ty(info.event, &subst)?;
    let rejection = l.ty(info.rejection, &subst)?;
    let (context_fields, context_field_types) = match l.types[context.0 as usize].kind.clone() {
        TypeKind::Record { fields } => (
            fields.iter().map(|field| field.name.clone()).collect(),
            fields.iter().map(|field| field.ty).collect(),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    let Some(tero_types::TypeDefKind::Sum(variants)) =
        typed.type_defs.get(&def).map(|info| &info.kind)
    else {
        return internal("a machine has no states");
    };
    let mut states = HashMap::new();
    let mut state_records = Vec::new();
    let mut outcome_variants = vec![VariantDef {
        name: "Stay".into(),
        fields: vec![FieldDef {
            name: "context".into(),
            ty: context,
        }],
    }];
    for (index, variant) in variants.iter().enumerate() {
        let mut definitions = Vec::new();
        for field in variant.fields.iter().flatten() {
            definitions.push(FieldDef {
                name: field.name.clone(),
                ty: l.ty(field.ty, &subst)?,
            });
        }
        let fields_type = record_type(
            l,
            format!("machine state fields {} {index}", def.0),
            &format!("{}Fields", variant.name),
            definitions.clone(),
        );
        outcome_variants.push(VariantDef {
            name: format!("Enter{}", variant.name),
            fields: vec![
                FieldDef {
                    name: "context".into(),
                    ty: context,
                },
                FieldDef {
                    name: "fields".into(),
                    ty: fields_type,
                },
            ],
        });
        states.insert(
            variant.def,
            StateShape {
                index: index as u32,
                fields_type,
                field_names: definitions.iter().map(|field| field.name.clone()).collect(),
            },
        );
        state_records.push(fields_type);
    }
    outcome_variants.push(VariantDef {
        name: "Reject".into(),
        fields: vec![FieldDef {
            name: "rejection".into(),
            ty: rejection,
        }],
    });
    let outcome = l.structural_type(
        format!("machine outcome {}", def.0),
        &format!("{name}Outcome"),
        TypeKind::Sum {
            variants: outcome_variants,
        },
    );
    let mut bound_parameters = Vec::new();
    for (index, param) in decl.params.iter().enumerate() {
        let Binder::Name(binder) = &param.binder else {
            continue;
        };
        let Some(local) = l.input.resolved.binders.get(&binder.id).copied() else {
            continue;
        };
        bound_parameters.push((
            index as u32,
            local,
            binder.text.clone(),
            l.ty(info.parameters[index], &subst)?,
        ));
    }
    let shape = Rc::new(MachineShape {
        parameters: bound_parameters,
        parameters_type: parameters,
        context_type: context,
        context_fields,
        context_field_types,
        outcome,
        states,
        state_count: variants.len() as u32,
    });
    let initial = match &decl.initial {
        Some(block) => Some(callback(
            l,
            def,
            &needs,
            &shape,
            Callback {
                kind: FunctionKind::MachineInitial(id),
                name: format!("{name}.initial"),
                params: &[("parameters", parameters)],
                result: context,
                span: block.span,
            },
            |inner, params| {
                let mut b = BlockBuilder::new(ScopeKind::Source, block.span);
                bind_parameters(inner, &mut b, params[0], block.span);
                let end =
                    inner.statements(&mut b, &block.statements, false, context, block.span)?;
                Ok(b.finish(end))
            },
        )?),
        None => None,
    };
    let mut start = 0;
    let mut machine_states = Vec::new();
    for (index, state) in decl.states.iter().enumerate() {
        if state.kind == tero_ast::StateKind::Start {
            start = index as u32;
        }
        let fields_type = state_records[index];
        machine_states.push(lower_state(
            l,
            LowerState {
                id,
                def,
                needs: &needs,
                shape: &shape,
                name: &name,
                parameters,
                context,
                event,
                outcome,
                rejection,
                index: index as u32,
                fields_type,
                decl: state,
            },
        )?);
    }
    l.machines[id.0 as usize].machine = Some(Machine {
        name: name.clone(),
        capability,
        parameters,
        context,
        event,
        rejection,
        outcome,
        evidence: needs,
        initial,
        start,
        states: machine_states,
    });
    let _ = decl as &MachineDecl;
    Ok(())
}

struct LowerState<'s> {
    id: MachineId,
    def: DefId,
    needs: &'s [CapabilityId],
    shape: &'s Rc<MachineShape>,
    name: &'s str,
    parameters: TypeId,
    context: TypeId,
    event: TypeId,
    outcome: TypeId,
    rejection: TypeId,
    index: u32,
    fields_type: TypeId,
    decl: &'s StateDecl,
}

fn bind_parameters(inner: &mut FnLower, b: &mut BlockBuilder, record: CoreLocal, span: Span) {
    let Some(machine) = inner.machine.clone() else {
        return;
    };
    for (index, local, name, ty) in &machine.shape.parameters {
        let operand = inner.bind(
            b,
            name,
            *ty,
            CoreExpr::Field {
                value: local_operand(record),
                ty: machine.shape.parameters_type,
                field: *index,
            },
            span,
        );
        inner.env.insert(*local, operand);
    }
}

fn bind_state(
    inner: &mut FnLower,
    b: &mut BlockBuilder,
    state: &StateDecl,
    fields_type: TypeId,
    fields: CoreLocal,
    context: CoreLocal,
    parameters: CoreLocal,
) {
    bind_parameters(inner, b, parameters, state.span);
    inner.set_machine_context(local_operand(context));
    let field_types = match inner.l.types[fields_type.0 as usize].kind.clone() {
        TypeKind::Record { fields } => fields,
        _ => Vec::new(),
    };
    for (index, field) in state.fields.iter().enumerate() {
        let Some(local) = inner.l.input.resolved.binders.get(&field.name.id).copied() else {
            continue;
        };
        let Some(definition) = field_types.get(index) else {
            continue;
        };
        let operand = inner.bind(
            b,
            &field.name.text,
            definition.ty,
            CoreExpr::Field {
                value: local_operand(fields),
                ty: fields_type,
                field: index as u32,
            },
            field.name.span,
        );
        inner.env.insert(local, operand);
    }
}

fn lower_state(l: &mut Lowering, s: LowerState) -> Lowered<MachineState> {
    let state = s.decl;
    let base = format!("{}.{}", s.name, state.name.text);
    let params: [(&str, TypeId); 3] = [
        ("parameters", s.parameters),
        ("context", s.context),
        ("fields", s.fields_type),
    ];
    let lines: Vec<&tero_ast::OnItem> = state
        .items
        .iter()
        .filter_map(|item| match item {
            StateItem::On(line) => Some(line),
            _ => None,
        })
        .collect();
    let on_event = if lines.is_empty() {
        None
    } else {
        let arms: Vec<Arm> = lines
            .iter()
            .map(|line| Arm {
                patterns: vec![line.pattern.clone()],
                guard: line.guard.clone(),
                body: Body::Expr(Box::new(line.outcome.clone())),
                span: line.span,
            })
            .collect();
        let key = lines[0].pattern.id;
        let all = [
            ("parameters", s.parameters),
            ("context", s.context),
            ("fields", s.fields_type),
            ("event", s.event),
        ];
        Some(callback(
            l,
            s.def,
            s.needs,
            s.shape,
            Callback {
                kind: FunctionKind::MachineOnEvent {
                    machine: s.id,
                    state: s.index,
                },
                name: format!("{base}.on_event"),
                params: &all,
                result: s.outcome,
                span: state.span,
            },
            |inner, locals| {
                let mut b = BlockBuilder::new(ScopeKind::Source, state.span);
                bind_state(
                    inner,
                    &mut b,
                    state,
                    s.fields_type,
                    locals[2],
                    locals[1],
                    locals[0],
                );
                let value = inner.match_arms(
                    key,
                    vec![local_operand(locals[3])],
                    &arms,
                    s.outcome,
                    state.span,
                )?;
                Ok(b.finish(BlockEnd::Yield(Box::new(value))))
            },
        )?)
    };
    let duration_type = {
        let duration = l.input.typed.builtins.map(|builtins| builtins.duration);
        match duration {
            Some(def) => l.named_type(def, Vec::new())?,
            None => return internal("no Duration type"),
        }
    };
    let mut timers = Vec::new();
    let mut work = None;
    for item in &state.items {
        match item {
            StateItem::After(after) => {
                let index = timers.len() as u32;
                let duration = callback(
                    l,
                    s.def,
                    s.needs,
                    s.shape,
                    Callback {
                        kind: FunctionKind::MachineTimerDuration {
                            machine: s.id,
                            state: s.index,
                            timer: index,
                        },
                        name: format!("{base}.after{index}.duration"),
                        params: &params,
                        result: duration_type,
                        span: after.span,
                    },
                    |inner, locals| {
                        let mut b = BlockBuilder::new(ScopeKind::Source, after.span);
                        bind_state(
                            inner,
                            &mut b,
                            state,
                            s.fields_type,
                            locals[2],
                            locals[1],
                            locals[0],
                        );
                        let value = inner.expr(&after.duration, &mut b)?;
                        Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(value)))))
                    },
                )?;
                let outcome = callback(
                    l,
                    s.def,
                    s.needs,
                    s.shape,
                    Callback {
                        kind: FunctionKind::MachineTimerOutcome {
                            machine: s.id,
                            state: s.index,
                            timer: index,
                        },
                        name: format!("{base}.after{index}.outcome"),
                        params: &params,
                        result: s.outcome,
                        span: after.span,
                    },
                    |inner, locals| {
                        let mut b = BlockBuilder::new(ScopeKind::Source, after.span);
                        bind_state(
                            inner,
                            &mut b,
                            state,
                            s.fields_type,
                            locals[2],
                            locals[1],
                            locals[0],
                        );
                        let value = inner.expr(&after.outcome, &mut b)?;
                        Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(value)))))
                    },
                )?;
                timers.push(Timer { duration, outcome });
            }
            StateItem::Work(item) if work.is_none() => {
                let Some(info) = l.input.typed.catches.get(&item.call.id) else {
                    return internal("work has no catch information");
                };
                let result = l.ty(info.result, &Subst::default())?;
                let start = callback(
                    l,
                    s.def,
                    s.needs,
                    s.shape,
                    Callback {
                        kind: FunctionKind::MachineWorkStart {
                            machine: s.id,
                            state: s.index,
                        },
                        name: format!("{base}.work.start"),
                        params: &params,
                        result,
                        span: item.span,
                    },
                    |inner, locals| {
                        let mut b = BlockBuilder::new(ScopeKind::Source, item.span);
                        bind_state(
                            inner,
                            &mut b,
                            state,
                            s.fields_type,
                            locals[2],
                            locals[1],
                            locals[0],
                        );
                        let value =
                            inner.catch_call(&item.call, &item.call, FailExit::Function, &mut b)?;
                        Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(value)))))
                    },
                )?;
                let all = [
                    ("parameters", s.parameters),
                    ("context", s.context),
                    ("fields", s.fields_type),
                    ("result", result),
                ];
                let outcome = callback(
                    l,
                    s.def,
                    s.needs,
                    s.shape,
                    Callback {
                        kind: FunctionKind::MachineWorkOutcome {
                            machine: s.id,
                            state: s.index,
                        },
                        name: format!("{base}.work.outcome"),
                        params: &all,
                        result: s.outcome,
                        span: item.span,
                    },
                    |inner, locals| {
                        let mut b = BlockBuilder::new(ScopeKind::Source, item.span);
                        bind_state(
                            inner,
                            &mut b,
                            state,
                            s.fields_type,
                            locals[2],
                            locals[1],
                            locals[0],
                        );
                        let value = inner.match_arms(
                            item.call.id,
                            vec![local_operand(locals[3])],
                            &item.arms,
                            s.outcome,
                            item.span,
                        )?;
                        Ok(b.finish(BlockEnd::Yield(Box::new(value))))
                    },
                )?;
                work = Some(Work { start, outcome });
            }
            StateItem::Work(_) | StateItem::On(_) => {}
        }
    }
    let _ = s.rejection;
    Ok(MachineState {
        name: state.name.text.clone(),
        fields: s.fields_type,
        is_final: state.kind == tero_ast::StateKind::Final,
        on_event,
        timers,
        work,
    })
}

impl FnLower<'_, '_> {
    pub fn set_machine_context(&mut self, context: Operand) {
        if let Some(machine) = self.machine.as_mut() {
            machine.context = Some(context);
        }
    }

    pub fn machine_outcome_type(&self) -> Option<TypeId> {
        self.machine.as_ref().map(|machine| machine.shape.outcome)
    }

    pub fn context_operand(&self) -> Lowered<Operand> {
        match self
            .machine
            .as_ref()
            .and_then(|machine| machine.context.clone())
        {
            Some(context) => Ok(context),
            None => internal("the context is not readable here"),
        }
    }

    fn outcome_value(
        &mut self,
        e: &Expr,
        variant: u32,
        fields: Vec<Operand>,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let Some(outcome) = self.machine_outcome_type() else {
            return internal("an outcome outside a machine");
        };
        Ok(self.bind(
            b,
            "_outcome",
            outcome,
            CoreExpr::Variant {
                ty: outcome,
                variant,
                fields,
            },
            e.span,
        ))
    }

    fn field_operands(
        &mut self,
        inits: &[FieldInit],
        b: &mut BlockBuilder,
    ) -> Lowered<HashMap<String, Operand>> {
        let mut operands = HashMap::new();
        for init in inits {
            match init {
                FieldInit::Field { name, value } => {
                    let operand = match value {
                        Some(value) => self.expr(value, b)?,
                        None => self.name_operand(name)?,
                    };
                    operands.insert(name.text.clone(), operand);
                }
                FieldInit::Spread { span, .. } => {
                    return internal(format!("a spread in a transition at {span:?}"));
                }
            }
        }
        Ok(operands)
    }

    fn context_after(
        &mut self,
        e: &Expr,
        set: Option<&[FieldInit]>,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let context = self.context_operand()?;
        let Some(set) = set else {
            return Ok(context);
        };
        let Some(machine) = self.machine.clone() else {
            return internal("a transition outside a machine");
        };
        let mut given = self.field_operands(set, b)?;
        let mut fields = Vec::new();
        for (index, name) in machine.shape.context_fields.iter().enumerate() {
            match given.remove(name) {
                Some(operand) => fields.push(operand),
                None => {
                    let ty = machine.shape.context_field_types[index];
                    fields.push(self.bind(
                        b,
                        name,
                        ty,
                        CoreExpr::Field {
                            value: context.clone(),
                            ty: machine.shape.context_type,
                            field: index as u32,
                        },
                        e.span,
                    ));
                }
            }
        }
        Ok(self.bind(
            b,
            "_context",
            machine.shape.context_type,
            CoreExpr::Record {
                ty: machine.shape.context_type,
                fields,
            },
            e.span,
        ))
    }

    pub fn transition_value(
        &mut self,
        e: &Expr,
        transition: &Transition,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let Some(machine) = self.machine.clone() else {
            return internal("a transition outside a machine");
        };
        let context = self.context_after(e, transition.set.as_deref(), b)?;
        match &transition.target {
            TransitionTarget::Stay(_) => self.outcome_value(e, 0, vec![context], b),
            TransitionTarget::State { name, fields } => {
                let Some(Res::Def(state)) = self.l.input.resolved.res(name.id) else {
                    return internal("a transition target is not resolved");
                };
                let Some(shape) = machine.shape.states.get(&state) else {
                    return internal("a transition names a state of another machine");
                };
                let mut given = match fields {
                    Some(inits) => self.field_operands(inits, b)?,
                    None => HashMap::new(),
                };
                let mut operands = Vec::new();
                for field in &shape.field_names {
                    match given.remove(field) {
                        Some(operand) => operands.push(operand),
                        None => return internal(format!("the field {field} is not given")),
                    }
                }
                let record = self.bind(
                    b,
                    "_fields",
                    shape.fields_type,
                    CoreExpr::Record {
                        ty: shape.fields_type,
                        fields: operands,
                    },
                    e.span,
                );
                self.outcome_value(e, 1 + shape.index, vec![context, record], b)
            }
        }
    }

    pub fn reject_value(
        &mut self,
        e: &Expr,
        reason: &Expr,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let Some(machine) = self.machine.clone() else {
            return internal("a rejection outside a machine");
        };
        let operand = self.expr(reason, b)?;
        self.outcome_value(e, 1 + machine.shape.state_count, vec![operand], b)
    }
}

#[allow(dead_code)]
fn unused(_: &ExprKind) {}
