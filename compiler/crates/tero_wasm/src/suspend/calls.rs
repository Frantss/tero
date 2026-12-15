use super::*;
use tero_core::{Call, Callee, FailAction, FailRoute, OperationSig, TypeKind};

impl Emitter<'_> {
    pub(crate) fn operation_params(&self, signature: &OperationSig) -> Vec<ValType> {
        let mut params = vec![ValType::I32];
        for &param in &signature.params {
            params.extend_from_slice(self.layouts.repr(param).wasm());
        }
        params.extend(signature.implicit_evidence.iter().map(|_| ValType::I32));
        params
    }

    pub(crate) fn async_adapter(
        &mut self,
        entry: u32,
        mut params: Vec<ValType>,
        result: Repr,
        fallible: bool,
        tail: bool,
    ) -> Result<u32> {
        let slot = params.len() as u32;
        params.extend([ValType::I32; 2]);
        if tail {
            params.push(ValType::I32);
        }
        let first_local = params.len() as u32;
        let signature = self.module.signature(&params, &[ValType::I32]);
        let adapter = self.module.declare_function(signature);
        let mut code = Code::default();
        let mut sink = code.sink();
        for i in 0..slot {
            sink.local_get(i);
        }
        if tail {
            sink.local_get(slot + 2);
        }
        sink.call(entry);
        let mut locals = result.wasm().to_vec();
        for i in (0..locals.len() as u32).rev() {
            sink.local_set(first_local + i);
        }
        let status_local = first_local + locals.len() as u32;
        if fallible {
            locals.push(ValType::I32);
            sink.local_tee(status_local)
                .if_(BlockType::Empty)
                .local_get(status_local)
                .return_()
                .end();
        }
        for (i, ty) in result.wasm().iter().enumerate() {
            sink.local_get(slot).local_get(first_local + i as u32);
            match *ty {
                ValType::I32 if result == Repr::Bool => sink.i32_store8(memory_argument(0, 0)),
                ValType::I32 => sink.i32_store(mem(0)),
                ValType::I64 => sink.i64_store(memory_argument(i as u32 * 8, 3)),
                ValType::F64 => sink.f64_store(memory_argument(0, 3)),
                _ => {
                    return Err(EmitError::Internal(
                        "unsupported callback result representation".into(),
                    ));
                }
            };
        }
        sink.i32_const(status::READY).end();
        self.module.define_function(adapter, code.finish(locals))?;
        Ok(adapter)
    }
}

impl FunctionEmitter<'_, '_> {
    fn safe_point(&mut self) -> Result {
        let resume = self.point();
        let regs = self.emitter.globals.registers;
        let fuel = mem(offset::REGISTERS_FUEL);
        self.ins()
            .global_get(regs)
            .i32_load(fuel)
            .i32_const(0)
            .i32_le_s()
            .if_(BlockType::Empty);
        self.put_word(offset::FRAME_RESUME_POINT, resume.number);
        self.task();
        self.ins()
            .i32_const(task_state::READY as i32)
            .i32_store(mem(TASK_STATE))
            .i32_const(status::PENDING)
            .return_()
            .end()
            .global_get(regs)
            .global_get(regs)
            .i32_load(fuel)
            .i32_const(1)
            .i32_sub()
            .i32_store(fuel);
        self.jump(resume);
        self.begin(resume)?;
        self.check_cancel();
        if self.emitter.host.native_tasks {
            self.call_runtime(tero_abi::RuntimeImport::TaskPoll)?;
            self.ins().local_set(CODE);
            self.check_cancel();
        }
        Ok(())
    }

    fn wait_args(&mut self, dest: u32) -> Point {
        let resume = self.point();
        self.put_word(offset::FRAME_RESUME_POINT, resume.number);
        self.ins()
            .local_get(FRAME)
            .i32_const(dest as i32)
            .i32_add()
            .local_get(FRAME);
        resume
    }

    fn resume(&mut self, point: Point) -> Result {
        self.begin(point)?;
        self.check_cancel();
        Ok(())
    }

    pub(super) fn wait_for(&mut self, entry: u32, dest: u32) -> Result {
        let point = self.wait_args(dest);
        self.ins().return_call(entry);
        self.resume(point)
    }

    pub(super) fn wait_indirect(
        &mut self,
        mut params: Vec<ValType>,
        slot: u32,
        dest: u32,
    ) -> Result {
        params.extend([ValType::I32; 2]);
        let signature = self.emitter.module.signature(&params, &[ValType::I32]);
        let point = self.wait_args(dest);
        self.ins()
            .local_get(slot)
            .return_call_indirect(0, signature);
        self.resume(point)
    }

    pub(super) fn park_machine(&mut self) -> Result {
        let next = self.point();
        self.put_word(offset::FRAME_RESUME_POINT, next.number);
        self.ins().return_();
        self.resume(next)
    }

