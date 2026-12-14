use super::*;
use crate::LINK_GLOBAL_TABLE_BASE;
use crate::intrinsics::load_slot;
use std::mem::offset_of;
use tero_abi::{RuntimeImport, TaskControlBlock, status};
use wasm_encoder::{BlockType, InstructionSink};

const ARG: u32 = offset_of!(TaskControlBlock, argument) as u32;
const CALLBACK: u32 = offset_of!(TaskControlBlock, callback) as u32;
const DEST: u32 = offset_of!(TaskControlBlock, destination) as u32;
const RESULT: u32 = offset_of!(TaskControlBlock, result_slot) as u32;
const TOP: u32 = offset_of!(TaskControlBlock, innermost) as u32;
const RESUME: u32 = offset_of!(TaskControlBlock, resume_code) as u32;

type Result<T> = std::result::Result<T, EmitError>;

fn mem(at: u32) -> wasm_encoder::MemArg {
    memory_argument(at, 2)
}

fn table(sink: &mut InstructionSink<'_>, slot: u32) {
    sink.global_get(LINK_GLOBAL_TABLE_BASE)
        .i32_const(slot as i32)
        .i32_add();
}

impl Emitter<'_> {
    pub(super) fn task_operation(
        &mut self,
        sig: &OperationSig,
        span: tero_base::Span,
    ) -> Result<u32> {
        match (sig.declaration_index, sig.name.as_str()) {
            (0, "all") | (1, "first") => self.group_operation(sig, span),
            (2, "within") => self.within_operation(sig),
            _ => Err(EmitError::Internal(format!(
                "unknown Tasks operation {}",
                sig.name
            ))),
        }
    }

    fn group_operation(&mut self, sig: &OperationSig, span: tero_base::Span) -> Result<u32> {
        let first = sig.name == "first";
        let Shape::Array {
            item,
            stride: input,
        } = self.layouts.get(sig.params[0]).shape
        else {
            return Err(EmitError::Internal("missing Tasks items".into()));
        };
        let TypeKind::Function { result, .. } = self.program.type_def(sig.params[2]).kind else {
            return Err(EmitError::Internal("missing Tasks callback".into()));
        };
        let mut output = self.layouts.repr(result).slot().size;
        let mut error = None;
        if first {
            let Shape::Sum { variants } = &self.layouts.get(result).shape else {
                return Err(EmitError::Internal("expected Result".into()));
            };
            let err = self.variant_named(result, "Err")?;
            let payload = variants[err as usize].fields[0].clone();
            output = payload.repr.slot().size;
            error = Some(payload);
        }
        let entry = self.worker(self.layouts.repr(item), None)?;
        let copy = self.copy_result(result, error, span)?;
        let mut params = self.operation_params(sig);
        params.extend([ValType::I32; 2]);
        let ty = self.module.signature(&params, &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let group = self.module.import_runtime(RuntimeImport::TaskGroup)?;
        let site = self.clock_site();
        let mut code = Code::default();
        let mut sink = code.sink();
        self.sync_out(&mut sink);
        sink.local_get(1).local_get(2).local_get(3);
        table(&mut sink, entry);
        table(&mut sink, copy);
        sink.i32_const(input as i32)
            .i32_const(output as i32)
            .i32_const(i32::from(first))
            .local_get(4)
            .global_get(site)
            .call(group);
        self.sync_in(&mut sink);
        sink.end();
        self.module.define_function(function, code.finish(vec![]))?;
        Ok(function)
    }

    pub(crate) fn worker(&mut self, item: Repr, wait: Option<i32>) -> Result<u32> {
        let mut params = vec![ValType::I32];
        params.extend_from_slice(item.wasm());
        params.extend([ValType::I32; 2]);
        let sig = self.module.signature(&params, &[ValType::I32]);
        let ty = self.module.signature(&[], &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let (task, frame, code, arg) = (0, 1, 2, 3);
        let mut body = Code::default();
        let mut sink = body.sink();
        self.sync_in(&mut sink);
        sink.global_get(self.globals.registers)
            .i32_load(mem(offset::REGISTERS_TASK))
            .local_tee(task)
            .i32_load(mem(TOP))
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(task)
            .i32_load(mem(ARG))
            .local_set(arg)
            .local_get(task)
            .i32_load(mem(CALLBACK));
        load_slot(&mut sink, item, arg);
        sink.local_get(task)
            .i32_load(mem(RESULT))
            .i32_const(0)
            .local_get(task)
            .i32_load(mem(CALLBACK))
            .i32_load(mem(if wait.is_some() {
                offset::HANDLER_OPERATIONS
            } else {
                offset::CLOSURE_CODE
            }))
            .i32_const(wait.unwrap_or(1))
            .i32_add()
            .call_indirect(0, sig)
            .local_set(code)
            .else_()
            .local_get(task)
            .i32_load(mem(RESUME))
            .local_set(code)
            .local_get(task)
            .i32_const(0)
            .i32_store(mem(RESUME))
            .end();
        self.resume_frames(&mut sink, task, frame, code);
        self.sync_out(&mut sink);
        sink.local_get(code).end();
        self.module
            .define_function(function, body.finish(vec![ValType::I32; 4]))?;
        Ok(self.module.add_table_entry(function))
    }

    fn copy_result(
        &mut self,
        result: TypeId,
        error: Option<crate::layout::FieldLayout>,
        span: tero_base::Span,
    ) -> Result<u32> {
        let ty = self.module.signature(&[], &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let mut body = Code::default();
        let mut sink = body.sink();
        self.sync_in(&mut sink);
        sink.global_get(self.globals.registers)
            .i32_load(mem(offset::REGISTERS_TASK))
            .local_tee(0)
            .i32_load(mem(RESULT))
            .local_set(1)
            .local_get(0)
            .i32_load(mem(DEST))
            .local_set(2);
        if let Some(payload) = error {
            sink.local_get(1)
                .i32_load(mem(0))
                .i32_load(mem(0))
                .if_(BlockType::Empty)
                .local_get(1)
                .i32_load(mem(0))
                .i32_const(payload.offset as i32)
                .i32_add()
                .local_set(1);
            self.copy_slot(&mut sink, payload.ty, span)?;
            sink.else_();
            self.copy_slot(&mut sink, result, span)?;
            sink.end();
        } else {
            self.copy_slot(&mut sink, result, span)?;
        }
        self.sync_out(&mut sink);
        sink.i32_const(status::READY).end();
        self.module
            .define_function(function, body.finish(vec![ValType::I32; 3]))?;
        Ok(self.module.add_table_entry(function))
    }

    fn copy_slot(
        &mut self,
        sink: &mut InstructionSink<'_>,
        ty: TypeId,
        span: tero_base::Span,
    ) -> Result<()> {
        let repr = self.layouts.repr(ty);
        if let Some(copy) = self.copy_function(ty, span) {
            let end = self.module.import_runtime(RuntimeImport::CopyEnd)?;
            sink.local_get(2);
            load_slot(sink, repr, 1);
            sink.global_get(self.globals.pool)
                .i32_const(-1)
                .i32_const(0)
                .call(copy);
            if repr == Repr::Pointer {
                sink.i32_store(mem(0));
            } else {
                sink.i64_store(memory_argument(0, 3));
            }
            sink.call(end);
        } else {
            sink.local_get(2)
                .local_get(1)
                .i32_const(repr.slot().size as i32)
                .memory_copy(0, 0);
        }
        Ok(())
    }

    pub(super) fn clock_deadline_slot(
        &mut self,
        cap: CapabilityId,
        defined: bool,
        span: tero_base::Span,
    ) -> Result<()> {
        if !self.host.deadlines
            || self.program.capabilities[cap.0 as usize].host != Some(HostCapability::Clock)
        {
            return Ok(());
        }
        let begin = self.module.import_runtime(RuntimeImport::Within)?;
        let signature = self.module.signature(&[ValType::I32; 6], &[ValType::I32]);
        let function = self.module.declare_function(signature);
        self.module.add_table_entry(function);
        let mut code = Code::default();
        let mut sink = code.sink();
        sink.local_get(0)
            .local_get(1)
            .local_get(2)
            .local_get(3)
            .local_get(4)
            .call(begin);
        if defined {
            let wait = self.program.capabilities[cap.0 as usize]
                .operations
                .iter()
                .position(|op| op.name == "wait")
                .ok_or(EmitError::NotImplemented {
                    feature: "[tasks.within.clock] a Clock without a lowered wait slot",
                    span: Some(span),
                })?;
            let worker = self.worker(Repr::Pointer, Some(wait as i32))?;
            let watch = self.module.import_runtime(RuntimeImport::ClockWatch)?;
            sink.local_tee(6).local_get(5);
            table(&mut sink, worker);
            sink.call(watch).local_get(6);
        }
        sink.end();
        self.module
            .define_function(function, code.finish(vec![ValType::I32]))?;
        Ok(())
    }
    fn within_operation(&mut self, sig: &OperationSig) -> Result<u32> {
        let resume = self.module.signature(&[ValType::I32; 3], &[ValType::I32]);
        let end = self.module.import_runtime(RuntimeImport::WithinEnd)?;
        let body = self.module.declare_function(resume);
        let mut finish = Code::default();
        let mut sink = finish.sink();
        self.sync_out(&mut sink);
        sink.local_get(0).local_get(2).call(end);
        self.sync_in(&mut sink);
        sink.end();
        self.module.define_function(body, finish.finish(vec![]))?;
        let slot = self.module.add_table_entry(body);

        let mut params = self.operation_params(sig);
        params.extend([ValType::I32; 2]);
        let ty = self.module.signature(&params, &[ValType::I32]);
        let function = self.module.declare_function(ty);
        let clock = sig
            .implicit_evidence
            .first()
            .ok_or_else(|| EmitError::Internal("Tasks.within requires Clock evidence".into()))?;
        let arm_slot = self.program.capabilities[clock.0 as usize].operations.len() as i32;
        let arm = self.module.signature(&[ValType::I32; 6], &[ValType::I32]);
        let site = self.clock_site();
        let mut code = Code::default();
        let mut sink = code.sink();
        self.sync_out(&mut sink);
        sink.local_get(1).local_get(5);
        table(&mut sink, slot);
        sink.local_get(4)
            .global_get(site)
            .local_get(3)
            .local_get(3)
            .i32_load(mem(offset::HANDLER_OPERATIONS))
            .i32_const(arm_slot)
            .i32_add()
            .call_indirect(0, arm)
            .local_set(6);
        self.sync_in(&mut sink);
        sink.local_get(2)
            .local_get(4)
            .local_get(6)
            .local_get(2)
            .i32_load(mem(offset::CLOSURE_CODE))
            .i32_const(1)
            .i32_add()
            .return_call_indirect(0, resume)
            .end();
        self.module
            .define_function(function, code.finish(vec![ValType::I32]))?;
        Ok(function)
    }
}
