mod calls;
mod keys;

use std::collections::HashMap;

use tero_abi::{
    CollectionKind, KeyKind, RuntimeImport, SCRATCH_SIZE, TEMPLATE_CAPTURE, TEMPLATE_TEXT,
    VIEW_MAX_LEN,
};
use tero_base::Span;
use tero_core::{Element, GrowOp, Operand, TemplatePiece, TypeId, TypeKind};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::{Repr, Shape};
use crate::module::LINK_GLOBAL_TABLE_BASE;
use crate::program::{Emitter, memory_argument};

pub(crate) use keys::{KeyFunctions, load_slot};

#[derive(Default)]
pub(crate) struct StorageState {
    scratch: Option<u32>,
    kinds: HashMap<(TypeId, Option<TypeId>), u32>,
    templates: HashMap<Vec<(bool, String)>, u32>,
    pub(crate) keys: HashMap<TypeId, KeyFunctions>,
}

fn memory_defect_rule() -> tero_rules::RuleId {
    tero_rules::memory::defect::MEMORY
}

pub(crate) struct CollectionInfo {
    pub kind: u32,
    pub stride: u32,
    pub value_type: Option<TypeId>,
    pub value_offset: u32,
    pub functions: Option<KeyFunctions>,
}

impl Emitter<'_> {
    pub(crate) fn scratch(&mut self) -> u32 {
        if let Some(offset) = self.storage.scratch {
            return offset;
        }
        let offset = self.module.add_static(&[0; SCRATCH_SIZE as usize], 8);
        self.storage.scratch = Some(offset);
        offset
    }

    fn key_kind(&self, key: TypeId) -> (KeyKind, u32) {
        let layout = self.layouts.get(key);
        match (layout.repr, &layout.shape) {
            (Repr::View, Shape::String) => (KeyKind::String, 8),
            (Repr::Bool | Repr::Tag | Repr::Int | Repr::Address | Repr::Empty, _) => {
                (KeyKind::Bitwise, layout.repr.slot().size)
            }
            _ => (KeyKind::Callbacks, layout.repr.slot().size),
        }
    }

    pub(crate) fn collection(
        &mut self,
        ty: TypeId,
        entry_record: Option<TypeId>,
        span: Span,
    ) -> Result<CollectionInfo, EmitError> {
        let (key_type, value_type, stride, value_offset) = match &self.layouts.get(ty).shape {
            Shape::Map { key, value, entry } => (
                *key,
                Some(*value),
                entry.size,
                entry.fields.get(1).map_or(0, |field| field.offset),
            ),
            Shape::Set { item, stride } => (*item, None, *stride, *stride),
            _ => {
                return Err(EmitError::Internal(format!(
                    "type {} is not a map or a set",
                    ty.0
                )));
            }
        };
        let (key_kind, key_size) = self.key_kind(key_type);
        let functions = match key_kind {
            KeyKind::Callbacks => Some(self.key_functions(key_type, span)?),
            _ => None,
        };
        let value_size = value_type.map_or(0, |value| self.layouts.repr(value).slot().size);
        let cache_key = (ty, entry_record);
        let kind = match self.storage.kinds.get(&cache_key) {
            Some(&kind) => kind,
            None => {
                let (block_size, key_offset, entry_value_offset) = match entry_record {
                    Some(record) => match &self.layouts.get(record).shape {
                        Shape::Record(block) if block.fields.len() == 2 => {
                            (block.size, block.fields[0].offset, block.fields[1].offset)
                        }
                        _ => {
                            return Err(EmitError::Internal(format!(
                                "type {} is not an Entry record",
                                record.0
                            )));
                        }
                    },
                    None => (0, 0, 0),
                };
                let record = CollectionKind {
                    stride,
                    key_size,
                    value_offset,
                    value_size,
                    key_kind: key_kind as u32,
                    entry_block_size: block_size,
                    entry_key_offset: key_offset,
                    entry_value_offset,
                };
                let words = [
                    record.stride,
                    record.key_size,
                    record.value_offset,
                    record.value_size,
                    record.key_kind,
                    record.entry_block_size,
                    record.entry_key_offset,
                    record.entry_value_offset,
                ];
                let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
                let kind = self.module.add_static(&bytes, 4);
                self.storage.kinds.insert(cache_key, kind);
                kind
            }
        };
        Ok(CollectionInfo {
            kind,
            stride,
            value_type,
            value_offset,
            functions,
        })
    }

    fn template_records(&mut self, pieces: &[TemplatePiece]) -> u32 {
        let key: Vec<(bool, String)> = pieces
            .iter()
            .map(|piece| match piece {
                TemplatePiece::Text(text) => (false, text.clone()),
                TemplatePiece::Capture => (true, String::new()),
            })
            .collect();
        if let Some(&records) = self.storage.templates.get(&key) {
            return records;
        }
        let texts: Vec<Option<u32>> = key
            .iter()
            .map(|(capture, text)| (!capture && !text.is_empty()).then(|| self.literal(text)))
            .collect();
        let records = self.module.static_len();
        let mut bytes = Vec::new();
        for (index, ((capture, text), literal)) in key.iter().zip(&texts).enumerate() {
            let own = records + index as u32 * 12;
            let (kind, offset, length) = if *capture {
                (TEMPLATE_CAPTURE, 0, 0)
            } else {
                match literal {
                    Some(address) => (
                        TEMPLATE_TEXT,
                        (*address as i64 - own as i64) as i32,
                        text.len() as u32,
                    ),
                    None => (TEMPLATE_TEXT, 0, 0),
                }
            };
            bytes.extend_from_slice(&kind.to_le_bytes());
            bytes.extend_from_slice(&offset.to_le_bytes());
            bytes.extend_from_slice(&length.to_le_bytes());
        }
        let placed = self.module.add_static(&bytes, 16);
        debug_assert_eq!(placed, records);
        self.storage.templates.insert(key, placed);
        placed
    }

    pub(crate) fn variant_named(&self, ty: TypeId, name: &str) -> Result<u32, EmitError> {
        match &self.program.type_def(ty).kind {
            TypeKind::Sum { variants } => variants
                .iter()
                .position(|variant| variant.name == name)
                .map(|index| index as u32)
                .ok_or_else(|| EmitError::Internal(format!("type {} has no variant {name}", ty.0))),
            _ => Err(EmitError::Internal(format!("type {} is not a sum", ty.0))),
        }
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn site_here(&mut self) -> i32 {
        let span = self.span;
        self.emitter.site(span)
    }

    pub(crate) fn call_runtime(&mut self, import: RuntimeImport) -> Result<(), EmitError> {
        let function = self.emitter.module.import_runtime(import)?;
        if import.syncs_registers() {
            self.sync_out();
        }
        self.ins().call(function);
        if import.syncs_registers() {
            self.sync_in();
        }
        Ok(())
    }

    pub(crate) fn spill(&mut self, operand: &Operand) -> Result<(Repr, Vec<u32>), EmitError> {
        let repr = self.operand(operand)?;
        let mut locals = Vec::new();
        for &ty in repr.wasm().iter().rev() {
            let local = self.new_local(ty);
            self.ins().local_set(local);
            locals.push(local);
        }
        locals.reverse();
        Ok((repr, locals))
    }

    pub(crate) fn store_value(&mut self, repr: Repr, address: u32, offset: u32, values: &[u32]) {
        match repr {
            Repr::Empty => {}
            Repr::Bool => {
                self.ins()
                    .local_get(address)
                    .local_get(values[0])
                    .i32_store8(memory_argument(offset, 0));
            }
            Repr::Tag | Repr::Pointer => {
                self.ins()
                    .local_get(address)
                    .local_get(values[0])
                    .i32_store(memory_argument(offset, 2));
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins()
                    .local_get(address)
                    .local_get(values[0])
                    .i64_store(memory_argument(offset, 3));
            }
            Repr::Float => {
                self.ins()
                    .local_get(address)
                    .local_get(values[0])
                    .f64_store(memory_argument(offset, 3));
            }
            Repr::Decimal => {
                self.ins()
                    .local_get(address)
                    .local_get(values[0])
                    .i64_store(memory_argument(offset, 3))
                    .local_get(address)
                    .local_get(values[1])
                    .i64_store(memory_argument(offset + 8, 3));
            }
        }
    }

    pub(crate) fn load_value(&mut self, repr: Repr, address: u32, offset: u32) {
        match repr {
            Repr::Empty => {}
            Repr::Bool => {
                self.ins()
                    .local_get(address)
                    .i32_load8_u(memory_argument(offset, 0));
            }
            Repr::Tag | Repr::Pointer => {
                self.ins()
                    .local_get(address)
                    .i32_load(memory_argument(offset, 2));
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins()
                    .local_get(address)
                    .i64_load(memory_argument(offset, 3));
            }
            Repr::Float => {
                self.ins()
                    .local_get(address)
                    .f64_load(memory_argument(offset, 3));
            }
            Repr::Decimal => {
                self.ins()
                    .local_get(address)
                    .i64_load(memory_argument(offset, 3))
                    .local_get(address)
                    .i64_load(memory_argument(offset + 8, 3));
            }
        }
    }

    pub(crate) fn push_floor(&mut self, consumes: bool) {
        if consumes {
            let mark = self.mark_local();
            self.ins().local_get(mark);
        } else {
            self.ins().i32_const(0);
        }
    }

    pub(crate) fn push_view_length(&mut self, view: u32) {
        self.ins()
            .local_get(view)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64()
            .i32_const(VIEW_MAX_LEN as i32)
            .i32_and();
    }

    pub(crate) fn push_view_address(&mut self, view: u32) {
        self.ins().local_get(view).i32_wrap_i64();
    }

    pub(crate) fn push_table_index(&mut self, slot: Option<u32>) {
        match slot {
            Some(slot) => {
                self.ins()
                    .global_get(LINK_GLOBAL_TABLE_BASE)
                    .i32_const(slot as i32)
                    .i32_add();
            }
            None => {
                self.ins().i32_const(0);
            }
        }
    }

    pub(crate) fn operand_type(&self, operand: &Operand) -> Result<TypeId, EmitError> {
        match operand {
            Operand::Local { local, .. } => Ok(self.function.locals[local.0 as usize].ty),
            Operand::Constant(id) => Ok(self.emitter.program.constants[id.0 as usize].ty),
            Operand::Literal(_) => Err(EmitError::Internal(
                "a literal where a collection was expected".to_string(),
            )),
        }
    }

    pub(crate) fn array_stride(&self, ty: TypeId) -> Result<(TypeId, Repr, u32), EmitError> {
        match &self.emitter.layouts.get(ty).shape {
            Shape::Array { item, stride } => Ok((*item, self.emitter.layouts.repr(*item), *stride)),
            _ => Err(EmitError::Internal(format!(
                "type {} is not an array",
                ty.0
            ))),
        }
    }

    pub(crate) fn spread_array_literal(
        &mut self,
        ty: TypeId,
        items: &[Element],
    ) -> Result<Repr, EmitError> {
        let (_, item_repr, stride) = self.array_stride(ty)?;
        if items.is_empty() {
            self.ins().i64_const(0);
            return Ok(Repr::View);
        }
        let site = self.site_here();
        let total = self.new_local(ValType::I64);
        self.ins().i64_const(0).local_set(total);
        let mut spread_views = Vec::new();
        for element in items {
            match element {
                Element::Item(_) => {
                    self.ins()
                        .local_get(total)
                        .i64_const(1)
                        .i64_add()
                        .local_set(total);
                    spread_views.push(None);
                }
                Element::Spread(operand) => {
                    let (_, values) = self.spill(operand)?;
                    self.ins().local_get(total);
                    self.push_view_length(values[0]);
                    self.ins().i64_extend_i32_u().i64_add().local_set(total);
                    spread_views.push(Some(values[0]));
                }
            }
        }
        let span = self.span;
        self.ins()
            .local_get(total)
            .i64_const(i64::from(VIEW_MAX_LEN))
            .i64_gt_u()
            .if_(BlockType::Empty);
        self.defect(memory_defect_rule(), span)?;
        self.ins().end();
        self.ins()
            .i32_const(stride as i32)
            .local_get(total)
            .i32_wrap_i64()
            .i32_const(site);
        self.call_runtime(RuntimeImport::StorageAllocate)?;
        let view = self.new_local(ValType::I64);
        let cursor = self.new_local(ValType::I32);
        self.ins().local_set(view);
        self.push_view_address(view);
        self.ins().local_set(cursor);
        for (element, spread) in items.iter().zip(&spread_views) {
            match (element, spread) {
                (Element::Item(operand), _) => {
                    let (_, values) = self.spill(operand)?;
                    self.store_value(item_repr, cursor, 0, &values);
                    self.ins()
                        .local_get(cursor)
                        .i32_const(stride as i32)
                        .i32_add()
                        .local_set(cursor);
                }
                (Element::Spread(_), Some(source)) => {
                    let bytes = self.new_local(ValType::I32);
                    self.push_view_length(*source);
                    self.ins()
                        .i32_const(stride as i32)
                        .i32_mul()
                        .local_set(bytes);
                    self.ins().local_get(cursor);
                    self.push_view_address(*source);
                    self.ins()
                        .local_get(bytes)
                        .memory_copy(0, 0)
                        .local_get(cursor)
                        .local_get(bytes)
                        .i32_add()
                        .local_set(cursor);
                }
                (Element::Spread(_), None) => {}
            }
        }
        self.ins().local_get(view);
        Ok(Repr::View)
    }

    pub(crate) fn grow(
        &mut self,
        op: GrowOp,
        ty: TypeId,
        base: &Operand,
        args: &[Operand],
        consumes: bool,
    ) -> Result<Repr, EmitError> {
        let site = self.site_here();
        let span = self.span;
        match op {
            GrowOp::Append | GrowOp::Prepend => {
                let (_, item_repr, stride) = self.array_stride(ty)?;
                let (_, values) = self.spill(&args[0])?;
                self.operand(base)?;
                self.ins().i32_const(stride as i32).i32_const(1);
                if op == GrowOp::Append {
                    self.push_floor(consumes);
                    self.ins().i32_const(site);
                    self.call_runtime(RuntimeImport::StorageGrow)?;
                } else {
                    self.ins().i32_const(site);
                    self.call_runtime(RuntimeImport::StoragePrepend)?;
                }
                let view = self.new_local(ValType::I64);
                let slot = self.new_local(ValType::I32);
                self.ins().local_set(view);
                self.push_view_address(view);
                if op == GrowOp::Append {
                    self.push_view_length(view);
                    self.ins()
                        .i32_const(1)
                        .i32_sub()
                        .i32_const(stride as i32)
                        .i32_mul()
                        .i32_add();
                }
                self.ins().local_set(slot);
                self.store_value(item_repr, slot, 0, &values);
                self.ins().local_get(view);
            }
            GrowOp::Concat => {
                let stride = match &self.emitter.layouts.get(ty).shape {
                    Shape::Array { stride, .. } => *stride,
                    Shape::String => 1,
                    _ => {
                        return Err(EmitError::Internal(format!(
                            "type {} cannot be concatenated",
                            ty.0
                        )));
                    }
                };
                self.operand(base)?;
                self.operand(&args[0])?;
                self.ins().i32_const(stride as i32);
                self.push_floor(consumes);
                self.ins().i32_const(site);
                self.call_runtime(RuntimeImport::StorageConcat)?;
            }
            GrowOp::MapInsert => {
                let info = self.emitter.collection(ty, None, span)?;
                self.insert_entry(
                    |emitter| emitter.operand(base).map(|_| ()),
                    &info,
                    &args[0],
                    Some(&args[1]),
                    consumes,
                    site,
                )?;
            }
            GrowOp::SetInsert => {
                let info = self.emitter.collection(ty, None, span)?;
                self.insert_entry(
                    |emitter| emitter.operand(base).map(|_| ()),
                    &info,
                    &args[0],
                    None,
                    consumes,
                    site,
                )?;
            }
        }
        Ok(Repr::View)
    }

    fn insert_entry(
        &mut self,
        push_base: impl FnOnce(&mut Self) -> Result<(), EmitError>,
        info: &CollectionInfo,
        key: &Operand,
        value: Option<&Operand>,
        consumes: bool,
        site: i32,
    ) -> Result<(), EmitError> {
        let scratch_offset = self.emitter.scratch();
        let scratch = self.new_local(ValType::I32);
        self.static_address(scratch_offset);
        self.ins().local_set(scratch);
        let (key_repr, key_values) = self.spill(key)?;
        self.store_value(key_repr, scratch, 0, &key_values);
        if let Some(value) = value {
            let (value_repr, value_values) = self.spill(value)?;
            self.store_value(value_repr, scratch, info.value_offset, &value_values);
        }
        push_base(self)?;
        self.static_address(info.kind);
        self.ins().local_get(scratch);
        self.push_table_index(info.functions.map(|functions| functions.equal_slot));
        self.push_table_index(info.functions.map(|functions| functions.hash_slot));
        self.push_floor(consumes);
        self.ins().i32_const(site);
        self.call_runtime(RuntimeImport::MapInsert)
    }

    pub(crate) fn map_literal(
        &mut self,
        ty: TypeId,
        entries: &[(Operand, Operand)],
    ) -> Result<Repr, EmitError> {
        let site = self.site_here();
        let span = self.here();
        let info = self.emitter.collection(ty, None, span)?;
        let view = self.new_local(ValType::I64);
        self.ins().i64_const(0).local_set(view);
        for (key, value) in entries {
            self.insert_entry(
                |emitter| {
                    emitter.ins().local_get(view);
                    Ok(())
                },
                &info,
                key,
                Some(value),
                true,
                site,
            )?;
            self.ins().local_set(view);
        }
        self.ins().local_get(view);
        Ok(Repr::View)
    }

    pub(crate) fn set_literal(&mut self, ty: TypeId, items: &[Operand]) -> Result<Repr, EmitError> {
        let site = self.site_here();
        let span = self.here();
        let info = self.emitter.collection(ty, None, span)?;
        let view = self.new_local(ValType::I64);
        self.ins().i64_const(0).local_set(view);
        for item in items {
            self.insert_entry(
                |emitter| {
                    emitter.ins().local_get(view);
                    Ok(())
                },
                &info,
                item,
                None,
                true,
                site,
            )?;
            self.ins().local_set(view);
        }
        self.ins().local_get(view);
        Ok(Repr::View)
    }

    pub(crate) fn some_value(
        &mut self,
        option: TypeId,
        payload: &[u32],
        site: i32,
    ) -> Result<u32, EmitError> {
        let some = self.emitter.variant_named(option, "Some")?;
        let layout = match &self.emitter.layouts.get(option).shape {
            Shape::Sum { variants } => variants[some as usize].clone(),
            _ => return Err(EmitError::Internal("an option is not a sum".to_string())),
        };
        let block = self.allocate(Size::Constant(layout.size), site)?;
        self.ins()
            .local_get(block)
            .i32_const(some as i32)
            .i32_store(memory_argument(0, 2));
        if let Some(field) = layout.fields.first() {
            self.store_value(field.repr, block, field.offset, payload);
        }
        Ok(block)
    }

    pub(crate) fn none_value(&mut self, option: TypeId) -> Result<(), EmitError> {
        let none = self.emitter.variant_named(option, "None")?;
        match self.emitter.static_variant(option, none, &[])? {
            Some(block) => {
                self.static_address(block);
                Ok(())
            }
            None => Err(EmitError::Internal("None has fields".to_string())),
        }
    }

    pub(crate) fn match_template(
        &mut self,
        value: &Operand,
        pieces: &[TemplatePiece],
        result: TypeId,
    ) -> Result<Repr, EmitError> {
        let site = self.site_here();
        let records = self.emitter.template_records(pieces);
        self.operand(value)?;
        self.static_address(records);
        self.ins().i32_const(pieces.len() as i32).i32_const(site);
        self.call_runtime(RuntimeImport::StringMatchTemplate)?;
        let captures = self.new_local(ValType::I64);
        self.ins()
            .local_tee(captures)
            .i64_const(tero_abi::TEMPLATE_NO_MATCH)
            .i64_eq()
            .if_(BlockType::Result(ValType::I32));
        self.none_value(result)?;
        self.ins().else_();
        let block = self.some_value(result, &[captures], site)?;
        self.ins().local_get(block).end();
        Ok(Repr::Pointer)
    }
}
