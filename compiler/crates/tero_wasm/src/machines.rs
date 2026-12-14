use crate::function::{Code, FunctionEmitter, Size};
use crate::layout::{Repr, Shape};
use crate::program::{Emitter, memory_argument};
use crate::{EmitError, LINK_GLOBAL_TABLE_BASE};
use std::mem::offset_of;
use tero_abi::{RuntimeImport, TaskControlBlock, machine::*, offset, status};
use tero_base::Span;
use tero_core::{Call, EvidenceRef, FunctionId, MachineId, MachineOperation, TypeId};
use tero_library::HostCapability;
use wasm_encoder::{BlockType, InstructionSink, ValType};

type Result<T> = std::result::Result<T, EmitError>;

fn mem(at: u32) -> wasm_encoder::MemArg {
    memory_argument(at, 2)
}

fn put(words: &mut [u32], offset: u32, value: u32) {
    words[(offset / 4) as usize] = value;
}

pub fn missing_machine_wait(program: &tero_core::Program) -> bool {
    program.machines.iter().any(|machine| {
        machine.states.iter().any(|state| !state.timers.is_empty())
            && machine.evidence.iter().any(|id| {
                let cap = &program.capabilities[id.0 as usize];
                cap.host == Some(HostCapability::Clock)
                    && !cap.operations.iter().any(|op| op.name == "wait")
                    && program.handlers.iter().any(|h| {
                        h.capability == *id
                            && matches!(h.kind, tero_core::HandlerKind::Defined { .. })
                    })
            })
    })
}

