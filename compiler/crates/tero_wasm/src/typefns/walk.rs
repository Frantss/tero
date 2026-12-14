use std::collections::HashMap;
use tero_abi::RuntimeImport;
use tero_core::TypeId;
use wasm_encoder::{BlockType, ValType};

use super::{Gen, Kind};
use crate::program::{Emitter, memory_argument};
use crate::{EmitError, LINK_GLOBAL_TABLE_BASE, Shape};

const TEXT: u32 = u32::MAX;
const CALLBACK: u32 = 0;
const ADDRESS: u32 = 4;
const STRIDE: u32 = 8;
const RIGHT: u32 = 8;
const REMAINING: u32 = 12;
const NARROW_STRIDE: u32 = 4;
const WIDE_STRIDE: u32 = 8;

#[derive(Default)]
pub(super) struct Walks {
    callbacks: HashMap<(Kind, TypeId), u32>,
    mapper: Option<u32>,
}

impl Emitter<'_> {
    pub(super) fn compound(&self, ty: TypeId) -> bool {
        matches!(
            self.layouts.get(ty).shape,
            Shape::Record(_)
                | Shape::Sum { .. }
                | Shape::Array { .. }
                | Shape::Set { .. }
                | Shape::Map { .. }
                | Shape::Union { .. }
                | Shape::Function
        ) && self.holds_addresses(ty)
    }

    pub(crate) fn mapper_copy(&mut self, span: tero_base::Span) -> Result<u32, EmitError> {
        if let Some(index) = self.typefns.walks.mapper {
            return Ok(index);
        }
        let sig = self.module.signature(&[ValType::I32; 4], &[ValType::I32]);
        let index = self.module.declare_function(sig);
        let mut g = Gen::begin(self, 4, span);
        let floor = g.floor()?;
        g.move_closure(false, 0, 1, 2, 3);
        g.drain(Kind::Copy, floor)?;
        let body = g.finish();
        self.module.define_function(index, body)?;
        self.typefns.walks.mapper = Some(index);
        Ok(index)
    }
}

impl Gen<'_, '_> {
    pub(super) fn walk(&mut self, kind: Kind, ty: TypeId) -> Result<(), EmitError> {
        let step = self.emitter.step(kind, ty, self.span);
        let floor = self.floor()?;
        for i in 0..self.body.params {
            self.ins().local_get(i);
        }
        self.ins().call(step);
        self.drain(kind, floor)
    }

    pub(super) fn floor(&mut self) -> Result<u32, EmitError> {
        let top = self.emitter.module.import_runtime(RuntimeImport::WalkTop)?;
        let floor = self.local(ValType::I32);
        self.ins().call(top).local_set(floor);
        Ok(floor)
    }

    fn callback_signature(&mut self, kind: Kind) -> u32 {
        match kind {
            Kind::Copy | Kind::Relocate => self.emitter.module.signature(&[ValType::I32; 4], &[]),
            Kind::Equal => self
                .emitter
                .module
                .signature(&[ValType::I32; 2], &[ValType::I32]),
            Kind::Hash => self
                .emitter
                .module
                .signature(&[ValType::I32, ValType::I64], &[ValType::I64]),
            Kind::Literal => self.emitter.module.signature(&[ValType::I32; 2], &[]),
            Kind::LiteralBound => self
                .emitter
                .module
                .signature(&[ValType::I32], &[ValType::I64]),
            _ => unreachable!(),
        }
    }

    fn callback(&mut self, kind: Kind, ty: TypeId) -> Result<u32, EmitError> {
        if let Some(&slot) = self.emitter.typefns.walks.callbacks.get(&(kind, ty)) {
            return Ok(slot);
        }
        let signature = self.callback_signature(kind);
        let index = self.emitter.module.declare_function(signature);
        let params = match kind {
            Kind::Copy | Kind::Relocate => 4,
            Kind::LiteralBound => 1,
            _ => 2,
        };
        let mut g = Gen::begin(self.emitter, params, self.span);
        match kind {
            Kind::Copy | Kind::Relocate => g.move_slot(kind, ty)?,
            Kind::Equal | Kind::Hash | Kind::Literal | Kind::LiteralBound => {
                let step = g.emitter.step(kind, ty, g.span);
                g.push_field_value(ty, 0);
                if kind == Kind::Equal {
                    g.push_field_value(ty, 1);
                } else if kind == Kind::Hash {
                    g.ins().local_get(1);
                }
                g.ins().call(step);
            }
            _ => unreachable!(),
        }
        let body = g.finish();
        self.emitter.module.define_function(index, body)?;
        let slot = self.emitter.module.add_table_entry(index);
        self.emitter
            .typefns
            .walks
            .callbacks
            .insert((kind, ty), slot);
        Ok(slot)
    }

