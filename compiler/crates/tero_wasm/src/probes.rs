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
        let span = self.span;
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
            "probe_roundtrip" => self.probe_roundtrip(call, ty).map(Some),
            "probe_storage_address" => {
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
        let span = self.span;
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
