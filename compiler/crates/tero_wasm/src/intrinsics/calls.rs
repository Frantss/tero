use tero_abi::{HostImport, RuntimeImport, TimeOp, VIEW_MAX_LEN, search, trim};
use tero_core::{Call, Operand};
use tero_library::IntrinsicFunction;
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::expect::Check;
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
            F::NeverUnreachable => {
                let reason = self.new_local(ValType::I64);
                self.operand(&args[0])?;
                self.ins().local_set(reason);
                let defect = self
                    .emitter
                    .module
                    .import_host(HostImport::ExplicitDefect)?;
                let rule = self
                    .emitter
                    .module
                    .link
                    .rule(tero_rules::memory::defect::EXPLICIT);
                self.ins().i32_const(rule).i32_const(site);
                self.push_view_address(reason);
                self.push_view_length(reason);
                self.ins().call(defect).unreachable();
                Ok(None)
            }
            F::ArrayLength | F::SetSize | F::MapSize => {
                self.operand(&args[0])?;
                self.ins()
                    .i64_const(32)
                    .i64_shr_u()
                    .i64_const(i64::from(VIEW_MAX_LEN))
                    .i64_and();
                Ok(Some(Repr::Int))
            }
            F::ExpectEqual => self.expect_check(call, Check::Equal),
            F::ExpectNotEqual => self.expect_check(call, Check::NotEqual),
            F::ExpectAtMost => self.expect_check(call, Check::AtMost),
            F::ExpectAtLeast => self.expect_check(call, Check::AtLeast),
            F::ExpectLiteral => self.expect_literal(call).map(Some),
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
            F::DurationCompare => self.duration_order(call),
            F::InstantFrom => self.time_call(call, TimeOp::InstantFrom, site),
            F::ZonedDateTimeFrom => self.time_call(call, TimeOp::ZonedDateTimeFrom, site),
            F::DateTimeFrom => self.time_call(call, TimeOp::DateTimeFrom, site),
            F::DateFrom => self.time_call(call, TimeOp::DateFrom, site),
            F::TimeFrom => self.time_call(call, TimeOp::TimeFrom, site),
            F::DurationFrom => self.time_call(call, TimeOp::DurationFrom, site),
            F::TimeZoneFrom => self.time_call(call, TimeOp::TimeZoneFrom, site),
            F::YearMonthFrom => self.time_call(call, TimeOp::YearMonthFrom, site),
            F::MonthDayFrom => self.time_call(call, TimeOp::MonthDayFrom, site),
            F::DurationYears => self.time_call(call, TimeOp::DurationYears, site),
            F::DurationMonths => self.time_call(call, TimeOp::DurationMonths, site),
            F::DurationWeeks => self.time_call(call, TimeOp::DurationWeeks, site),
            F::DurationDays => self.time_call(call, TimeOp::DurationDays, site),
            F::DurationHours => self.time_call(call, TimeOp::DurationHours, site),
            F::DurationMinutes => self.time_call(call, TimeOp::DurationMinutes, site),
            F::DurationSeconds => self.time_call(call, TimeOp::DurationSeconds, site),
            F::DurationMilliseconds => self.time_call(call, TimeOp::DurationMilliseconds, site),
            F::DurationMicroseconds => self.time_call(call, TimeOp::DurationMicroseconds, site),
            F::DurationNanoseconds => self.time_call(call, TimeOp::DurationNanoseconds, site),
            F::DurationAdd => self.time_call(call, TimeOp::DurationAdd, site),
            F::DurationSubtract => self.time_call(call, TimeOp::DurationSubtract, site),
            F::DurationNegated => self.time_call(call, TimeOp::DurationNegated, site),
            F::DurationAbs => self.time_call(call, TimeOp::DurationAbs, site),
            F::DateAdd => self.time_call(call, TimeOp::DateAdd, site),
            F::DateSubtract => self.time_call(call, TimeOp::DateSubtract, site),
            F::DateUntil => self.time_call(call, TimeOp::DateUntil, site),
            F::DateSince => self.time_call(call, TimeOp::DateSince, site),
            F::DateToDateTime => self.time_call(call, TimeOp::DateToDateTime, site),
            F::DateToZonedDateTime => self.time_call(call, TimeOp::DateToZonedDateTime, site),
            F::DateToYearMonth => self.time_call(call, TimeOp::DateToYearMonth, site),
            F::DateToMonthDay => self.time_call(call, TimeOp::DateToMonthDay, site),
            F::TimeAdd => self.time_call(call, TimeOp::TimeAdd, site),
            F::TimeSubtract => self.time_call(call, TimeOp::TimeSubtract, site),
            F::TimeUntil => self.time_call(call, TimeOp::TimeUntil, site),
            F::TimeSince => self.time_call(call, TimeOp::TimeSince, site),
            F::DateTimeAdd => self.time_call(call, TimeOp::DateTimeAdd, site),
            F::DateTimeSubtract => self.time_call(call, TimeOp::DateTimeSubtract, site),
            F::DateTimeUntil => self.time_call(call, TimeOp::DateTimeUntil, site),
            F::DateTimeSince => self.time_call(call, TimeOp::DateTimeSince, site),
            F::DateTimeToZonedDateTime => {
                self.time_call(call, TimeOp::DateTimeToZonedDateTime, site)
            }
            F::DateTimeToDate => self.time_call(call, TimeOp::DateTimeToDate, site),
            F::DateTimeToTime => self.time_call(call, TimeOp::DateTimeToTime, site),
            F::ZonedDateTimeAdd => self.time_call(call, TimeOp::ZonedDateTimeAdd, site),
            F::ZonedDateTimeSubtract => self.time_call(call, TimeOp::ZonedDateTimeSubtract, site),
            F::ZonedDateTimeUntil => self.time_call(call, TimeOp::ZonedDateTimeUntil, site),
            F::ZonedDateTimeSince => self.time_call(call, TimeOp::ZonedDateTimeSince, site),
            F::ZonedDateTimeToInstant => self.time_call(call, TimeOp::ZonedDateTimeToInstant, site),
            F::ZonedDateTimeToDate => self.time_call(call, TimeOp::ZonedDateTimeToDate, site),
            F::ZonedDateTimeToDateTime => {
                self.time_call(call, TimeOp::ZonedDateTimeToDateTime, site)
            }
            F::ZonedDateTimeToTime => self.time_call(call, TimeOp::ZonedDateTimeToTime, site),
            F::ZonedDateTimeWithTimeZone => {
                self.time_call(call, TimeOp::ZonedDateTimeWithTimeZone, site)
            }
            F::ZonedDateTimeStartOfDay => {
                self.time_call(call, TimeOp::ZonedDateTimeStartOfDay, site)
            }
            F::InstantAdd => self.time_call(call, TimeOp::InstantAdd, site),
            F::InstantSubtract => self.time_call(call, TimeOp::InstantSubtract, site),
            F::InstantUntil => self.time_call(call, TimeOp::InstantUntil, site),
            F::InstantSince => self.time_call(call, TimeOp::InstantSince, site),
            F::InstantToZonedDateTime => self.time_call(call, TimeOp::InstantToZonedDateTime, site),
            F::InstantFromEpochMilliseconds => {
                self.time_call(call, TimeOp::InstantFromEpochMilliseconds, site)
            }
            F::YearMonthAdd => self.time_call(call, TimeOp::YearMonthAdd, site),
            F::YearMonthSubtract => self.time_call(call, TimeOp::YearMonthSubtract, site),
            F::YearMonthUntil => self.time_call(call, TimeOp::YearMonthUntil, site),
            F::YearMonthSince => self.time_call(call, TimeOp::YearMonthSince, site),
            F::YearMonthToDate => self.time_call(call, TimeOp::YearMonthToDate, site),
            F::MonthDayToDate => self.time_call(call, TimeOp::MonthDayToDate, site),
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
