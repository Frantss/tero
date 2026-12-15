use super::*;
use crate::mappers::{PREVIOUS, ROUTES};
use tero_abi::{Route, RouteTable};
use tero_core::{Callee, FailExit, Ownership, TailCall};

impl FunctionEmitter<'_, '_> {
    pub(crate) fn restore_parent(&mut self, parent: u32) {
        self.task();
        self.ins().local_get(parent).i32_store(mem(TOP));
    }

    pub(super) fn state_tail(&mut self, tail: &TailCall) -> Result {
        let call = &tail.call;
        let parent = self.word(offset::FRAME_PARENT);
        let result = self.word(offset::FRAME_RESULT_SLOT);
        let mark = self.mark_local();
        if self.emitter.group_status(self.function) {
            let floor = self.emitter.globals.mapper_floor;
            self.ins()
                .local_get(parent)
                .i32_load(mem(HEAD))
                .global_set(floor);
        }
        if let Callee::Closure(closure) = &call.callee {
            return self.tail_closure(tail, closure, mark, Some((result, parent)));
        }
        let Callee::Function(target) = call.callee else {
            return Err(self.unsupported("a tail transfer to a non-function"));
        };
        let entry = self.emitter.functions[target.0 as usize];
        let inner = entry
            .inner
            .ok_or_else(|| EmitError::Internal("missing tail entry".into()))?;
        let evidence = call
            .evidence
            .iter()
            .map(|&e| self.frame_evidence(e))
            .collect::<Result<Vec<_>>>()?;
        let args = self.tail_arguments(tail, target, false, None)?;
        self.restore_parent(parent);
        for arg in args {
            self.restore_values(&arg);
        }
        self.restore_values(&evidence);
        let target = self.emitter.program.function(target);
        if target.suspends {
            self.ins()
                .local_get(result)
                .local_get(parent)
                .local_get(mark)
                .return_call(inner);
        } else {
            self.ins().local_get(mark).call(inner);
            let repr = self.emitter.layouts.repr(target.result);
            let values = self.keep_values(repr);
            self.store_locals(result, 0, repr, &values);
            if !self.emitter.group_status(target) {
                self.ins().i32_const(status::READY);
            }
            self.ins().return_();
        }
        Ok(())
    }

    pub(super) fn group_machine(
        &mut self,
        entry: u32,
        inner: u32,
        count: u32,
        inputs: &[u32],
    ) -> Result {
        let group = if self.emitter.group_status(self.function) {
            self.machine = Machine {
                active: true,
                ..Machine::default()
            };
            self.parameter_locals = 2;
            let start = self.point();
            self.machine.current = start;
            self.machine.cancel = self.point();
            self.machine.done = self.point();
            self.map_group()?;
            self.begin(self.machine.done)?;
            self.complete()?;
            self.begin(self.machine.cancel)?;
            self.cancelled()?;
            self.finish_state()?;
            self.machine.active = false;
            Some(self.dispatch()?)
        } else {
            None
        };
        self.parameter_locals = count + 2;
        let (result, parent) = if let Some(dispatch) = group {
            let saved = self.save_sp();
            let frame = self.new_frame(dispatch, saved, count, count + 1, LOCALS)?;
            let dest = self.new_local(ValType::I32);
            self.ins()
                .local_get(frame)
                .i32_const(0)
                .i32_store(mem(offset::FRAME_RESUME_POINT))
                .local_get(frame)
                .i32_const(RESULT as i32)
                .i32_add()
                .local_set(dest);
            (dest, frame)
        } else {
            (count, count + 1)
        };
        let mark = self.save_sp();
        let mut next = 0;
        if self.function.kind == FunctionKind::FunctionValue {
            self.ins().local_get(0);
            next = 1;
        }
        for param in &self.function.params {
            let decl = &self.function.locals[param.0 as usize];
            let first = inputs[param.0 as usize];
            next = first + self.emitter.layouts.repr(decl.ty).wasm().len() as u32;
            for i in first..next {
                self.ins().local_get(i);
            }
            if decl.ownership == Ownership::Owned
                && self.emitter.mutation != Some(Mutation::OuterEntryCopy)
            {
                self.independent_copy(decl.ty)?;
            }
        }
        for i in next..count {
            self.ins().local_get(i);
        }
        self.ins()
            .local_get(result)
            .local_get(parent)
            .local_get(mark)
            .return_call(inner)
            .end();
        let body = take(&mut self.code).finish(take(&mut self.extra_locals));
        self.emitter.module.define_function(entry, body)
    }

