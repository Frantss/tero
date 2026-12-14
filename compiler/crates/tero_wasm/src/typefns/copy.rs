use std::mem::offset_of;

use tero_abi::{MAP_HEADER_SIZE, MapHeader, RuntimeImport, STORAGE_HEADER_SIZE, offset};
use tero_core::TypeId;
use wasm_encoder::{BlockType, ValType};

use super::{Gen, Kind};
use crate::EmitError;
use crate::function::Size;
use crate::layout::{BlockLayout, Repr, Shape};
use crate::program::memory_argument;

const LARGEST_ALLOCATION: i64 = i32::MAX as i64;

#[derive(Clone, Copy)]
pub(super) enum Movement {
    Copy,
    Relocate,
}

impl Movement {
    fn kind(self) -> Kind {
        match self {
            Self::Copy => Kind::Copy,
            Self::Relocate => Kind::Relocate,
        }
    }
}

pub(super) struct Arguments {
    pub(super) value: u32,
    pub(super) low: u32,
    pub(super) high: u32,
    pub(super) delta: u32,
}

impl<'a, 'p> Gen<'a, 'p> {
    pub(super) fn copy(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let width = self.emitter.layouts.repr(ty).wasm().len() as u32;
        let arguments = Arguments {
            value: 0,
            low: width,
            high: width + 1,
            delta: width + 2,
        };
        self.move_value(ty, Movement::Copy, &arguments)
    }

    pub(super) fn relocate(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let width = self.emitter.layouts.repr(ty).wasm().len() as u32;
        let arguments = Arguments {
            value: 0,
            low: width,
            high: width + 1,
            delta: width + 2,
        };
        self.move_value(ty, Movement::Relocate, &arguments)
    }

    fn move_value(
        &mut self,
        ty: TypeId,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let layout = self.emitter.layouts.get(ty).clone();
        match layout.shape {
            Shape::Record(record) => self.move_record(&record, movement, arguments),
            Shape::Sum { variants } => self.move_sum(&variants, movement, arguments),
            Shape::Union { .. } => self.move_union(ty, movement, arguments),
            Shape::String => self.move_text(movement, arguments),
            Shape::Array { item, stride } => self.move_array(item, stride, movement, arguments),
            Shape::Map { entry, .. } => {
                let fields: Vec<_> = entry
                    .fields
                    .iter()
                    .map(|field| (field.ty, field.offset))
                    .collect();
                self.move_indexed_storage(entry.size, &fields, movement, arguments)
            }
            Shape::Set { item, stride } => {
                self.move_indexed_storage(stride, &[(item, 0)], movement, arguments)
            }
            Shape::Function => {
                self.move_closure(
                    matches!(movement, Movement::Relocate),
                    arguments.value,
                    arguments.low,
                    arguments.high,
                    arguments.delta,
                );
                Ok(())
            }
            Shape::Time(kind) => self.move_time(kind, movement, arguments),
            Shape::Scalar | Shape::Address => {
                self.ins().local_get(arguments.value);
                Ok(())
            }
        }
    }

    pub(super) fn return_unless_in_range(&mut self, arguments: &Arguments, address: u32) {
        self.in_range(address, arguments.low, arguments.high);
        self.ins()
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(address)
            .return_()
            .end();
    }

    fn move_field(
        &mut self,
        block: u32,
        offset: u32,
        ty: TypeId,
        repr: Repr,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        if self.emitter.compound(ty) {
            return self.defer(movement.kind(), ty, block, offset, None);
        }
        let temp = self.temps(repr);
        self.load(block, offset, repr, temp);
        self.move_part(ty, temp, repr, movement, arguments)?;
        self.store(block, offset, repr, temp);
        Ok(())
    }

    fn move_part(
        &mut self,
        ty: TypeId,
        temp: u32,
        repr: Repr,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let function = self.emitter.step(movement.kind(), ty, self.span);
        if matches!(movement, Movement::Copy)
            && repr != Repr::Union
            && self.emitter.mutation != Some(crate::Mutation::CopySharing)
        {
            return self.shared_part(
                temp,
                repr,
                function,
                arguments,
                self.emitter.compound(ty) && repr != Repr::Tag,
            );
        }
        self.push(temp, repr);
        self.ins()
            .local_get(arguments.low)
            .local_get(arguments.high)
            .local_get(arguments.delta);
        self.ins().call(function);
        self.pop_into(temp, repr);
        Ok(())
    }

    pub(crate) fn move_capture(
        &mut self,
        block: u32,
        capture: &crate::closures::CaptureSlot,
        relocate: bool,
    ) -> Result<(), EmitError> {
        let movement = if relocate {
            Movement::Relocate
        } else {
            Movement::Copy
        };
        self.move_field(
            block,
            capture.offset,
            capture.ty,
            capture.repr,
            movement,
            &Arguments {
                value: 0,
                low: 1,
                high: 2,
                delta: 3,
            },
        )
    }

