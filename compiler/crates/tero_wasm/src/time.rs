use std::mem::{offset_of, size_of};

use tero_abi::{
    DateRecord, DateTimeRecord, DurationRecord, InstantRecord, MonthDayRecord, TIME_ZONE_NAMED,
    TIME_ZONE_OFFSET, TimeRecord, TimeZoneRecord, YearMonthRecord, ZonedDateTimeRecord, time_kind,
};
use tero_base::TimeValue;
use tero_core::TimeKind;

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::Repr;
use crate::program::memory_argument;

const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const ZONE_AT: u32 = offset_of!(ZonedDateTimeRecord, zone) as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Width {
    Byte,
    Word,
    Signed,
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub offset: u32,
    pub width: Width,
}

const fn field(offset: usize, width: Width) -> Field {
    Field {
        offset: offset as u32,
        width,
    }
}

const DATE_AT: usize = offset_of!(DateTimeRecord, date);
const TIME_AT: usize = offset_of!(DateTimeRecord, time);

const INSTANT: [Field; 2] = [
    field(offset_of!(InstantRecord, seconds), Width::Long),
    field(offset_of!(InstantRecord, nanosecond), Width::Word),
];

const DATE: [Field; 3] = [
    field(offset_of!(DateRecord, year), Width::Signed),
    field(offset_of!(DateRecord, month), Width::Byte),
    field(offset_of!(DateRecord, day), Width::Byte),
];

const TIME: [Field; 4] = [
    field(offset_of!(TimeRecord, hour), Width::Byte),
    field(offset_of!(TimeRecord, minute), Width::Byte),
    field(offset_of!(TimeRecord, second), Width::Byte),
    field(offset_of!(TimeRecord, nanosecond), Width::Word),
];

const DATE_TIME: [Field; 7] = [
    field(DATE_AT + offset_of!(DateRecord, year), Width::Signed),
    field(DATE_AT + offset_of!(DateRecord, month), Width::Byte),
    field(DATE_AT + offset_of!(DateRecord, day), Width::Byte),
    field(TIME_AT + offset_of!(TimeRecord, hour), Width::Byte),
    field(TIME_AT + offset_of!(TimeRecord, minute), Width::Byte),
    field(TIME_AT + offset_of!(TimeRecord, second), Width::Byte),
    field(TIME_AT + offset_of!(TimeRecord, nanosecond), Width::Word),
];

const YEAR_MONTH: [Field; 2] = [
    field(offset_of!(YearMonthRecord, year), Width::Signed),
    field(offset_of!(YearMonthRecord, month), Width::Byte),
];

const MONTH_DAY: [Field; 2] = [
    field(offset_of!(MonthDayRecord, month), Width::Byte),
    field(offset_of!(MonthDayRecord, day), Width::Byte),
];

const DURATION: [Field; 10] = [
    field(offset_of!(DurationRecord, years), Width::Long),
    field(offset_of!(DurationRecord, months), Width::Long),
    field(offset_of!(DurationRecord, weeks), Width::Long),
    field(offset_of!(DurationRecord, days), Width::Long),
    field(offset_of!(DurationRecord, hours), Width::Long),
    field(offset_of!(DurationRecord, minutes), Width::Long),
    field(offset_of!(DurationRecord, seconds), Width::Long),
    field(offset_of!(DurationRecord, milliseconds), Width::Long),
    field(offset_of!(DurationRecord, microseconds), Width::Long),
    field(offset_of!(DurationRecord, nanoseconds), Width::Long),
];

const TIME_ZONE: [Field; 1] = [field(offset_of!(TimeZoneRecord, kind), Width::Word)];

const ZONED_DATE_TIME: [Field; 3] = [
    field(offset_of!(InstantRecord, seconds), Width::Long),
    field(offset_of!(InstantRecord, nanosecond), Width::Word),
    field(
        offset_of!(ZonedDateTimeRecord, zone) + offset_of!(TimeZoneRecord, kind),
        Width::Word,
    ),
];

pub(crate) fn equal_fields(kind: TimeKind) -> &'static [Field] {
    match kind {
        TimeKind::Instant => &INSTANT,
        TimeKind::ZonedDateTime => &ZONED_DATE_TIME,
        TimeKind::DateTime => &DATE_TIME,
        TimeKind::Date => &DATE,
        TimeKind::Time => &TIME,
        TimeKind::YearMonth => &YEAR_MONTH,
        TimeKind::MonthDay => &MONTH_DAY,
        TimeKind::Duration => &DURATION,
        TimeKind::TimeZone => &TIME_ZONE,
    }
}

