use std::collections::HashMap;
use std::mem::offset_of;

use tero_abi::{CLOSURE_CAPTURES_OFFSET, ClosureDescriptor, NO_SITE, offset};
use tero_base::Span;
use tero_core::{Call, EvidenceRef, FunctionId, LocalId, Operand, TypeId, TypeKind};
use wasm_encoder::{BlockType, InstructionSink, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::Repr;
use crate::program::{Emitter, memory_argument};
use crate::typefns::Gen;

const CLOSURE_ALIGN: u32 = 8;
const EVIDENCE_SLOT: u32 = 4;
const DESCRIPTOR_ALIGN: u32 = 4;

#[derive(Clone, Debug)]
pub(crate) struct CaptureSlot {
    pub local: LocalId,
    pub ty: TypeId,
    pub repr: Repr,
    pub offset: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct ClosureLayout {
    pub captures: Vec<CaptureSlot>,
    pub evidence: Vec<u32>,
    pub size: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct ClosureInfo {
    pub slot: u32,
    pub descriptor: u32,
    pub static_block: Option<u32>,
}

enum Patch {
    Table { at: u32, slot: u32 },
    Static { at: u32, target: u32 },
}

#[derive(Default)]
pub(crate) struct Closures {
    infos: HashMap<FunctionId, ClosureInfo>,
    patches: Vec<Patch>,
}

fn round_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}

impl Emitter<'_> {
    pub(crate) fn closure_layout(&self, id: FunctionId) -> ClosureLayout {
        let function = self.program.function(id);
        let mut offset = CLOSURE_CAPTURES_OFFSET;
        let mut captures = Vec::new();
        for &local in &function.captures {
            let ty = function.locals[local.0 as usize].ty;
            let repr = self.layouts.repr(ty);
            let slot = repr.slot();
            offset = round_up(offset, slot.align);
            captures.push(CaptureSlot {
                local,
                ty,
                repr,
                offset,
            });
            offset += slot.size;
        }
        offset = round_up(offset, EVIDENCE_SLOT);
        let mut evidence = Vec::new();
        for _ in &function.evidence {
            evidence.push(offset);
            offset += EVIDENCE_SLOT;
        }
        ClosureLayout {
            captures,
            evidence,
            size: round_up(offset, CLOSURE_ALIGN),
        }
    }

    pub(crate) fn closure_info(
        &mut self,
        id: FunctionId,
        span: Span,
    ) -> Result<ClosureInfo, EmitError> {
        if let Some(&info) = self.closures.infos.get(&id) {
            return Ok(info);
        }
        let layout = self.closure_layout(id);
        let entry = self.functions[id.0 as usize].entry;
        let slot = self.module.add_table_entry(entry);
        let copy = self.closure_copy_function(&layout, span)?;
        let relocate = self.closure_relocate_function(&layout, span)?;
        let copy_slot = self.module.add_table_entry(copy);
        let relocate_slot = self.module.add_table_entry(relocate);
        let mut bytes = [0u8; size_of::<ClosureDescriptor>()];
        bytes[offset_of!(ClosureDescriptor, size)..][..4]
            .copy_from_slice(&layout.size.to_le_bytes());
        let descriptor = self.module.add_static(&bytes, DESCRIPTOR_ALIGN);
        self.closures.patches.push(Patch::Table {
            at: descriptor + offset_of!(ClosureDescriptor, copy) as u32,
            slot: copy_slot,
        });
        self.closures.patches.push(Patch::Table {
            at: descriptor + offset_of!(ClosureDescriptor, relocate) as u32,
            slot: relocate_slot,
        });
        let static_block = if layout.captures.is_empty() && layout.evidence.is_empty() {
            let block = self.module.add_static(&[0; 8], CLOSURE_ALIGN);
            self.closures.patches.push(Patch::Table {
                at: block + offset::CLOSURE_CODE,
                slot,
            });
            self.closures.patches.push(Patch::Static {
                at: block + offset::CLOSURE_DESCRIPTOR,
                target: descriptor,
            });
            Some(block)
        } else {
            None
        };
        let info = ClosureInfo {
            slot,
            descriptor,
            static_block,
        };
        self.closures.infos.insert(id, info);
        Ok(info)
    }

    fn closure_copy_function(
        &mut self,
        layout: &ClosureLayout,
        span: Span,
    ) -> Result<u32, EmitError> {
        let signature = self.module.signature(&[ValType::I32; 3], &[ValType::I32]);
        let index = self.module.declare_function(signature);
        let mut copies = Vec::new();
        for capture in &layout.captures {
            if let Some(copy) = self.copy_function(capture.ty, span) {
                copies.push((capture.clone(), copy));
            }
        }
        let mut generator = Gen::begin(self, 3, span);
        let block = generator.allocate(Size::Constant(layout.size), NO_SITE)?;
        generator
            .ins()
            .local_get(block)
            .local_get(0)
            .i32_const(layout.size as i32)
            .memory_copy(0, 0);
        for (capture, copy) in copies {
            let temp = generator.temps(capture.repr);
            generator.load(block, capture.offset, capture.repr, temp);
            generator.push(temp, capture.repr);
            generator.ins().local_get(1).local_get(2).call(copy);
            generator.pop_into(temp, capture.repr);
            generator.store(block, capture.offset, capture.repr, temp);
        }
        generator.ins().local_get(block);
        let body = generator.finish();
        self.module.define_function(index, body)?;
        Ok(index)
    }

    fn closure_relocate_function(
        &mut self,
        layout: &ClosureLayout,
        span: Span,
    ) -> Result<u32, EmitError> {
        let signature = self.module.signature(&[ValType::I32; 4], &[ValType::I32]);
        let index = self.module.declare_function(signature);
        let mut moves = Vec::new();
        for capture in &layout.captures {
            if let Some(relocate) = self.relocate_function(capture.ty, span) {
                moves.push((capture.clone(), relocate));
            }
        }
        let mut generator = Gen::begin(self, 4, span);
        for (capture, relocate) in moves {
            let temp = generator.temps(capture.repr);
            generator.load(0, capture.offset, capture.repr, temp);
            generator.push(temp, capture.repr);
            generator
                .ins()
                .local_get(1)
                .local_get(2)
                .local_get(3)
                .call(relocate);
            generator.pop_into(temp, capture.repr);
            generator.store(0, capture.offset, capture.repr, temp);
        }
        generator.ins().local_get(0);
        let body = generator.finish();
        self.module.define_function(index, body)?;
        Ok(index)
    }

    pub(crate) fn emit_closure_patches(&self, sink: &mut InstructionSink<'_>) {
        let static_base = crate::LINK_GLOBAL_STATIC_BASE;
        let table_base = crate::LINK_GLOBAL_TABLE_BASE;
        for patch in &self.closures.patches {
            match patch {
                Patch::Table { at, slot } => {
                    sink.global_get(static_base)
                        .global_get(table_base)
                        .i32_const(*slot as i32)
                        .i32_add()
                        .i32_store(memory_argument(*at, 2));
                }
                Patch::Static { at, target } => {
                    sink.global_get(static_base)
                        .global_get(static_base)
                        .i32_const(*target as i32)
                        .i32_add()
                        .i32_store(memory_argument(*at, 2));
                }
            }
        }
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn closure(
        &mut self,
        function: FunctionId,
        captures: &[Operand],
        evidence: &[EvidenceRef],
    ) -> Result<Repr, EmitError> {
        let info = self.emitter.closure_info(function, self.span)?;
        if let Some(block) = info.static_block {
            self.static_address(block);
            return Ok(Repr::Pointer);
        }
        let layout = self.emitter.closure_layout(function);
        let site = self.emitter.site(self.span);
        let block = self.allocate(Size::Constant(layout.size), site)?;
        self.ins()
            .local_get(block)
            .global_get(crate::LINK_GLOBAL_TABLE_BASE)
            .i32_const(info.slot as i32)
            .i32_add()
            .i32_store(memory_argument(offset::CLOSURE_CODE, 2))
            .local_get(block);
        self.static_address(info.descriptor);
        self.ins()
            .i32_store(memory_argument(offset::CLOSURE_DESCRIPTOR, 2));
        for (capture, operand) in layout.captures.iter().zip(captures) {
            let copy = self.emitter.copy_function(capture.ty, self.span);
            match copy {
                None => self.store_operand(block, capture.offset, capture.repr, operand)?,
                Some(copy) => {
                    self.ins().local_get(block);
                    let produced = self.operand(operand)?;
                    if produced != capture.repr {
                        return Err(EmitError::Internal(format!(
                            "a capture of representation {:?} is given {produced:?}",
                            capture.repr
                        )));
                    }
                    self.ins()
                        .global_get(crate::LINK_GLOBAL_STATIC_BASE)
                        .i32_const(-1)
                        .call(copy);
                    match capture.repr {
                        Repr::Pointer => self.ins().i32_store(memory_argument(capture.offset, 2)),
                        _ => self.ins().i64_store(memory_argument(capture.offset, 3)),
                    };
                }
            }
        }
        for (position, reference) in evidence.iter().enumerate() {
            let local = self.evidence_local(*reference)?;
            self.ins()
                .local_get(block)
                .local_get(local)
                .i32_store(memory_argument(layout.evidence[position], 2));
        }
        self.ins().local_get(block);
        Ok(Repr::Pointer)
    }

    pub(crate) fn load_closure_state(&mut self) -> Result<(), EmitError> {
        if self.function.kind != tero_core::FunctionKind::FunctionValue {
            return Ok(());
        }
        let layout = self.emitter.closure_layout(self.id);
        for capture in &layout.captures {
            self.ins().local_get(0);
            self.load_top(capture.repr, capture.offset);
            self.store_local(capture.local, capture.repr)?;
        }
        for (position, &at) in layout.evidence.iter().enumerate() {
            let local = self.evidence_start + position as u32;
            self.ins()
                .local_get(0)
                .i32_load(memory_argument(at, 2))
                .local_set(local);
        }
        Ok(())
    }

    pub(crate) fn closure_call(
        &mut self,
        call: &Call,
        closure: &Operand,
    ) -> Result<Option<Repr>, EmitError> {
        let Operand::Local { local, .. } = closure else {
            return Err(self.unsupported("calls of function values that are not locals"));
        };
        let ty = self.function.locals[local.0 as usize].ty;
        let program = self.emitter.program;
        let TypeKind::Function { params, .. } = &program.type_def(ty).kind else {
            return Err(EmitError::Internal(
                "a closure call's callee is not of function type".to_string(),
            ));
        };
        let mut wasm_params = vec![ValType::I32];
        for &param in params {
            wasm_params.extend_from_slice(self.emitter.layouts.repr(param).wasm());
        }
        let result = self.emitter.layouts.repr(call.result);
        let signature = self.emitter.module.signature(&wasm_params, result.wasm());
        self.operand(closure)?;
        for argument in &call.args {
            self.operand(argument)?;
        }
        self.operand(closure)?;
        self.ins()
            .i32_load(memory_argument(offset::CLOSURE_CODE, 2))
            .call_indirect(0, signature);
        Ok(Some(result))
    }
}

impl Gen<'_, '_> {
    pub(crate) fn move_closure(
        &mut self,
        relocating: bool,
        value: u32,
        low: u32,
        high: u32,
        delta: u32,
    ) {
        self.in_range(value, low, high);
        self.ins()
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(value)
            .return_()
            .end();
        let arguments = if relocating { 4 } else { 3 };
        let signature = self
            .emitter
            .module
            .signature(&vec![ValType::I32; arguments], &[ValType::I32]);
        if relocating {
            let moved = self.local(ValType::I32);
            self.ins()
                .local_get(value)
                .local_get(delta)
                .i32_add()
                .local_set(moved)
                .local_get(moved)
                .local_get(low)
                .local_get(high)
                .local_get(delta)
                .local_get(moved)
                .i32_load(memory_argument(offset::CLOSURE_DESCRIPTOR, 2))
                .i32_load(memory_argument(
                    offset_of!(ClosureDescriptor, relocate) as u32,
                    2,
                ))
                .call_indirect(0, signature);
        } else {
            self.ins()
                .local_get(value)
                .local_get(low)
                .local_get(high)
                .local_get(value)
                .i32_load(memory_argument(offset::CLOSURE_DESCRIPTOR, 2))
                .i32_load(memory_argument(
                    offset_of!(ClosureDescriptor, copy) as u32,
                    2,
                ))
                .call_indirect(0, signature);
        }
    }
}