    pub(super) fn move_slot(&mut self, kind: Kind, ty: TypeId) -> Result<(), EmitError> {
        let repr = self.emitter.layouts.repr(ty);
        let temp = self.temps(repr);
        self.load(0, 0, repr, temp);
        let movement = if kind == Kind::Copy {
            Movement::Copy
        } else {
            Movement::Relocate
        };
        self.move_part(
            ty,
            temp,
            repr,
            movement,
            &Arguments {
                value: temp,
                low: 1,
                high: 2,
                delta: 3,
            },
        )?;
        self.store(0, 0, repr, temp);
        Ok(())
    }

    fn shared_part(
        &mut self,
        temp: u32,
        repr: Repr,
        function: u32,
        arguments: &Arguments,
        queued: bool,
    ) -> Result<(), EmitError> {
        let lookup = self
            .emitter
            .module
            .import_runtime(RuntimeImport::CopyLookup)?;
        let record = self
            .emitter
            .module
            .import_runtime(RuntimeImport::CopyRecord)?;
        let site = self.emitter.site(self.span);
        let source = self.local(ValType::I32);
        let length = self.local(ValType::I32);
        let found = self.local(ValType::I32);
        self.ins().local_get(temp);
        if repr == Repr::View {
            self.ins().i32_wrap_i64();
            self.view_length(temp);
            self.ins()
                .local_tee(length)
                .i32_eqz()
                .if_(BlockType::Empty)
                .i64_const(0)
                .local_set(temp)
                .end();
        }
        self.ins().local_set(source);
        self.in_range(source, arguments.low, arguments.high);
        if repr == Repr::View {
            self.ins().local_get(length).i32_eqz().i32_eqz().i32_and();
        }
        self.ins()
            .if_(BlockType::Empty)
            .local_get(source)
            .local_get(length)
            .call(lookup)
            .local_tee(found)
            .if_(BlockType::Empty);
        if repr == Repr::View {
            self.view_of(found, length);
        } else {
            self.ins().local_get(found);
        }
        self.ins().local_set(temp).else_();
        let siblings = if queued { Some(self.floor()?) } else { None };
        self.ins()
            .local_get(temp)
            .local_get(arguments.low)
            .local_get(arguments.high)
            .local_get(arguments.delta)
            .call(function)
            .local_set(temp);
        if let Some(siblings) = siblings {
            self.ins().local_get(siblings).if_(BlockType::Empty);
        }
        self.ins()
            .local_get(source)
            .local_get(length)
            .local_get(temp);
        if repr == Repr::View {
            self.ins().i32_wrap_i64();
        }
        self.ins().i32_const(site).call(record);
        if queued {
            self.ins().end();
        }
        self.ins().end().end();
        Ok(())
    }

    fn move_block_fields(
        &mut self,
        block: u32,
        layout: &BlockLayout,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        for field in layout.fields.iter().rev() {
            if self.emitter.holds_addresses(field.ty) {
                self.move_field(
                    block,
                    field.offset,
                    field.ty,
                    field.repr,
                    movement,
                    arguments,
                )?;
            }
        }
        Ok(())
    }

    fn holds_addresses_in(&self, layout: &BlockLayout) -> bool {
        layout
            .fields
            .iter()
            .any(|field| self.emitter.holds_addresses(field.ty))
    }

    pub(super) fn duplicate(
        &mut self,
        source: u32,
        layout: &BlockLayout,
    ) -> Result<u32, EmitError> {
        let size = layout.size.next_multiple_of(8).max(8);
        let site = self.emitter.site(self.span);
        let block = self.allocate(Size::Constant(size), site)?;
        self.ins()
            .local_get(block)
            .local_get(source)
            .i32_const(layout.size as i32)
            .memory_copy(0, 0);
        Ok(block)
    }

    pub(super) fn relocated_pointer(&mut self, arguments: &Arguments) -> u32 {
        let moved = self.local(ValType::I32);
        self.ins()
            .local_get(arguments.value)
            .local_get(arguments.delta)
            .i32_add()
            .local_set(moved);
        moved
    }

    fn move_record(
        &mut self,
        layout: &BlockLayout,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        self.return_unless_in_range(arguments, arguments.value);
        let block = match movement {
            Movement::Copy => self.duplicate(arguments.value, layout)?,
            Movement::Relocate => self.relocated_pointer(arguments),
        };
        self.move_block_fields(block, layout, movement, arguments)?;
        self.ins().local_get(block);
        if matches!(movement, Movement::Copy) {
            self.ins().local_get(arguments.delta).i32_add();
        }
        Ok(())
    }