    fn map_group(&mut self) -> Result {
        self.check_cancel();
        let head = self.word(HEAD);
        self.ins().local_get(CODE).i32_eqz().if_(BlockType::Empty);
        self.release_mappers(head, Mutation::MapperReleaseOnSuccess)?;
        self.jump(self.machine.done);
        self.ins().end();
        let regs = self.emitter.globals.registers;
        let cursor = self.mapper_head();
        self.store_locals(FRAME, SCRATCH, Repr::Pointer, &[cursor]);
        self.ins()
            .local_get(FRAME)
            .local_get(CODE)
            .i32_const(status::FAILED_BASE)
            .i32_sub()
            .i32_store(mem(MEMBER))
            .local_get(FRAME)
            .global_get(regs)
            .i32_load(mem(offset::REGISTERS_FAILURE))
            .i32_store(mem(FAILURE));
        let step = self.point();
        let done = self.point();
        self.jump(step);
        self.begin(step)?;
        let frame = self.word(SCRATCH);
        let index = self.word(MEMBER);
        let routes = self.new_local(ValType::I32);
        self.ins()
            .local_get(frame)
            .local_get(FRAME)
            .i32_load(mem(HEAD))
            .i32_eq()
            .if_(BlockType::Empty);
        self.jump(done);
        self.ins()
            .end()
            .local_get(FRAME)
            .local_get(frame)
            .i32_load(mem(PREVIOUS))
            .i32_store(mem(SCRATCH))
            .local_get(frame)
            .i32_load(mem(ROUTES))
            .local_tee(routes)
            .i32_eqz()
            .if_(BlockType::Empty);
        self.renumber(frame, index);
        self.store_locals(FRAME, MEMBER, Repr::Tag, &[index]);
        self.jump(step);
        self.ins().end();
        let route = self.new_local(ValType::I32);
        let slot = self.new_local(ValType::I32);
        let table = size_of::<RouteTable>() as u32;
        self.ins()
            .local_get(routes)
            .local_get(index)
            .i32_const(size_of::<Route>() as i32)
            .i32_mul()
            .i32_add()
            .local_set(route)
            .local_get(FRAME)
            .local_get(route)
            .i32_load(mem(table + offset_of!(Route, target) as u32))
            .i32_store(mem(MEMBER))
            .local_get(route)
            .i32_load(mem(table + offset_of!(Route, mapper) as u32))
            .local_tee(slot)
            .i32_const(0)
            .i32_lt_s()
            .if_(BlockType::Empty);
        self.jump(step);
        self.ins().end();
        let closure = self.new_local(ValType::I32);
        let copy = self.emitter.mapper_copy(self.here())?;
        self.load_mapper(frame, slot, closure, copy)?;
        self.ins()
            .local_get(closure)
            .i32_load(mem(offset::CLOSURE_CODE))
            .i32_const(1)
            .i32_add()
            .local_set(slot)
            .local_get(closure)
            .local_get(FRAME)
            .i32_load(mem(FAILURE));
        self.wait_indirect(vec![ValType::I32; 2], slot, FAILURE)?;
        self.jump(step);
        self.begin(done)?;
        let head = self.word(HEAD);
        self.release_mappers(head, Mutation::MapperReleaseOnFailure)?;
        for (index, &failure) in self.function.fails.iter().enumerate() {
            self.ins()
                .local_get(FRAME)
                .i32_load(mem(MEMBER))
                .i32_const(index as i32)
                .i32_eq()
                .if_(BlockType::Empty);
            self.state_failure(failure, FailExit::Function)?;
            self.ins().end();
        }
        self.ins().unreachable();
        Ok(())
    }
}
