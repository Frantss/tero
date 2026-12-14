use std::mem::offset_of;
use tero_abi::{MAP_HEADER_SIZE, MapHeader, RuntimeImport, STORAGE_HEADER_SIZE, offset};
use tero_core::{
    ArgMode, Block, BlockEnd, Call, Callee, Expr, FunctionId, LocalId, Operand, Stmt, TailCall,
    TypeId,
};
use wasm_encoder::{BlockType, ValType};

use crate::function::FunctionEmitter;
use crate::program::memory_argument;
use crate::{EmitError, Mutation, Shape};

#[derive(Clone, Copy)]
enum Root {
    Record(u32),
    Storage(u32),
    Indexed,
}

impl Root {
    fn header(self) -> u32 {
        match self {
            Self::Record(_) => 0,
            Self::Storage(_) => STORAGE_HEADER_SIZE,
            Self::Indexed => MAP_HEADER_SIZE,
        }
    }
}

struct Range {
    low: u32,
    high: u32,
    top: u32,
    segment: u32,
}

impl FunctionEmitter<'_, '_> {
    pub(super) fn observe_stack(&mut self) -> Result<(), EmitError> {
        if self.emitter.mutation == Some(Mutation::Observe) {
            self.ins().i32_const(0).i32_const(0);
            self.call_runtime(RuntimeImport::FramePeak)?;
            self.ins().drop();
        }
        Ok(())
    }

    fn flat_root(&self, ty: TypeId) -> Option<Root> {
        let scalar = |t| tero_core::is_scalar_type(&self.emitter.program.types, t);
        match &self.emitter.layouts.get(ty).shape {
            Shape::Record(b) if b.size != 0 && b.fields.iter().all(|f| scalar(f.ty)) => {
                Some(Root::Record(b.size.next_multiple_of(8)))
            }
            Shape::String => Some(Root::Storage(1)),
            Shape::Array { item, stride } if scalar(*item) => Some(Root::Storage(*stride)),
            Shape::Map { key, value, .. } if scalar(*key) && scalar(*value) => Some(Root::Indexed),
            Shape::Set { item, .. } if scalar(*item) => Some(Root::Indexed),
            _ => None,
        }
    }

    fn root_size(&mut self, root: Root, block: u32) {
        match root {
            Root::Record(size) => {
                self.ins().i32_const(size as i32);
                return;
            }
            Root::Storage(stride) => {
                self.ins()
                    .local_get(block)
                    .i32_load(memory_argument(offset::STORAGE_CAPACITY, 2))
                    .i32_const(stride as i32)
                    .i32_mul();
            }
            Root::Indexed => {
                self.ins()
                    .local_get(block)
                    .i32_load(memory_argument(
                        offset_of!(MapHeader, index_capacity) as u32,
                        2,
                    ))
                    .i32_const(4)
                    .i32_mul()
                    .local_get(block)
                    .i32_load(memory_argument(
                        offset_of!(MapHeader, index_offset) as u32,
                        2,
                    ))
                    .i32_add();
            }
        }
        self.ins()
            .i32_const(root.header() as i32 + 7)
            .i32_add()
            .i32_const(-8)
            .i32_and();
    }

    fn root_address(&mut self, root: Root, value: u32) {
        self.ins().local_get(value);
        if root.header() != 0 {
            self.ins()
                .i32_wrap_i64()
                .i32_const(root.header() as i32)
                .i32_sub();
        }
    }

    pub(crate) fn independent_copy(&mut self, ty: TypeId) -> Result<(), EmitError> {
        if let Some(copy) = self.emitter.copy_function(ty, self.span) {
            let pool = self.emitter.globals.pool;
            self.ins()
                .global_get(pool)
                .i32_const(-1)
                .i32_const(0)
                .call(copy);
            self.end_copy(ty)?;
        }
        Ok(())
    }

    fn end_copy(&mut self, ty: TypeId) -> Result<(), EmitError> {
        if self.flat_root(ty).is_none() {
            let clear = self.emitter.module.import_runtime(RuntimeImport::CopyEnd)?;
            self.ins().call(clear);
        }
        Ok(())
    }