pub(crate) fn order_fields(kind: TimeKind) -> Option<&'static [Field]> {
    match kind {
        TimeKind::Instant | TimeKind::ZonedDateTime => Some(&INSTANT),
        TimeKind::DateTime => Some(&DATE_TIME),
        TimeKind::Date => Some(&DATE),
        TimeKind::Time => Some(&TIME),
        TimeKind::YearMonth => Some(&YEAR_MONTH),
        TimeKind::MonthDay | TimeKind::TimeZone | TimeKind::Duration => None,
    }
}

pub(crate) fn name_offset(kind: TimeKind) -> Option<u32> {
    match kind {
        TimeKind::ZonedDateTime => Some(ZONE_AT + offset_of!(TimeZoneRecord, name) as u32),
        TimeKind::TimeZone => Some(offset_of!(TimeZoneRecord, name) as u32),
        _ => None,
    }
}

pub(crate) fn block_size(kind: TimeKind) -> u32 {
    (match kind {
        TimeKind::Instant => size_of::<InstantRecord>(),
        TimeKind::ZonedDateTime => size_of::<ZonedDateTimeRecord>(),
        TimeKind::DateTime => size_of::<DateTimeRecord>(),
        TimeKind::Date => size_of::<DateRecord>(),
        TimeKind::Time => size_of::<TimeRecord>(),
        TimeKind::YearMonth => size_of::<YearMonthRecord>(),
        TimeKind::MonthDay => size_of::<MonthDayRecord>(),
        TimeKind::Duration => size_of::<DurationRecord>(),
        TimeKind::TimeZone => size_of::<TimeZoneRecord>(),
    }) as u32
}

pub(crate) fn abi_kind(kind: TimeKind) -> i32 {
    match kind {
        TimeKind::Instant => time_kind::INSTANT,
        TimeKind::ZonedDateTime => time_kind::ZONED_DATE_TIME,
        TimeKind::DateTime => time_kind::DATE_TIME,
        TimeKind::Date => time_kind::DATE,
        TimeKind::Time => time_kind::TIME,
        TimeKind::YearMonth => time_kind::YEAR_MONTH,
        TimeKind::MonthDay => time_kind::MONTH_DAY,
        TimeKind::Duration => time_kind::DURATION,
        TimeKind::TimeZone => time_kind::TIME_ZONE,
    }
}

pub(crate) fn kind_of(value: &TimeValue) -> TimeKind {
    match value {
        TimeValue::Instant { .. } => TimeKind::Instant,
        TimeValue::ZonedDateTime { .. } => TimeKind::ZonedDateTime,
        TimeValue::DateTime(..) => TimeKind::DateTime,
        TimeValue::Date(_) => TimeKind::Date,
        TimeValue::Time(_) => TimeKind::Time,
        TimeValue::YearMonth { .. } => TimeKind::YearMonth,
        TimeValue::MonthDay { .. } => TimeKind::MonthDay,
        TimeValue::Duration(_) => TimeKind::Duration,
        TimeValue::TimeZone(_) => TimeKind::TimeZone,
    }
}

pub(crate) struct TimeBlock {
    pub bytes: Vec<u8>,
    pub name: Option<String>,
}

fn put(bytes: &mut [u8], offset: usize, value: &[u8]) {
    bytes[offset..offset + value.len()].copy_from_slice(value);
}

fn fixed_offset_seconds(name: &str) -> Option<i32> {
    let bytes = name.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = |at: usize| -> Option<i32> {
        let pair = bytes.get(at..at + 2)?;
        pair.iter()
            .all(u8::is_ascii_digit)
            .then(|| i32::from(pair[0] - b'0') * 10 + i32::from(pair[1] - b'0'))
    };
    let hours = digits(1)?;
    if *bytes.get(3)? != b':' {
        return None;
    }
    let minutes = digits(4)?;
    let seconds = match bytes.len() {
        6 => 0,
        9 if bytes[6] == b':' => digits(7)?,
        _ => return None,
    };
    Some(sign * (hours * 3_600 + minutes * 60 + seconds))
}