    pub(super) fn state_call(&mut self, call: &Call, dest: u32) -> Result {
        #[cfg(feature = "probes")]
        if let Some(repr) = self.probe(call)? {
            self.save(dest, repr);
            return Ok(());
        }
        match &call.callee {
            Callee::Function(target) => {
                self.state_invoke(*target, &call.args, &call.evidence, dest, &call.on_failure)
            }
            Callee::Operation {
                capability,
                operation,
                handler,
            } => {
                self.safe_point()?;
                self.set_clock_site(*capability, call);
                let ops = &self.emitter.program.capabilities[capability.0 as usize].operations;
                let signature = &ops[*operation as usize];
                let record = self.frame_evidence(*handler)?;
                self.ins().local_get(record);
                for arg in &call.args {
                    self.operand(arg)?;
                }
                self.push_evidence(&call.evidence)?;
                let slot = self.new_local(ValType::I32);
                self.ins()
                    .local_get(record)
                    .i32_load(mem(offset::HANDLER_OPERATIONS))
                    .i32_const(*operation as i32)
                    .i32_add()
                    .local_set(slot);
                if self
                    .emitter
                    .host
                    .waiting
                    .contains(&(*capability, *operation))
                {
                    let params = self.emitter.operation_params(signature);
                    self.wait_indirect(params, slot, dest)?;
                } else {
                    let sig = self.emitter.operation_type(signature)?;
                    self.ins().local_get(slot).call_indirect(0, sig);
                    self.save(dest, self.emitter.layouts.repr(call.result));
                    if !signature.fails.is_empty() {
                        self.ins().local_set(CODE);
                    }
                }
                self.state_routes(&call.on_failure)
            }
            Callee::Closure(operand) if !call.suspends => {
                if let Some(repr) = self.closure_call(call, operand)? {
                    self.save(dest, repr);
                }
                Ok(())
            }
            Callee::Closure(operand) => {
                let tero_core::Operand::Local { local, .. } = operand else {
                    return Err(self.unsupported("a non-local closure"));
                };
                let ty = self.function.locals[local.0 as usize].ty;
                let TypeKind::Function { params, .. } = &self.emitter.program.type_def(ty).kind
                else {
                    return Err(EmitError::Internal("invalid closure type".into()));
                };
                let mut types = vec![ValType::I32];
                for &ty in params {
                    types.extend_from_slice(self.emitter.layouts.repr(ty).wasm());
                }
                let slot = self.new_local(ValType::I32);
                self.operand(operand)?;
                self.ins()
                    .i32_load(mem(offset::CLOSURE_CODE))
                    .i32_const(1)
                    .i32_add()
                    .local_set(slot);
                self.operand(operand)?;
                for arg in &call.args {
                    self.operand(arg)?;
                }
                self.wait_indirect(types, slot, dest)
            }
            Callee::Intrinsic(_) => {
                if let Some(repr) = self.call(call)? {
                    self.save(dest, repr);
                }
                if !call.on_failure.is_empty() {
                    self.ins().local_set(CODE);
                }
                self.state_routes(&call.on_failure)
            }
            Callee::Machine {
                machine,
                operation,
                handler,
            } => {
                self.safe_point()?;
                let awaits = matches!(
                    operation,
                    tero_core::MachineOperation::Wait
                        | tero_core::MachineOperation::Snapshot
                        | tero_core::MachineOperation::Done
                );
                let repr = self.machine_call(
                    call,
                    *machine,
                    *operation,
                    *handler,
                    awaits.then_some((FRAME, dest)),
                )?;
                if *operation == tero_core::MachineOperation::Start {
                    self.save(dest, repr);
                } else if awaits {
                    self.park_machine()?;
                } else {
                    self.ins().local_set(CODE);
                }
                self.state_routes(&call.on_failure)
            }
        }
    }

    pub(super) fn state_invoke(
        &mut self,
        target: FunctionId,
        args: &[tero_core::Operand],
        evidence: &[EvidenceRef],
        dest: u32,
        routes: &[FailRoute],
    ) -> Result {
        let f = self.emitter.program.function(target);
        let entry = self.emitter.functions[target.0 as usize].entry;
        for arg in args {
            self.operand(arg)?;
        }
        self.push_evidence(evidence)?;
        if f.suspends {
            self.wait_for(entry, dest)?;
        } else {
            self.ins().call(entry);
            self.save(dest, self.emitter.layouts.repr(f.result));
            if !f.fails.is_empty() {
                self.ins().local_set(CODE);
            }
        }
        self.state_routes(routes)
    }

    fn state_routes(&mut self, routes: &[FailRoute]) -> Result {
        if routes.is_empty() {
            return Ok(());
        }
        let join = self.point();
        self.ins().local_get(CODE).i32_eqz().if_(BlockType::Empty);
        self.jump(join);
        self.ins().end();
        let regs = self.emitter.globals.registers;
        self.ins()
            .local_get(FRAME)
            .global_get(regs)
            .i32_load(mem(offset::REGISTERS_FAILURE))
            .i32_store(mem(FAILURE));
        let mut cases = vec![];
        for i in 0..routes.len() {
            let case = self.point();
            self.ins()
                .local_get(CODE)
                .i32_const(status::FAILED_BASE + i as i32)
                .i32_eq()
                .if_(BlockType::Empty);
            self.jump(case);
            self.ins().end();
            cases.push(case);
        }
        self.ins().unreachable();
        for (route, case) in routes.iter().zip(cases) {
            self.begin(case)?;
            match &route.action {
                FailAction::Exit(exit) => self.state_failure(route.failure, *exit)?,
                FailAction::Map {
                    mapper,
                    captures,
                    evidence,
                    mapped,
                    exit,
                    ..
                } => {
                    self.closure(*mapper, captures, evidence)?;
                    self.ins().local_get(FRAME).i32_load(mem(FAILURE));
                    let entry = self.emitter.functions[mapper.0 as usize].entry;
                    if self.emitter.program.function(*mapper).suspends {
                        self.wait_for(entry, FAILURE)?;
                    } else {
                        self.ins().call(entry);
                        self.save(FAILURE, Repr::Pointer);
                    }
                    self.state_failure(*mapped, *exit)?;
                }
            }
        }
        self.begin(join)
    }
}
