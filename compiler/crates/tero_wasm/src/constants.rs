use std::collections::{HashMap, HashSet};
use std::mem::offset_of;

use tero_abi::{MapHeader, STORAGE_HEADER_SIZE, VIEW_STORAGE_START};
use tero_base::{NodeId, Value};
use tero_core::{ConstantId, TypeId};

use crate::EmitError;
use crate::arith::decimal_words;
use crate::intrinsics::KeyFunctions;
use crate::layout::{Repr, Shape};
use crate::program::Emitter;
use crate::time::{name_offset, time_block};

#[cfg(feature = "probes")]
thread_local! {
    static STEPS:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
}

#[cfg(feature = "probes")]
pub fn take_constant_steps() -> usize {
    STEPS.replace(0)
}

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
    nodes: HashMap<(TypeId, NodeId), Immediate>,
    pub shared: Vec<(u32, Value)>,
    repeated: HashSet<u32>,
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

impl Immediate {
    fn write(self, out: &mut [u8], at: usize, relocs: &mut Vec<u32>) {
        match self {
            Self::Empty => {}
            Self::Bool(value) => out[at] = u8::from(value),
            Self::Int(value) => put(out, at, &value.to_le_bytes()),
            Self::Float(value) => put(out, at, &value.to_le_bytes()),
            Self::Decimal(low, high) => {
                put(out, at, &low.to_le_bytes());
                put(out, at + 8, &high.to_le_bytes());
            }
            Self::Tag(index) => put(out, at, &index.to_le_bytes()),
            Self::Pointer(offset) => {
                put(out, at, &offset.to_le_bytes());
                relocs.push(at as u32);
            }
            Self::View(view) => {
                put(out, at, &view.to_le_bytes());
                if view != 0 {
                    relocs.push(at as u32);
                }
            }
        }
    }
}