impl Emitter<'_> {
    fn machine_words(&mut self, words: Vec<u32>) -> u32 {
        let bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        self.module.add_static(&bytes, 4)
    }

    fn machine_copy(&mut self, ty: TypeId, span: Span) -> Result<u32> {
        let Some(copy) = self.copy_function(ty, span) else {
            return Ok(0);
        };
        let end = self.module.import_runtime(RuntimeImport::CopyEnd)?;
        let ty = self.module.signature(&[ValType::I32; 2], &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let mut body = Code::default();
        let mut sink = body.sink();
        self.sync_in(&mut sink);
        sink.local_get(1)
            .global_get(self.globals.pool)
            .i32_const(-1)
            .i32_const(0)
            .call(copy)
            .call(end);
        self.sync_out(&mut sink);
        sink.end();
        self.module.define_function(function, body.finish(vec![]))?;
        Ok(1 + self.module.add_table_entry(function))
    }

    fn callback_inputs(&self, sink: &mut InstructionSink<'_>, id: FunctionId, m: u32, input: u32) {
        let f = self.program.function(id);
        for (i, local) in f.params.iter().enumerate() {
            if self.layouts.repr(f.locals[local.0 as usize].ty) == Repr::Empty {
                continue;
            }
            if i == 3 {
                sink.local_get(input);
            } else {
                sink.local_get(m)
                    .i32_load(mem([PARAMETERS, CONTEXT, FIELDS][i]));
            }
        }
        for i in 0..f.evidence.len() as u32 {
            sink.local_get(m)
                .i32_load(mem(SCOPE))
                .i32_load(mem(EVIDENCE + 4 * i));
        }
    }

    fn machine_callback(&mut self, id: FunctionId) -> Result<u32> {
        let ty = self.module.signature(&[ValType::I32; 2], &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let mut body = Code::default();
        let mut sink = body.sink();
        self.sync_in(&mut sink);
        self.callback_inputs(&mut sink, id, 0, 1);
        sink.call(self.functions[id.0 as usize].entry);
        if self.layouts.repr(self.program.function(id).result) == Repr::Empty {
            sink.i32_const(0);
        }
        self.sync_out(&mut sink);
        sink.end();
        self.module.define_function(function, body.finish(vec![]))?;
        Ok(1 + self.module.add_table_entry(function))
    }

    fn machine_worker(&mut self, id: FunctionId) -> Result<u32> {
        let ty = self.module.signature(&[], &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let mut body = Code::default();
        let mut sink = body.sink();
        let (task, frame, code, m) = (0, 1, 2, 3);
        let top = offset_of!(TaskControlBlock, innermost) as u32;
        let resume = offset_of!(TaskControlBlock, resume_code) as u32;
        let result = offset_of!(TaskControlBlock, result_slot) as u32;
        self.sync_in(&mut sink);
        sink.global_get(self.globals.registers)
            .i32_load(mem(offset::REGISTERS_TASK))
            .local_tee(task)
            .i32_load(mem(top))
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(task)
            .i32_load(mem(offset_of!(TaskControlBlock, argument) as u32))
            .i32_load(mem(WORK_INPUT))
            .local_set(m);
        self.callback_inputs(&mut sink, id, m, 0);
        let entry = self.functions[id.0 as usize].entry;
        if self.program.function(id).suspends {
            sink.local_get(task)
                .i32_load(mem(result))
                .i32_const(0)
                .call(entry)
                .local_set(code);
        } else {
            sink.call(entry)
                .local_set(frame)
                .local_get(task)
                .i32_load(mem(result))
                .local_get(frame)
                .i32_store(mem(0))
                .i32_const(status::READY)
                .local_set(code);
        }
        sink.else_()
            .local_get(task)
            .i32_load(mem(resume))
            .local_set(code)
            .local_get(task)
            .i32_const(0)
            .i32_store(mem(resume))
            .end();
        self.resume_frames(&mut sink, task, frame, code);
        self.sync_out(&mut sink);
        sink.local_get(code).end();
        self.module
            .define_function(function, body.finish(vec![ValType::I32; 4]))?;
        Ok(1 + self.module.add_table_entry(function))
    }
    pub(crate) fn machine_description(&mut self, id: MachineId, span: Span) -> Result<u32> {
        if let Some(&addr) = self.machine_tables.get(&id) {
            return Ok(addr);
        }
        let machine = &self.program.machines[id.0 as usize];
        let mut words =
            vec![0; (STATES / 4) as usize + machine.states.len() * (STATE_SIZE / 4) as usize];
        if let Some(initial) = machine.initial {
            put(&mut words, INITIAL, self.machine_callback(initial)?);
        }
        put(&mut words, START, machine.start);
        put(&mut words, COUNT, machine.states.len() as u32);
        for (at, ty) in [
            (COPY_PARAMS, machine.parameters),
            (COPY_CONTEXT, machine.context),
            (COPY_EVENT, machine.event),
            (COPY_REJECTION, machine.rejection),
        ] {
            put(&mut words, at, self.machine_copy(ty, span)?);
        }
        for (index, state) in machine.states.iter().enumerate() {
            let base = STATES + index as u32 * STATE_SIZE;
            if let Some(on) = state.on_event {
                put(&mut words, base + ON, self.machine_callback(on)?);
            }
            let Shape::Record(block) = &self.layouts.get(state.fields).shape else {
                return Err(EmitError::Internal(
                    "machine fields are not a record".into(),
                ));
            };
            if block.size != 0 {
                put(
                    &mut words,
                    base + COPY_FIELDS,
                    self.machine_copy(state.fields, span)?,
                );
            }
            put(&mut words, base + FINAL, u32::from(state.is_final));
            let start = words.len() as u32 * 4;
            put(&mut words, base + JOBS, start);
            put(
                &mut words,
                base + JOB_COUNT,
                state.timers.len() as u32 + u32::from(state.work.is_some()),
            );
            if let Some(work) = &state.work {
                let f = self.program.function(work.start);
                let mut job = [0; (JOB_SIZE / 4) as usize];
                put(&mut job, BEGIN, self.machine_worker(work.start)?);
                put(&mut job, COMPLETE, self.machine_callback(work.outcome)?);
                put(&mut job, COPY_RESULT, self.machine_copy(f.result, f.span)?);
                put(&mut job, SITE, self.site(f.span) as u32);
                words.extend(job);
            }
            for timer in &state.timers {
                let mut job = [0; (JOB_SIZE / 4) as usize];
                let clock = machine
                    .evidence
                    .iter()
                    .position(|id| {
                        self.program.capabilities[id.0 as usize].host == Some(HostCapability::Clock)
                    })
                    .ok_or_else(|| {
                        EmitError::Internal("missing [machines.after.clock] evidence".into())
                    })?;
                let capability = &self.program.capabilities[machine.evidence[clock].0 as usize];
                if let Some(wait) = capability
                    .operations
                    .iter()
                    .position(|op| op.name == "wait")
                {
                    put(
                        &mut job,
                        BEGIN,
                        1 + self.worker(Repr::Pointer, Some(wait as i32))?,
                    );
                }
                put(&mut job, CLOCK, clock as u32);
                put(&mut job, DURATION, self.machine_callback(timer.duration)?);
                put(&mut job, COMPLETE, self.machine_callback(timer.outcome)?);
                put(
                    &mut job,
                    SITE,
                    self.site(self.program.function(timer.duration).span) as u32,
                );
                words.extend(job);
            }
        }
        let addr = self.machine_words(words);
        self.machine_tables.insert(id, addr);
        Ok(addr)
    }

    fn snapshot_layout(&mut self, id: MachineId, ty: TypeId) -> Result<u32> {
        if let Some(&addr) = self.snapshot_tables.get(&id) {
            return Ok(addr);
        }
        let Shape::Record(snapshot) = &self.layouts.get(ty).shape else {
            return Err(EmitError::Internal(
                "expected [machines.snapshot.form]".into(),
            ));
        };
        let states = snapshot.fields[0].ty;
        let mut plan = vec![0];
        if self.layouts.repr(states) == Repr::Pointer {
            let Shape::Sum { variants } = &self.layouts.get(states).shape else {
                return Err(EmitError::Internal(
                    "expected machine state variants".into(),
                ));
            };
            plan.resize(1 + variants.len(), 0);
            plan[0] = 1;
            for (i, (variant, state)) in variants
                .iter()
                .zip(&self.program.machines[id.0 as usize].states)
                .enumerate()
            {
                let Shape::Record(fields) = &self.layouts.get(state.fields).shape else {
                    return Err(EmitError::Internal("expected machine fields".into()));
                };
                plan[i + 1] = plan.len() as u32 * 4;
                plan.extend([variant.size, fields.fields.len() as u32]);
                for (src, dst) in fields.fields.iter().zip(&variant.fields) {
                    plan.extend([src.offset, dst.offset, src.repr.slot().size]);
                }
            }
        }
        let addr = self.machine_words(plan);
        self.snapshot_tables.insert(id, addr);
        Ok(addr)
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn open_machine(&mut self, id: MachineId, with: &tero_core::With) -> Result<u32> {
        let table = self.emitter.machine_description(id, with.span)?;
        let size = (EVIDENCE + 4 * with.evidence.len() as u32).next_multiple_of(8);
        let site = self.emitter.site(with.span);
        let record = self.allocate(Size::Constant(size), site)?;
        self.ins()
            .local_get(record)
            .global_get(LINK_GLOBAL_TABLE_BASE)
            .i32_store(mem(TABLE))
            .local_get(record);
        self.static_address(table);
        self.ins().i32_store(mem(DESCRIPTION));
        for (i, &source) in with.evidence.iter().enumerate() {
            let evidence = self.evidence_local(source)?;
            self.ins()
                .local_get(record)
                .local_get(evidence)
                .i32_store(mem(EVIDENCE + i as u32 * 4));
        }
        self.ins().local_get(record);
        self.call_runtime(RuntimeImport::MachineOpen)?;
        Ok(record)
    }

    pub(crate) fn machine_call(
        &mut self,
        call: &Call,
        id: MachineId,
        op: MachineOperation,
        handler: EvidenceRef,
        dest: Option<(u32, u32)>,
    ) -> Result<Repr> {
        let site = self.emitter.site(call.span);
        let scope = self.evidence_local(handler)?;
        let machine = &self.emitter.program.machines[id.0 as usize];
        if op == MachineOperation::Start {
            self.ins().local_get(scope);
            self.record(machine.parameters, &call.args)?;
            self.ins().i32_const(site);
            self.call_runtime(RuntimeImport::MachineStart)?;
            return Ok(Repr::Address);
        }
        let operation = match op {
            MachineOperation::Send => SEND,
            MachineOperation::Wait => WAIT,
            MachineOperation::Snapshot => SNAPSHOT,
            MachineOperation::Done => DONE,
            MachineOperation::Start => {
                return Err(EmitError::Internal("invalid machine request".into()));
            }
        };
        self.ins().local_get(scope);
        self.operand(&call.args[0])?;
        self.ins().i32_const(operation as i32);
        if operation <= WAIT {
            self.operand(&call.args[1])?;
        } else {
            self.ins().i32_const(0);
        }
        if let Some((frame, at)) = dest {
            self.ins().local_get(frame).i32_const(at as i32).i32_add();
            let layout = self.emitter.snapshot_layout(id, call.result)?;
            self.static_address(layout);
        } else {
            self.ins().i32_const(0).i32_const(0);
        }
        let ended = call
            .on_failure
            .iter()
            .position(|r| r.failure != machine.rejection)
            .unwrap_or(0);
        self.ins()
            .i32_const(status::FAILED_BASE + ended as i32)
            .i32_const(site);
        self.call_runtime(RuntimeImport::MachineAsk)?;
        Ok(Repr::Empty)
    }
}
