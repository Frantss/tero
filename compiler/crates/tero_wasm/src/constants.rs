use std::collections::HashMap;
use std::mem::offset_of;

use tero_abi::{MapHeader, STORAGE_HEADER_SIZE, VIEW_STORAGE_START};
use tero_base::Value;
use tero_core::{ConstantId, TypeId};

use crate::EmitError;
use crate::arith::decimal_words;
use crate::intrinsics::KeyFunctions;
use crate::layout::{Repr, Shape};
use crate::program::Emitter;
use crate::time::{name_offset, time_block};

const LINEAR_SCAN_ENTRIES: usize = 8;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Immediate {
    Empty,
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(i64, i64),
    Tag(u32),
    Pointer(u32),
    View(i64),
}

pub(crate) struct Rehash {
    pub view: i64,
    pub kind: u32,
    pub functions: Option<KeyFunctions>,
}

#[derive(Default)]
pub(crate) struct ConstantState {
    placed: HashMap<u32, Immediate>,
    relocations: Vec<u32>,
    pub rehash: Vec<Rehash>,
}

fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out[at..at + bytes.len()].copy_from_slice(bytes);
}

fn view_bits(address: u32, length: usize) -> i64 {
    i64::from(address) + (i64::from(length as u32 | VIEW_STORAGE_START) << 32)
}

fn not_a_constant(ty: TypeId) -> EmitError {
    EmitError::Internal(format!(
        "a constant of type {} does not match its value",
        ty.0
    ))
}

fn check_depth(value: &Value, span: tero_base::Span) -> Result<(), EmitError> {
    let mut stack = vec![(value, 0)];
    while let Some((parent, index)) = stack.pop() {
        let child = match parent {
            Value::Array(items)
            | Value::Set(items)
            | Value::Record(items)
            | Value::Variant { fields: items, .. } => items.get(index),
            Value::Map(entries) => entries
                .get(index / 2)
                .map(|(key, value)| if index % 2 == 0 { key } else { value }),
            _ => None,
        };
        if let Some(child) = child {
            if stack.len() == 64 {
                return Err(EmitError::NotImplemented {
                    feature: "constants nested more than 64 levels deep",
                    span: Some(span),
                });
            }
            stack.push((parent, index + 1));
            stack.push((child, 0));
        }
    }
    Ok(())
}