    fn move_sum(
        &mut self,
        variants: &[BlockLayout],
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        self.return_unless_in_range(arguments, arguments.value);
        let result = self.local(ValType::I32);
        let source = match movement {
            Movement::Copy => arguments.value,
            Movement::Relocate => self.relocated_pointer(arguments),
        };
        let tag = self.local(ValType::I32);
        self.ins()
            .local_get(source)
            .i32_load(memory_argument(offset_of_tag(), 2))
            .local_set(tag);
        let indices: Vec<usize> = match movement {
            Movement::Copy => (0..variants.len()).collect(),
            Movement::Relocate => (0..variants.len())
                .filter(|&index| self.holds_addresses_in(&variants[index]))
                .collect(),
        };
        self.ins().local_get(source).local_set(result);
        self.branch_on(
            tag,
            &indices,
            BlockType::Empty,
            &mut |generator, index| {
                let layout = &variants[index];
                let block = match movement {
                    Movement::Copy => generator.duplicate(source, layout)?,
                    Movement::Relocate => source,
                };
                generator.move_block_fields(block, layout, movement, arguments)?;
                generator.ins().local_get(block).local_set(result);
                Ok(())
            },
            &mut |_| Ok(()),
        )?;
        self.ins().local_get(result);
        if matches!(movement, Movement::Copy) {
            self.ins().local_get(arguments.delta).i32_add();
        }
        Ok(())
    }

    fn move_union(
        &mut self,
        ty: TypeId,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let members = self.unions(ty)?;
        let member = self.union_member(arguments.value);
        let payload = self.union_payload(arguments.value);
        let indices: Vec<usize> = (0..members.len())
            .filter(|&index| self.emitter.holds_addresses(members[index]))
            .collect();
        self.branch_on(
            member,
            &indices,
            BlockType::Empty,
            &mut |generator, index| {
                generator.move_part(members[index], payload, Repr::Tag, movement, arguments)
            },
            &mut |_| Ok(()),
        )?;
        self.union_of(member, payload);
        Ok(())
    }

    fn view_parts(&mut self, arguments: &Arguments) -> (u32, u32) {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(arguments.value);
        self.ins().local_set(length);
        self.view_address(arguments.value);
        self.ins().local_set(address);
        self.ins()
            .local_get(length)
            .i32_eqz()
            .if_(BlockType::Empty)
            .i64_const(0)
            .return_()
            .end();
        self.in_range(address, arguments.low, arguments.high);
        self.ins()
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(arguments.value)
            .return_()
            .end();
        (length, address)
    }

    fn move_text(&mut self, movement: Movement, arguments: &Arguments) -> Result<(), EmitError> {
        let (length, address) = self.view_parts(arguments);
        match movement {
            Movement::Copy => self.copy_storage(length, address, 1, None, arguments),
            Movement::Relocate => self.relocated_view(address, arguments),
        }
    }

    fn move_array(
        &mut self,
        item: TypeId,
        stride: u32,
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let (length, address) = self.view_parts(arguments);
        let items = self
            .emitter
            .holds_addresses(item)
            .then_some((item, self.emitter.layouts.repr(item)));
        match movement {
            Movement::Copy => self.copy_storage(length, address, stride, items, arguments),
            Movement::Relocate => {
                let moved = self.local(ValType::I32);
                self.ins()
                    .local_get(address)
                    .local_get(arguments.delta)
                    .i32_add()
                    .local_set(moved);
                if let Some((item, _)) = items {
                    self.move_column(
                        moved,
                        length,
                        stride,
                        (item, 0),
                        Movement::Relocate,
                        arguments,
                    )?;
                }
                self.view_over(moved, arguments);
                Ok(())
            }
        }
    }

    fn move_indexed_storage(
        &mut self,
        stride: u32,
        fields: &[(TypeId, u32)],
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let (length, address) = self.view_parts(arguments);
        let moved = self.local(ValType::I32);
        match movement {
            Movement::Copy => {
                let header = self.local(ValType::I32);
                let bytes = self.local(ValType::I32);
                self.ins()
                    .local_get(address)
                    .i32_const(MAP_HEADER_SIZE as i32)
                    .i32_sub()
                    .local_tee(header)
                    .i32_load(memory_argument(
                        offset_of!(MapHeader, index_capacity) as u32,
                        2,
                    ))
                    .i32_const(4)
                    .i32_mul()
                    .local_get(header)
                    .i32_load(memory_argument(
                        offset_of!(MapHeader, index_offset) as u32,
                        2,
                    ))
                    .i32_add()
                    .i32_const(MAP_HEADER_SIZE as i32 + 7)
                    .i32_add()
                    .i32_const(-8)
                    .i32_and()
                    .local_set(bytes);
                let site = self.emitter.site(self.span);
                let destination = self.allocate(Size::Local(bytes), site)?;
                self.ins()
                    .local_get(destination)
                    .local_get(header)
                    .local_get(bytes)
                    .memory_copy(0, 0)
                    .local_get(destination)
                    .i32_const(MAP_HEADER_SIZE as i32)
                    .i32_add()
                    .local_set(moved);
            }
            Movement::Relocate => {
                self.ins()
                    .local_get(address)
                    .local_get(arguments.delta)
                    .i32_add()
                    .local_set(moved);
            }
        }
        let children: Vec<_> = fields
            .iter()
            .copied()
            .filter(|(ty, _)| self.emitter.holds_addresses(*ty))
            .collect();
        for child in children {
            self.move_column(moved, length, stride, child, movement, arguments)?;
        }
        if matches!(movement, Movement::Copy) {
            self.ins()
                .local_get(moved)
                .local_get(arguments.delta)
                .i32_add()
                .local_set(moved);
        }
        self.view_over(moved, arguments);
        Ok(())
    }

