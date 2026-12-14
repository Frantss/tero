use super::*;
use tero_abi::HANDLER_EVIDENCE_OFFSET;
use tero_core::{Catch, FailExit, HandlerKind, With};

impl FunctionEmitter<'_, '_> {
    fn unwind_to(&mut self, depth: usize, target: Point) {
        if let Some(&cleanup) = self
            .machine
            .cleanups
            .get(depth..)
            .and_then(|path| path.last())
        {
            self.put_word(STOP, depth as u32);
            self.put_word(DEST, target.number);
            self.jump(cleanup);
        } else {
            self.jump(target);
        }
    }

    pub(super) fn check_cancel(&mut self) {
        self.ins()
            .local_get(CODE)
            .i32_const(status::CANCELLED)
            .i32_eq()
            .if_(BlockType::Empty);
        let owner = self.word(SHIELD);
        self.ins()
            .local_get(owner)
            .if_(BlockType::Empty)
            .local_get(owner)
            .i32_const(1)
            .i32_store(mem(DEFERRED))
            .i32_const(status::READY)
            .local_set(CODE)
            .else_();
        self.unwind_to(0, self.machine.cancel);
        self.ins().end().end();
    }

    pub(super) fn state_failure(&mut self, failure: TypeId, exit: FailExit) -> Result {
        match exit {
            FailExit::Function => {
                if !self.machine.cleanups.is_empty() {
                    let leave = self.point();
                    self.unwind_to(0, leave);
                    self.begin(leave)?;
                }
                let code = self.own_failure_status(failure)?;
                let value = self.word(FAILURE);
                self.detach();
                self.release_value(failure, value, Mutation::FailureRelease)?;
                let regs = self.emitter.globals.registers;
                self.ins()
                    .global_get(regs)
                    .local_get(value)
                    .i32_store(mem(offset::REGISTERS_FAILURE))
                    .i32_const(code)
                    .return_();
            }
            FailExit::Catch(region) => {
                let &(target, depth, error) = self
                    .machine
                    .catches
                    .get(&region)
                    .ok_or_else(|| EmitError::Internal("missing catch continuation".into()))?;
                if let Some(member) = self.error_member(error, failure)? {
                    self.put_word(MEMBER, member);
                }
                self.unwind_to(depth, target);
            }
        }
        Ok(())
    }

    pub(super) fn state_catch(&mut self, catch: &Catch, dest: u32) -> Result {
        let variants = self.result_variants(catch.result)?;
        let success = self.point();
        let failed = self.point();
        let join = self.point();
        let site = self.emitter.site(self.span);
        self.machine.catches.insert(
            catch.region,
            (failed, self.machine.cleanups.len(), catch.error),
        );
        self.state_block(&catch.body, SCRATCH, success)?;
        self.machine.catches.remove(&catch.region);
        self.begin(success)?;
        let field = &variants.ok.1.fields[0];
        let block = self.allocate_variant(variants.ok.0, &variants.ok.1, site)?;
        self.ins().local_get(FRAME);
        self.load_top(field.repr, SCRATCH);
        let values = self.keep_values(field.repr);
        self.store_locals(block, field.offset, field.repr, &values);
        self.store_locals(FRAME, dest, Repr::Pointer, &[block]);
        self.jump(join);
        self.begin(failed)?;
        let field = &variants.err.1.fields[0];
        let block = self.allocate_variant(variants.err.0, &variants.err.1, site)?;
        self.ins()
            .local_get(block)
            .local_get(FRAME)
            .i32_load(mem(FAILURE));
        if field.repr == Repr::Union {
            self.ins()
                .i64_extend_i32_u()
                .local_get(FRAME)
                .i32_load(mem(MEMBER))
                .i64_extend_i32_u()
                .i64_const(32)
                .i64_shl()
                .i64_or()
                .i64_store(memory_argument(field.offset, 3));
        } else {
            self.ins().i32_store(mem(field.offset));
        }
        self.store_locals(FRAME, dest, Repr::Pointer, &[block]);
        self.jump(join);
        self.begin(join)
    }

