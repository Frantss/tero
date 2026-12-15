use tero_abi::{NO_SITE, RuntimeImport, TIME_TEXT_MAX_BYTES};
use tero_core::TimeKind;
use wasm_encoder::{BlockType, ValType};

use super::Gen;
use super::copy::{Arguments, Movement};
use crate::EmitError;
use crate::layout::BlockLayout;
use crate::program::memory_argument;
use crate::time::{Field, Width, abi_kind, block_size, equal_fields, name_offset, order_fields};

impl<'a, 'p> Gen<'a, 'p> {
    fn push_field(&mut self, block: u32, field: Field) {
        self.ins().local_get(block);
        match field.width {
            Width::Byte => self
                .ins()
                .i32_load8_u(memory_argument(field.offset, 0))
                .i64_extend_i32_u(),
            Width::Word => self
                .ins()
                .i32_load(memory_argument(field.offset, 2))
                .i64_extend_i32_u(),
            Width::Signed => self
                .ins()
                .i32_load(memory_argument(field.offset, 2))
                .i64_extend_i32_s(),
            Width::Long => self.ins().i64_load(memory_argument(field.offset, 3)),
        };
    }

    fn load_name(&mut self, block: u32, offset: u32) -> u32 {
        let name = self.local(ValType::I64);
        self.ins()
            .local_get(block)
            .i64_load(memory_argument(offset, 3))
            .local_set(name);
        name
    }

    pub(super) fn move_time(
        &mut self,
        kind: TimeKind,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        self.return_unless_in_range(arguments, arguments.value);
        let layout = BlockLayout {
            size: block_size(kind),
            align: 8,
            fields: Vec::new(),
        };
        let block = match movement {
            Movement::Copy => self.duplicate(arguments.value, &layout)?,
            Movement::Relocate => self.relocated_pointer(arguments),
        };
        if let Some(offset) = name_offset(kind) {
            self.move_name(block, offset, movement, arguments)?;
        }
        self.ins().local_get(block);
        if matches!(movement, Movement::Copy) {
            self.ins().local_get(arguments.delta).i32_add();
        }
        Ok(())
    }

    fn move_name(
        &mut self,
        block: u32,
        offset: u32,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let name = self.load_name(block, offset);
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(name);
        self.ins().local_set(length);
        self.view_address(name);
        self.ins().local_set(address);
        self.in_range(address, arguments.low, arguments.high);
        self.ins()
            .local_get(length)
            .i32_eqz()
            .i32_eqz()
            .i32_and()
            .if_(BlockType::Empty);
        match movement {
            Movement::Copy => self.copy_storage(length, address, 1, None, arguments)?,
            Movement::Relocate => {
                self.ins()
                    .local_get(name)
                    .i64_const(-(1i64 << 32))
                    .i64_and()
                    .local_get(address)
                    .local_get(arguments.delta)
                    .i32_add()
                    .i64_extend_i32_u()
                    .i64_or();
            }
        }
        self.ins().local_set(name).end();
        self.ins()
            .local_get(block)
            .local_get(name)
            .i64_store(memory_argument(offset, 3));
        Ok(())
    }

    pub(super) fn equal_time(
        &mut self,
        kind: TimeKind,
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        for &field in equal_fields(kind) {
            self.push_field(first, field);
            self.push_field(second, field);
            self.ins().i64_ne();
            self.return_when(0);
        }
        match name_offset(kind) {
            Some(offset) => {
                let left = self.load_name(first, offset);
                let right = self.load_name(second, offset);
                self.equal_text(left, right);
            }
            None => {
                self.ins().i32_const(1);
            }
        }
        Ok(())
    }

    pub(super) fn compare_time(
        &mut self,
        kind: TimeKind,
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        if kind == TimeKind::Duration {
            let compare = self
                .emitter
                .module
                .import_runtime(RuntimeImport::DurationCompare)?;
            self.ins().local_get(first).local_get(second).call(compare);
            return Ok(());
        }
        let Some(fields) = order_fields(kind) else {
            return Err(EmitError::Internal(format!(
                "{kind:?} has no built-in ordering"
            )));
        };
        let order = self.local(ValType::I32);
        for &field in fields {
            self.push_field(first, field);
            self.push_field(second, field);
            self.ins().i64_gt_s();
            self.push_field(first, field);
            self.push_field(second, field);
            self.ins()
                .i64_lt_s()
                .i32_sub()
                .local_tee(order)
                .if_(BlockType::Empty)
                .local_get(order)
                .return_()
                .end();
        }
        self.ins().i32_const(0);
        Ok(())
    }

    pub(super) fn hash_time(&mut self, kind: TimeKind, value: u32, hash: u32) {
        for &field in equal_fields(kind) {
            self.push_field(value, field);
            self.mix(hash);
        }
        if let Some(offset) = name_offset(kind) {
            let name = self.load_name(value, offset);
            self.hash_text(name, hash);
        }
    }

    pub(super) fn literal_time(&mut self, kind: TimeKind, value: u32) -> Result<(), EmitError> {
        let write_time = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteTime)?;
        match from_name(kind) {
            Some(name) => self.put_text(&format!("{name}.from(\"")),
            None => self.put_byte(b'@'),
        }
        self.sync_out();
        self.ins()
            .i32_const(abi_kind(kind))
            .local_get(value)
            .i32_const(NO_SITE)
            .call(write_time);
        self.sync_in();
        if from_name(kind).is_some() {
            self.put_text("\")");
        }
        Ok(())
    }

    pub(super) fn literal_time_bound(
        &mut self,
        kind: TimeKind,
        total: u32,
    ) -> Result<(), EmitError> {
        let around =
            from_name(kind).map_or(1, |name| name.len() as i64 + ".from(\"\")".len() as i64);
        self.add_to(total, i64::from(TIME_TEXT_MAX_BYTES) + around);
        Ok(())
    }
}

/// The types with no literal are written as a call of their `from` on their text ([host.test.report]).
fn from_name(kind: TimeKind) -> Option<&'static str> {
    match kind {
        TimeKind::Duration => Some("Duration"),
        TimeKind::TimeZone => Some("TimeZone"),
        TimeKind::YearMonth => Some("YearMonth"),
        TimeKind::MonthDay => Some("MonthDay"),
        TimeKind::ZonedDateTime => Some("ZonedDateTime"),
        TimeKind::Instant | TimeKind::Date | TimeKind::DateTime | TimeKind::Time => None,
    }
}