fn put_zone(bytes: &mut [u8], at: usize, zone: &str, moment_offset: Option<i32>) {
    let fixed = fixed_offset_seconds(zone);
    let kind = if fixed.is_some() {
        TIME_ZONE_OFFSET
    } else {
        TIME_ZONE_NAMED
    };
    put(
        bytes,
        at + offset_of!(TimeZoneRecord, kind),
        &kind.to_le_bytes(),
    );
    let offset = moment_offset.or(fixed).unwrap_or(0);
    put(
        bytes,
        at + offset_of!(TimeZoneRecord, offset_seconds),
        &offset.to_le_bytes(),
    );
}

fn put_instant(bytes: &mut [u8], epoch_nanoseconds: i128) {
    let seconds = epoch_nanoseconds.div_euclid(NANOSECONDS_PER_SECOND) as i64;
    let nanosecond = epoch_nanoseconds.rem_euclid(NANOSECONDS_PER_SECOND) as u32;
    put(
        bytes,
        offset_of!(InstantRecord, seconds),
        &seconds.to_le_bytes(),
    );
    put(
        bytes,
        offset_of!(InstantRecord, nanosecond),
        &nanosecond.to_le_bytes(),
    );
}

fn put_date(bytes: &mut [u8], at: usize, date: &tero_base::CalendarDate) {
    put(
        bytes,
        at + offset_of!(DateRecord, year),
        &date.year.to_le_bytes(),
    );
    bytes[at + offset_of!(DateRecord, month)] = date.month;
    bytes[at + offset_of!(DateRecord, day)] = date.day;
}

fn put_time(bytes: &mut [u8], at: usize, time: &tero_base::TimeOfDay) {
    put(
        bytes,
        at + offset_of!(TimeRecord, nanosecond),
        &time.nanosecond.to_le_bytes(),
    );
    bytes[at + offset_of!(TimeRecord, hour)] = time.hour;
    bytes[at + offset_of!(TimeRecord, minute)] = time.minute;
    bytes[at + offset_of!(TimeRecord, second)] = time.second;
}