    fn push_field_value(&mut self, ty: TypeId, address: u32) {
        let repr = self.emitter.layouts.repr(ty);
        let temp = self.temps(repr);
        self.load(address, 0, repr, temp);
        self.push(temp, repr);
    }

    fn job(&mut self, callback: u32) -> Result<u32, EmitError> {
        let push = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WalkPush)?;
        let site = self.emitter.site(self.span);
        let slot = self.local(ValType::I32);
        self.ins()
            .i32_const(site)
            .call(push)
            .local_tee(slot)
            .i32_const(callback as i32)
            .i32_store(memory_argument(CALLBACK, 2));
        Ok(slot)
    }

    pub(super) fn defer(
        &mut self,
        kind: Kind,
        ty: TypeId,
        block: u32,
        offset: u32,
        range: Option<(u32, u32)>,
    ) -> Result<(), EmitError> {
        let callback = self.callback(kind, ty)?;
        self.defer_slot(callback, block, offset, range)
    }

    pub(super) fn defer_slot(
        &mut self,
        callback: u32,
        block: u32,
        offset: u32,
        range: Option<(u32, u32)>,
    ) -> Result<(), EmitError> {
        let slot = self.job(callback)?;
        self.ins()
            .local_get(slot)
            .local_get(block)
            .i32_const(offset as i32)
            .i32_add()
            .i32_store(memory_argument(ADDRESS, 2));
        if let Some((length, stride)) = range {
            self.ins()
                .local_get(slot)
                .i32_const(stride as i32)
                .i32_store(memory_argument(STRIDE, 2))
                .local_get(slot)
                .local_get(length)
                .i32_const(1)
                .i32_sub()
                .i32_store(memory_argument(REMAINING, 2));
        } else {
            self.ins()
                .local_get(slot)
                .i32_const(0)
                .i32_store(memory_argument(REMAINING, 2));
        }
        Ok(())
    }

    pub(super) fn defer_text(&mut self, text: &str) -> Result<(), EmitError> {
        let offset = self.emitter.literal(text);
        let top = self.floor()?;
        self.ins()
            .block(BlockType::Empty)
            .local_get(top)
            .if_(BlockType::Empty)
            .local_get(top)
            .i32_load(memory_argument(CALLBACK, 2))
            .i32_const(TEXT as i32)
            .i32_eq()
            .local_get(top)
            .i32_load(memory_argument(ADDRESS, 2))
            .i32_const(offset as i32)
            .i32_eq()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(top)
            .local_get(top)
            .i32_load(memory_argument(REMAINING, 2))
            .i32_const(1)
            .i32_add()
            .i32_store(memory_argument(REMAINING, 2))
            .br(2)
            .end()
            .end();
        let slot = self.job(TEXT)?;
        self.ins()
            .local_get(slot)
            .i32_const(offset as i32)
            .i32_store(memory_argument(ADDRESS, 2))
            .local_get(slot)
            .i64_const(0)
            .i64_store(memory_argument(STRIDE, 2))
            .end();
        Ok(())
    }

    fn write_text(&mut self, offset: u32) {
        let sp = self.emitter.globals.sp;
        let start = self.local(ValType::I32);
        let len = self.local(ValType::I32);
        self.ins()
            .global_get(sp)
            .global_get(crate::LINK_GLOBAL_STATIC_BASE)
            .local_get(offset)
            .i32_add()
            .local_tee(start)
            .local_get(start)
            .i32_const(tero_abi::STORAGE_HEADER_SIZE as i32)
            .i32_sub()
            .i32_load(memory_argument(tero_abi::offset::STORAGE_USED, 2))
            .local_tee(len)
            .memory_copy(0, 0)
            .global_get(sp)
            .local_get(len)
            .i32_add()
            .global_set(sp);
    }

    pub(super) fn defer_equal(
        &mut self,
        ty: TypeId,
        first: u32,
        second: u32,
        offset: u32,
    ) -> Result<(), EmitError> {
        let callback = self.callback(Kind::Equal, ty)?;
        let slot = self.job(callback)?;
        for (at, block) in [(ADDRESS, first), (RIGHT, second)] {
            self.ins()
                .local_get(slot)
                .local_get(block)
                .i32_const(offset as i32)
                .i32_add()
                .i32_store(memory_argument(at, 2));
        }
        self.ins()
            .local_get(slot)
            .i32_const(0)
            .i32_store(memory_argument(REMAINING, 2));
        Ok(())
    }

    pub(super) fn defer_equal_range(
        &mut self,
        ty: TypeId,
        first: u32,
        second: u32,
        length: u32,
        stride: u32,
    ) -> Result<(), EmitError> {
        let callback = self.callback(Kind::Equal, ty)?;
        let slot = self.job(callback)?;
        for (at, block) in [(ADDRESS, first), (RIGHT, second)] {
            self.ins()
                .local_get(slot)
                .local_get(block)
                .i32_store(memory_argument(at, 2));
        }
        self.ins()
            .local_get(slot)
            .local_get(length)
            .i32_const(1)
            .i32_sub()
            .i32_const(1)
            .i32_shl()
            .i32_const(i32::from(stride == WIDE_STRIDE))
            .i32_or()
            .i32_store(memory_argument(REMAINING, 2));
        Ok(())
    }

    fn drain(&mut self, kind: Kind, floor: u32) -> Result<(), EmitError> {
        let top = self.emitter.module.import_runtime(RuntimeImport::WalkTop)?;
        let pop = self.emitter.module.import_runtime(RuntimeImport::WalkPop)?;
        let signature = self.callback_signature(kind);
        let slot = self.local(ValType::I32);
        let function = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        let result = match kind {
            Kind::Equal => Some(self.local(ValType::I32)),
            Kind::Hash | Kind::LiteralBound => Some(self.local(ValType::I64)),
            _ => None,
        };
        if let Some(acc) = result {
            self.ins().local_set(acc);
        }
        self.ins()
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .call(top)
            .local_tee(slot)
            .local_get(floor)
            .i32_eq()
            .br_if(1)
            .local_get(slot)
            .i32_load(memory_argument(CALLBACK, 2))
            .local_set(function)
            .local_get(slot)
            .i32_load(memory_argument(ADDRESS, 2))
            .local_set(address);
        match kind {
            Kind::Copy | Kind::Relocate => {
                self.advance(slot, address, pop);
                self.ins()
                    .local_get(address)
                    .local_get(1)
                    .local_get(2)
                    .local_get(3);
            }
            Kind::Equal => {
                let right = self.local(ValType::I32);
                let field = self.local(ValType::I32);
                self.ins()
                    .local_get(slot)
                    .i32_load(memory_argument(RIGHT, 2))
                    .local_set(right)
                    .local_get(slot)
                    .i32_load(memory_argument(REMAINING, 2))
                    .local_set(field)
                    .local_get(result.unwrap())
                    .i32_eqz()
                    .if_(BlockType::Empty)
                    .call(pop)
                    .drop()
                    .br(1)
                    .end()
                    .local_get(field)
                    .i32_const(1)
                    .i32_shr_u()
                    .if_(BlockType::Empty);
                for (at, base) in [(ADDRESS, address), (RIGHT, right)] {
                    self.ins()
                        .local_get(slot)
                        .local_get(base)
                        .i32_const(NARROW_STRIDE as i32)
                        .local_get(field)
                        .i32_const(1)
                        .i32_and()
                        .i32_shl()
                        .i32_add()
                        .i32_store(memory_argument(at, 2));
                }
                self.ins()
                    .local_get(slot)
                    .local_get(field)
                    .i32_const(2)
                    .i32_sub()
                    .i32_store(memory_argument(REMAINING, 2))
                    .else_()
                    .call(pop)
                    .drop()
                    .end()
                    .local_get(address)
                    .local_get(right);
            }
            Kind::Hash => {
                self.advance(slot, address, pop);
                self.ins().local_get(address).local_get(result.unwrap());
            }
            Kind::LiteralBound => {
                self.advance(slot, address, pop);
                self.ins().local_get(result.unwrap()).local_get(address);
            }
            Kind::Literal => {
                let remaining = self.advance(slot, address, pop);
                self.ins()
                    .local_get(function)
                    .i32_const(TEXT as i32)
                    .i32_eq()
                    .if_(BlockType::Empty);
                self.write_text(address);
                self.ins()
                    .br(1)
                    .end()
                    .local_get(address)
                    .local_get(remaining);
            }
            _ => unreachable!(),
        }
        self.ins()
            .global_get(LINK_GLOBAL_TABLE_BASE)
            .local_get(function)
            .i32_add()
            .call_indirect(0, signature);
        if kind == Kind::LiteralBound {
            self.ins().i64_add();
        }
        if let Some(acc) = result {
            self.ins().local_set(acc);
        }
        self.ins().br(0).end().end();
        if let Some(acc) = result {
            self.ins().local_get(acc);
        }
        Ok(())
    }

    fn advance(&mut self, slot: u32, address: u32, pop: u32) -> u32 {
        let remaining = self.local(ValType::I32);
        self.ins()
            .local_get(slot)
            .i32_load(memory_argument(REMAINING, 2))
            .local_tee(remaining)
            .if_(BlockType::Empty)
            .local_get(slot)
            .local_get(address)
            .local_get(slot)
            .i32_load(memory_argument(STRIDE, 2))
            .i32_add()
            .i32_store(memory_argument(ADDRESS, 2))
            .local_get(slot)
            .local_get(remaining)
            .i32_const(1)
            .i32_sub()
            .i32_store(memory_argument(REMAINING, 2))
            .else_()
            .call(pop)
            .drop()
            .end();
        remaining
    }
}