    pub(super) fn release_value(
        &mut self,
        ty: TypeId,
        value: u32,
        step: Mutation,
    ) -> Result<(), EmitError> {
        self.observe_stack()?;
        if self.emitter.mutation == Some(step) {
            return Ok(());
        }
        let mark = self.mark_local();
        if !self.emitter.holds_addresses(ty) {
            return self.release_to(mark);
        }
        let g = self.emitter.globals;
        self.ins()
            .global_get(g.sp)
            .local_get(mark)
            .i32_ne()
            .if_(BlockType::Empty);
        let flat = self.flat_root(ty);
        if let Some(root) = flat {
            self.root_address(root, value);
            self.ins().local_get(mark).i32_eq();
            if root.header() != 0 {
                self.ins()
                    .local_get(value)
                    .i64_const(0)
                    .i64_lt_s()
                    .i32_and();
            }
            self.ins().if_(BlockType::Empty);
            self.release_to(mark)?;
            self.root_size(root, mark);
            self.ins()
                .local_get(mark)
                .i32_add()
                .global_set(g.sp)
                .else_();
            if self.function.tail_group.is_some() {
                let segment = self.new_local(ValType::I32);
                self.ins()
                    .global_get(g.base)
                    .local_tee(segment)
                    .local_get(mark)
                    .i32_gt_u()
                    .local_get(mark)
                    .global_get(g.sp)
                    .i32_gt_u()
                    .i32_or();
                self.root_address(root, value);
                self.ins().local_get(segment).i32_eq().i32_and();
                if root.header() != 0 {
                    self.ins()
                        .local_get(value)
                        .i64_const(0)
                        .i64_lt_s()
                        .i32_and();
                }
                self.ins().if_(BlockType::Empty);
                self.slide_segments(mark, None, Some(segment))?;
                self.root_size(root, segment);
                self.ins()
                    .local_get(segment)
                    .i32_add()
                    .global_set(g.sp)
                    .else_();
            }
        }
        let range = self.copy_range(mark);
        let delta = self.new_local(ValType::I32);
        self.copy_delta(mark, range.top, delta);
        let moved = self.copy_up(ty, value, &range, delta)?;
        let fits = self.fits_at_mark(mark, &range)?;
        self.ins().local_get(fits).if_(BlockType::Empty);
        self.move_down(mark, range.top)?;
        self.ins().local_get(moved).local_set(value).else_();
        let first = self.new_chain(range.top)?;
        self.ins().i32_const(0).local_set(delta);
        let moved = self.copy_up(ty, value, &range, delta)?;
        let retry = Range {
            low: range.low,
            high: range.high,
            top: first,
            segment: first,
        };
        let room = self
            .emitter
            .module
            .import_runtime(RuntimeImport::FrameRoom)?;
        self.sync_out();
        self.ins()
            .global_get(g.base)
            .local_get(first)
            .i32_eq()
            .local_get(mark)
            .call(room)
            .global_get(g.sp)
            .local_get(first)
            .i32_sub()
            .i32_ge_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(first)
            .global_set(g.sp);
        self.copy_delta(mark, first, delta);
        let packed = self.copy_up(ty, value, &retry, delta)?;
        self.move_down(mark, first)?;
        self.ins()
            .local_get(packed)
            .local_set(value)
            .else_()
            .local_get(moved)
            .local_set(value);
        self.slide_segments(mark, None, Some(first))?;
        self.ins().end();
        self.ins().end();
        if flat.is_some() {
            self.ins().end();
            if self.function.tail_group.is_some() {
                self.ins().end();
            }
        }
        self.ins().end();
        Ok(())
    }

    fn copy_range(&mut self, mark: u32) -> Range {
        let g = self.emitter.globals;
        let low = self.new_local(ValType::I32);
        let high = self.new_local(ValType::I32);
        let top = self.new_local(ValType::I32);
        let segment = self.new_local(ValType::I32);
        self.ins()
            .global_get(g.sp)
            .local_set(top)
            .global_get(g.base)
            .local_set(segment)
            .local_get(mark)
            .local_get(segment)
            .i32_ge_u()
            .local_get(mark)
            .local_get(top)
            .i32_le_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(mark)
            .local_set(low)
            .local_get(top)
            .local_set(high)
            .else_()
            .global_get(g.pool)
            .local_set(low)
            .i32_const(-1)
            .local_set(high)
            .end();
        Range {
            low,
            high,
            top,
            segment,
        }
    }

