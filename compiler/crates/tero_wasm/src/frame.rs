use std::mem::offset_of;
use tero_abi::{MAP_HEADER_SIZE, MapHeader, RuntimeImport, STORAGE_HEADER_SIZE, offset};
use tero_core::{
    ArgMode, Block, BlockEnd, Call, Callee, Expr, Frontier, FunctionId, LocalId, Operand, Stmt,
    TailCall, TypeId,
};
use wasm_encoder::{BlockType, ValType};

use crate::function::FunctionEmitter;
use crate::layout::Repr;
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
        let incremental = !independent && self.pinned.is_some() && self.incremental_tail(tail);
        let mut frontiers = tail
            .frontiers
            .iter()
            .copied()
            .chain(std::iter::repeat(Frontier::Whole));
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
            let frontier = frontiers.next().unwrap_or_default();
            if !matches!(mode, ArgMode::Scalar | ArgMode::Borrowed)
                && self.emitter.holds_addresses(ty)
            {
                if let Some(root) = self.flat_root(ty) {
                    roots.push((root, words[0]));
                } else {
                    deep.push((ty, words[0], frontier));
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
        #[cfg(debug_assertions)]
        self.check_root_floor(mark, &roots)?;
        if deep.is_empty() {
            self.slide_roots(mark, &roots, None)?;
            self.measure_pinned(mark)?;
        } else if incremental {
            self.incremental(tail, mark, &roots, &deep)?;
        } else {
            let deep: Vec<(TypeId, u32)> = deep.iter().map(|&(ty, value, _)| (ty, value)).collect();
            if let Some(clean) = pinned {
                self.ins().local_get(clean).i32_eqz().if_(BlockType::Empty);
            }
            self.compact(mark, &roots, &deep, independent)?;
            self.measure_pinned(mark)?;
            if pinned.is_some() {
                self.ins().end();
            }
        }
        Ok(args)
    }

    #[cfg(debug_assertions)]
    fn check_root_floor(&mut self, mark: u32, roots: &[KeptRoot]) -> Result<(), EmitError> {
        if self.emitter.mutation.is_none() {
            let g = self.emitter.globals;
            for r in roots {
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
        Ok(())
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

    pub(super) fn tail_closure(
        &mut self,
        tail: &TailCall,
        closure: &Operand,
        mark: u32,
        continuation: Option<(u32, u32)>,
    ) -> Result<(), EmitError> {
        let call = &tail.call;
        let ty = self.operand_type(closure)?;
        let tero_core::TypeKind::Function { params, .. } = &self.emitter.program.type_def(ty).kind
        else {
            return Err(EmitError::Internal("invalid closure type".into()));
        };
        self.operand(closure)?;
        let block = self.keep_values(Repr::Pointer)[0];
        let mut deep = vec![(ty, block)];
        let mut roots = Vec::new();
        let mut inputs = vec![block];
        let mut signature = vec![ValType::I32];
        for (i, (arg, &ty)) in call.args.iter().zip(params).enumerate() {
            let repr = self.operand(arg)?;
            let words = self.keep_values(repr);
            if tail.arg_modes.get(i) == Some(&ArgMode::OwnedPassThrough)
                && let Some(root) = self.flat_root(ty)
            {
                roots.push(self.measure_root(root, words[0]));
            } else if self.emitter.holds_addresses(ty) {
                deep.push((ty, words[0]));
            }
            inputs.extend(words);
            signature.extend_from_slice(repr.wasm());
        }
        self.observe_stack()?;
        #[cfg(debug_assertions)]
        self.check_root_floor(mark, &roots)?;
        self.compact(mark, &roots, &deep, false)?;
        let mut slot = 1 + i32::from(self.emitter.has_suspension);
        let bridge = continuation.is_none() && self.needs_never_bridge(call);
        let results = if let Some((result, parent)) = continuation {
            self.restore_parent(parent);
            inputs.extend([result, parent]);
            signature.extend([ValType::I32; 2]);
            slot += 1;
            vec![ValType::I32]
        } else if bridge {
            vec![ValType::I32; usize::from(self.emitter.group_status(self.function))]
        } else {
            self.emitter.inner_results(self.function)
        };
        signature.push(ValType::I32);
        let sig = self.emitter.module.signature(&signature, &results);
        self.restore_values(&inputs);
        self.ins()
            .local_get(mark)
            .local_get(block)
            .i32_load(memory_argument(offset::CLOSURE_CODE, 2))
            .i32_const(slot)
            .i32_add();
        if bridge {
            self.ins().call_indirect(0, sig).unreachable();
        } else {
            self.ins().return_call_indirect(0, sig);
        }
        Ok(())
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

const PINNED_FLOOR: i32 = 4096;

pub(crate) struct Pinned {
    pub grown: u32,
    pub live: u32,
}

fn tail_calls<'b>(block: &'b Block, found: &mut Vec<&'b TailCall>) {
    for statement in &block.statements {
        let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
        tail_calls_in(value, found);
    }
    match &block.end {
        BlockEnd::TailCall(tail) => found.push(tail),
        BlockEnd::Yield(value) => tail_calls_in(value, found),
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn tail_calls_in<'b>(expr: &'b Expr, found: &mut Vec<&'b TailCall>) {
    match expr {
        Expr::Switch(switch) => {
            for case in &switch.cases {
                tail_calls(&case.body, found);
            }
            if let Some(default) = &switch.default {
                tail_calls(default, found);
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            tail_calls(then, found);
            tail_calls(otherwise, found);
        }
        Expr::Block(block) => tail_calls(block, found),
        Expr::With(with) => tail_calls(&with.body, found),
        Expr::Catch(catch) => tail_calls(&catch.body, found),
        Expr::Undecided { operation, .. } => tail_calls_in(operation, found),
        _ => {}
    }
}

impl FunctionEmitter<'_, '_> {
    pub(super) fn compacts_incrementally(&self) -> bool {
        let mut found = Vec::new();
        tail_calls(&self.function.body, &mut found);
        found.into_iter().any(|tail| self.incremental_tail(tail))
    }

    fn incremental_tail(&self, tail: &TailCall) -> bool {
        if tail.call.callee != Callee::Function(self.id) || tail.frontiers.is_empty() {
            return false;
        }
        let mut deep = 0;
        for ((mode, frontier), param) in tail
            .arg_modes
            .iter()
            .zip(&tail.frontiers)
            .zip(&self.function.params)
        {
            let ty = self.function.locals[param.0 as usize].ty;
            if matches!(mode, ArgMode::Scalar | ArgMode::Borrowed)
                || !self.emitter.holds_addresses(ty)
                || self.flat_root(ty).is_some()
            {
                continue;
            }
            match frontier {
                Frontier::Whole => return false,
                Frontier::Clean => deep += 1,
                Frontier::Appended(_) => {
                    if !matches!(self.emitter.layouts.get(ty).shape, Shape::Array { .. }) {
                        return false;
                    }
                    deep += 1;
                }
            }
        }
        deep > 0
    }

    fn chain_bytes(&mut self, from: u32) -> u32 {
        let g = self.emitter.globals;
        let bytes = self.new_local(ValType::I32);
        let base = self.new_local(ValType::I32);
        let end = self.new_local(ValType::I32);
        let previous = offset_of!(tero_abi::SegmentHeader, previous) as u32;
        let previous_sp = offset_of!(tero_abi::SegmentHeader, previous_sp) as u32;
        let header = tero_abi::SEGMENT_HEADER_SIZE as i32;
        self.ins()
            .i32_const(0)
            .local_set(bytes)
            .global_get(g.base)
            .local_set(base)
            .global_get(g.sp)
            .local_set(end)
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(base)
            .local_get(from)
            .i32_le_u()
            .local_get(from)
            .local_get(end)
            .i32_le_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(bytes)
            .local_get(end)
            .local_get(from)
            .i32_sub()
            .i32_add()
            .local_set(bytes)
            .br(2)
            .end()
            .local_get(bytes)
            .local_get(end)
            .local_get(base)
            .i32_sub()
            .i32_add()
            .local_set(bytes)
            .local_get(base)
            .i32_const(header)
            .i32_sub()
            .i32_load(memory_argument(previous_sp, 2))
            .local_set(end)
            .local_get(base)
            .i32_const(header)
            .i32_sub()
            .i32_load(memory_argument(previous, 2))
            .local_tee(base)
            .i32_eqz()
            .br_if(1)
            .local_get(base)
            .i32_const(header)
            .i32_add()
            .local_set(base)
            .br(0)
            .end()
            .end();
        bytes
    }

    fn incremental(
        &mut self,
        tail: &TailCall,
        mark: u32,
        roots: &[KeptRoot],
        deep: &[(TypeId, u32, Frontier)],
    ) -> Result<(), EmitError> {
        let (Some(kept), Some(Pinned { grown, live })) = (self.kept, self.pinned.as_ref()) else {
            return Err(EmitError::Internal(
                "an incremental transfer without a pinned region".into(),
            ));
        };
        let (grown, live) = (*grown, *live);
        let g = self.emitter.globals;
        let whole: Vec<(TypeId, u32)> = deep.iter().map(|&(ty, value, _)| (ty, value)).collect();
        for param in self.dropped(tail) {
            let bytes = self.dropped_bytes(param, mark, kept)?;
            self.ins()
                .local_get(grown)
                .local_get(bytes)
                .i32_add()
                .local_set(grown);
        }
        self.ins()
            .local_get(grown)
            .i32_const(1)
            .i32_shl()
            .local_get(live)
            .i32_const(PINNED_FLOOR)
            .local_get(live)
            .i32_const(PINNED_FLOOR)
            .i32_gt_u()
            .select()
            .i32_gt_u();
        if self.emitter.mutation == Some(Mutation::PinnedLimit) {
            self.ins().drop();
            self.ins().i32_const(0);
        }
        self.ins().if_(BlockType::Empty);
        self.compact(mark, roots, &whole, false)?;
        self.measure_pinned(mark)?;
        self.ins()
            .else_()
            .global_get(g.base)
            .local_get(kept)
            .i32_le_u()
            .local_get(kept)
            .global_get(g.sp)
            .i32_le_u()
            .i32_and()
            .global_get(g.limit)
            .global_get(g.sp)
            .i32_sub()
            .global_get(g.sp)
            .local_get(kept)
            .i32_sub()
            .i32_const(1)
            .i32_shl()
            .i32_ge_u()
            .i32_and()
            .if_(BlockType::Empty);
        let abandoned = self.incremental_step(kept, roots, deep)?;
        self.ins()
            .local_get(grown)
            .local_get(abandoned)
            .i32_add()
            .local_set(grown)
            .local_get(live)
            .global_get(g.sp)
            .local_get(kept)
            .i32_sub()
            .i32_add()
            .local_set(live)
            .else_();
        let bytes = self.chain_bytes(kept);
        self.ins()
            .local_get(grown)
            .local_get(bytes)
            .i32_add()
            .local_set(grown)
            .local_get(live)
            .local_get(bytes)
            .i32_add()
            .local_set(live)
            .end()
            .end();
        Ok(())
    }

    pub(super) fn measure_pinned(&mut self, mark: u32) -> Result<(), EmitError> {
        let Some(Pinned { grown, live }) = self.pinned.as_ref() else {
            return Ok(());
        };
        let (grown, live) = (*grown, *live);
        let bytes = self.chain_bytes(mark);
        self.ins()
            .local_get(bytes)
            .local_set(live)
            .i32_const(0)
            .local_set(grown);
        Ok(())
    }

    fn incremental_step(
        &mut self,
        kept: u32,
        roots: &[KeptRoot],
        deep: &[(TypeId, u32, Frontier)],
    ) -> Result<u32, EmitError> {
        let g = self.emitter.globals;
        let abandoned = self.new_local(ValType::I32);
        let floor = self.new_local(ValType::I32);
        self.ins()
            .i32_const(0)
            .local_set(abandoned)
            .local_get(kept)
            .local_set(floor);
        for root in roots {
            self.raise_floor(floor, kept, root.address, root.size);
        }
        for &(ty, value, frontier) in deep {
            let (Frontier::Appended(_), Shape::Array { stride, .. }) =
                (frontier, self.emitter.layouts.get(ty).shape.clone())
            else {
                continue;
            };
            let header = self.new_local(ValType::I32);
            let size = self.new_local(ValType::I32);
            self.ins()
                .local_get(value)
                .i32_wrap_i64()
                .i32_const(STORAGE_HEADER_SIZE as i32)
                .i32_sub()
                .local_set(header)
                .local_get(value)
                .i64_const(0)
                .i64_lt_s()
                .if_(BlockType::Empty);
            self.root_size(Root::Storage(stride), header);
            self.ins()
                .local_set(size)
                .else_()
                .i32_const(0)
                .local_set(size)
                .end();
            self.raise_floor(floor, kept, header, size);
        }
        let kept = floor;
        let mut moving = Vec::new();
        for root in roots {
            let size = self.new_local(ValType::I32);
            self.ins()
                .local_get(root.address)
                .local_get(kept)
                .i32_ge_u()
                .local_get(root.address)
                .global_get(g.sp)
                .i32_lt_u()
                .i32_and()
                .if_(BlockType::Result(ValType::I32))
                .local_get(root.size)
                .else_()
                .i32_const(0)
                .end()
                .local_set(size);
            moving.push((root.root, root.value, root.address, size));
        }
        let mut appended = Vec::new();
        for &(ty, value, frontier) in deep {
            let Frontier::Appended(base) = frontier else {
                continue;
            };
            let Shape::Array { item, stride } = self.emitter.layouts.get(ty).shape.clone() else {
                return Err(EmitError::Internal(
                    "an appended frontier on a value that is not an array".into(),
                ));
            };
            let header = self.new_local(ValType::I32);
            let size = self.new_local(ValType::I32);
            self.ins()
                .local_get(value)
                .i32_wrap_i64()
                .i32_const(STORAGE_HEADER_SIZE as i32)
                .i32_sub()
                .local_set(header)
                .local_get(value)
                .i64_const(0)
                .i64_lt_s()
                .local_get(header)
                .local_get(kept)
                .i32_ge_u()
                .i32_and()
                .local_get(header)
                .global_get(g.sp)
                .i32_lt_u()
                .i32_and()
                .if_(BlockType::Empty);
            self.root_size(Root::Storage(stride), header);
            self.ins()
                .local_set(size)
                .else_()
                .i32_const(0)
                .local_set(size)
                .end();
            moving.push((Root::Storage(stride), value, header, size));
            let before = self.local_map[base.0 as usize];
            let old = self.new_local(ValType::I32);
            self.ins()
                .local_get(size)
                .local_get(before)
                .i64_const(0)
                .i64_lt_s()
                .i32_and()
                .if_(BlockType::Empty)
                .local_get(before)
                .i32_wrap_i64()
                .i32_const(STORAGE_HEADER_SIZE as i32)
                .i32_sub()
                .local_set(old);
            self.root_size(Root::Storage(stride), old);
            self.ins()
                .local_get(abandoned)
                .i32_add()
                .local_set(abandoned)
                .end();
            appended.push((value, before, item, stride));
        }
        let dest = self.new_local(ValType::I32);
        self.ins().local_get(kept);
        for &(_, _, _, size) in &moving {
            self.ins().local_get(size).i32_add();
        }
        self.ins().local_set(dest);
        let range = Range {
            low: kept,
            high: self.new_local(ValType::I32),
            top: self.new_local(ValType::I32),
            segment: self.new_local(ValType::I32),
        };
        self.ins()
            .global_get(g.sp)
            .local_tee(range.high)
            .local_set(range.top)
            .global_get(g.base)
            .local_set(range.segment);
        let delta = self.new_local(ValType::I32);
        self.copy_delta(dest, range.top, delta);
        let mut copies = Vec::new();
        for &(ty, value, frontier) in deep {
            if frontier == Frontier::Clean {
                copies.push((value, self.copy_up(ty, value, &range, delta)?));
            }
        }
        if self.emitter.mutation != Some(Mutation::WrittenSlots) {
            for &(value, base, item, stride) in &appended {
                self.copy_written_slots(value, base, item, stride, &range, delta)?;
            }
        }
        let end = self.new_local(ValType::I32);
        self.ins().global_get(g.sp).local_set(end);
        self.slide_new_roots(kept, &moving)?;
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
        self.observe_stack()?;
        Ok(abandoned)
    }

    fn raise_floor(&mut self, floor: u32, kept: u32, address: u32, size: u32) {
        self.ins()
            .local_get(size)
            .i32_eqz()
            .i32_eqz()
            .local_get(address)
            .local_get(kept)
            .i32_lt_u()
            .i32_and()
            .local_get(address)
            .local_get(size)
            .i32_add()
            .local_get(floor)
            .i32_gt_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(address)
            .local_get(size)
            .i32_add()
            .local_set(floor)
            .end();
    }

    fn copy_written_slots(
        &mut self,
        value: u32,
        base: u32,
        item: TypeId,
        stride: u32,
        range: &Range,
        delta: u32,
    ) -> Result<(), EmitError> {
        let Some(copy) = self.emitter.copy_function(item, self.span) else {
            return Ok(());
        };
        let repr = self.emitter.layouts.repr(item);
        let slot = self.new_local(ValType::I32);
        let last = self.new_local(ValType::I32);
        let length = |emitter: &mut Self, view: u32| {
            emitter
                .ins()
                .local_get(view)
                .i64_const(32)
                .i64_shr_u()
                .i32_wrap_i64()
                .i32_const(i32::MAX)
                .i32_and();
        };
        self.ins().local_get(value).i32_wrap_i64();
        length(self, value);
        self.ins()
            .i32_const(stride as i32)
            .i32_mul()
            .i32_add()
            .local_set(last)
            .local_get(value)
            .i32_wrap_i64();
        length(self, base);
        self.ins()
            .i32_const(stride as i32)
            .i32_mul()
            .i32_add()
            .local_set(slot)
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(slot)
            .local_get(last)
            .i32_ge_u()
            .br_if(1)
            .local_get(slot);
        match repr {
            Repr::Pointer => {
                self.ins().local_get(slot).i32_load(memory_argument(0, 2));
            }
            _ => {
                self.ins().local_get(slot).i64_load(memory_argument(0, 3));
            }
        }
        self.ins()
            .local_get(range.low)
            .local_get(range.high)
            .local_get(delta)
            .call(copy);
        match repr {
            Repr::Pointer => {
                self.ins().i32_store(memory_argument(0, 2));
            }
            _ => {
                self.ins().i64_store(memory_argument(0, 3));
            }
        }
        self.ins()
            .local_get(slot)
            .i32_const(stride as i32)
            .i32_add()
            .local_set(slot)
            .br(0)
            .end()
            .end();
        self.end_copy(item)
    }

    fn slide_new_roots(
        &mut self,
        kept: u32,
        moving: &[(Root, u32, u32, u32)],
    ) -> Result<(), EmitError> {
        if moving.is_empty() {
            let sp = self.emitter.globals.sp;
            self.ins().local_get(kept).global_set(sp);
            return Ok(());
        }
        let stride = size_of::<tero_abi::FrameRoot>();
        let table = self
            .emitter
            .module
            .add_static(&vec![0; stride * moving.len()], 4);
        let base = self.new_local(ValType::I32);
        self.static_address(table);
        self.ins().local_set(base);
        for (i, &(_, _, address, size)) in moving.iter().enumerate() {
            let at = (i * stride) as u32;
            self.ins()
                .local_get(base)
                .local_get(size)
                .if_(BlockType::Result(ValType::I32))
                .local_get(address)
                .else_()
                .i32_const(0)
                .end()
                .i32_store(memory_argument(at, 2))
                .local_get(base)
                .local_get(size)
                .i32_store(memory_argument(at + 4, 2));
        }
        self.slide_segments(kept, Some((base, moving.len())), None)?;
        for (i, &(root, value, _, size)) in moving.iter().enumerate() {
            self.ins().local_get(size).if_(BlockType::Empty);
            if root.header() == 0 {
                self.ins()
                    .local_get(base)
                    .i32_load(memory_argument((i * stride) as u32, 2));
            } else {
                self.ins()
                    .local_get(value)
                    .i64_const(-(1i64 << 32))
                    .i64_and()
                    .local_get(base)
                    .i32_load(memory_argument((i * stride) as u32, 2))
                    .i32_const(root.header() as i32)
                    .i32_add()
                    .i64_extend_i32_u()
                    .i64_or();
            }
            self.ins().local_set(value).end();
        }
        Ok(())
    }
}

type Holds = std::collections::HashMap<LocalId, Vec<LocalId>>;

struct Holding<'a> {
    copies: &'a dyn Fn(FunctionId) -> bool,
    holds: Holds,
}

fn contains_tail(block: &Block, target: &TailCall) -> bool {
    let mut found = Vec::new();
    tail_calls(block, &mut found);
    found.into_iter().any(|tail| std::ptr::eq(tail, target))
}

impl Holding<'_> {
    fn operand(&self, operand: &Operand, into: &mut Vec<LocalId>) {
        if let Operand::Local { local, .. } = operand
            && let Some(held) = self.holds.get(local)
        {
            for param in held {
                if !into.contains(param) {
                    into.push(*param);
                }
            }
        }
    }

    fn block(&mut self, block: &Block) -> Vec<LocalId> {
        for statement in &block.statements {
            let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
            let held = self.expr(value);
            if let Stmt::Let { local, .. } = statement {
                self.holds.insert(*local, held);
            }
        }
        match &block.end {
            BlockEnd::Yield(value) => self.expr(value),
            _ => Vec::new(),
        }
    }

    fn arms<'b>(&mut self, arms: impl Iterator<Item = &'b Block>) -> Vec<LocalId> {
        let mut held = Vec::new();
        for arm in arms {
            for param in self.block(arm) {
                if !held.contains(&param) {
                    held.push(param);
                }
            }
        }
        held
    }

    fn expr(&mut self, expr: &Expr) -> Vec<LocalId> {
        let mut held = Vec::new();
        match expr {
            Expr::Call(Call {
                callee: Callee::Function(id),
                ..
            }) if (self.copies)(*id) => {}
            Expr::Prim { .. } | Expr::Check { .. } | Expr::Interpolate { .. } => {}
            Expr::Switch(switch) => {
                return self.arms(switch.cases.iter().map(|c| &c.body).chain(&switch.default));
            }
            Expr::If {
                then, otherwise, ..
            } => return self.arms([then, otherwise].into_iter()),
            Expr::Block(block) => return self.block(block),
            Expr::With(with) => return self.block(&with.body),
            Expr::Catch(catch) => return self.block(&catch.body),
            Expr::Undecided { operation, .. } => return self.expr(operation),
            Expr::Operand(value)
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. }
            | Expr::MatchTemplate { value, .. }
            | Expr::InjectUnion { value, .. }
            | Expr::TimeField { value, .. } => self.operand(value, &mut held),
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. }
            | Expr::Closure {
                captures: fields, ..
            } => {
                for field in fields {
                    self.operand(field, &mut held);
                }
            }
            Expr::Map { entries, .. } => {
                for (key, value) in entries {
                    self.operand(key, &mut held);
                    self.operand(value, &mut held);
                }
            }
            Expr::Array { items, .. } => {
                for tero_core::Element::Item(v) | tero_core::Element::Spread(v) in items {
                    self.operand(v, &mut held);
                }
            }
            Expr::Grow { base, args, .. } => {
                self.operand(base, &mut held);
                for arg in args {
                    self.operand(arg, &mut held);
                }
            }
            Expr::RecordUpdate { base, fields, .. } => {
                self.operand(base, &mut held);
                for (_, value) in fields {
                    self.operand(value, &mut held);
                }
            }
            Expr::Call(call) => {
                if let Callee::Closure(value) = &call.callee {
                    self.operand(value, &mut held);
                }
                for arg in &call.args {
                    self.operand(arg, &mut held);
                }
            }
        }
        held
    }

    fn trace(&mut self, block: &Block, target: &TailCall) -> bool {
        for statement in &block.statements {
            let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
            if self.trace_expr(value, target) {
                return true;
            }
            let held = self.expr(value);
            if let Stmt::Let { local, .. } = statement {
                self.holds.insert(*local, held);
            }
        }
        match &block.end {
            BlockEnd::TailCall(tail) => std::ptr::eq(&**tail, target),
            BlockEnd::Yield(value) => self.trace_expr(value, target),
            _ => false,
        }
    }

    fn trace_expr(&mut self, expr: &Expr, target: &TailCall) -> bool {
        let arms: Vec<&Block> = match expr {
            Expr::Switch(switch) => switch
                .cases
                .iter()
                .map(|c| &c.body)
                .chain(&switch.default)
                .collect(),
            Expr::If {
                then, otherwise, ..
            } => vec![then, otherwise],
            Expr::Block(block) => vec![block],
            Expr::With(with) => vec![&with.body],
            Expr::Catch(catch) => vec![&catch.body],
            Expr::Undecided { operation, .. } => return self.trace_expr(operation, target),
            _ => return false,
        };
        for arm in arms {
            if contains_tail(arm, target) {
                return self.trace(arm, target);
            }
        }
        false
    }
}

impl FunctionEmitter<'_, '_> {
    fn dropped(&self, tail: &TailCall) -> Vec<LocalId> {
        let program = self.emitter.program;
        let copies = |id: FunctionId| program.function(id).instance.source == "$copy";
        let owned: Vec<LocalId> = self
            .function
            .params
            .iter()
            .copied()
            .filter(|p| {
                let decl = &self.function.locals[p.0 as usize];
                decl.ownership == tero_core::Ownership::Owned
                    && self.emitter.holds_addresses(decl.ty)
            })
            .collect();
        let mut holding = Holding {
            copies: &copies,
            holds: owned.iter().map(|p| (*p, vec![*p])).collect(),
        };
        if !holding.trace(&self.function.body, tail) {
            return Vec::new();
        }
        let mut kept = Vec::new();
        for (arg, mode) in tail.call.args.iter().zip(&tail.arg_modes) {
            if let ArgMode::Reuses(base) = mode
                && !kept.contains(base)
            {
                kept.push(*base);
            }
            holding.operand(arg, &mut kept);
        }
        owned.into_iter().filter(|p| !kept.contains(p)).collect()
    }

    fn dropped_bytes(&mut self, param: LocalId, mark: u32, kept: u32) -> Result<u32, EmitError> {
        let ty = self.function.locals[param.0 as usize].ty;
        let value = self.local_map[param.0 as usize];
        let bytes = self.new_local(ValType::I32);
        if let Some(root) = self.flat_root(ty) {
            let measured = self.measure_root(root, value);
            self.ins()
                .local_get(measured.address)
                .local_get(kept)
                .i32_lt_u()
                .if_(BlockType::Result(ValType::I32))
                .local_get(measured.size)
                .else_()
                .i32_const(0)
                .end()
                .local_set(bytes);
            return Ok(bytes);
        }
        let g = self.emitter.globals;
        let copy = self
            .emitter
            .copy_function(ty, self.span)
            .ok_or_else(|| EmitError::Internal("missing measuring copy".into()))?;
        let before = self.new_local(ValType::I32);
        let low = self.new_local(ValType::I32);
        let high = self.new_local(ValType::I32);
        self.ins()
            .global_get(g.sp)
            .local_set(before)
            .global_get(g.base)
            .local_get(mark)
            .i32_le_u()
            .local_get(mark)
            .local_get(kept)
            .i32_le_u()
            .i32_and()
            .local_get(kept)
            .global_get(g.sp)
            .i32_le_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(mark)
            .local_set(low)
            .local_get(kept)
            .local_set(high)
            .else_()
            .global_get(g.pool)
            .local_set(low)
            .i32_const(-1)
            .local_set(high)
            .end()
            .local_get(value)
            .local_get(low)
            .local_get(high)
            .i32_const(0)
            .call(copy)
            .drop();
        self.end_copy(ty)?;
        let measured = self.chain_bytes(before);
        self.ins().local_get(measured).local_set(bytes);
        self.release_to(before)?;
        Ok(bytes)
    }
}
