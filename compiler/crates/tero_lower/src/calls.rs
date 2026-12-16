use tero_ast::{Call as AstCall, Expr, ExprKind};
use tero_core::{
    Call, Callee, EvidenceRef, Expr as CoreExpr, FailAction, FailExit, FailRoute, GrowOp,
    InstanceKey, Literal, Operand, RegionId, TypeId, TypeKind,
};
use tero_library::{Intrinsic, IntrinsicFunction, host_defects};
use tero_resolve::DefId;
use tero_types::CallTarget;

use crate::builder::BlockBuilder;
use crate::function::FnLower;
use crate::state::{Lowered, Subst, Work, internal, unsupported};

pub enum RoutePlan<'e> {
    Unmarked,
    Exit(FailExit),
    Map {
        function: &'e Expr,
        exit: FailExit,
    },
    Catch {
        region: RegionId,
        handled: Vec<TypeId>,
        outer: FailExit,
    },
}

impl FnLower<'_, '_> {
    pub fn provider(&self, capability: tero_core::CapabilityId) -> Lowered<EvidenceRef> {
        match self
            .providers
            .iter()
            .rev()
            .find(|(candidate, _)| *candidate == capability)
        {
            Some((_, evidence)) => Ok(*evidence),
            None => internal(format!(
                "no handler or evidence for capability {} here",
                self.l.capabilities[capability.0 as usize].capability.name
            )),
        }
    }

    pub fn function_instance(
        &mut self,
        def: DefId,
        type_args: Vec<TypeId>,
        bits: Vec<bool>,
    ) -> Lowered<tero_core::FunctionId> {
        if !self.l.reachable.contains(&(def, type_args.clone())) {
            return internal(format!(
                "TypedProgram.reachable lacks the instance of {} that a call needs",
                self.l.qualified_name(def)
            ));
        }
        let key = InstanceKey {
            source: self.l.qualified_name(def),
            definition: Some(def.0),
            type_args: type_args.clone(),
            callback_suspends: bits.clone(),
        };
        if let Some(id) = self.l.instances.get(&key) {
            return Ok(*id);
        }
        let id = self.l.reserve_function(None);
        self.l.instances.insert(key, id);
        self.l.queue.push_back(Work::Declared {
            id,
            def,
            type_args,
            bits,
        });
        Ok(id)
    }

    fn suspends_bit(&mut self, operand: &Operand) -> bool {
        let Operand::Local { local, .. } = operand else {
            return false;
        };
        if let Some(function) = self.closure_defs.get(local) {
            let node = self.l.closures[function].node;
            return self.l.oracle.closure_nodes.contains(&node);
        }
        if let Some(position) = self.callback_params.get(local) {
            return self.bits[*position];
        }
        let ty = self.builder.locals[local.0 as usize].ty;
        let key = self.l.signature_key(ty);
        self.l.oracle.signatures.contains(&key)
    }