enum Job<'a> {
    Visit(TypeId, &'a Value),
    Finish(TypeId, &'a Value, NodeId, usize),
}

impl Emitter<'_> {
    pub(crate) fn constant_immediate(&mut self, id: ConstantId) -> Result<Immediate, EmitError> {
        if let Some(&immediate) = self.constants.placed.get(&id.0) {
            return Ok(immediate);
        }
        let constant = &self.program.constants[id.0 as usize];
        let mut jobs = vec![Job::Visit(constant.ty, &constant.value)];
        let mut results = Vec::new();
        while let Some(job) = jobs.pop() {
            #[cfg(feature = "probes")]
            STEPS.set(STEPS.get() + 1);
            match job {
                Job::Visit(ty, value) => {
                    if let Some(node) = value.node_id() {
                        if let Some(&placed) = self.constants.nodes.get(&(ty, node)) {
                            if let Immediate::Pointer(address) = placed
                                && self.constants.repeated.insert(address)
                            {
                                self.constants.shared.push((address, value.clone()));
                            }
                            results.push(placed);
                            continue;
                        }
                        jobs.push(Job::Finish(ty, value, node, results.len()));
                        match (&self.layouts.get(ty).shape, value) {
                            (Shape::Record(block), Value::Record(fields)) => {
                                for (field, v) in block.fields.iter().zip(fields.iter()).rev() {
                                    jobs.push(Job::Visit(field.ty, v));
                                }
                            }
                            (Shape::Sum { variants }, Value::Variant { index, fields }) => {
                                let layout = variants
                                    .get(*index as usize)
                                    .ok_or_else(|| not_a_constant(ty))?;
                                for (field, v) in layout.fields.iter().zip(fields.iter()).rev() {
                                    jobs.push(Job::Visit(field.ty, v));
                                }
                            }
                            (Shape::Array { item, .. }, Value::Array(values))
                            | (Shape::Set { item, .. }, Value::Set(values)) => {
                                jobs.extend(values.iter().rev().map(|v| Job::Visit(*item, v)));
                            }
                            (Shape::Map { key, value, .. }, Value::Map(entries)) => {
                                for (k, v) in entries.iter().rev() {
                                    jobs.push(Job::Visit(*value, v));
                                    jobs.push(Job::Visit(*key, k));
                                }
                            }
                            _ => return Err(not_a_constant(ty)),
                        }
                    } else {
                        results.push(self.place_node(ty, value, &[])?);
                    }
                }
                Job::Finish(ty, value, node, start) => {
                    let immediate = self.place_node(ty, value, &results[start..])?;
                    self.constants.nodes.insert((ty, node), immediate);
                    results.truncate(start);
                    results.push(immediate);
                }
            }
        }
        let immediate = results[0];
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

    fn place_node(
        &mut self,
        ty: TypeId,
        value: &Value,
        children: &[Immediate],
    ) -> Result<Immediate, EmitError> {
        let layout = self.layouts.get(ty).clone();
        Ok(match (layout.repr, &layout.shape, value) {
            (Repr::Empty, _, _) => Immediate::Empty,
            (Repr::Bool, _, Value::Bool(v)) => Immediate::Bool(*v),
            (Repr::Int, _, Value::Int(v)) => Immediate::Int(*v),
            (Repr::Float, _, Value::Float(v)) => Immediate::Float(*v),
            (Repr::Decimal, _, Value::Decimal(v)) => {
                let (a, b) = decimal_words(*v);
                Immediate::Decimal(a, b)
            }
            (Repr::Tag, _, Value::Variant { index, .. }) => Immediate::Tag(*index),
            (_, Shape::Record(block), Value::Record(_)) => Immediate::Pointer(if block.size == 0 {
                self.empty_block()
            } else {
                self.block_image(block, None, children)
            }),
            (_, Shape::Sum { variants }, Value::Variant { index, .. }) => {
                let block = &variants[*index as usize];
                Immediate::Pointer(if block.fields.is_empty() {
                    self.static_variant(ty, *index, &[])?
                        .ok_or_else(|| not_a_constant(ty))?
                } else {
                    self.block_image(block, Some(*index), children)
                })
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
                        Immediate::View(view).write(&mut image, name_at as usize, &mut inner);
                        self.place_image(&image, 8, &inner)
                    }
                };
                Immediate::Pointer(offset)
            }
            (_, Shape::String, Value::String(text)) => {
                let view = if text.is_empty() {
                    0
                } else {
                    view_bits(self.literal(text), text.len())
                };
                Immediate::View(view)
            }

            (_, Shape::Array { stride, .. }, Value::Array(_)) => {
                if children.is_empty() {
                    return Ok(Immediate::View(0));
                }
                let header = STORAGE_HEADER_SIZE as usize;
                let size = (header + children.len() * *stride as usize).next_multiple_of(8);
                let mut image = vec![0; size];
                let len = (children.len() as u32).to_le_bytes();
                put(&mut image, 0, &len);
                put(&mut image, 4, &len);
                let mut inner = Vec::new();
                for (i, item) in children.iter().enumerate() {
                    item.write(&mut image, header + i * *stride as usize, &mut inner);
                }
                let offset = self.place_image(&image, 8, &inner);
                Immediate::View(view_bits(offset + STORAGE_HEADER_SIZE, children.len()))
            }
            (_, Shape::Set { stride, .. }, Value::Set(_)) => {
                self.map_image(ty, *stride as usize, &[0], children)?
            }
            (_, Shape::Map { entry, .. }, Value::Map(_)) => self.map_image(
                ty,
                entry.size as usize,
                &[entry.fields[0].offset, entry.fields[1].offset],
                children,
            )?,
            _ => return Err(not_a_constant(ty)),
        })
    }

    fn block_image(
        &mut self,
        block: &crate::BlockLayout,
        tag: Option<u32>,
        children: &[Immediate],
    ) -> u32 {
        let mut image = vec![0; block.size.next_multiple_of(8) as usize];
        if let Some(index) = tag {
            put(&mut image, 0, &index.to_le_bytes());
        }
        let mut inner = Vec::new();
        for (field, value) in block.fields.iter().zip(children) {
            value.write(&mut image, field.offset as usize, &mut inner);
        }
        self.place_image(&image, block.align.max(8), &inner)
    }

    fn map_image(
        &mut self,
        ty: TypeId,
        stride: usize,
        offsets: &[u32],
        children: &[Immediate],
    ) -> Result<Immediate, EmitError> {
        let count = children.len() / offsets.len();
        if count == 0 {
            return Ok(Immediate::View(0));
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
        for (index, entry) in children.chunks_exact(offsets.len()).enumerate() {
            for (&at, value) in offsets.iter().zip(entry) {
                value.write(
                    &mut image,
                    header + index * stride + at as usize,
                    &mut inner,
                );
            }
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
        Ok(Immediate::View(view))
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
