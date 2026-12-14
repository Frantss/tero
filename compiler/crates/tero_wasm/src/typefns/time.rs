use tero_abi::{NO_SITE, RuntimeImport, TIME_TEXT_MAX_BYTES};
use tero_core::TimeKind;
use wasm_encoder::{BlockType, ValType};

use super::Gen;
use super::copy::{Arguments, Movement};
use crate::EmitError;
use crate::layout::BlockLayout;
use crate::program::memory_argument;
use crate::time::{abi_kind, block_size, name_offset};

impl<'a, 'p> Gen<'a, 'p> {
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

    pub(super) fn literal_time(&mut self, kind: TimeKind, value: u32) -> Result<(), EmitError> {
        if !has_literal(kind) {
            return Err(self.unsupported(NO_LITERAL_FORM));
        }
        let write_time = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteTime)?;
        self.put_byte(b'@');
        self.sync_out();
        self.ins()
            .i32_const(abi_kind(kind))
            .local_get(value)
            .i32_const(NO_SITE)
            .call(write_time);
        self.sync_in();
        Ok(())
    }

    pub(super) fn literal_time_bound(
        &mut self,
        kind: TimeKind,
        total: u32,
    ) -> Result<(), EmitError> {
        if !has_literal(kind) {
            return Err(self.unsupported(NO_LITERAL_FORM));
        }
        self.add_to(total, i64::from(TIME_TEXT_MAX_BYTES) + 1);
        Ok(())
    }
}

const NO_LITERAL_FORM: &str =
    "the literal text of Duration, YearMonth, MonthDay, TimeZone and ZonedDateTime values";

fn has_literal(kind: TimeKind) -> bool {
    matches!(
        kind,
        TimeKind::Instant | TimeKind::Date | TimeKind::DateTime | TimeKind::Time
    )
}
