use tero_abi::{RuntimeImport, VIEW_MAX_LEN, search, trim};
use tero_core::{Call, Operand};
use tero_library::IntrinsicFunction;
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::FunctionEmitter;
use crate::layout::Repr;

use super::CollectionInfo;

impl FunctionEmitter<'_, '_> {
    pub(crate) fn intrinsic_call(
        &mut self,
        call: &Call,
        function: IntrinsicFunction,
    ) -> Result<Option<Repr>, EmitError> {
        use IntrinsicFunction as F;
        let site = self.emitter.site(call.span);
        let args = &call.args;
        match function {
            F::ArrayLength | F::SetSize | F::MapSize => {
                self.operand(&args[0])?;
                self.ins()
                    .i64_const(32)
                    .i64_shr_u()
                    .i64_const(i64::from(VIEW_MAX_LEN))
                    .i64_and();
                Ok(Some(Repr::Int))
            }
            F::ArrayGet => self.array_get(call, site).map(Some),
            F::ArrayRange => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::ArrayRange)?;
                Ok(Some(Repr::View))
            }
            F::ArrayRepeat => self.array_repeat(call, site).map(Some),
            F::ArrayReverse => {
                let (_, _, stride) = self.array_stride(call.result)?;
                self.operand(&args[0])?;
                self.ins().i32_const(stride as i32).i32_const(site);
                self.call_runtime(RuntimeImport::ArrayReverse)?;
                Ok(Some(Repr::View))
            }
            F::ArraySlice => {
                let (_, _, stride) = self.array_stride(call.result)?;
                for arg in args.iter().take(3) {
                    self.operand(arg)?;
                }
                self.ins().i32_const(stride as i32);
                self.call_runtime(RuntimeImport::ArraySlice)?;
                Ok(Some(Repr::View))
            }
            F::StringLength => {
                self.operand(&args[0])?;
                self.call_runtime(RuntimeImport::StringLength)?;
                Ok(Some(Repr::Int))
            }
            F::StringSlice => {
                for arg in args.iter().take(3) {
                    self.operand(arg)?;
                }
                self.call_runtime(RuntimeImport::StringSlice)?;
                Ok(Some(Repr::View))
            }
            F::StringContains | F::StringStartsWith | F::StringEndsWith => {
                let mode = match function {
                    F::StringContains => search::CONTAINS,
                    F::StringStartsWith => search::STARTS_WITH,
                    _ => search::ENDS_WITH,
                };
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().i32_const(mode);
                self.call_runtime(RuntimeImport::StringSearch)?;
                Ok(Some(Repr::Bool))
            }
            F::StringCodePoints => {
                self.operand(&args[0])?;
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::StringCodePoints)?;
                Ok(Some(Repr::View))
            }
            F::StringSplit | F::StringJoin => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().i32_const(site);
                self.call_runtime(if function == F::StringSplit {
                    RuntimeImport::StringSplit
                } else {
                    RuntimeImport::StringJoin
                })?;
                Ok(Some(Repr::View))
            }
            F::StringTrim | F::StringTrimStart | F::StringTrimEnd => {
                let mode = match function {
                    F::StringTrim => trim::BOTH,
                    F::StringTrimStart => trim::START,
                    _ => trim::END,
                };
                self.operand(&args[0])?;
                self.ins().i32_const(mode);
                self.call_runtime(RuntimeImport::StringTrim)?;
                Ok(Some(Repr::View))
            }
            F::StringToUpper | F::StringToLower => {
                self.operand(&args[0])?;
                self.ins()
                    .i32_const(i32::from(function == F::StringToUpper))
                    .i32_const(site);
                self.call_runtime(RuntimeImport::StringCase)?;
                Ok(Some(Repr::View))
            }
            F::StringReplace => {
                for arg in args.iter().take(3) {
                    self.operand(arg)?;
                }
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::StringReplace)?;
                Ok(Some(Repr::View))
            }
            F::StringRepeat => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::StringRepeat)?;
                Ok(Some(Repr::View))
            }
            F::SetContains => {
                let info = self.collection_of(&args[0])?;
                self.find_entry(&args[0], &info, &args[1])?;
                self.ins().i32_const(0).i32_ge_s();
                Ok(Some(Repr::Bool))
            }
            F::SetRemove | F::MapRemove => {
                let info = self.collection_of(&args[0])?;
                let key = self.key_scratch(&args[1], &info)?;
                self.operand(&args[0])?;
                self.static_address(info.kind);
                self.ins().local_get(key);
                self.push_table_index(info.functions.map(|functions| functions.equal_slot));
                self.push_table_index(info.functions.map(|functions| functions.hash_slot));
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::MapRemove)?;
                Ok(Some(Repr::View))
            }
            F::MapGet => self.map_get(call, site).map(Some),
            F::MapEntries => {
                let (entry, _, _) = self.array_stride(call.result)?;
                let ty = self.operand_type(&args[0])?;
                let info = self.emitter.collection(ty, Some(entry), call.span)?;
                self.operand(&args[0])?;
                self.static_address(info.kind);
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::MapEntries)?;
                Ok(Some(Repr::View))
            }
            F::SetToArray => {
                let info = self.collection_of(&args[0])?;
                self.operand(&args[0])?;
                self.static_address(info.kind);
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::SetToArray)?;
                Ok(Some(Repr::View))
            }
            F::NonZeroFrom => self.non_zero_from(call).map(Some),
            _ => Err(EmitError::NotImplemented {
                feature: "this library function",
                span: Some(call.span),
            }),
        }
    }

    fn collection_of(&mut self, operand: &Operand) -> Result<CollectionInfo, EmitError> {
        let ty = self.operand_type(operand)?;
        let span = self.here();
        self.emitter.collection(ty, None, span)
    }

    fn key_scratch(&mut self, key: &Operand, info: &CollectionInfo) -> Result<u32, EmitError> {
        let _ = info;
        let scratch_offset = self.emitter.scratch();
        let scratch = self.new_local(ValType::I32);
        self.static_address(scratch_offset);
        self.ins().local_set(scratch);
        let (repr, values) = self.spill(key)?;
        self.store_value(repr, scratch, 0, &values);
        Ok(scratch)
    }

    fn find_entry(
        &mut self,
        view: &Operand,
        info: &CollectionInfo,
        key: &Operand,
    ) -> Result<(), EmitError> {
        let scratch = self.key_scratch(key, info)?;
        self.operand(view)?;
        self.static_address(info.kind);
        self.ins().local_get(scratch);
        self.push_table_index(info.functions.map(|functions| functions.equal_slot));
        self.push_table_index(info.functions.map(|functions| functions.hash_slot));
        self.call_runtime(RuntimeImport::MapFind)
    }

    fn map_get(&mut self, call: &Call, site: i32) -> Result<Repr, EmitError> {
        let info = self.collection_of(&call.args[0])?;
        let value_type = info
            .value_type
            .ok_or_else(|| EmitError::Internal("Map.get on a set".to_string()))?;
        let value_repr = self.emitter.layouts.repr(value_type);
        let view = self.new_local(ValType::I64);
        let entry = self.new_local(ValType::I32);
        self.operand(&call.args[0])?;
        self.ins().local_set(view);
        let scratch = self.key_scratch(&call.args[1], &info)?;
        self.ins().local_get(view);
        self.static_address(info.kind);
        self.ins().local_get(scratch);
        self.push_table_index(info.functions.map(|functions| functions.equal_slot));
        self.push_table_index(info.functions.map(|functions| functions.hash_slot));
        self.call_runtime(RuntimeImport::MapFind)?;
        self.ins()
            .local_tee(entry)
            .i32_const(0)
            .i32_lt_s()
            .if_(BlockType::Result(ValType::I32));
        self.none_value(call.result)?;
        self.ins().else_();
        let address = self.new_local(ValType::I32);
        self.push_view_address(view);
        self.ins()
            .local_get(entry)
            .i32_const(info.stride as i32)
            .i32_mul()
            .i32_add()
            .local_set(address);
        self.load_value(value_repr, address, info.value_offset);
        let mut payload = Vec::new();
        for &ty in value_repr.wasm().iter().rev() {
            let local = self.new_local(ty);
            self.ins().local_set(local);
            payload.push(local);
        }
        payload.reverse();
        let block = self.some_value(call.result, &payload, site)?;
        self.ins().local_get(block).end();
        Ok(Repr::Pointer)
    }

    fn array_get(&mut self, call: &Call, site: i32) -> Result<Repr, EmitError> {
        let array = self.operand_type(&call.args[0])?;
        let (_, item_repr, stride) = self.array_stride(array)?;
        let view = self.new_local(ValType::I64);
        let index = self.new_local(ValType::I64);
        self.operand(&call.args[0])?;
        self.ins().local_set(view);
        self.operand(&call.args[1])?;
        self.ins().local_set(index);
        self.ins().local_get(index);
        self.push_view_length(view);
        self.ins()
            .i64_extend_i32_u()
            .i64_lt_u()
            .if_(BlockType::Result(ValType::I32));
        let address = self.new_local(ValType::I32);
        self.push_view_address(view);
        self.ins()
            .local_get(index)
            .i32_wrap_i64()
            .i32_const(stride as i32)
            .i32_mul()
            .i32_add()
            .local_set(address);
        self.load_value(item_repr, address, 0);
        let mut payload = Vec::new();
        for &ty in item_repr.wasm().iter().rev() {
            let local = self.new_local(ty);
            self.ins().local_set(local);
            payload.push(local);
        }
        payload.reverse();
        let block = self.some_value(call.result, &payload, site)?;
        self.ins().local_get(block).else_();
        self.none_value(call.result)?;
        self.ins().end();
        Ok(Repr::Pointer)
    }

    fn array_repeat(&mut self, call: &Call, site: i32) -> Result<Repr, EmitError> {
        let (_, item_repr, stride) = self.array_stride(call.result)?;
        let (_, values) = self.spill(&call.args[0])?;
        let count = self.new_local(ValType::I64);
        let view = self.new_local(ValType::I64);
        let address = self.new_local(ValType::I32);
        let index = self.new_local(ValType::I32);
        let span = self.here();
        self.operand(&call.args[1])?;
        self.ins()
            .local_tee(count)
            .i64_const(0)
            .i64_le_s()
            .if_(BlockType::Empty)
            .i64_const(0)
            .local_set(view)
            .else_()
            .local_get(count)
            .i64_const(i64::from(VIEW_MAX_LEN))
            .i64_gt_u()
            .if_(BlockType::Empty);
        self.defect(tero_rules::memory::defect::MEMORY, span)?;
        self.ins()
            .end()
            .i32_const(stride as i32)
            .local_get(count)
            .i32_wrap_i64()
            .i32_const(site);
        self.call_runtime(RuntimeImport::StorageAllocate)?;
        self.ins().local_tee(view).i32_wrap_i64().local_set(address);
        self.ins().i32_const(0).local_set(index);
        self.ins().block(BlockType::Empty).loop_(BlockType::Empty);
        self.ins()
            .local_get(index)
            .local_get(count)
            .i32_wrap_i64()
            .i32_ge_u()
            .br_if(1);
        self.store_value(item_repr, address, 0, &values);
        self.ins()
            .local_get(address)
            .i32_const(stride as i32)
            .i32_add()
            .local_set(address)
            .local_get(index)
            .i32_const(1)
            .i32_add()
            .local_set(index)
            .br(0)
            .end()
            .end()
            .end()
            .local_get(view);
        Ok(Repr::View)
    }

    fn non_zero_from(&mut self, call: &Call) -> Result<Repr, EmitError> {
        let site = self.emitter.site(call.span);
        let (repr, values) = self.spill(&call.args[0])?;
        match repr {
            Repr::Int => {
                self.ins().local_get(values[0]).i64_eqz();
            }
            _ => {
                return Err(EmitError::NotImplemented {
                    feature: "NonZero.from on a number that is not an Int",
                    span: Some(call.span),
                });
            }
        }
        self.ins().if_(BlockType::Result(ValType::I32));
        self.none_value(call.result)?;
        self.ins().else_();
        let block = self.some_value(call.result, &values, site)?;
        self.ins().local_get(block).end();
        Ok(Repr::Pointer)
    }
}
