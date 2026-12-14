use tero_abi::{
    DECIMAL_TEXT_MAX_BYTES, FLOAT_TEXT_MAX_BYTES, RuntimeImport, STORAGE_HEADER_SIZE,
    TIME_TEXT_MAX_BYTES, VIEW_MAX_LEN, VIEW_STORAGE_START, offset,
};
use tero_base::{decimal, text};
use tero_core::{Literal, Operand, TextPart, TimeKind, TypeId};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::{Repr, Shape};
use crate::program::memory_argument;
use crate::time::{abi_kind, name_offset};

const INT_TEXT_MAX_BYTES: u64 = 20;
const BOOL_TEXT_MAX_BYTES: u64 = 5;
const LARGEST_ALLOCATION: u64 = i32::MAX as u64;

enum Piece {
    Text(String),
    Int(Operand),
    Float(Operand),
    Decimal(Operand),
    Bool(u32),
    String(u32),
    Time {
        kind: TimeKind,
        block: u32,
        name: Option<u32>,
    },
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn interpolate(&mut self, parts: &[TextPart]) -> Result<Repr, EmitError> {
        let pieces = self.text_pieces(parts)?;
        let mut text_bytes: u64 = 0;
        let mut written_bytes: u64 = 0;
        let mut written_count: u64 = 0;
        let mut bool_count: u64 = 0;
        let mut views = Vec::new();
        for piece in &pieces {
            match piece {
                Piece::Text(text) => text_bytes += text.len() as u64,
                Piece::Int(_) => {
                    written_bytes += INT_TEXT_MAX_BYTES;
                    written_count += 1;
                }
                Piece::Float(_) => {
                    written_bytes += u64::from(FLOAT_TEXT_MAX_BYTES);
                    written_count += 1;
                }
                Piece::Decimal(_) => {
                    written_bytes += u64::from(DECIMAL_TEXT_MAX_BYTES);
                    written_count += 1;
                }
                Piece::Bool(_) => bool_count += 1,
                Piece::String(local) => views.push(*local),
                Piece::Time { name, .. } => {
                    written_bytes += u64::from(TIME_TEXT_MAX_BYTES);
                    written_count += 1;
                    views.extend(name);
                }
            }
        }
        if written_count == 0 && bool_count == 0 && views.is_empty() {
            let text: String = pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) => text.as_str(),
                    _ => "",
                })
                .collect();
            self.string_constant(&text);
            return Ok(Repr::View);
        }

        let site = self.emitter.site(self.span);
        let header = u64::from(STORAGE_HEADER_SIZE);
        let fixed = header + text_bytes + written_bytes + BOOL_TEXT_MAX_BYTES * bool_count;
        let size = if views.is_empty() {
            let rounded = fixed.next_multiple_of(8);
            if rounded > LARGEST_ALLOCATION {
                return Err(self.unsupported("a text longer than 2 GiB"));
            }
            Size::Constant(rounded as u32)
        } else {
            Size::Local(self.dynamic_size(fixed, &views)?)
        };
        let block = self.allocate(size, site)?;

        let start = self.new_local(ValType::I32);
        let cursor = self.new_local(ValType::I32);
        self.ins()
            .local_get(block)
            .i32_const(STORAGE_HEADER_SIZE as i32)
            .i32_add()
            .local_tee(start)
            .local_set(cursor);
        if written_count > 0 {
            let sp = self.emitter.globals.sp;
            self.ins().local_get(start).global_set(sp);
        }
        for piece in &pieces {
            match piece {
                Piece::Text(text) => self.copy_text(cursor, text),
                Piece::String(view) => self.copy_view(cursor, *view),
                Piece::Bool(local) => {
                    self.ins().local_get(*local).if_(BlockType::Empty);
                    self.copy_text(cursor, "true");
                    self.ins().else_();
                    self.copy_text(cursor, "false");
                    self.ins().end();
                }
                Piece::Int(operand) => self.write_int(cursor, operand, site)?,
                Piece::Float(operand) => self.write_float(cursor, operand, site)?,
                Piece::Decimal(operand) => self.write_decimal(cursor, operand, site)?,
                Piece::Time { kind, block, .. } => self.write_time(cursor, *kind, *block, site)?,
            }
        }
        self.finish_text(block, start, cursor);
        Ok(Repr::View)
    }

    fn text_pieces(&mut self, parts: &[TextPart]) -> Result<Vec<Piece>, EmitError> {
        let mut pieces: Vec<Piece> = Vec::new();
        for part in parts {
            let piece = match part {
                TextPart::Text(text) => Piece::Text(text.clone()),
                TextPart::Value { value, ty } => match (self.text_kind(*ty)?, value) {
                    (TextKind::Int, Operand::Literal(Literal::Int(number))) => {
                        Piece::Text(number.to_string())
                    }
                    (TextKind::String, Operand::Literal(Literal::String(text))) => {
                        Piece::Text(text.clone())
                    }
                    (TextKind::Bool, Operand::Literal(Literal::Bool(truth))) => {
                        Piece::Text(truth.to_string())
                    }
                    (TextKind::Float, Operand::Literal(Literal::Float(number)))
                        if text::float_text(*number).is_ok() =>
                    {
                        Piece::Text(
                            text::float_text(*number)
                                .map_or_else(|_| String::new(), |written| written.as_str().into()),
                        )
                    }
                    (TextKind::Decimal, Operand::Literal(Literal::Decimal(number))) => {
                        Piece::Text(decimal::text(*number).as_str().to_string())
                    }
                    (TextKind::Time(_), Operand::Literal(Literal::Time(time))) => {
                        Piece::Text(text::time_value_text(time))
                    }
                    (TextKind::Time(kind), operand) => {
                        self.operand(operand)?;
                        let block = self.new_local(ValType::I32);
                        self.ins().local_set(block);
                        let name = name_offset(kind).map(|at| {
                            let name = self.new_local(ValType::I64);
                            self.ins()
                                .local_get(block)
                                .i64_load(memory_argument(at, 3))
                                .local_set(name);
                            name
                        });
                        Piece::Time { kind, block, name }
                    }
                    (TextKind::Int, operand) => Piece::Int(operand.clone()),
                    (TextKind::Float, operand) => Piece::Float(operand.clone()),
                    (TextKind::Decimal, operand) => Piece::Decimal(operand.clone()),
                    (TextKind::Bool, operand) => {
                        self.operand(operand)?;
                        let local = self.new_local(ValType::I32);
                        self.ins().local_set(local);
                        Piece::Bool(local)
                    }
                    (TextKind::String, operand) => {
                        self.operand(operand)?;
                        let local = self.new_local(ValType::I64);
                        self.ins().local_set(local);
                        Piece::String(local)
                    }
                },
            };
            match (pieces.last_mut(), piece) {
                (Some(Piece::Text(last)), Piece::Text(next)) => last.push_str(&next),
                (_, piece) => pieces.push(piece),
            }
        }
        pieces.retain(|piece| !matches!(piece, Piece::Text(text) if text.is_empty()));
        Ok(pieces)
    }

    fn text_kind(&self, ty: TypeId) -> Result<TextKind, EmitError> {
        let layout = self.emitter.layouts.get(ty);
        match (layout.repr, &layout.shape) {
            (Repr::Int, _) => Ok(TextKind::Int),
            (Repr::Bool, _) => Ok(TextKind::Bool),
            (Repr::Float, _) => Ok(TextKind::Float),
            (Repr::Decimal, _) => Ok(TextKind::Decimal),
            (Repr::View, Shape::String) => Ok(TextKind::String),
            (_, Shape::Time(kind)) => Ok(TextKind::Time(*kind)),
            _ => Err(self.unsupported("interpolation of values that have no text")),
        }
    }

    fn dynamic_size(&mut self, fixed: u64, views: &[u32]) -> Result<u32, EmitError> {
        let total = self.new_local(ValType::I64);
        let size = self.new_local(ValType::I32);
        let rule = tero_rules::memory::defect::MEMORY;
        let span = self.span;
        self.ins().i64_const((fixed + 7) as i64);
        for &view in views {
            self.ins()
                .local_get(view)
                .i64_const(32)
                .i64_shr_u()
                .i64_const(i64::from(VIEW_MAX_LEN))
                .i64_and()
                .i64_add();
        }
        self.ins()
            .i64_const(-8)
            .i64_and()
            .local_tee(total)
            .i64_const(LARGEST_ALLOCATION as i64)
            .i64_gt_u()
            .if_(BlockType::Empty);
        self.defect(rule, span)?;
        self.ins()
            .end()
            .local_get(total)
            .i32_wrap_i64()
            .local_set(size);
        Ok(size)
    }

    fn copy_text(&mut self, cursor: u32, text: &str) {
        let address = self.emitter.literal(text);
        self.ins().local_get(cursor);
        self.static_address(address);
        self.ins()
            .i32_const(text.len() as i32)
            .memory_copy(0, 0)
            .local_get(cursor)
            .i32_const(text.len() as i32)
            .i32_add()
            .local_set(cursor);
    }

    fn copy_view(&mut self, cursor: u32, view: u32) {
        let length = self.new_local(ValType::I32);
        self.ins()
            .local_get(view)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64()
            .i32_const(VIEW_MAX_LEN as i32)
            .i32_and()
            .local_set(length)
            .local_get(cursor)
            .local_get(view)
            .i32_wrap_i64()
            .local_get(length)
            .memory_copy(0, 0)
            .local_get(cursor)
            .local_get(length)
            .i32_add()
            .local_set(cursor);
    }

    fn write_int(&mut self, cursor: u32, operand: &Operand, site: i32) -> Result<(), EmitError> {
        let write_int = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteInt)?;
        let sp = self.emitter.globals.sp;
        self.ins().local_get(cursor).global_set(sp);
        self.sync_out();
        self.operand(operand)?;
        self.ins().i32_const(site).call(write_int);
        self.sync_in();
        self.ins().global_get(sp).local_set(cursor);
        Ok(())
    }

    fn write_float(&mut self, cursor: u32, operand: &Operand, site: i32) -> Result<(), EmitError> {
        let write_float = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteFloat)?;
        let sp = self.emitter.globals.sp;
        self.ins().local_get(cursor).global_set(sp);
        self.sync_out();
        self.operand(operand)?;
        self.ins().i32_const(site).call(write_float);
        self.sync_in();
        self.ins().if_(BlockType::Empty);
        let span = self.span;
        self.defect(tero_rules::lexical::interpolation::TEXT, span)?;
        self.ins().end().global_get(sp).local_set(cursor);
        Ok(())
    }

    fn write_time(
        &mut self,
        cursor: u32,
        kind: TimeKind,
        block: u32,
        site: i32,
    ) -> Result<(), EmitError> {
        let write_time = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteTime)?;
        let sp = self.emitter.globals.sp;
        self.ins().local_get(cursor).global_set(sp);
        self.sync_out();
        self.ins()
            .i32_const(abi_kind(kind))
            .local_get(block)
            .i32_const(site)
            .call(write_time);
        self.sync_in();
        self.ins().global_get(sp).local_set(cursor);
        Ok(())
    }

    fn write_decimal(
        &mut self,
        cursor: u32,
        operand: &Operand,
        site: i32,
    ) -> Result<(), EmitError> {
        let write_decimal = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteDecimal)?;
        let sp = self.emitter.globals.sp;
        self.ins().local_get(cursor).global_set(sp);
        self.sync_out();
        self.operand(operand)?;
        self.ins().i32_const(site).call(write_decimal);
        self.sync_in();
        self.ins().global_get(sp).local_set(cursor);
        Ok(())
    }

    fn finish_text(&mut self, block: u32, start: u32, cursor: u32) {
        let sp = self.emitter.globals.sp;
        let end = self.new_local(ValType::I32);
        self.ins()
            .local_get(cursor)
            .i32_const(7)
            .i32_add()
            .i32_const(-8)
            .i32_and()
            .local_tee(end)
            .global_set(sp)
            .local_get(block)
            .local_get(end)
            .local_get(start)
            .i32_sub()
            .i32_store(memory_argument(offset::STORAGE_CAPACITY, 2))
            .local_get(block)
            .local_get(cursor)
            .local_get(start)
            .i32_sub()
            .i32_store(memory_argument(offset::STORAGE_USED, 2))
            .local_get(cursor)
            .local_get(start)
            .i32_sub()
            .i64_extend_i32_u()
            .i64_const(i64::from(VIEW_STORAGE_START))
            .i64_or()
            .i64_const(32)
            .i64_shl()
            .local_get(start)
            .i64_extend_i32_u()
            .i64_or();
    }
}

enum TextKind {
    Time(TimeKind),
    Int,
    Float,
    Decimal,
    Bool,
    String,
}
