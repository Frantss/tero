use tero_abi::SUM_TAG_OFFSET;
use tero_core::TypeId;
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::{BlockLayout, Shape};
use crate::program::memory_argument;

impl FunctionEmitter<'_, '_> {
    pub(super) fn release_failure(&mut self, ty: TypeId, value: u32) -> Result<(), EmitError> {
        let mark = self.mark_local();
        if !self.emitter.holds_addresses(ty) {
            return self.release_to(mark);
        }
        let Shape::Sum { variants } = self.emitter.layouts.get(ty).shape.clone() else {
            return Err(self.unsupported("a failure without a sum layout [failures.type.only_sum]"));
        };
        let globals = self.emitter.globals;
        self.ins()
            .local_get(mark)
            .global_get(globals.base)
            .i32_ge_u()
            .local_get(mark)
            .global_get(globals.sp)
            .i32_le_u()
            .i32_and()
            .local_get(value)
            .local_get(mark)
            .i32_lt_u()
            .local_get(value)
            .global_get(globals.sp)
            .i32_ge_u()
            .i32_or()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(mark)
            .global_set(globals.sp)
            .else_();
        let tag = self.new_local(ValType::I32);
        self.ins()
            .local_get(value)
            .i32_load(memory_argument(SUM_TAG_OFFSET, 2))
            .local_set(tag);
        for (index, layout) in variants.iter().enumerate() {
            if layout
                .fields
                .iter()
                .any(|field| self.emitter.holds_addresses(field.ty))
            {
                continue;
            }
            self.ins()
                .local_get(tag)
                .i32_const(index as i32)
                .i32_eq()
                .if_(BlockType::Empty);
            self.release_flat_variant(mark, value, tag, layout)?;
            self.ins().end();
        }
        self.ins().end();
        Ok(())
    }

    fn release_flat_variant(
        &mut self,
        mark: u32,
        value: u32,
        tag: u32,
        layout: &BlockLayout,
    ) -> Result<(), EmitError> {
        let mut payload = Vec::new();
        for field in &layout.fields {
            self.ins().local_get(value);
            self.load_top(field.repr, field.offset);
            payload.push(self.keep_values(field.repr));
        }
        self.release_to(mark)?;
        let site = self.emitter.site(self.span);
        let block = self.allocate(Size::Constant(layout.size.next_multiple_of(8)), site)?;
        self.ins()
            .local_get(block)
            .local_get(tag)
            .i32_store(memory_argument(SUM_TAG_OFFSET, 2));
        for (field, words) in layout.fields.iter().zip(payload) {
            self.store_locals(block, field.offset, field.repr, &words);
        }
        self.ins().local_get(block).local_set(value);
        Ok(())
    }
}