    pub(super) fn state_with(&mut self, with: &With, dest: u32) -> Result {
        let at = self.slot(Repr::Pointer)?;
        self.regions.insert(with.region, at);
        let program = self.emitter.program;
        let cleanup = match &program.handler(with.handler).kind {
            HandlerKind::Host(_) => {
                let record = self.emitter.host_record(with.handler)?;
                self.static_address(record);
                self.save(at, Repr::Pointer);
                None
            }
            HandlerKind::Defined {
                setup,
                environment,
                cleanup,
                ..
            } => {
                self.state_invoke(
                    *setup,
                    &with.args,
                    &with.evidence,
                    SCRATCH,
                    &with.setup_failure,
                )?;
                let first = self.emitter.defined_operations(with.handler)?;
                let site = self.emitter.site(with.span);
                let size = HANDLER_EVIDENCE_OFFSET + 4 * with.evidence.len() as u32;
                let record = self.allocate(Size::Constant(size.next_multiple_of(8)), site)?;
                self.ins()
                    .local_get(record)
                    .global_get(LINK_GLOBAL_TABLE_BASE)
                    .i32_const(first as i32)
                    .i32_add()
                    .i32_store(mem(offset::HANDLER_OPERATIONS))
                    .local_get(record);
                if self.emitter.layouts.repr(*environment) == Repr::Pointer {
                    self.ins().local_get(FRAME).i32_load(mem(SCRATCH));
                } else {
                    self.ins().i32_const(0);
                }
                self.ins().i32_store(mem(offset::HANDLER_ENVIRONMENT));
                for (i, &source) in with.evidence.iter().enumerate() {
                    let local = self.frame_evidence(source)?;
                    self.ins()
                        .local_get(record)
                        .local_get(local)
                        .i32_store(mem(HANDLER_EVIDENCE_OFFSET + 4 * i as u32));
                }
                self.store_locals(FRAME, at, Repr::Pointer, &[record]);
                cleanup.map(|id| (Some((id, *environment)), self.point()))
            }
            HandlerKind::MachineRun(id) => {
                let record = self.open_machine(*id, with)?;
                self.store_locals(FRAME, at, Repr::Pointer, &[record]);
                Some((None, self.point()))
            }
        };
        let join = self.point();
        if let Some((target, start)) = cleanup {
            let finish = self.point();
            self.machine.cleanups.push(start);
            self.state_block(&with.body, dest, finish)?;
            self.begin(finish)?;
            self.unwind_to(self.machine.cleanups.len() - 1, join);
            self.machine.cleanups.pop();
            self.begin(start)?;
            let record = self.word(at);
            let (entry, suspends) = if let Some((id, environment)) = target {
                let f = program.function(id);
                let entry = self.emitter.functions[id.0 as usize].entry;
                if self.emitter.layouts.repr(environment) == Repr::Pointer {
                    self.ins()
                        .local_get(record)
                        .i32_load(mem(offset::HANDLER_ENVIRONMENT));
                }
                for i in 0..f.evidence.len() as u32 {
                    self.ins()
                        .local_get(record)
                        .i32_load(mem(HANDLER_EVIDENCE_OFFSET + i * 4));
                }
                (Some(entry), f.suspends)
            } else {
                (None, true)
            };
            if suspends {
                self.ins()
                    .local_get(FRAME)
                    .i32_load(mem(SHIELD))
                    .i32_eqz()
                    .if_(BlockType::Empty)
                    .local_get(FRAME)
                    .local_get(FRAME)
                    .i32_store(mem(SHIELD))
                    .end();
                if let Some(entry) = entry {
                    self.wait_for(entry, SCRATCH)?;
                } else {
                    self.ins().local_get(record);
                    self.call_runtime(tero_abi::RuntimeImport::MachineClose)?;
                    self.park_machine()?;
                }
                self.ins()
                    .local_get(FRAME)
                    .i32_load(mem(SHIELD))
                    .local_get(FRAME)
                    .i32_eq()
                    .if_(BlockType::Empty);
                self.put_word(SHIELD, 0);
                self.ins()
                    .local_get(FRAME)
                    .i32_load(mem(DEFERRED))
                    .if_(BlockType::Empty);
                self.put_word(DEFERRED, 0);
                self.unwind_to(0, self.machine.cancel);
                self.ins().end().end();
            } else if let Some(entry) = entry {
                self.ins().call(entry);
            }
            if let Some(&outer) = self.machine.cleanups.last() {
                let height = self.machine.cleanups.len() as i32;
                self.ins()
                    .local_get(FRAME)
                    .i32_load(mem(STOP))
                    .i32_const(height)
                    .i32_lt_u()
                    .if_(BlockType::Empty);
                self.jump(outer);
                self.ins().end();
            }
            let sig = self
                .emitter
                .module
                .signature(&[ValType::I32; 3], &[ValType::I32]);
            self.ins()
                .local_get(FRAME)
                .local_get(FRAME)
                .i32_load(mem(DEST))
                .i32_const(status::READY)
                .local_get(FRAME)
                .i32_load(mem(offset::FRAME_BODY))
                .return_call_indirect(0, sig);
        } else {
            self.state_block(&with.body, dest, join)?;
        }
        self.regions.remove(&with.region);
        self.begin(join)
    }
}