    fn move_column(
        &mut self,
        block: u32,
        length: u32,
        stride: u32,
        (ty, offset): (TypeId, u32),
        movement: Movement,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        if self.emitter.compound(ty) {
            return self.defer(movement.kind(), ty, block, offset, Some((length, stride)));
        }
        let repr = self.emitter.layouts.repr(ty);
        self.counted_loop(length, &mut |g, index| {
            let slot = g.item_address(block, index, stride);
            g.move_field(slot, offset, ty, repr, movement, arguments)
        })
    }

    pub(super) fn item_address(&mut self, start: u32, index: u32, stride: u32) -> u32 {
        let slot = self.local(ValType::I32);
        self.ins()
            .local_get(start)
            .local_get(index)
            .i32_const(stride as i32)
            .i32_mul()
            .i32_add()
            .local_set(slot);
        slot
    }

    fn relocated_view(&mut self, address: u32, arguments: &Arguments) -> Result<(), EmitError> {
        let moved = self.local(ValType::I32);
        self.ins()
            .local_get(address)
            .local_get(arguments.delta)
            .i32_add()
            .local_set(moved);
        self.view_over(moved, arguments);
        Ok(())
    }

    fn view_over(&mut self, address: u32, arguments: &Arguments) {
        self.ins()
            .local_get(arguments.value)
            .i64_const(-(1i64 << 32))
            .i64_and()
            .local_get(address)
            .i64_extend_i32_u()
            .i64_or();
    }

    pub(super) fn copy_storage(
        &mut self,
        length: u32,
        address: u32,
        stride: u32,
        items: Option<(TypeId, Repr)>,
        arguments: &Arguments,
    ) -> Result<(), EmitError> {
        let total = self.local(ValType::I64);
        let size = self.local(ValType::I32);
        let capacity = if matches!(items, Some((_, Repr::Pointer))) {
            let cap = self.local(ValType::I32);
            self.ins()
                .local_get(length)
                .i32_const(1)
                .i32_add()
                .local_set(cap);
            cap
        } else {
            length
        };
        self.ins()
            .local_get(capacity)
            .i64_extend_i32_u()
            .i64_const(i64::from(stride))
            .i64_mul()
            .i64_const(i64::from(STORAGE_HEADER_SIZE) + 7)
            .i64_add()
            .i64_const(-8)
            .i64_and()
            .local_tee(total)
            .i64_const(LARGEST_ALLOCATION)
            .i64_gt_u()
            .if_(BlockType::Empty);
        let site = self.emitter.site(self.span);
        self.defect(tero_rules::memory::defect::MEMORY, site)?;
        self.ins()
            .end()
            .local_get(total)
            .i32_wrap_i64()
            .local_set(size);
        let block = self.allocate(Size::Local(size), site)?;
        let start = self.local(ValType::I32);
        self.ins()
            .local_get(block)
            .i32_const(STORAGE_HEADER_SIZE as i32)
            .i32_add()
            .local_set(start)
            .local_get(block)
            .local_get(capacity)
            .i32_store(memory_argument(offset::STORAGE_CAPACITY, 2))
            .local_get(block)
            .local_get(length)
            .i32_store(memory_argument(offset::STORAGE_USED, 2))
            .local_get(start)
            .local_get(address)
            .local_get(length)
            .i32_const(stride as i32)
            .i32_mul()
            .memory_copy(0, 0);
        if let Some((item, _)) = items {
            self.move_column(start, length, stride, (item, 0), Movement::Copy, arguments)?;
        }
        self.ins()
            .local_get(start)
            .local_get(arguments.delta)
            .i32_add()
            .local_set(start);
        self.view_of(start, length);
        Ok(())
    }
}

fn offset_of_tag() -> u32 {
    tero_abi::SUM_TAG_OFFSET
}