    pub fn build_call(
        &mut self,
        e: &Expr,
        call: &AstCall,
        plan: &RoutePlan,
        b: &mut BlockBuilder,
    ) -> Lowered<CoreExpr> {
        let typed = self.l.input.typed;
        let Some(info) = typed.calls.get(&e.id) else {
            return internal(format!("call {} has no information", call.name.text));
        };
        let result = self.expr_type(e.id)?;
        let fails = self.l.failures_in_order(&info.fails, &self.subst)?;
        let mut args = Vec::new();
        for argument in &call.args {
            args.push(self.expr(argument, b)?);
        }
        match info.target {
            CallTarget::Function(def) => {
                let decl = self.l.function_decl(def)?;
                let mut type_args = Vec::new();
                for arg in &info.type_args {
                    type_args.push(self.l.ty(*arg, &self.subst)?);
                }
                if decl.body.is_none() {
                    return self.library_call(e, def, type_args, args, result, &fails, plan, b);
                }
                let signature = match typed.signatures.get(&def) {
                    Some(signature) => signature,
                    None => {
                        return internal(format!("function {} has no signature", call.name.text));
                    }
                };
                let mut bits = Vec::new();
                let callee_subst = Subst::of(def, type_args.clone());
                for (position, param) in signature.params.iter().enumerate() {
                    let ty = self.l.ty(*param, &callee_subst)?;
                    if matches!(self.l.types[ty.0 as usize].kind, TypeKind::Function { .. }) {
                        let operand = args[position].clone();
                        bits.push(self.suspends_bit(&operand));
                    }
                }
                if let Some(position) = self.l.call_site_text_argument(def) {
                    let Some(argument) = call.args.get(position) else {
                        return internal(format!("{} has no argument to quote", call.name.text));
                    };
                    let text = self.l.source_text(argument.span);
                    args.push(self.l.literal_operand(Literal::String(text)));
                }
                let id = self.function_instance(def, type_args, bits)?;
                let mut evidence = Vec::new();
                for cap in &signature.needs {
                    let capability = self.l.capability(*cap);
                    evidence.push(self.provider(capability)?);
                }
                let on_failure = self.routes(&fails, plan)?;
                Ok(CoreExpr::Call(Call {
                    callee: Callee::Function(id),
                    args,
                    evidence,
                    type_args: Vec::new(),
                    result,
                    on_failure,
                    suspends: false,
                    defects: Vec::new(),
                    span: e.span,
                }))
            }
            CallTarget::Value(local) => {
                let Some(operand) = self.env.get(&local).cloned() else {
                    return internal("a called function value is not bound");
                };
                Ok(CoreExpr::Call(Call {
                    callee: Callee::Closure(operand),
                    args,
                    evidence: Vec::new(),
                    type_args: Vec::new(),
                    result,
                    on_failure: Vec::new(),
                    suspends: false,
                    defects: Vec::new(),
                    span: e.span,
                }))
            }
            CallTarget::Operation {
                operation,
                capability,
            } => {
                let cap = self.l.capability(capability);
                let handler = self.provider(cap)?;
                let mut type_args = Vec::new();
                for arg in &info.type_args {
                    type_args.push(self.l.ty(*arg, &self.subst)?);
                }
                let implicit: Vec<_> = info
                    .implicit_needs
                    .iter()
                    .map(|need| self.l.capability(*need))
                    .collect();
                let mut evidence = Vec::new();
                for capability in &implicit {
                    evidence.push(self.provider(*capability)?);
                }
                let operation_subst = Subst::of(operation, type_args.clone());
                let slot = self
                    .l
                    .operation_slot(cap, operation, type_args, implicit, |l| {
                        let Some(signature) = l.input.typed.signatures.get(&operation) else {
                            return internal("an operation has no signature");
                        };
                        let mut params = Vec::new();
                        for param in &signature.params {
                            params.push(l.ty(*param, &operation_subst)?);
                        }
                        let result = l.ty(signature.result, &operation_subst)?;
                        let fails = l.failures_in_order(&signature.fails, &operation_subst)?;
                        Ok((params, result, fails))
                    })?;
                let defects = self.l.capabilities[cap.0 as usize]
                    .capability
                    .host
                    .map(|host| host_defects(host).to_vec())
                    .unwrap_or_default();
                let on_failure = self.routes(&fails, plan)?;
                Ok(CoreExpr::Call(Call {
                    callee: Callee::Operation {
                        capability: cap,
                        operation: slot,
                        handler,
                    },
                    args,
                    evidence,
                    type_args: Vec::new(),
                    result,
                    on_failure,
                    suspends: false,
                    defects,
                    span: e.span,
                }))
            }
            CallTarget::Machine { machine, op } => {
                let operation = match op {
                    tero_resolve::MachineOp::Start => tero_core::MachineOperation::Start,
                    tero_resolve::MachineOp::Send => tero_core::MachineOperation::Send,
                    tero_resolve::MachineOp::Wait => tero_core::MachineOperation::Wait,
                    tero_resolve::MachineOp::Snapshot => tero_core::MachineOperation::Snapshot,
                    tero_resolve::MachineOp::Done => tero_core::MachineOperation::Done,
                    tero_resolve::MachineOp::Run => {
                        return internal("a machine run is called like a function");
                    }
                };
                let capability = self.l.capability(tero_types::CapRef {
                    capability: machine,
                    tag: None,
                });
                let handler = self.provider(capability)?;
                let id = self.l.machine_id(machine);
                let on_failure = self.routes(&fails, plan)?;
                Ok(CoreExpr::Call(Call {
                    callee: Callee::Machine {
                        machine: id,
                        operation,
                        handler,
                    },
                    args,
                    evidence: Vec::new(),
                    type_args: Vec::new(),
                    result,
                    on_failure,
                    suspends: false,
                    defects: Vec::new(),
                    span: e.span,
                }))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn library_call(
        &mut self,
        e: &Expr,
        def: DefId,
        type_args: Vec<TypeId>,
        mut args: Vec<Operand>,
        result: TypeId,
        fails: &[TypeId],
        plan: &RoutePlan,
        _b: &mut BlockBuilder,
    ) -> Lowered<CoreExpr> {
        let definition = self.l.def(def);
        let namespace = definition
            .namespace
            .map(|namespace| self.l.def(namespace).name.as_str());
        let grow = |op: GrowOp, mut args: Vec<Operand>| {
            let base = args.remove(0);
            CoreExpr::Grow {
                op,
                ty: result,
                base,
                args,
                consumes: false,
            }
        };
        if let Some(Intrinsic::Function(function)) = definition.intrinsic {
            match function {
                IntrinsicFunction::ExpectCallSource => {
                    return match &self.call_source {
                        Some(source) => Ok(CoreExpr::Operand(source.clone())),
                        None => internal("expect_call_source is called outside a quoting check"),
                    };
                }
                IntrinsicFunction::ArrayEmpty => {
                    return Ok(CoreExpr::Array {
                        ty: result,
                        items: Vec::new(),
                    });
                }
                IntrinsicFunction::MapEmpty => {
                    return Ok(CoreExpr::Map {
                        ty: result,
                        entries: Vec::new(),
                    });
                }
                IntrinsicFunction::SetEmpty => {
                    return Ok(CoreExpr::Set {
                        ty: result,
                        items: Vec::new(),
                    });
                }
                IntrinsicFunction::ArrayAppend => return Ok(grow(GrowOp::Append, args)),
                IntrinsicFunction::ArrayConcat => return Ok(grow(GrowOp::Concat, args)),
                IntrinsicFunction::MapInsert => return Ok(grow(GrowOp::MapInsert, args)),
                IntrinsicFunction::SetInsert => return Ok(grow(GrowOp::SetInsert, args)),
                IntrinsicFunction::NonZeroValue => {
                    return Ok(CoreExpr::Operand(args.remove(0)));
                }
                _ => {}
            }
        }
        match (namespace, definition.name.as_str()) {
            (Some("Array"), "empty") => {
                return Ok(CoreExpr::Array {
                    ty: result,
                    items: Vec::new(),
                });
            }
            (Some("Map"), "empty") => {
                return Ok(CoreExpr::Map {
                    ty: result,
                    entries: Vec::new(),
                });
            }
            (Some("Set"), "empty") => {
                return Ok(CoreExpr::Set {
                    ty: result,
                    items: Vec::new(),
                });
            }
            (Some("Array"), "append") => return Ok(grow(GrowOp::Append, args)),
            (Some("Array"), "concat") => return Ok(grow(GrowOp::Concat, args)),
            (Some("Map"), "insert") => return Ok(grow(GrowOp::MapInsert, args)),
            (Some("Set"), "insert") => return Ok(grow(GrowOp::SetInsert, args)),
            _ => {}
        }
        match definition.intrinsic {
            Some(Intrinsic::Function(function)) => {
                let defects = tero_library::INTRINSICS
                    .iter()
                    .find(|entry| entry.intrinsic == Intrinsic::Function(function))
                    .map(|entry| entry.defects.to_vec())
                    .unwrap_or_default();
                let on_failure = self.routes(fails, plan)?;
                Ok(CoreExpr::Call(Call {
                    callee: Callee::Intrinsic(function),
                    args,
                    evidence: Vec::new(),
                    type_args,
                    result,
                    on_failure,
                    suspends: false,
                    defects,
                    span: e.span,
                }))
            }
            _ => unsupported(
                format!(
                    "the library function {} has no body and no intrinsic",
                    definition.name
                ),
                Some(e.span),
            ),
        }
    }

    pub fn routes(&mut self, fails: &[TypeId], plan: &RoutePlan) -> Lowered<Vec<FailRoute>> {
        if fails.is_empty() {
            return Ok(Vec::new());
        }
        match plan {
            RoutePlan::Unmarked => Ok(fails
                .iter()
                .map(|failure| FailRoute {
                    failure: *failure,
                    action: FailAction::Exit(self.current_exit()),
                })
                .collect()),
            RoutePlan::Exit(exit) => Ok(fails
                .iter()
                .map(|failure| FailRoute {
                    failure: *failure,
                    action: FailAction::Exit(*exit),
                })
                .collect()),
            RoutePlan::Catch {
                region,
                handled,
                outer,
            } => Ok(fails
                .iter()
                .map(|failure| FailRoute {
                    failure: *failure,
                    action: FailAction::Exit(if handled.contains(failure) {
                        FailExit::Catch(*region)
                    } else {
                        *outer
                    }),
                })
                .collect()),
            RoutePlan::Map { function, exit } => {
                let ExprKind::Function { params, body } = &function.kind else {
                    return internal("an else mapper is not a function value");
                };
                let mut scratch = BlockBuilder::new(tero_core::ScopeKind::Synthetic, function.span);
                let parts = self.function_value(function, params, body, &mut scratch)?;
                let mapper_type = self.expr_type(function.id)?;
                let mapped = match self.l.types[mapper_type.0 as usize].kind.clone() {
                    TypeKind::Function { result, .. } => result,
                    _ => return internal("an else mapper has no function type"),
                };
                Ok(fails
                    .iter()
                    .map(|failure| FailRoute {
                        failure: *failure,
                        action: FailAction::Map {
                            mapper: parts.function,
                            captures: parts.captures.clone(),
                            evidence: parts.evidence.clone(),
                            mapped,
                            exit: *exit,
                            suspends: false,
                        },
                    })
                    .collect())
            }
        }
    }
}
