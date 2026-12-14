use tero_core::TypeId;
use wasm_encoder::{BlockType, ValType};

use super::{Gen, Kind};
use crate::EmitError;
use crate::layout::{BlockLayout, FieldLayout, Repr, Shape};
use crate::program::memory_argument;

use super::static_keys::HASH_PRIME;

impl<'a, 'p> Gen<'a, 'p> {
    pub(super) fn equal(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let layout = self.emitter.layouts.get(ty).clone();
        let first = 0;
        let second = layout.repr.wasm().len() as u32;
        if layout.repr == Repr::Pointer {
            self.shared_equal(first, second);
        }
        match (layout.repr, &layout.shape) {
            (Repr::Empty, _) => {
                self.ins().i32_const(1);
            }
            (Repr::Bool | Repr::Tag, _) => {
                self.ins().local_get(first).local_get(second).i32_eq();
            }
            (Repr::Int | Repr::Address, _) => {
                self.ins().local_get(first).local_get(second).i64_eq();
            }
            (Repr::Float, _) => {
                self.ins().local_get(first).local_get(second).f64_eq();
            }
            (Repr::Decimal, _) => {
                self.decimal_order(first, second)?;
                self.ins().i32_eqz();
            }
            (_, Shape::String) => self.equal_text(first, second),
            (_, Shape::Record(record)) => self.equal_record(record, first, second)?,
            (_, Shape::Sum { variants }) => self.equal_sum(variants, first, second)?,
            (_, Shape::Union { .. }) => self.equal_union(ty, first, second)?,
            (_, Shape::Array { item, stride }) => {
                self.equal_array(*item, *stride, first, second)?
            }
            (_, Shape::Set { stride, .. }) => {
                self.equal_indexed(ty, first, second, *stride, None)?
            }
            (_, Shape::Map { value, entry, .. }) => {
                let at = entry.fields[1].offset;
                self.equal_indexed(ty, first, second, entry.size, Some((*value, at)))?
            }
            (_, Shape::Function) => return Err(self.unsupported("equality of function values")),
            (_, Shape::Time(kind)) => self.equal_time(*kind, first, second)?,
            (_, Shape::Scalar | Shape::Address) => {
                return Err(EmitError::Internal(format!(
                    "no equality for type {}",
                    ty.0
                )));
            }
        }
        Ok(())
    }

    fn decimal_order(&mut self, first: u32, second: u32) -> Result<(), EmitError> {
        let compare = self
            .emitter
            .module
            .import_runtime(tero_abi::RuntimeImport::DecimalCompare)?;
        self.ins()
            .local_get(first)
            .local_get(first + 1)
            .local_get(second)
            .local_get(second + 1)
            .call(compare);
        Ok(())
    }

    pub(super) fn return_when(&mut self, result: i32) {
        self.ins()
            .if_(BlockType::Empty)
            .i32_const(result)
            .return_()
            .end();
    }

