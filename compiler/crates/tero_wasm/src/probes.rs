use tero_abi::NO_SITE;
use tero_core::{Call, Callee};
use wasm_encoder::ValType;

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::Repr;

impl FunctionEmitter<'_, '_> {
    pub(crate) fn probe(&mut self, call: &Call) -> Result<Option<Repr>, EmitError> {
        let Callee::Function(id) = &call.callee else {
            return Ok(None);
        };
        let program = self.emitter.program;
        let function = program.function(*id);
        match function.name.as_str() {
            "probe_state_steps" => {
                let steps = self
                    .emitter
                    .state_steps
                    .ok_or_else(|| self.unsupported("missing state step counter"))?;
                self.ins().global_get(steps).i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            "probe_begin" | "probe_live" | "probe_peak" => {
                let sp = self.emitter.globals.sp;
                let op = match function.name.as_str() {
                    "probe_begin" => 1,
                    "probe_live" => 2,
                    _ => 0,
                };
                self.ins().global_get(sp).i32_const(op);
                self.call_runtime(tero_abi::RuntimeImport::FramePeak)?;
                self.ins().i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            name if name.starts_with("probe_parameter_") => {
                let index = name
                    .trim_start_matches("probe_parameter_")
                    .parse::<usize>()
                    .map_err(|_| self.unsupported("invalid parameter probe"))?;
                let param = self
                    .function
                    .params
                    .get(index)
                    .ok_or_else(|| self.unsupported("missing probe parameter"))?;
                let ty = self.function.locals[param.0 as usize].ty;
                let value = self.local_map[param.0 as usize];
                if self.machine.active {
                    self.ins().local_get(0);
                    self.load_top(self.emitter.layouts.repr(ty), value);
                } else {
                    self.ins().local_get(value);
                }
                if self.emitter.layouts.repr(ty) == Repr::View {
                    self.ins().i32_wrap_i64();
                }
                self.ins().i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            "probe_mapper_count" => {
                let head = self.new_local(ValType::I32);
                let count = self.new_local(ValType::I32);
                let regs = self.emitter.globals.registers;
                self.ins()
                    .global_get(regs)
                    .i32_load(crate::program::memory_argument(
                        tero_abi::offset::REGISTERS_MAPPERS,
                        2,
                    ))
                    .local_set(head)
                    .i32_const(0)
                    .local_set(count)
                    .block(wasm_encoder::BlockType::Empty)
                    .loop_(wasm_encoder::BlockType::Empty)
                    .local_get(head)
                    .i32_eqz()
                    .br_if(1)
                    .local_get(count)
                    .i32_const(1)
                    .i32_add()
                    .local_set(count)
                    .local_get(head)
                    .i32_load(crate::program::memory_argument(
                        std::mem::offset_of!(tero_abi::MapperFrame, previous) as u32,
                        2,
                    ))
                    .local_set(head)
                    .br(0)
                    .end()
                    .end()
                    .local_get(count)
                    .i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            "probe_mapper_head" => {
                let regs = self.emitter.globals.registers;
                self.ins()
                    .global_get(regs)
                    .i32_load(crate::program::memory_argument(
                        tero_abi::offset::REGISTERS_MAPPERS,
                        2,
                    ))
                    .i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            "probe_stack_top" => {
                let sp = self.emitter.globals.sp;
                self.ins().global_get(sp).i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            "probe_frame_mark" => {
                let mark = self.mark_local();
                self.ins().local_get(mark).i64_extend_i32_u();
                return Ok(Some(Repr::Int));
            }
            _ => {}
        }
        let Some(&first_param) = function.params.first() else {
            return Ok(None);
        };
        let ty = function.locals[first_param.0 as usize].ty;
        let span = self.here();
        match function.name.as_str() {
            "probe_literal" => {
                let literal = self.emitter.literal_text_function(ty, span);
                self.push_arguments(call)?;
                self.ins().call(literal);
                Ok(Some(Repr::View))
            }
            "probe_hash_equal" => {
                let hash = self.emitter.hash_function(ty, span);
                for argument in &call.args {
                    self.operand(argument)?;
                    self.ins().i64_const(7).call(hash);
                }
                self.ins().i64_eq();
                Ok(Some(Repr::Bool))
            }
            "probe_compare" => {
                let compare = self.emitter.compare_function(ty, span);
                self.push_arguments(call)?;
                self.ins().call(compare).i64_extend_i32_s();
                Ok(Some(Repr::Int))
            }
            "probe_relocate" => {
                self.push_arguments(call)?;
                if let Some(relocate) = self.emitter.relocate_function(ty, span) {
                    let pool = self.emitter.globals.pool;
                    self.ins()
                        .global_get(pool)
                        .i32_const(-1)
                        .i32_const(0)
                        .call(relocate);
                }
                Ok(Some(self.emitter.layouts.repr(ty)))
            }
            "probe_roundtrip" => self.probe_roundtrip(call, ty).map(Some),
            name if name.starts_with("probe_storage_address") => {
                self.push_arguments(call)?;
                match self.emitter.layouts.repr(ty) {
                    Repr::Pointer => {}
                    Repr::View => {
                        self.ins().i32_wrap_i64();
                    }
                    _ => return Err(self.unsupported("a root probe without a block or storage")),
                }
                self.ins().i64_extend_i32_u();
                Ok(Some(Repr::Int))
            }
            _ => Ok(None),
        }
    }

    fn push_arguments(&mut self, call: &Call) -> Result<(), EmitError> {
        for argument in &call.args {
            self.operand(argument)?;
        }
        Ok(())
    }

    fn probe_roundtrip(&mut self, call: &Call, ty: tero_core::TypeId) -> Result<Repr, EmitError> {
        let span = self.here();
        let repr = self.emitter.layouts.repr(ty);
        let (Some(copy), Some(relocate)) = (
            self.emitter.copy_function(ty, span),
            self.emitter.relocate_function(ty, span),
        ) else {
            self.push_arguments(call)?;
            return Ok(repr);
        };
        let sp = self.emitter.globals.sp;
        let value = self.new_local(repr.wasm()[0]);
        let copied = self.new_local(repr.wasm()[0]);
        let moved = self.new_local(repr.wasm()[0]);
        let start = self.new_local(ValType::I32);
        let end = self.new_local(ValType::I32);
        let size = self.new_local(ValType::I32);
        let clear = self
            .emitter
            .module
            .import_runtime(tero_abi::RuntimeImport::CopyEnd)?;
        self.push_arguments(call)?;
        self.ins()
            .local_set(value)
            .global_get(sp)
            .local_set(start)
            .local_get(value)
            .i32_const(0)
            .i32_const(-1)
            .i32_const(0)
            .call(copy)
            .call(clear)
            .local_set(copied)
            .global_get(sp)
            .local_tee(end)
            .local_get(start)
            .i32_sub()
            .local_set(size);
        let destination = self.allocate(Size::Local(size), NO_SITE)?;
        self.ins()
            .local_get(destination)
            .local_get(start)
            .local_get(size)
            .memory_copy(0, 0)
            .local_get(copied)
            .local_get(start)
            .local_get(end)
            .local_get(destination)
            .local_get(start)
            .i32_sub()
            .call(relocate)
            .local_set(moved)
            .local_get(start)
            .i32_const(0)
            .local_get(size)
            .memory_fill(0)
            .local_get(moved);
        Ok(repr)
    }
}

impl crate::program::Emitter<'_> {
    pub(crate) fn cancel_probe(
        &mut self,
        sink: &mut wasm_encoder::InstructionSink<'_>,
        code: u32,
    ) -> Result<(), EmitError> {
        use crate::function::Code;
        use tero_abi::status;
        use wasm_encoder::BlockType;
        let cancel =
            self.module
                .add_global(ValType::I32, true, &wasm_encoder::ConstExpr::i32_const(0));
        let request = self.module.signature(&[], &[]);
        let index = self.module.declare_function(request);
        let mut body = Code::default();
        body.sink().i32_const(1).global_set(cancel).end();
        self.module
            .define_function(index, body.finish(Vec::new()))?;
        self.module.export_function("probe_cancel", index);
        sink.global_get(cancel)
            .if_(BlockType::Empty)
            .i32_const(0)
            .global_set(cancel)
            .i32_const(status::CANCELLED)
            .local_set(code)
            .end();
        Ok(())
    }
}
