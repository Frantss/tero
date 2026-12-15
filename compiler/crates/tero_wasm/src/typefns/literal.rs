use tero_abi::{NO_SITE, RuntimeImport, STORAGE_HEADER_SIZE, offset};
use tero_core::{TypeId, TypeKind};
use wasm_encoder::{BlockType, ValType};

use super::{Gen, Kind};
use crate::EmitError;
use crate::function::Size;
use crate::layout::{BlockLayout, Repr, Shape};
use crate::program::memory_argument;

const LARGEST_ALLOCATION: i64 = i32::MAX as i64;
const INT_BOUND: i64 = 27;
const DECIMAL_BOUND: i64 = 39;
const BOOL_BOUND: i64 = 5;
const FLOAT_BOUND: i64 = tero_abi::FLOAT_TEXT_MAX_BYTES as i64 + 1;

enum Part {
    Text(String),
    Field { offset: u32, ty: TypeId, repr: Repr },
}

fn plan(head: String, layout: &BlockLayout, names: &[String], bare: bool) -> Vec<Part> {
    if layout.fields.is_empty() {
        let text = if bare { head } else { format!("{head} {{}}") };
        return vec![Part::Text(text)];
    }
    let mut parts = Vec::new();
    for (index, (field, name)) in layout.fields.iter().zip(names).enumerate() {
        let lead = if index == 0 {
            format!("{head} {{ {name}: ")
        } else {
            format!(", {name}: ")
        };
        parts.push(Part::Text(lead));
        parts.push(Part::Field {
            offset: field.offset,
            ty: field.ty,
            repr: field.repr,
        });
    }
    parts.push(Part::Text(" }".to_string()));
    parts
}

impl<'a, 'p> Gen<'a, 'p> {
    fn type_name(&self, ty: TypeId) -> String {
        self.emitter.program.type_def(ty).name.clone()
    }

    fn record_plan(&self, ty: TypeId, layout: &BlockLayout) -> Vec<Part> {
        let names = match &self.emitter.program.type_def(ty).kind {
            TypeKind::Record { fields } => fields.iter().map(|field| field.name.clone()).collect(),
            _ => Vec::new(),
        };
        plan(self.type_name(ty), layout, &names, false)
    }

    fn variant_plans(&self, ty: TypeId, variants: &[BlockLayout]) -> Vec<Vec<Part>> {
        let TypeKind::Sum {
            variants: definitions,
        } = &self.emitter.program.type_def(ty).kind
        else {
            return Vec::new();
        };
        let owner = self.type_name(ty);
        definitions
            .iter()
            .zip(variants)
            .map(|(definition, layout)| {
                let names: Vec<String> = definition
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect();
                plan(format!("{owner}.{}", definition.name), layout, &names, true)
            })
            .collect()
    }