impl Emitter<'_> {
    pub(crate) fn constant_immediate(
        &mut self,
        id: ConstantId,
        span: tero_base::Span,
    ) -> Result<Immediate, EmitError> {
        if let Some(&immediate) = self.constants.placed.get(&id.0) {
            return Ok(immediate);
        }
        let program = self.program;
        let constant = &program.constants[id.0 as usize];
        check_depth(&constant.value, span)?;
        let repr = self.layouts.repr(constant.ty);
        let mut slot = vec![0u8; repr.slot().size as usize];
        let mut relocations = Vec::new();
        self.write_value(constant.ty, &constant.value, &mut slot, 0, &mut relocations)?;
        let immediate = match repr {
            Repr::Empty => Immediate::Empty,
            Repr::Bool => Immediate::Bool(slot[0] != 0),
            Repr::Int => Immediate::Int(i64::from_le_bytes(slot[..8].try_into().unwrap())),
            Repr::Float => Immediate::Float(f64::from_le_bytes(slot[..8].try_into().unwrap())),
            Repr::Decimal => Immediate::Decimal(
                i64::from_le_bytes(slot[..8].try_into().unwrap()),
                i64::from_le_bytes(slot[8..16].try_into().unwrap()),
            ),
            Repr::Tag => Immediate::Tag(u32::from_le_bytes(slot[..4].try_into().unwrap())),
            Repr::Pointer => Immediate::Pointer(u32::from_le_bytes(slot[..4].try_into().unwrap())),
            Repr::View => Immediate::View(i64::from_le_bytes(slot[..8].try_into().unwrap())),
            Repr::Union | Repr::Address => {
                return Err(EmitError::NotImplemented {
                    feature: "constants that are failure unions or machine addresses",
                    span: None,
                });
            }
        };
        self.constants.placed.insert(id.0, immediate);
        Ok(immediate)
    }

    fn place_image(&mut self, bytes: &[u8], align: u32, relocations: &[u32]) -> u32 {
        let offset = self.module.add_static(bytes, align);
        self.constants
            .relocations
            .extend(relocations.iter().map(|at| offset + at));
        offset
    }

    fn write_view(&mut self, out: &mut [u8], at: usize, relocs: &mut Vec<u32>, view: i64) {
        put(out, at, &view.to_le_bytes());
        if view != 0 {
            relocs.push(at as u32);
        }
    }

    fn write_pointer(&mut self, out: &mut [u8], at: usize, relocs: &mut Vec<u32>, offset: u32) {
        put(out, at, &offset.to_le_bytes());
        relocs.push(at as u32);
    }

    fn write_value(
        &mut self,
        ty: TypeId,
        value: &Value,
        out: &mut [u8],
        at: usize,
        relocs: &mut Vec<u32>,
    ) -> Result<(), EmitError> {
        let layout = self.layouts.get(ty).clone();
        match (layout.repr, &layout.shape, value) {
            (Repr::Empty, _, _) => {}
            (Repr::Bool, _, Value::Bool(value)) => out[at] = u8::from(*value),
            (Repr::Int, _, Value::Int(value)) => put(out, at, &value.to_le_bytes()),
            (Repr::Float, _, Value::Float(value)) => put(out, at, &value.to_le_bytes()),
            (Repr::Decimal, _, Value::Decimal(value)) => {
                let (low, high) = decimal_words(*value);
                put(out, at, &low.to_le_bytes());
                put(out, at + 8, &high.to_le_bytes());
            }
            (Repr::Tag, _, Value::Variant { index, .. }) => put(out, at, &index.to_le_bytes()),
            (_, Shape::Record(block), Value::Record(fields)) => {
                if block.size == 0 {
                    let empty = self.empty_block();
                    self.write_pointer(out, at, relocs, empty);
                    return Ok(());
                }
                let mut image = vec![0u8; block.size.next_multiple_of(8) as usize];
                let mut inner = Vec::new();
                for (field, value) in block.fields.iter().zip(fields.iter()) {
                    self.write_value(
                        field.ty,
                        value,
                        &mut image,
                        field.offset as usize,
                        &mut inner,
                    )?;
                }
                let offset = self.place_image(&image, block.align.max(8), &inner);
                self.write_pointer(out, at, relocs, offset);
            }
            (_, Shape::Sum { variants }, Value::Variant { index, fields }) => {
                let variant = variants
                    .get(*index as usize)
                    .ok_or_else(|| not_a_constant(ty))?;
                let offset = if variant.fields.is_empty() {
                    self.static_variant(ty, *index, &[])?
                        .ok_or_else(|| not_a_constant(ty))?
                } else {
                    let mut image = vec![0u8; variant.size.next_multiple_of(8) as usize];
                    put(&mut image, 0, &index.to_le_bytes());
                    let mut inner = Vec::new();
                    for (field, value) in variant.fields.iter().zip(fields.iter()) {
                        self.write_value(
                            field.ty,
                            value,
                            &mut image,
                            field.offset as usize,
                            &mut inner,
                        )?;
                    }
                    self.place_image(&image, variant.align.max(8), &inner)
                };
                self.write_pointer(out, at, relocs, offset);
            }
            (_, Shape::Time(kind), Value::Time(time)) => {
                let block = time_block(time);
                let name = block.name.zip(name_offset(*kind));
                let offset = match name {
                    None => self.time_template(&block.bytes),
                    Some((text, name_at)) => {
                        let mut image = block.bytes;
                        image.resize(image.len().next_multiple_of(8), 0);
                        let mut inner = Vec::new();
                        let storage = self.literal(&text);
                        let view = view_bits(storage, text.len());
                        self.write_view(&mut image, name_at as usize, &mut inner, view);
                        self.place_image(&image, 8, &inner)
                    }
                };
                self.write_pointer(out, at, relocs, offset);
            }
            (_, Shape::String, Value::String(text)) => {
                let view = if text.is_empty() {
                    0
                } else {
                    view_bits(self.literal(text), text.len())
                };
                self.write_view(out, at, relocs, view);
            }
            (_, Shape::Array { item, stride }, Value::Array(items)) => {
                let view = self.array_image(*item, *stride, items)?;
                self.write_view(out, at, relocs, view);
            }
            (_, Shape::Set { item, stride }, Value::Set(items)) => {
                let mut distinct: Vec<&Value> = Vec::new();
                for item in items.iter() {
                    if !distinct.contains(&item) {
                        distinct.push(item);
                    }
                }
                let slots: Vec<(TypeId, usize, &Value)> = distinct
                    .iter()
                    .enumerate()
                    .map(|(index, value)| (*item, index * *stride as usize, *value))
                    .collect();
                let view = self.map_image(ty, None, *stride as usize, &slots, distinct.len())?;
                self.write_view(out, at, relocs, view);
            }
            (
                _,
                Shape::Map {
                    key,
                    value: value_ty,
                    entry,
                },
                Value::Map(entries),
            ) => {
                let mut distinct: Vec<(&Value, &Value)> = Vec::new();
                for (entry_key, entry_value) in entries.iter() {
                    match distinct.iter_mut().find(|(known, _)| *known == entry_key) {
                        Some(found) => found.1 = entry_value,
                        None => distinct.push((entry_key, entry_value)),
                    }
                }
                let stride = entry.size as usize;
                let (key_at, value_at) = (
                    entry.fields[0].offset as usize,
                    entry.fields[1].offset as usize,
                );
                let mut slots: Vec<(TypeId, usize, &Value)> = Vec::new();
                for (index, (entry_key, entry_value)) in distinct.iter().enumerate() {
                    slots.push((*key, index * stride + key_at, *entry_key));
                    slots.push((*value_ty, index * stride + value_at, *entry_value));
                }
                let view = self.map_image(ty, Some(entry.size), stride, &slots, distinct.len())?;
                self.write_view(out, at, relocs, view);
            }
            _ => return Err(not_a_constant(ty)),
        }
        Ok(())
    }

    fn array_image(
        &mut self,
        item: TypeId,
        stride: u32,
        items: &[Value],
    ) -> Result<i64, EmitError> {
        if items.is_empty() {
            return Ok(0);
        }
        let header = STORAGE_HEADER_SIZE as usize;
        let size = (header + items.len() * stride as usize).next_multiple_of(8);
        let mut image = vec![0u8; size];
        put(&mut image, 0, &(items.len() as u32).to_le_bytes());
        put(&mut image, 4, &(items.len() as u32).to_le_bytes());
        let mut inner = Vec::new();
        for (index, value) in items.iter().enumerate() {
            self.write_value(
                item,
                value,
                &mut image,
                header + index * stride as usize,
                &mut inner,
            )?;
        }
        let offset = self.place_image(&image, 8, &inner);
        Ok(view_bits(offset + STORAGE_HEADER_SIZE, items.len()))
    }

    fn map_image(
        &mut self,
        ty: TypeId,
        _entry: Option<u32>,
        stride: usize,
        slots: &[(TypeId, usize, &Value)],
        count: usize,
    ) -> Result<i64, EmitError> {
        if count == 0 {
            return Ok(0);
        }
        let header = std::mem::size_of::<MapHeader>();
        let entries = count * stride;
        let index_offset = (entries + 3) & !3;
        let index_capacity = if count > LINEAR_SCAN_ENTRIES {
            (count * 2).next_power_of_two()
        } else {
            0
        };
        let size = (header + index_offset + index_capacity * 4).next_multiple_of(8);
        let mut image = vec![0u8; size];
        put(
            &mut image,
            offset_of!(MapHeader, index_capacity),
            &(index_capacity as u32).to_le_bytes(),
        );
        put(
            &mut image,
            offset_of!(MapHeader, index_offset),
            &(index_offset as u32).to_le_bytes(),
        );
        let storage = offset_of!(MapHeader, storage);
        put(&mut image, storage, &(count as u32).to_le_bytes());
        put(&mut image, storage + 4, &(count as u32).to_le_bytes());
        let mut inner = Vec::new();
        for (slot_ty, at, value) in slots {
            self.write_value(*slot_ty, value, &mut image, header + at, &mut inner)?;
        }
        let offset = self.place_image(&image, 8, &inner);
        let view = view_bits(offset + header as u32, count);
        if index_capacity > 0 {
            let span = self.program.function(self.program.entry).span;
            let info = self.collection(ty, None, span)?;
            self.constants.rehash.push(Rehash {
                view,
                kind: info.kind,
                functions: info.functions,
            });
        }
        Ok(view)
    }

    pub(crate) fn relocation_table(&mut self) -> Option<(u32, u32)> {
        if self.constants.relocations.is_empty() {
            return None;
        }
        let bytes: Vec<u8> = self
            .constants
            .relocations
            .iter()
            .flat_map(|at| at.to_le_bytes())
            .collect();
        let count = self.constants.relocations.len() as u32;
        Some((self.module.add_static(&bytes, 4), count))
    }
}