    pub(super) fn equal_text(&mut self, first: u32, second: u32) {
        let first_length = self.local(ValType::I32);
        let second_length = self.local(ValType::I32);
        self.view_length(first);
        self.ins().local_set(first_length);
        self.view_length(second);
        self.ins().local_set(second_length);
        self.ins()
            .local_get(first_length)
            .local_get(second_length)
            .i32_ne();
        self.return_when(0);
        let first_address = self.local(ValType::I32);
        let second_address = self.local(ValType::I32);
        self.view_address(first);
        self.ins().local_set(first_address);
        self.view_address(second);
        self.ins().local_set(second_address);
        self.ins()
            .local_get(first_address)
            .local_get(second_address)
            .i32_eq();
        self.return_when(1);
        self.counted_loop_ok(first_length, &mut |generator, index| {
            generator
                .ins()
                .local_get(first_address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .local_get(second_address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .i32_ne();
            generator.return_when(0);
        });
        self.ins().i32_const(1);
    }

    fn counted_loop_ok(&mut self, length: u32, body: &mut dyn FnMut(&mut Gen<'a, 'p>, u32)) {
        let _ = self.counted_loop(length, &mut |generator, index| {
            body(generator, index);
            Ok(())
        });
    }

    fn split_fields<'b>(&self, layout: &'b BlockLayout) -> (&'b [FieldLayout], &'b [FieldLayout]) {
        let first = layout
            .fields
            .iter()
            .position(|f| self.emitter.compound(f.ty))
            .unwrap_or(layout.fields.len());
        layout.fields.split_at(first)
    }

    fn equal_fields(
        &mut self,
        layout: &BlockLayout,
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        let (direct, deferred) = self.split_fields(layout);
        for field in direct {
            if field.repr == Repr::Empty {
                continue;
            }
            let left = self.temps(field.repr);
            let right = self.temps(field.repr);
            self.load(first, field.offset, field.repr, left);
            self.load(second, field.offset, field.repr, right);
            let span = self.span;
            let function = self.emitter.equal_function(field.ty, span);
            self.push(left, field.repr);
            self.push(right, field.repr);
            self.ins().call(function).i32_eqz();
            self.return_when(0);
        }
        for field in deferred.iter().rev() {
            if field.repr != Repr::Empty {
                self.defer_equal(field.ty, first, second, field.offset)?;
            }
        }
        Ok(())
    }

    fn equal_array(
        &mut self,
        item: TypeId,
        stride: u32,
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let other = self.local(ValType::I32);
        let left = self.local(ValType::I32);
        let right = self.local(ValType::I32);
        self.view_length(first);
        self.ins().local_set(length);
        self.view_length(second);
        self.ins()
            .local_set(other)
            .local_get(length)
            .local_get(other)
            .i32_ne();
        self.return_when(0);
        self.view_address(first);
        self.ins().local_set(left);
        self.view_address(second);
        self.ins().local_set(right);
        if self.emitter.compound(item) {
            self.ins().local_get(length).if_(BlockType::Empty);
            self.defer_equal_range(item, left, right, length, stride)?;
            self.ins().end();
        } else {
            let repr = self.emitter.layouts.repr(item);
            let span = self.span;
            let function = self.emitter.equal_function(item, span);
            self.counted_loop(length, &mut |generator, index| {
                let before = generator.item_address(left, index, stride);
                let after = generator.item_address(right, index, stride);
                let a = generator.temps(repr);
                let b = generator.temps(repr);
                generator.load(before, 0, repr, a);
                generator.load(after, 0, repr, b);
                generator.push(a, repr);
                generator.push(b, repr);
                generator.ins().call(function).i32_eqz();
                generator.return_when(0);
                Ok(())
            })?;
        }
        self.ins().i32_const(1);
        Ok(())
    }

    fn equal_indexed(
        &mut self,
        ty: TypeId,
        first: u32,
        second: u32,
        stride: u32,
        value: Option<(TypeId, u32)>,
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let other = self.local(ValType::I32);
        self.view_length(first);
        self.ins().local_set(length);
        self.view_length(second);
        self.ins()
            .local_set(other)
            .local_get(length)
            .local_get(other)
            .i32_ne();
        self.return_when(0);
        let span = self.span;
        let info = self.emitter.collection(ty, None, span)?;
        let find = self
            .emitter
            .module
            .import_runtime(tero_abi::RuntimeImport::MapFind)?;
        let left = self.local(ValType::I32);
        let right = self.local(ValType::I32);
        self.view_address(first);
        self.ins().local_set(left);
        self.view_address(second);
        self.ins().local_set(right);
        self.counted_loop(length, &mut |generator, index| {
            let entry = generator.item_address(left, index, stride);
            let found = generator.local(ValType::I32);
            generator
                .ins()
                .local_get(second)
                .global_get(crate::LINK_GLOBAL_STATIC_BASE)
                .i32_const(info.kind as i32)
                .i32_add()
                .local_get(entry);
            for slot in [
                info.functions.map(|functions| functions.equal_slot),
                info.functions.map(|functions| functions.hash_slot),
            ] {
                match slot {
                    Some(slot) => generator
                        .ins()
                        .global_get(crate::LINK_GLOBAL_TABLE_BASE)
                        .i32_const(slot as i32)
                        .i32_add(),
                    None => generator.ins().i32_const(0),
                };
            }
            generator
                .ins()
                .call(find)
                .local_tee(found)
                .i32_const(0)
                .i32_lt_s();
            generator.return_when(0);
            if let Some((ty, at)) = value {
                let other_entry = generator.item_address(right, found, stride);
                if generator.emitter.compound(ty) {
                    generator.defer_equal(ty, entry, other_entry, at)?;
                } else {
                    let repr = generator.emitter.layouts.repr(ty);
                    let span = generator.span;
                    let function = generator.emitter.equal_function(ty, span);
                    let a = generator.temps(repr);
                    let b = generator.temps(repr);
                    generator.load(entry, at, repr, a);
                    generator.load(other_entry, at, repr, b);
                    generator.push(a, repr);
                    generator.push(b, repr);
                    generator.ins().call(function).i32_eqz();
                    generator.return_when(0);
                }
            }
            Ok(())
        })?;
        self.ins().i32_const(1);
        Ok(())
    }

    fn hash_array(
        &mut self,
        item: TypeId,
        stride: u32,
        value: u32,
        hash: u32,
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(value);
        self.ins().local_set(length);
        self.view_address(value);
        self.ins().local_set(address);
        self.ins().local_get(length).i64_extend_i32_u();
        self.mix(hash);
        if self.emitter.compound(item) {
            self.ins().local_get(length).if_(BlockType::Empty);
            self.defer(Kind::Hash, item, address, 0, Some((length, stride)))?;
            self.ins().end();
        } else {
            let repr = self.emitter.layouts.repr(item);
            let span = self.span;
            let function = self.emitter.hash_function(item, span);
            self.counted_loop(length, &mut |generator, index| {
                let slot = generator.item_address(address, index, stride);
                let temp = generator.temps(repr);
                generator.load(slot, 0, repr, temp);
                generator.push(temp, repr);
                generator
                    .ins()
                    .local_get(hash)
                    .call(function)
                    .local_set(hash);
                Ok(())
            })?;
        }
        Ok(())
    }

    fn hash_unordered(
        &mut self,
        value: u32,
        hash: u32,
        stride: u32,
        parts: &[(TypeId, u32)],
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        let total = self.local(ValType::I64);
        self.view_length(value);
        self.ins().local_set(length);
        self.view_address(value);
        self.ins().local_set(address);
        self.ins().i64_const(0).local_set(total);
        self.counted_loop(length, &mut |generator, index| {
            let entry = generator.item_address(address, index, stride);
            let part = generator.local(ValType::I64);
            generator.ins().i64_const(0).local_set(part);
            for &(ty, at) in parts {
                let repr = generator.emitter.layouts.repr(ty);
                let span = generator.span;
                let function = generator.emitter.hash_function(ty, span);
                let temp = generator.temps(repr);
                generator.load(entry, at, repr, temp);
                generator.push(temp, repr);
                generator
                    .ins()
                    .local_get(part)
                    .call(function)
                    .local_set(part);
            }
            generator
                .ins()
                .local_get(total)
                .local_get(part)
                .i64_add()
                .local_set(total);
            Ok(())
        })?;
        self.ins().local_get(length).i64_extend_i32_u();
        self.mix(hash);
        self.ins().local_get(total);
        self.mix(hash);
        Ok(())
    }

    fn equal_record(
        &mut self,
        record: &BlockLayout,
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        self.equal_fields(record, first, second)?;
        self.ins().i32_const(1);
        Ok(())
    }

    pub(super) fn tag_of(&mut self, block: u32) -> u32 {
        let tag = self.local(ValType::I32);
        self.ins()
            .local_get(block)
            .i32_load(memory_argument(tero_abi::SUM_TAG_OFFSET, 2))
            .local_set(tag);
        tag
    }

    fn equal_sum(
        &mut self,
        variants: &[BlockLayout],
        first: u32,
        second: u32,
    ) -> Result<(), EmitError> {
        let first_tag = self.tag_of(first);
        let second_tag = self.tag_of(second);
        self.ins()
            .local_get(first_tag)
            .local_get(second_tag)
            .i32_ne();
        self.return_when(0);
        let indices: Vec<usize> = (0..variants.len())
            .filter(|&index| !variants[index].fields.is_empty())
            .collect();
        self.branch_on(
            first_tag,
            &indices,
            BlockType::Empty,
            &mut |generator, index| generator.equal_fields(&variants[index], first, second),
            &mut |_| Ok(()),
        )?;
        self.ins().i32_const(1);
        Ok(())
    }

    fn equal_union(&mut self, ty: TypeId, first: u32, second: u32) -> Result<(), EmitError> {
        let members = self.unions(ty)?;
        let first_member = self.union_member(first);
        let second_member = self.union_member(second);
        self.ins()
            .local_get(first_member)
            .local_get(second_member)
            .i32_ne();
        self.return_when(0);
        let first_payload = self.union_payload(first);
        let second_payload = self.union_payload(second);
        let indices: Vec<usize> = (0..members.len()).collect();
        self.branch_on(
            first_member,
            &indices,
            BlockType::Result(ValType::I32),
            &mut |generator, index| {
                let span = generator.span;
                let function = generator.emitter.step(Kind::Equal, members[index], span);
                generator
                    .ins()
                    .local_get(first_payload)
                    .local_get(second_payload)
                    .call(function);
                Ok(())
            },
            &mut |generator| {
                generator.ins().i32_const(0);
                Ok(())
            },
        )
    }

    pub(super) fn compare(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let layout = self.emitter.layouts.get(ty).clone();
        let first = 0;
        let second = layout.repr.wasm().len() as u32;
        match (layout.repr, &layout.shape) {
            (Repr::Int, _) => {
                self.ins()
                    .local_get(first)
                    .local_get(second)
                    .i64_gt_s()
                    .local_get(first)
                    .local_get(second)
                    .i64_lt_s()
                    .i32_sub();
            }
            (Repr::Bool | Repr::Tag, _) => {
                self.ins()
                    .local_get(first)
                    .local_get(second)
                    .i32_gt_u()
                    .local_get(first)
                    .local_get(second)
                    .i32_lt_u()
                    .i32_sub();
            }
            (Repr::Float, _) => {
                let first_key = self.float_key(first);
                let second_key = self.float_key(second);
                self.ins()
                    .local_get(first_key)
                    .local_get(second_key)
                    .i64_gt_s()
                    .local_get(first_key)
                    .local_get(second_key)
                    .i64_lt_s()
                    .i32_sub();
            }
            (Repr::Decimal, _) => self.decimal_order(first, second)?,
            (_, Shape::String) => self.compare_text(first, second),
            (_, Shape::Time(kind)) => self.compare_time(*kind, first, second)?,
            _ => {
                return Err(EmitError::Internal(format!(
                    "type {} has no built-in ordering",
                    ty.0
                )));
            }
        }
        Ok(())
    }

    fn float_key(&mut self, value: u32) -> u32 {
        let bits = self.local(ValType::I64);
        let key = self.local(ValType::I64);
        self.ins()
            .local_get(value)
            .i64_reinterpret_f64()
            .local_tee(bits)
            .local_get(bits)
            .i64_const(63)
            .i64_shr_s()
            .i64_const(i64::MAX)
            .i64_and()
            .i64_xor()
            .local_set(key);
        key
    }

    fn compare_text(&mut self, first: u32, second: u32) {
        let first_length = self.local(ValType::I32);
        let second_length = self.local(ValType::I32);
        let shared = self.local(ValType::I32);
        let first_address = self.local(ValType::I32);
        let second_address = self.local(ValType::I32);
        self.view_length(first);
        self.ins().local_set(first_length);
        self.view_length(second);
        self.ins().local_set(second_length);
        self.view_address(first);
        self.ins().local_set(first_address);
        self.view_address(second);
        self.ins().local_set(second_address);
        self.ins()
            .local_get(first_length)
            .local_get(second_length)
            .local_get(first_length)
            .local_get(second_length)
            .i32_lt_u()
            .select()
            .local_set(shared);
        self.counted_loop_ok(shared, &mut |generator, index| {
            let left = generator.local(ValType::I32);
            let right = generator.local(ValType::I32);
            generator
                .ins()
                .local_get(first_address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .local_set(left)
                .local_get(second_address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .local_set(right)
                .local_get(left)
                .local_get(right)
                .i32_ne()
                .if_(BlockType::Empty)
                .i32_const(1)
                .i32_const(-1)
                .local_get(left)
                .local_get(right)
                .i32_gt_u()
                .select()
                .return_()
                .end();
        });
        self.ins()
            .local_get(first_length)
            .local_get(second_length)
            .i32_gt_u()
            .local_get(first_length)
            .local_get(second_length)
            .i32_lt_u()
            .i32_sub();
    }

    pub(super) fn hash_text(&mut self, value: u32, hash: u32) {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(value);
        self.ins().local_set(length);
        self.view_address(value);
        self.ins().local_set(address);
        self.counted_loop_ok(length, &mut |generator, index| {
            generator
                .ins()
                .local_get(address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .i64_extend_i32_u();
            generator.mix(hash);
        });
    }

    pub(super) fn mix(&mut self, hash: u32) {
        self.ins()
            .local_get(hash)
            .i64_add()
            .i64_const(HASH_PRIME)
            .i64_mul()
            .local_set(hash);
    }

    pub(super) fn hash(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let layout = self.emitter.layouts.get(ty).clone();
        let value = 0;
        let seed = layout.repr.wasm().len() as u32;
        if layout.repr == Repr::Pointer {
            self.shared_hash(value, seed);
        }
        let hash = self.local(ValType::I64);
        self.ins().local_get(seed).local_set(hash);
        match (layout.repr, &layout.shape) {
            (Repr::Empty, _) => {}
            (Repr::Bool | Repr::Tag, _) => {
                self.ins().local_get(value).i64_extend_i32_u();
                self.mix(hash);
            }
            (Repr::Int | Repr::Address, _) => {
                self.ins().local_get(value);
                self.mix(hash);
            }
            (Repr::Float, _) => {
                self.ins()
                    .local_get(value)
                    .f64_const(0.0.into())
                    .f64_eq()
                    .if_(BlockType::Result(ValType::I64))
                    .i64_const(0)
                    .else_()
                    .local_get(value)
                    .i64_reinterpret_f64()
                    .end();
                self.mix(hash);
            }
            (Repr::Decimal, _) => {
                let normalize = self
                    .emitter
                    .module
                    .import_runtime(tero_abi::RuntimeImport::Decimal)?;
                let record = self.local(ValType::I32);
                self.ins()
                    .i32_const(tero_abi::DecimalOp::Normalize as i32)
                    .local_get(value)
                    .local_get(value + 1)
                    .i64_const(0)
                    .i64_const(0)
                    .call(normalize)
                    .local_set(record)
                    .local_get(record)
                    .i64_load(memory_argument(tero_abi::offset::NUMBER_RESULT_LOW, 3));
                self.mix(hash);
                self.ins()
                    .local_get(record)
                    .i64_load(memory_argument(tero_abi::offset::NUMBER_RESULT_HIGH, 3));
                self.mix(hash);
            }
            (_, Shape::String) => self.hash_text(value, hash),
            (_, Shape::Record(record)) => self.hash_fields(record, value, hash)?,
            (_, Shape::Sum { variants }) => {
                let tag = self.tag_of(value);
                self.ins().local_get(tag).i64_extend_i32_u();
                self.mix(hash);
                let indices: Vec<usize> = (0..variants.len())
                    .filter(|&index| !variants[index].fields.is_empty())
                    .collect();
                self.branch_on(
                    tag,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| generator.hash_fields(&variants[index], value, hash),
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Union { .. }) => {
                let members = self.unions(ty)?;
                let member = self.union_member(value);
                let payload = self.union_payload(value);
                self.ins().local_get(member).i64_extend_i32_u();
                self.mix(hash);
                let indices: Vec<usize> = (0..members.len()).collect();
                self.branch_on(
                    member,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| {
                        let span = generator.span;
                        let function = generator.emitter.step(Kind::Hash, members[index], span);
                        generator
                            .ins()
                            .local_get(payload)
                            .local_get(hash)
                            .call(function)
                            .local_set(hash);
                        Ok(())
                    },
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Array { item, stride }) => self.hash_array(*item, *stride, value, hash)?,
            (_, Shape::Set { item, stride }) => {
                self.hash_unordered(value, hash, *stride, &[(*item, 0)])?
            }
            (
                _,
                Shape::Map {
                    key,
                    value: item,
                    entry,
                },
            ) => {
                let at = entry.fields[1].offset;
                self.hash_unordered(value, hash, entry.size, &[(*key, 0), (*item, at)])?
            }
            (_, Shape::Function) => return Err(self.unsupported("hashing function values")),
            (_, Shape::Time(kind)) => self.hash_time(*kind, value, hash),
            (_, Shape::Scalar | Shape::Address) => {
                return Err(EmitError::Internal(format!("no hash for type {}", ty.0)));
            }
        }
        self.ins().local_get(hash);
        Ok(())
    }

    fn hash_fields(
        &mut self,
        layout: &BlockLayout,
        block: u32,
        hash: u32,
    ) -> Result<(), EmitError> {
        let (direct, deferred) = self.split_fields(layout);
        for field in direct {
            if field.repr == Repr::Empty {
                continue;
            }
            let temp = self.temps(field.repr);
            self.load(block, field.offset, field.repr, temp);
            let span = self.span;
            let function = self.emitter.hash_function(field.ty, span);
            self.push(temp, field.repr);
            self.ins().local_get(hash).call(function).local_set(hash);
        }
        for field in deferred.iter().rev() {
            if field.repr != Repr::Empty {
                self.defer(Kind::Hash, field.ty, block, field.offset, None)?;
            }
        }
        Ok(())
    }
}