pub(crate) fn time_block(value: &TimeValue) -> TimeBlock {
    let mut bytes = vec![0u8; block_size(kind_of(value)) as usize];
    let mut name = None;
    match value {
        TimeValue::Instant { epoch_nanoseconds } => put_instant(&mut bytes, *epoch_nanoseconds),
        TimeValue::ZonedDateTime {
            epoch_nanoseconds,
            offset_seconds,
            zone,
        } => {
            put_instant(&mut bytes, *epoch_nanoseconds);
            put_zone(&mut bytes, ZONE_AT as usize, zone, Some(*offset_seconds));
            name = Some(zone.clone());
        }
        TimeValue::DateTime(date, time) => {
            put_date(&mut bytes, DATE_AT, date);
            put_time(&mut bytes, TIME_AT, time);
        }
        TimeValue::Date(date) => put_date(&mut bytes, 0, date),
        TimeValue::Time(time) => put_time(&mut bytes, 0, time),
        TimeValue::YearMonth { year, month } => {
            put(
                &mut bytes,
                offset_of!(YearMonthRecord, year),
                &year.to_le_bytes(),
            );
            bytes[offset_of!(YearMonthRecord, month)] = *month;
        }
        TimeValue::MonthDay { month, day } => {
            bytes[offset_of!(MonthDayRecord, month)] = *month;
            bytes[offset_of!(MonthDayRecord, day)] = *day;
        }
        TimeValue::Duration(duration) => {
            let fields = [
                duration.years,
                duration.months,
                duration.weeks,
                duration.days,
                duration.hours,
                duration.minutes,
                duration.seconds,
                duration.milliseconds,
                duration.microseconds,
                duration.nanoseconds,
            ];
            for (index, field) in fields.iter().enumerate() {
                put(&mut bytes, index * size_of::<i64>(), &field.to_le_bytes());
            }
        }
        TimeValue::TimeZone(zone) => {
            put_zone(&mut bytes, 0, zone, None);
            name = Some(zone.clone());
        }
    }
    TimeBlock { bytes, name }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn time_literal(&mut self, value: &TimeValue) -> Result<Repr, EmitError> {
        let kind = kind_of(value);
        let block = time_block(value);
        let size = block.bytes.len() as u32;
        let template = self.emitter.time_template(&block.bytes);
        let (Some(name), Some(at)) = (block.name, name_offset(kind)) else {
            self.static_address(template);
            return Ok(Repr::Pointer);
        };
        let site = self.emitter.site(self.span);
        let local = self.allocate(Size::Constant(size.next_multiple_of(8)), site)?;
        self.ins().local_get(local);
        self.static_address(template);
        self.ins().i32_const(size as i32).memory_copy(0, 0);
        self.ins().local_get(local);
        self.string_constant(&name);
        self.ins().i64_store(memory_argument(at, 3));
        self.ins().local_get(local);
        Ok(Repr::Pointer)
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn time_field(
        &mut self,
        value: &tero_core::Operand,
        ty: tero_core::TypeId,
        field: u32,
    ) -> Result<Repr, EmitError> {
        use tero_library::FieldKind;
        let tero_core::TypeKind::Time(kind) = self.emitter.program.type_def(ty).kind else {
            return Err(EmitError::Internal("invalid time receiver".into()));
        };
        let def = tero_core::time_kind_fields(kind)
            .get(field as usize)
            .ok_or_else(|| EmitError::Internal("missing time field".into()))?;
        let op = tero_abi::TimeField::named(def.name)
            .ok_or_else(|| self.unsupported("unknown time getter"))?;
        let site = self.emitter.site(self.span);
        self.ins().i32_const(abi_kind(kind));
        self.operand(value)?;
        self.ins().i32_const(op as i32).i32_const(site);
        self.call_runtime(tero_abi::RuntimeImport::TimeField)?;
        let repr = match def.kind {
            FieldKind::Int => Repr::Int,
            FieldKind::Bool => Repr::Bool,
            FieldKind::String => Repr::View,
            FieldKind::TimeZone => Repr::Pointer,
        };
        if matches!(repr, Repr::Bool | Repr::Pointer) {
            self.ins().i32_wrap_i64();
        }
        Ok(repr)
    }

    pub(crate) fn time_call(
        &mut self,
        call: &tero_core::Call,
        op: tero_abi::TimeOp,
        site: i32,
    ) -> Result<Option<Repr>, EmitError> {
        use tero_abi::{RuntimeImport, offset, status};
        use wasm_encoder::{BlockType, ValType};
        self.ins().i32_const(op as i32);
        for i in 0..2 {
            if let Some(arg) = call.args.get(i) {
                if self.operand(arg)? == Repr::Pointer {
                    self.ins().i64_extend_i32_u();
                }
            } else {
                self.ins().i64_const(0);
            }
        }
        if let Some(last) = call.args.get(2) {
            self.operand(last)?;
        } else {
            self.ins().i32_const(0);
        }
        self.ins().i32_const(site);
        self.call_runtime(RuntimeImport::Time)?;
        let result = self.new_local(ValType::I32);
        self.ins().local_tee(result).i32_eqz();
        if let Some(route) = call.on_failure.first() {
            self.ins().if_(BlockType::Result(ValType::I32));
            let variant = self.emitter.variant_named(route.failure, "InvalidText")?;
            let registers = self.emitter.globals.registers;
            self.ins().global_get(registers);
            self.variant(route.failure, variant, &call.args)?;
            self.ins()
                .i32_store(memory_argument(offset::REGISTERS_FAILURE, 2))
                .i32_const(status::FAILED_BASE)
                .else_()
                .i32_const(status::READY)
                .end()
                .local_get(result);
            if !self.function.suspends {
                self.route_failures(&call.on_failure, Repr::Pointer)?;
            }
        } else {
            self.ins().if_(BlockType::Empty);
            self.defect(tero_rules::prelude::time::DEFECT, call.span)?;
            self.ins().end().local_get(result);
        }
        Ok(Some(Repr::Pointer))
    }

    pub(crate) fn duration_order(
        &mut self,
        call: &tero_core::Call,
    ) -> Result<Option<Repr>, EmitError> {
        use wasm_encoder::{BlockType, ValType};
        self.operand(&call.args[0])?;
        self.operand(&call.args[1])?;
        self.call_runtime(tero_abi::RuntimeImport::DurationCompare)?;
        let cmp = self.new_local(ValType::I32);
        self.ins()
            .local_tee(cmp)
            .i32_const(tero_abi::DURATION_UNORDERED)
            .i32_eq()
            .if_(BlockType::Empty);
        self.defect(
            tero_rules::expressions::comparison::DURATION_ORDER,
            call.span,
        )?;
        let (less, equal, greater) = self.ordering_variants(call.result)?;
        self.ins()
            .end()
            .i32_const(less)
            .i32_const(greater)
            .i32_const(equal)
            .local_get(cmp)
            .select()
            .local_get(cmp)
            .i32_const(0)
            .i32_lt_s()
            .select();
        Ok(Some(Repr::Tag))
    }
}
