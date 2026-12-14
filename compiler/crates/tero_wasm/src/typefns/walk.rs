use std::collections::HashMap;
use tero_abi::RuntimeImport;
use tero_core::TypeId;
use wasm_encoder::{BlockType, ValType};

use super::{Gen, Kind};
use crate::program::{Emitter, memory_argument};
use crate::{EmitError, LINK_GLOBAL_TABLE_BASE, Shape};

const CALLBACK: u32 = 0;
const ADDRESS: u32 = 4;
const STRIDE: u32 = 8;
const REMAINING: u32 = 12;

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
            _ => unreachable!(),
        }
    }

    fn callback(&mut self, kind: Kind, ty: TypeId) -> Result<u32, EmitError> {
        if let Some(&slot) = self.emitter.typefns.walks.callbacks.get(&(kind, ty)) {
            return Ok(slot);
        }
        let signature = self.callback_signature(kind);
        let index = self.emitter.module.declare_function(signature);
        let mut g = Gen::begin(self.emitter, 4, self.span);
        g.move_slot(kind, ty)?;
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

    fn drain(&mut self, kind: Kind, floor: u32) -> Result<(), EmitError> {
        let top = self.emitter.module.import_runtime(RuntimeImport::WalkTop)?;
        let pop = self.emitter.module.import_runtime(RuntimeImport::WalkPop)?;
        let signature = self.callback_signature(kind);
        let slot = self.local(ValType::I32);
        let function = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        let remaining = self.local(ValType::I32);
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
            .local_set(address)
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
            .end()
            .local_get(address)
            .local_get(1)
            .local_get(2)
            .local_get(3)
            .global_get(LINK_GLOBAL_TABLE_BASE)
            .local_get(function)
            .i32_add()
            .call_indirect(0, signature)
            .br(0)
            .end()
            .end();
        Ok(())
    }
}