    fn copy_delta(&mut self, dest: u32, top: u32, delta: u32) {
        if self.emitter.mutation != Some(Mutation::CopyDelta) {
            self.ins()
                .local_get(dest)
                .local_get(top)
                .i32_sub()
                .local_set(delta);
        }
    }

    fn copy_up(
        &mut self,
        ty: TypeId,
        value: u32,
        range: &Range,
        delta: u32,
    ) -> Result<u32, EmitError> {
        let copy = self
            .emitter
            .copy_function(ty, self.span)
            .ok_or_else(|| EmitError::Internal("missing frame copy".into()))?;
        let moved = self.new_local(self.emitter.layouts.repr(ty).wasm()[0]);
        self.ins()
            .local_get(value)
            .local_get(range.low)
            .local_get(range.high)
            .local_get(delta)
            .call(copy)
            .local_set(moved);
        self.end_copy(ty)?;
        self.observe_stack()?;
        Ok(moved)
    }

    fn fits_at_mark(&mut self, mark: u32, range: &Range) -> Result<u32, EmitError> {
        let g = self.emitter.globals;
        let fits = self.new_local(ValType::I32);
        let room = self
            .emitter
            .module
            .import_runtime(RuntimeImport::FrameRoom)?;
        self.ins()
            .global_get(g.base)
            .local_get(range.segment)
            .i32_eq()
            .local_tee(fits)
            .local_get(range.low)
            .local_get(mark)
            .i32_ne()
            .i32_and()
            .if_(BlockType::Empty);
        self.sync_out();
        self.ins()
            .local_get(mark)
            .call(room)
            .global_get(g.sp)
            .local_get(range.top)
            .i32_sub()
            .i32_ge_u()
            .local_set(fits)
            .end();
        Ok(fits)
    }

    fn move_down(&mut self, dest: u32, top: u32) -> Result<(), EmitError> {
        let g = self.emitter.globals;
        let size = self.new_local(ValType::I32);
        self.ins()
            .local_get(dest)
            .local_get(top)
            .global_get(g.sp)
            .local_get(top)
            .i32_sub()
            .local_tee(size)
            .memory_copy(0, 0);
        self.release_to(dest)?;
        self.ins()
            .local_get(dest)
            .local_get(size)
            .i32_add()
            .global_set(g.sp);
        Ok(())
    }

    fn new_chain(&mut self, top: u32) -> Result<u32, EmitError> {
        self.release_to(top)?;
        let grow = self
            .emitter
            .module
            .import_runtime(RuntimeImport::StackGrow)?;
        let site = self.emitter.site(self.span);
        let first = self.new_local(ValType::I32);
        self.sync_out();
        self.ins()
            .i32_const(0)
            .i32_const(site)
            .call(grow)
            .local_set(first);
        self.sync_in();
        Ok(first)
    }

    fn slide_segments(
        &mut self,
        mark: u32,
        roots: Option<(u32, usize)>,
        first: Option<u32>,
    ) -> Result<(), EmitError> {
        let slide = self
            .emitter
            .module
            .import_runtime(RuntimeImport::FrameSlide)?;
        self.sync_out();
        self.ins().local_get(mark);
        if let Some((base, len)) = roots {
            self.ins().local_get(base).i32_const(len as i32);
        } else {
            self.ins().i32_const(0).i32_const(0);
        }
        if let Some(first) = first {
            self.ins().local_get(first);
        } else {
            self.ins().i32_const(0);
        }
        self.ins().call(slide);
        self.sync_in();
        Ok(())
    }
}

struct KeptRoot {
    root: Root,
    value: u32,
    address: u32,
    size: u32,
}