    pub(super) fn put_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let address = self.emitter.literal(text);
        let sp = self.emitter.globals.sp;
        self.ins()
            .global_get(sp)
            .global_get(crate::LINK_GLOBAL_STATIC_BASE)
            .i32_const(address as i32)
            .i32_add()
            .i32_const(text.len() as i32)
            .memory_copy(0, 0)
            .global_get(sp)
            .i32_const(text.len() as i32)
            .i32_add()
            .global_set(sp);
    }

    pub(super) fn put_byte(&mut self, byte: u8) {
        let sp = self.emitter.globals.sp;
        self.ins()
            .global_get(sp)
            .i32_const(i32::from(byte))
            .i32_store8(memory_argument(0, 0))
            .global_get(sp)
            .i32_const(1)
            .i32_add()
            .global_set(sp);
    }

    fn put_local_byte(&mut self, byte: u32) {
        let sp = self.emitter.globals.sp;
        self.ins()
            .global_get(sp)
            .local_get(byte)
            .i32_store8(memory_argument(0, 0))
            .global_get(sp)
            .i32_const(1)
            .i32_add()
            .global_set(sp);
    }

    fn put_int(&mut self, value: u32) -> Result<(), EmitError> {
        let write_int = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteInt)?;
        let sp = self.emitter.globals.sp;
        let first = self.local(ValType::I32);
        self.ins().global_get(sp).local_set(first);
        self.sync_out();
        self.ins()
            .local_get(value)
            .i32_const(NO_SITE)
            .call(write_int);
        self.sync_in();
        let end = self.local(ValType::I32);
        self.ins().global_get(sp).local_set(end);
        self.group_digits(first, end);
        self.put_byte(b'i');
        Ok(())
    }

    fn group_digits(&mut self, first: u32, end: u32) {
        let sp = self.emitter.globals.sp;
        let digits = self.local(ValType::I32);
        let groups = self.local(ValType::I32);
        let source = self.local(ValType::I32);
        let target = self.local(ValType::I32);
        let run = self.local(ValType::I32);
        self.ins()
            .local_get(first)
            .local_get(first)
            .i32_load8_u(memory_argument(0, 0))
            .i32_const(i32::from(b'-'))
            .i32_eq()
            .i32_add()
            .local_set(digits)
            .local_get(end)
            .local_get(digits)
            .i32_sub()
            .i32_const(1)
            .i32_sub()
            .i32_const(3)
            .i32_div_s()
            .local_set(groups)
            .local_get(groups)
            .if_(BlockType::Empty)
            .local_get(end)
            .local_tee(source)
            .local_get(groups)
            .i32_add()
            .local_tee(target)
            .local_get(end)
            .global_get(sp)
            .local_get(end)
            .i32_sub()
            .memory_copy(0, 0)
            .global_get(sp)
            .local_get(groups)
            .i32_add()
            .global_set(sp)
            .i32_const(0)
            .local_set(run)
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(source)
            .local_get(digits)
            .i32_eq()
            .br_if(1)
            .local_get(source)
            .i32_const(1)
            .i32_sub()
            .local_set(source)
            .local_get(run)
            .i32_const(3)
            .i32_eq()
            .if_(BlockType::Empty)
            .local_get(target)
            .i32_const(1)
            .i32_sub()
            .local_tee(target)
            .i32_const(i32::from(b'_'))
            .i32_store8(memory_argument(0, 0))
            .i32_const(0)
            .local_set(run)
            .end()
            .local_get(target)
            .i32_const(1)
            .i32_sub()
            .local_tee(target)
            .local_get(source)
            .i32_load8_u(memory_argument(0, 0))
            .i32_store8(memory_argument(0, 0))
            .local_get(run)
            .i32_const(1)
            .i32_add()
            .local_set(run)
            .br(0)
            .end()
            .end()
            .end();
    }

    fn put_float(&mut self, value: u32) -> Result<(), EmitError> {
        let write_float = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteFloatLiteral)?;
        self.sync_out();
        self.ins()
            .local_get(value)
            .i32_const(NO_SITE)
            .call(write_float);
        self.sync_in();
        self.ins().if_(BlockType::Empty);
        self.defect(tero_rules::lexical::interpolation::TEXT, NO_SITE)?;
        self.ins().end();
        self.put_byte(b'f');
        Ok(())
    }

    fn put_decimal(&mut self, value: u32) -> Result<(), EmitError> {
        let write_decimal = self
            .emitter
            .module
            .import_runtime(RuntimeImport::WriteDecimal)?;
        let sp = self.emitter.globals.sp;
        let first = self.local(ValType::I32);
        self.ins().global_get(sp).local_set(first);
        self.sync_out();
        self.ins()
            .local_get(value)
            .local_get(value + 1)
            .i32_const(NO_SITE)
            .call(write_decimal);
        self.sync_in();
        let end = self.local(ValType::I32);
        self.ins().local_get(first).local_set(end);
        self.ins()
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(end)
            .global_get(sp)
            .i32_eq()
            .br_if(1)
            .local_get(end)
            .i32_load8_u(memory_argument(0, 0))
            .i32_const(i32::from(b'.'))
            .i32_eq()
            .br_if(1)
            .local_get(end)
            .i32_const(1)
            .i32_add()
            .local_set(end)
            .br(0)
            .end()
            .end();
        self.group_digits(first, end);
        self.put_byte(b'd');
        Ok(())
    }

    fn put_escaped(&mut self, value: u32) {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(value);
        self.ins().local_set(length);
        self.view_address(value);
        self.ins().local_set(address);
        self.put_byte(b'"');
        let _ = self.counted_loop(length, &mut |generator, index| {
            let byte = generator.local(ValType::I32);
            generator
                .ins()
                .local_get(address)
                .local_get(index)
                .i32_add()
                .i32_load8_u(memory_argument(0, 0))
                .local_set(byte);
            for special in *b"\"\\{" {
                generator
                    .ins()
                    .local_get(byte)
                    .i32_const(i32::from(special))
                    .i32_eq()
                    .if_(BlockType::Empty);
                generator.put_byte(b'\\');
                generator.put_local_byte(byte);
                generator.ins().else_();
            }
            for (special, text) in [(b'\n', "\\n"), (b'\t', "\\t")] {
                generator
                    .ins()
                    .local_get(byte)
                    .i32_const(i32::from(special))
                    .i32_eq()
                    .if_(BlockType::Empty);
                generator.put_text(text);
                generator.ins().else_();
            }
            generator.put_local_byte(byte);
            for _ in 0..5 {
                generator.ins().end();
            }
            Ok(())
        });
        self.put_byte(b'"');
    }

    fn write_parts(&mut self, parts: &[Part], block: u32) -> Result<(), EmitError> {
        let split = parts
            .iter()
            .position(|p| matches!(p,Part::Field{ty,..} if self.emitter.compound(*ty)))
            .unwrap_or(parts.len());
        let (direct, deferred) = parts.split_at(split);
        for part in direct {
            match part {
                Part::Text(text) => self.put_text(text),
                Part::Field { offset, ty, repr } => {
                    if *repr == Repr::Empty {
                        self.put_text("()");
                        continue;
                    }
                    let temp = self.temps(*repr);
                    self.load(block, *offset, *repr, temp);
                    let span = self.span;
                    let function = self.emitter.literal_function(*ty, span);
                    self.push(temp, *repr);
                    self.ins().call(function);
                }
            }
        }
        for part in deferred.iter().rev() {
            match part {
                Part::Text(text) => self.defer_text(text)?,
                Part::Field { offset, ty, .. } => {
                    self.defer(Kind::Literal, *ty, block, *offset, None)?
                }
            }
        }
        Ok(())
    }

    fn bound_parts(&mut self, parts: &[Part], block: u32, total: u32) -> Result<(), EmitError> {
        let mut fixed = 0i64;
        for part in parts.iter().rev() {
            match part {
                Part::Text(text) => fixed += text.len() as i64,
                Part::Field { offset, ty, repr } => {
                    if *repr == Repr::Empty {
                        fixed += 2;
                        continue;
                    }
                    if self.emitter.compound(*ty) {
                        self.defer(Kind::LiteralBound, *ty, block, *offset, None)?;
                        continue;
                    }
                    let temp = self.temps(*repr);
                    self.load(block, *offset, *repr, temp);
                    let span = self.span;
                    let function = self.emitter.literal_bound_function(*ty, span);
                    self.push(temp, *repr);
                    self.ins()
                        .call(function)
                        .local_get(total)
                        .i64_add()
                        .local_set(total);
                }
            }
        }
        self.add_to(total, fixed);
        Ok(())
    }

    pub(super) fn add_to(&mut self, total: u32, amount: i64) {
        self.ins()
            .local_get(total)
            .i64_const(amount)
            .i64_add()
            .local_set(total);
    }

    fn brand_inner(&self, ty: TypeId) -> Option<TypeId> {
        self.emitter
            .program
            .brands
            .iter()
            .find(|(brand, _)| *brand == ty)
            .map(|(_, inner)| *inner)
    }

    pub(super) fn literal(&mut self, ty: TypeId) -> Result<(), EmitError> {
        if let Some(inner) = self.brand_inner(ty) {
            let name = self.type_name(ty);
            self.put_text(&format!("{name} {{ value: "));
            if self.emitter.compound(inner) {
                self.defer_text(" }")?;
                self.literal(inner)?;
            } else {
                self.literal(inner)?;
                self.put_text(" }");
            }
            return Ok(());
        }
        let layout = self.emitter.layouts.get(ty).clone();
        let value = 0;
        match (layout.repr, &layout.shape) {
            (Repr::Empty, _) => self.put_text("()"),
            (Repr::Bool, _) => {
                self.ins().local_get(value).if_(BlockType::Empty);
                self.put_text("true");
                self.ins().else_();
                self.put_text("false");
                self.ins().end();
            }
            (Repr::Int, _) => self.put_int(value)?,
            (Repr::Float, _) => self.put_float(value)?,
            (Repr::Decimal, _) => self.put_decimal(value)?,
            (Repr::Tag, Shape::Sum { variants }) => {
                let plans = self.variant_plans(ty, variants);
                let indices: Vec<usize> = (0..plans.len()).collect();
                self.branch_on(
                    value,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| generator.write_parts(&plans[index], value),
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::String) => self.put_escaped(value),
            (_, Shape::Record(record)) => {
                let parts = self.record_plan(ty, record);
                self.write_parts(&parts, value)?;
            }
            (_, Shape::Sum { variants }) => {
                let plans = self.variant_plans(ty, variants);
                let tag = self.tag_of(value);
                let indices: Vec<usize> = (0..plans.len()).collect();
                self.branch_on(
                    tag,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| generator.write_parts(&plans[index], value),
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Union { .. }) => {
                let members = self.unions(ty)?;
                let member = self.union_member(value);
                let payload = self.union_payload(value);
                let indices: Vec<usize> = (0..members.len()).collect();
                self.branch_on(
                    member,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| {
                        let span = generator.span;
                        let function = generator.emitter.step(Kind::Literal, members[index], span);
                        generator.ins().local_get(payload).call(function);
                        Ok(())
                    },
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Array { item, stride }) => {
                self.write_sequence(value, "[", "]", false, &[(*item, 0)], *stride)?
            }
            (_, Shape::Set { item, stride }) => {
                self.write_sequence(value, "#[", "]", false, &[(*item, 0)], *stride)?
            }
            (_, Shape::Map { entry, .. }) => {
                let fields: Vec<(TypeId, u32)> = entry
                    .fields
                    .iter()
                    .map(|field| (field.ty, field.offset))
                    .collect();
                self.write_sequence(value, "#{", "}", true, &fields, entry.size)?
            }
            (_, Shape::Function) => self.put_text("<function>"),
            (_, Shape::Time(kind)) => self.literal_time(*kind, value)?,
            (_, Shape::Address) => {
                return Err(self.unsupported("the literal text of machine addresses"));
            }
            (_, Shape::Scalar) => {
                return Err(EmitError::Internal(format!("no literal for type {}", ty.0)));
            }
        }
        Ok(())
    }

    fn write_sequence(
        &mut self,
        view: u32,
        open: &str,
        close: &str,
        pairs: bool,
        parts: &[(TypeId, u32)],
        stride: u32,
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(view);
        self.ins().local_set(length);
        self.view_address(view);
        self.ins().local_set(address);
        self.put_text(open);
        self.ins().local_get(length).if_(BlockType::Empty);
        if pairs {
            self.put_text(" ");
            self.defer_text(" }")?;
        } else {
            self.defer_text(close)?;
        }
        let signature = self.emitter.module.signature(&[ValType::I32; 2], &[]);
        let index = self.emitter.module.declare_function(signature);
        let mut entry = Gen::begin(self.emitter, 2, self.span);
        entry.ins().local_get(1).if_(BlockType::Empty);
        entry.defer_text(", ")?;
        entry.ins().end();
        let mut plan = Vec::new();
        for (position, &(ty, offset)) in parts.iter().enumerate() {
            if position == 1 {
                plan.push(Part::Text(": ".to_string()));
            }
            plan.push(Part::Field {
                ty,
                offset,
                repr: entry.emitter.layouts.repr(ty),
            });
        }
        entry.write_parts(&plan, 0)?;
        let body = entry.finish();
        self.emitter.module.define_function(index, body)?;
        let callback = self.emitter.module.add_table_entry(index);
        self.defer_slot(callback, address, 0, Some((length, stride)))?;
        self.ins().else_();
        self.put_text(close);
        self.ins().end();
        Ok(())
    }

    pub(super) fn literal_bound(&mut self, ty: TypeId) -> Result<(), EmitError> {
        if let Some(inner) = self.brand_inner(ty) {
            let extra = self.type_name(ty).len() as i64 + " { value:  }".len() as i64;
            self.literal_bound(inner)?;
            self.ins().i64_const(extra).i64_add();
            return Ok(());
        }
        let layout = self.emitter.layouts.get(ty).clone();
        let value = 0;
        let total = self.local(ValType::I64);
        match (layout.repr, &layout.shape) {
            (Repr::Empty, _) => self.add_to(total, 2),
            (Repr::Bool, _) => self.add_to(total, BOOL_BOUND),
            (Repr::Int, _) => self.add_to(total, INT_BOUND),
            (Repr::Float, _) => self.add_to(total, FLOAT_BOUND),
            (Repr::Decimal, _) => self.add_to(total, DECIMAL_BOUND),
            (Repr::Tag, Shape::Sum { variants }) => {
                let longest = self
                    .variant_plans(ty, variants)
                    .iter()
                    .map(|parts| fixed_length(parts))
                    .max()
                    .unwrap_or(0);
                self.add_to(total, longest);
            }
            (_, Shape::String) => {
                let length = self.local(ValType::I32);
                self.view_length(value);
                self.ins()
                    .local_set(length)
                    .local_get(length)
                    .i64_extend_i32_u()
                    .i64_const(2)
                    .i64_mul()
                    .local_get(total)
                    .i64_add()
                    .local_set(total);
                self.add_to(total, 2);
            }
            (_, Shape::Record(record)) => {
                let parts = self.record_plan(ty, record);
                self.bound_parts(&parts, value, total)?;
            }
            (_, Shape::Sum { variants }) => {
                let plans = self.variant_plans(ty, variants);
                let tag = self.tag_of(value);
                let indices: Vec<usize> = (0..plans.len()).collect();
                self.branch_on(
                    tag,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| generator.bound_parts(&plans[index], value, total),
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Union { .. }) => {
                let members = self.unions(ty)?;
                let member = self.union_member(value);
                let payload = self.union_payload(value);
                let indices: Vec<usize> = (0..members.len()).collect();
                self.branch_on(
                    member,
                    &indices,
                    BlockType::Empty,
                    &mut |generator, index| {
                        let span = generator.span;
                        let function =
                            generator
                                .emitter
                                .step(Kind::LiteralBound, members[index], span);
                        generator
                            .ins()
                            .local_get(payload)
                            .call(function)
                            .local_get(total)
                            .i64_add()
                            .local_set(total);
                        Ok(())
                    },
                    &mut |_| Ok(()),
                )?;
            }
            (_, Shape::Array { item, stride }) => {
                self.bound_sequence(value, total, 3, 2, &[(*item, 0)], *stride)?
            }
            (_, Shape::Set { item, stride }) => {
                self.bound_sequence(value, total, 3, 2, &[(*item, 0)], *stride)?
            }
            (_, Shape::Map { entry, .. }) => {
                let fields: Vec<(TypeId, u32)> = entry
                    .fields
                    .iter()
                    .map(|field| (field.ty, field.offset))
                    .collect();
                self.bound_sequence(value, total, 5, 4, &fields, entry.size)?
            }
            (_, Shape::Function) => self.add_to(total, "<function>".len() as i64),
            (_, Shape::Time(kind)) => self.literal_time_bound(*kind, total)?,
            (_, Shape::Address) => {
                return Err(self.unsupported("the literal text of machine addresses"));
            }
            (_, Shape::Scalar) => {
                return Err(EmitError::Internal(format!("no literal for type {}", ty.0)));
            }
        }
        self.ins().local_get(total);
        Ok(())
    }

    fn bound_sequence(
        &mut self,
        view: u32,
        total: u32,
        fixed: i64,
        per_entry: i64,
        parts: &[(TypeId, u32)],
        stride: u32,
    ) -> Result<(), EmitError> {
        let length = self.local(ValType::I32);
        let address = self.local(ValType::I32);
        self.view_length(view);
        self.ins().local_set(length);
        self.view_address(view);
        self.ins().local_set(address);
        self.add_to(total, fixed);
        self.ins()
            .local_get(length)
            .i64_extend_i32_u()
            .i64_const(per_entry)
            .i64_mul()
            .local_get(total)
            .i64_add()
            .local_set(total);
        self.ins().local_get(length).if_(BlockType::Empty);
        for &(ty, offset) in parts {
            self.defer(
                Kind::LiteralBound,
                ty,
                address,
                offset,
                Some((length, stride)),
            )?;
        }
        self.ins().end();
        Ok(())
    }

    pub(super) fn literal_text(&mut self, ty: TypeId) -> Result<(), EmitError> {
        let layout = self.emitter.layouts.get(ty).clone();
        let value = 0;
        let span = self.span;
        let bound = self.emitter.literal_bound_function(ty, span);
        let write = self.emitter.literal_function(ty, span);
        let total = self.local(ValType::I64);
        let size = self.local(ValType::I32);
        self.push(value, layout.repr);
        self.ins()
            .call(bound)
            .i64_const(i64::from(STORAGE_HEADER_SIZE) + 7)
            .i64_add()
            .i64_const(-8)
            .i64_and()
            .local_tee(total)
            .i64_const(LARGEST_ALLOCATION)
            .i64_gt_u()
            .if_(BlockType::Empty);
        let site = self.emitter.site(span);
        self.defect(tero_rules::memory::defect::MEMORY, site)?;
        self.ins()
            .end()
            .local_get(total)
            .i32_wrap_i64()
            .local_set(size);
        let block = self.allocate(Size::Local(size), site)?;
        let start = self.local(ValType::I32);
        let end = self.local(ValType::I32);
        let length = self.local(ValType::I32);
        let sp = self.emitter.globals.sp;
        self.ins()
            .local_get(block)
            .i32_const(STORAGE_HEADER_SIZE as i32)
            .i32_add()
            .local_tee(start)
            .global_set(sp);
        self.push(value, layout.repr);
        self.ins()
            .call(write)
            .global_get(sp)
            .local_tee(end)
            .local_get(start)
            .i32_sub()
            .local_set(length)
            .local_get(end)
            .i32_const(7)
            .i32_add()
            .i32_const(-8)
            .i32_and()
            .global_set(sp)
            .local_get(block)
            .global_get(sp)
            .local_get(start)
            .i32_sub()
            .i32_store(memory_argument(offset::STORAGE_CAPACITY, 2))
            .local_get(block)
            .local_get(length)
            .i32_store(memory_argument(offset::STORAGE_USED, 2));
        self.view_of(start, length);
        Ok(())
    }
}

fn fixed_length(parts: &[Part]) -> i64 {
    parts
        .iter()
        .map(|part| match part {
            Part::Text(text) => text.len() as i64,
            Part::Field { .. } => 0,
        })
        .sum()
}