impl FunctionEmitter<'_, '_> {
    pub(super) fn fused_tail<'b>(
        &self,
        block: &'b Block,
    ) -> Option<(&'b [Stmt], LocalId, &'b Operand, &'b TailCall)> {
        let BlockEnd::TailCall(tail) = &block.end else {
            return None;
        };
        let (
            Stmt::Let {
                local,
                value:
                    Expr::Call(Call {
                        callee: Callee::Function(id),
                        args,
                        result,
                        ..
                    }),
                ..
            },
            prefix,
        ) = block.statements.split_last()?
        else {
            return None;
        };
        if self.emitter.program.function(*id).instance.source != "$copy"
            || !tail.call.on_failure.is_empty()
            || !self.emitter.holds_addresses(*result)
            || self.flat_root(*result).is_some()
        {
            return None;
        }
        let mut kept = tail
            .call
            .args
            .iter()
            .zip(&tail.arg_modes)
            .filter(|(_, mode)| !matches!(mode, ArgMode::Scalar | ArgMode::Borrowed));
        if !matches!(kept.next(), Some((Operand::Local { local: id, .. }, ArgMode::Fresh)) if id == local)
            || kept.next().is_some()
        {
            return None;
        }
        Some((prefix, *local, args.first()?, tail))
    }

    pub(super) fn transferred_spine<'b>(&self, block: &'b Block) -> Option<(&'b TailCall, u32)> {
        let kept = self.kept?;
        let BlockEnd::TailCall(tail) = &block.end else {
            return None;
        };
        let Stmt::Let { local, .. } = block.statements.last()? else {
            return None;
        };
        let source = Operand::Local {
            local: *local,
            last_use: true,
        };
        if !tail.call.on_failure.is_empty()
            || !self.extends_owned_spine(block.statements.last()?, &source, tail)
        {
            return None;
        }
        let mut held = tail
            .call
            .args
            .iter()
            .zip(&tail.arg_modes)
            .filter(|(_, mode)| !matches!(mode, ArgMode::Scalar | ArgMode::Borrowed));
        match (held.next(), held.next()) {
            (Some((Operand::Local { local: id, .. }, ArgMode::Fresh)), None) if id == local => {
                Some((tail, kept))
            }
            _ => None,
        }
    }

    pub(super) fn extends_owned_spine(
        &self,
        statement: &Stmt,
        source: &Operand,
        tail: &TailCall,
    ) -> bool {
        let Stmt::Let {
            local,
            value:
                Expr::Variant {
                    ty,
                    variant,
                    fields,
                },
            ..
        } = statement
        else {
            return false;
        };
        if tail.call.callee != Callee::Function(self.id)
            || !matches!(source,Operand::Local {local:id,..} if id==local)
        {
            return false;
        }
        let Some(Operand::Local {
            local: acc,
            last_use: true,
        }) = fields.last()
        else {
            return false;
        };
        let Shape::Sum { variants } = &self.emitter.layouts.get(*ty).shape else {
            return false;
        };
        let Some((last, others)) = variants[*variant as usize].fields.split_last() else {
            return false;
        };
        last.ty == *ty
            && others
                .iter()
                .all(|field| !self.emitter.holds_addresses(field.ty))
            && self
                .function
                .params
                .iter()
                .zip(&tail.arg_modes)
                .any(|(p, mode)| p == acc && *mode == ArgMode::Fresh)
            && self.function.locals[acc.0 as usize].ownership == tero_core::Ownership::Owned
    }

    pub(super) fn tail_arguments(
        &mut self,
        tail: &TailCall,
        target: FunctionId,
        independent: bool,
        pinned: Option<u32>,
    ) -> Result<Vec<Vec<u32>>, EmitError> {
        let callee = self.emitter.program.function(target);
        let mut args = Vec::new();
        let mut roots = Vec::new();
        let mut deep = Vec::new();
        for ((arg, mode), param) in tail
            .call
            .args
            .iter()
            .zip(&tail.arg_modes)
            .zip(&callee.params)
        {
            let repr = self.operand(arg)?;
            let words = self.keep_values(repr);
            let ty = callee.locals[param.0 as usize].ty;
            if !matches!(mode, ArgMode::Scalar | ArgMode::Borrowed)
                && self.emitter.holds_addresses(ty)
            {
                if let Some(root) = self.flat_root(ty) {
                    roots.push((root, words[0]));
                } else {
                    deep.push((ty, words[0]));
                }
            }
            args.push(words);
        }
        let mark = self.mark_local();
        if !self.failures_pass_through(&tail.call, target) && !tail.call.on_failure.is_empty() {
            let range = self.copy_range(mark);
            self.push_mappers(&tail.call, callee, range.low, range.high)?;
        }
        self.observe_stack()?;
        let roots: Vec<_> = roots
            .into_iter()
            .map(|(root, v)| self.measure_root(root, v))
            .collect();
        if cfg!(debug_assertions) && self.emitter.mutation.is_none() {
            let g = self.emitter.globals;
            for r in &roots {
                let error = self
                    .emitter
                    .module
                    .import_host(tero_abi::HostImport::InternalError)?;
                self.ins()
                    .local_get(r.size)
                    .i32_eqz()
                    .i32_eqz()
                    .local_get(mark)
                    .global_get(g.base)
                    .i32_ge_u()
                    .i32_and()
                    .local_get(mark)
                    .global_get(g.sp)
                    .i32_le_u()
                    .i32_and()
                    .local_get(r.address)
                    .local_get(mark)
                    .i32_lt_u()
                    .i32_and()
                    .if_(BlockType::Empty)
                    .i32_const(tero_abi::InternalError::Corrupt as i32)
                    .call(error)
                    .unreachable()
                    .end();
            }
        }
        if deep.is_empty() {
            self.slide_roots(mark, &roots, None)?;
        } else {
            if let Some(clean) = pinned {
                self.ins().local_get(clean).i32_eqz().if_(BlockType::Empty);
            }
            self.compact(mark, &roots, &deep, independent)?;
            if pinned.is_some() {
                self.ins().end();
            }
        }
        Ok(args)
    }

    fn measure_root(&mut self, root: Root, value: u32) -> KeptRoot {
        let address = self.new_local(ValType::I32);
        let size = self.new_local(ValType::I32);
        let pool = self.emitter.globals.pool;
        self.root_address(root, value);
        self.ins().local_tee(address).global_get(pool).i32_ge_u();
        if root.header() != 0 {
            self.ins()
                .local_get(value)
                .i64_const(0)
                .i64_lt_s()
                .i32_and();
        }
        self.ins().if_(BlockType::Empty);
        self.root_size(root, address);
        self.ins()
            .local_set(size)
            .else_()
            .i32_const(0)
            .local_set(size)
            .end();
        KeptRoot {
            root,
            value,
            address,
            size,
        }
    }

    fn compact(
        &mut self,
        mark: u32,
        roots: &[KeptRoot],
        deep: &[(TypeId, u32)],
        independent: bool,
    ) -> Result<(), EmitError> {
        if self.emitter.mutation == Some(Mutation::DeepCopyUp) {
            return self.slide_roots(mark, roots, None);
        }
        let g = self.emitter.globals;
        let range = self.copy_range(mark);
        let local_range = self.new_local(ValType::I32);
        self.ins()
            .local_get(range.low)
            .local_get(mark)
            .i32_eq()
            .local_set(local_range);
        if independent {
            self.ins()
                .global_get(g.pool)
                .local_set(range.low)
                .i32_const(-1)
                .local_set(range.high);
        }
        let dest = self.new_local(ValType::I32);
        let delta = self.new_local(ValType::I32);
        self.ins().local_get(mark);
        for root in roots {
            self.ins().local_get(root.size).i32_add();
        }
        self.ins().local_set(dest);
        self.copy_delta(dest, range.top, delta);
        let mut copies = Vec::new();
        for &(ty, value) in deep {
            copies.push((value, self.copy_up(ty, value, &range, delta)?));
        }
        let end = self.new_local(ValType::I32);
        self.ins()
            .global_get(g.sp)
            .local_set(end)
            .global_get(g.base)
            .local_get(range.segment)
            .i32_eq()
            .local_get(local_range)
            .i32_and()
            .if_(BlockType::Empty);
        self.slide_roots(mark, roots, None)?;
        self.ins()
            .local_get(dest)
            .local_get(range.top)
            .local_get(end)
            .local_get(range.top)
            .i32_sub()
            .memory_copy(0, 0)
            .local_get(end)
            .local_get(delta)
            .i32_add()
            .global_set(g.sp);
        for (value, copy) in copies {
            self.ins().local_get(copy).local_set(value);
        }
        self.ins().else_();
        let first = self.new_chain(range.top)?;
        self.ins().i32_const(0).local_set(delta);
        for &(ty, value) in deep {
            let moved = self.copy_up(ty, value, &range, delta)?;
            self.ins().local_get(moved).local_set(value);
        }
        self.slide_roots(mark, roots, Some(first))?;
        self.ins().end();
        Ok(())
    }

    fn slide_roots(
        &mut self,
        mark: u32,
        roots: &[KeptRoot],
        first: Option<u32>,
    ) -> Result<(), EmitError> {
        if roots.is_empty() && first.is_none() {
            return self.release_to(mark);
        }
        if self.emitter.mutation == Some(Mutation::RootSlide) && !roots.is_empty() {
            return Ok(());
        }
        let g = self.emitter.globals;
        let fast = roots.len() == 1 && first.is_none();
        if fast {
            let r = &roots[0];
            self.ins()
                .local_get(mark)
                .global_get(g.base)
                .i32_ge_u()
                .local_get(mark)
                .global_get(g.sp)
                .i32_le_u()
                .i32_and()
                .if_(BlockType::Empty)
                .local_get(r.size)
                .if_(BlockType::Empty)
                .local_get(mark)
                .local_get(r.address)
                .i32_ne()
                .if_(BlockType::Empty)
                .local_get(mark)
                .local_get(r.address)
                .local_get(r.size)
                .memory_copy(0, 0)
                .local_get(mark)
                .local_set(r.address)
                .end()
                .end()
                .local_get(mark)
                .local_get(r.size)
                .i32_add()
                .global_set(g.sp)
                .else_()
                .local_get(r.address)
                .global_get(g.base)
                .i32_eq()
                .local_get(r.size)
                .i32_eqz()
                .i32_eqz()
                .i32_and()
                .global_get(g.base)
                .i32_const(tero_abi::SEGMENT_HEADER_SIZE as i32)
                .i32_sub()
                .i32_load(memory_argument(
                    offset_of!(tero_abi::SegmentHeader, previous_sp) as u32,
                    2,
                ))
                .local_get(mark)
                .i32_eq()
                .i32_and()
                .if_(BlockType::Empty)
                .local_get(r.address)
                .local_get(r.size)
                .i32_add()
                .global_set(g.sp)
                .else_();
        }
        if roots.is_empty() {
            self.slide_segments(mark, None, first)?;
        } else {
            let stride = size_of::<tero_abi::FrameRoot>();
            let table = self
                .emitter
                .module
                .add_static(&vec![0; stride * roots.len()], 4);
            let base = self.new_local(ValType::I32);
            self.static_address(table);
            self.ins().local_set(base);
            for (i, r) in roots.iter().enumerate() {
                let at = (i * stride) as u32;
                self.ins()
                    .local_get(base)
                    .local_get(r.address)
                    .i32_store(memory_argument(at, 2))
                    .local_get(base)
                    .local_get(r.size)
                    .i32_store(memory_argument(at + 4, 2));
            }
            self.slide_segments(mark, Some((base, roots.len())), first)?;
            for (i, r) in roots.iter().enumerate() {
                self.ins()
                    .local_get(base)
                    .i32_load(memory_argument((i * stride) as u32, 2))
                    .local_set(r.address);
            }
        }
        if fast {
            self.ins().end().end();
        }
        for r in roots {
            if r.root.header() == 0 {
                self.ins().local_get(r.address);
            } else {
                self.ins()
                    .local_get(r.value)
                    .i64_const(-(1i64 << 32))
                    .i64_and()
                    .local_get(r.address)
                    .i32_const(r.root.header() as i32)
                    .i32_add()
                    .i64_extend_i32_u()
                    .i64_or();
            }
            self.ins().local_set(r.value);
        }
        Ok(())
    }
}
