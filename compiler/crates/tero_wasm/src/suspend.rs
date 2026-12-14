mod calls;
mod groups;
mod regions;

use std::collections::HashMap;
use std::mem::{offset_of, take};

use tero_abi::{FRAME_SLOTS_OFFSET, TaskControlBlock, offset, status, task_state};
use tero_core::{
    Block, BlockEnd, EvidenceRef, Expr, FunctionId, FunctionKind, RegionId, Stmt, TypeId,
};
use wasm_encoder::{BlockType, InstructionSink, ValType};

use crate::function::{Code, FunctionEmitter, Size};
use crate::program::{Emitter, FunctionEntry, memory_argument};
use crate::{EmitError, LINK_GLOBAL_TABLE_BASE, Mutation, Repr};

const TOP: u32 = offset_of!(TaskControlBlock, innermost) as u32;
const TASK_RESULT: u32 = offset_of!(TaskControlBlock, result_slot) as u32;
const TASK_STATE: u32 = offset_of!(TaskControlBlock, state) as u32;
const FRAME: u32 = 0;
const CODE: u32 = 1;
const MARK: u32 = FRAME_SLOTS_OFFSET;
const HEAD: u32 = MARK + 4;
const SHIELD: u32 = HEAD + 4;
const DEFERRED: u32 = SHIELD + 4;
const FAILURE: u32 = DEFERRED + 4;
const MEMBER: u32 = FAILURE + 4;
const STOP: u32 = MEMBER + 4;
const DEST: u32 = STOP + 4;
const RESULT: u32 = DEST + 4;
const SCRATCH: u32 = RESULT + 16;
const LOCALS: u32 = SCRATCH + 16;

type Result<T = ()> = std::result::Result<T, EmitError>;

#[derive(Clone, Copy, Default)]
struct Point {
    number: u32,
    function: u32,
}

#[derive(Default)]
pub(crate) struct Machine {
    pub active: bool,
    states: Vec<u32>,
    current: Point,
    size: u32,
    done: Point,
    cancel: Point,
    cleanups: Vec<Point>,
    catches: HashMap<RegionId, (Point, usize, TypeId)>,
}

fn mem(at: u32) -> wasm_encoder::MemArg {
    memory_argument(at, 2)
}

pub(crate) fn emit(emitter: &mut Emitter<'_>, id: FunctionId, entry: FunctionEntry) -> Result {
    let mut f = FunctionEmitter::new(emitter, id, false);
    let function = f.function;
    let input_count = f.parameter_locals;
    let inputs = f.local_map.clone();
    let evidence = f.evidence_start;
    f.machine.size = LOCALS;
    for (index, decl) in function.locals.iter().enumerate() {
        let repr = f.emitter.layouts.repr(decl.ty);
        f.local_map[index] = f.slot(repr)?;
    }
    f.evidence_start = f.machine.size.next_multiple_of(4);
    f.machine.size = f.evidence_start;
    for _ in &function.evidence {
        f.slot(Repr::Pointer)?;
    }
    f.machine.active = true;
    f.parameter_locals = 2;
    f.extra_locals.clear();
    let first = f.point();
    f.machine.current = first;
    f.machine.done = f.point();
    f.machine.cancel = f.point();
    if function.instance.source == "$copy" {
        let input = function
            .params
            .first()
            .ok_or_else(|| EmitError::Internal("a copy needs its source".into()))?;
        let repr = f.emitter.layouts.repr(function.result);
        f.ins().local_get(FRAME);
        f.load_top(repr, f.local_map[input.0 as usize]);
        f.independent_copy(function.result)?;
        f.save(RESULT, repr);
        f.jump(f.machine.done);
    } else {
        f.state_block(&function.body, RESULT, f.machine.done)?;
    }
    f.begin(f.machine.done)?;
    f.complete()?;
    f.begin(f.machine.cancel)?;
    f.cancelled()?;
    f.finish_state()?;
    let dispatch = f.dispatch()?;
    f.machine.active = false;
    f.parameter_locals = input_count + 2 + u32::from(entry.inner.is_some());
    let mark = if entry.inner.is_some() {
        input_count + 2
    } else {
        f.save_sp()
    };
    let frame = f.new_frame(dispatch, mark, input_count, input_count + 1, f.machine.size)?;
    for &param in &function.params {
        let repr = f.emitter.layouts.repr(function.locals[param.0 as usize].ty);
        let input = inputs[param.0 as usize];
        let words: Vec<_> = (input..input + repr.wasm().len() as u32).collect();
        f.store_locals(frame, f.local_map[param.0 as usize], repr, &words);
    }
    if function.kind == FunctionKind::FunctionValue {
        let layout = f.emitter.closure_layout(id);
        for capture in &layout.captures {
            f.ins().local_get(0);
            f.load_top(capture.repr, capture.offset);
            let words = f.keep_values(capture.repr);
            f.store_locals(
                frame,
                f.local_map[capture.local.0 as usize],
                capture.repr,
                &words,
            );
        }
        for (i, at) in layout.evidence.iter().enumerate() {
            let dest = f.evidence_start + i as u32 * 4;
            f.ins()
                .local_get(frame)
                .local_get(0)
                .i32_load(mem(*at))
                .i32_store(mem(dest));
        }
    } else {
        for i in 0..function.evidence.len() as u32 {
            let dest = f.evidence_start + i * 4;
            f.ins()
                .local_get(frame)
                .local_get(evidence + i)
                .i32_store(mem(dest));
        }
    }
    f.ins()
        .local_get(frame)
        .i32_const(status::READY)
        .return_call(first.function)
        .end();
    let body = take(&mut f.code).finish(take(&mut f.extra_locals));
    f.emitter
        .module
        .define_function(entry.inner.unwrap_or(entry.entry), body)?;
    if let Some(inner) = entry.inner {
        f.group_machine(entry.entry, inner, input_count, &inputs)?;
    }
    Ok(())
}

impl FunctionEmitter<'_, '_> {
    fn slot(&mut self, repr: Repr) -> Result<u32> {
        let layout = repr.slot();
        let at = self.machine.size.next_multiple_of(layout.align);
        self.machine.size = at
            .checked_add(layout.size)
            .filter(|n| *n <= u32::MAX - 16)
            .ok_or_else(|| self.unsupported("a suspension frame larger than wasm memory"))?;
        Ok(at)
    }

    pub(crate) fn frame_mark(&mut self) -> u32 {
        self.word(MARK)
    }

    fn save_sp(&mut self) -> u32 {
        let sp = self.emitter.globals.sp;
        let saved = self.new_local(ValType::I32);
        self.ins().global_get(sp).local_set(saved);
        saved
    }

    fn task(&mut self) {
        let regs = self.emitter.globals.registers;
        self.ins()
            .global_get(regs)
            .i32_load(mem(offset::REGISTERS_TASK));
    }

    fn new_frame(
        &mut self,
        dispatch: u32,
        mark: u32,
        result: u32,
        parent: u32,
        size: u32,
    ) -> Result<u32> {
        let site = self.emitter.site(self.function.span);
        let frame = self.allocate(Size::Constant(size.next_multiple_of(8)), site)?;
        let regs = self.emitter.globals.registers;
        self.ins()
            .local_get(frame)
            .global_get(LINK_GLOBAL_TABLE_BASE)
            .i32_const(dispatch as i32)
            .i32_add()
            .i32_store(mem(offset::FRAME_BODY));
        for (at, local) in [
            (MARK, mark),
            (offset::FRAME_RESULT_SLOT, result),
            (offset::FRAME_PARENT, parent),
        ] {
            self.ins()
                .local_get(frame)
                .local_get(local)
                .i32_store(mem(at));
        }
        self.ins()
            .local_get(frame)
            .global_get(regs)
            .i32_load(mem(offset::REGISTERS_MAPPERS))
            .i32_store(mem(HEAD))
            .local_get(frame)
            .local_get(parent)
            .if_(BlockType::Result(ValType::I32))
            .local_get(parent)
            .i32_load(mem(SHIELD))
            .else_()
            .i32_const(0)
            .end()
            .i32_store(mem(SHIELD))
            .local_get(frame)
            .i32_const(0)
            .i32_store(mem(DEFERRED));
        self.task();
        self.ins().local_get(frame).i32_store(mem(TOP));
        Ok(frame)
    }

    fn point(&mut self) -> Point {
        let sig = self
            .emitter
            .module
            .signature(&[ValType::I32; 2], &[ValType::I32]);
        let function = self.emitter.module.declare_function(sig);
        let number = self.machine.states.len() as u32;
        self.machine.states.push(function);
        Point { number, function }
    }

    fn dispatch(&mut self) -> Result<u32> {
        let start = self.emitter.module.table_len();
        for function in take(&mut self.machine.states) {
            self.emitter.module.add_table_entry(function);
        }
        let sig = self
            .emitter
            .module
            .signature(&[ValType::I32; 3], &[ValType::I32]);
        let state = self
            .emitter
            .module
            .signature(&[ValType::I32; 2], &[ValType::I32]);
        let dispatcher = self.emitter.module.declare_function(sig);
        let mut code = Code::default();
        code.sink()
            .local_get(0)
            .local_get(2)
            .global_get(LINK_GLOBAL_TABLE_BASE)
            .i32_const(start as i32)
            .i32_add()
            .local_get(1)
            .i32_add()
            .return_call_indirect(0, state)
            .end();
        self.emitter
            .module
            .define_function(dispatcher, code.finish(Vec::new()))?;
        Ok(self.emitter.module.add_table_entry(dispatcher))
    }

    fn finish_state(&mut self) -> Result {
        self.ins().end();
        let body = take(&mut self.code).finish(take(&mut self.extra_locals));
        self.emitter
            .module
            .define_function(self.machine.current.function, body)
    }

    fn begin(&mut self, next: Point) -> Result {
        self.finish_state()?;
        self.machine.current = next;
        #[cfg(feature = "probes")]
        if let Some(count) = self.emitter.state_steps {
            self.ins()
                .global_get(count)
                .i32_const(1)
                .i32_add()
                .global_set(count);
        }
        Ok(())
    }

    fn jump(&mut self, next: Point) {
        self.ins()
            .local_get(FRAME)
            .i32_const(status::READY)
            .return_call(next.function);
    }

    fn put_word(&mut self, at: u32, value: u32) {
        self.ins()
            .local_get(FRAME)
            .i32_const(value as i32)
            .i32_store(mem(at));
    }

    fn word(&mut self, at: u32) -> u32 {
        let local = self.new_local(ValType::I32);
        self.ins()
            .local_get(FRAME)
            .i32_load(mem(at))
            .local_set(local);
        local
    }

    fn save(&mut self, at: u32, repr: Repr) {
        let values = self.keep_values(repr);
        self.store_locals(FRAME, at, repr, &values);
    }

    pub(crate) fn frame_evidence(&mut self, evidence: EvidenceRef) -> Result<u32> {
        let at = match evidence {
            EvidenceRef::Param(n) => self.evidence_start + 4 * n,
            EvidenceRef::Installed(region) => *self.regions.get(&region).ok_or_else(|| {
                EmitError::Internal("missing installed evidence in suspension frame".into())
            })?,
        };
        Ok(self.word(at))
    }

    fn state_block(&mut self, block: &Block, dest: u32, next: Point) -> Result {
        let saved = self.span;
        for statement in &block.statements {
            let (target, value, span) = match statement {
                Stmt::Let { local, value, span } => {
                    (self.local_map[local.0 as usize], value, *span)
                }
                Stmt::Do { value, span } => (SCRATCH, value, *span),
            };
            self.span = span;
            self.state_expr(value, target)?;
        }
        self.span = block.span;
        match &block.end {
            BlockEnd::Yield(expr) => {
                self.state_expr(expr, dest)?;
                self.jump(next);
            }
            BlockEnd::TailCall(tail) => self.state_tail(tail)?,
            BlockEnd::Fail {
                failure,
                value,
                exit,
                span,
            } => {
                self.span = *span;
                self.operand(value)?;
                self.save(FAILURE, Repr::Pointer);
                self.state_failure(*failure, *exit)?;
            }
            end @ BlockEnd::Unreachable(_) => {
                self.block_end(end)?;
            }
        }
        self.span = saved;
        Ok(())
    }

    fn state_expr(&mut self, expr: &Expr, dest: u32) -> Result {
        match expr {
            Expr::If {
                condition,
                then,
                otherwise,
                ..
            } => {
                let yes = self.point();
                let no = self.point();
                let join = self.point();
                self.operand(condition)?;
                self.ins().if_(BlockType::Empty);
                self.jump(yes);
                self.ins().end();
                self.jump(no);
                for (point, block) in [(yes, then), (no, otherwise)] {
                    self.begin(point)?;
                    self.state_block(block, dest, join)?;
                }
                self.begin(join)?;
            }
            Expr::Switch(switch) => {
                let join = self.point();
                let repr = self.operand(&switch.on)?;
                let subject = self.keep_values(repr).first().copied().unwrap_or(FRAME);
                let mut cases = Vec::new();
                for (i, case) in switch.cases.iter().enumerate() {
                    let arm = self.point();
                    cases.push((arm, &case.body));
                    if i + 1 == switch.cases.len() && switch.default.is_none() {
                        self.jump(arm);
                    } else {
                        self.case_test(&case.test, subject, repr, switch.on_type)?;
                        self.ins().if_(BlockType::Empty);
                        self.jump(arm);
                        self.ins().end();
                    }
                }
                if let Some(block) = &switch.default {
                    let arm = self.point();
                    self.jump(arm);
                    cases.push((arm, block));
                }
                self.ins().unreachable();
                for (point, block) in cases {
                    self.begin(point)?;
                    self.state_block(block, dest, join)?;
                }
                self.begin(join)?;
            }
            Expr::Block(block) => {
                let join = self.point();
                self.state_block(block, dest, join)?;
                self.begin(join)?;
            }
            Expr::With(with) => self.state_with(with, dest)?,
            Expr::Catch(catch) => self.state_catch(catch, dest)?,
            Expr::Call(call) => self.within(call.span, |f| f.state_call(call, dest))?,
            _ => {
                if let Some(repr) = self.expr(expr)? {
                    self.save(dest, repr);
                }
            }
        }
        Ok(())
    }

    fn detach(&mut self) {
        self.task();
        self.ins()
            .local_get(FRAME)
            .i32_load(mem(offset::FRAME_PARENT))
            .i32_store(mem(TOP));
    }

    fn complete(&mut self) -> Result {
        let repr = self.emitter.layouts.repr(self.function.result);
        let slot = self.word(offset::FRAME_RESULT_SLOT);
        self.ins().local_get(FRAME);
        self.load_top(repr, RESULT);
        let values = self.keep_values(repr);
        self.detach();
        if repr.holds_addresses() {
            self.release_value(self.function.result, values[0], Mutation::ResultRelease)?;
        } else if self.emitter.mutation != Some(Mutation::ResultRelease) {
            self.observe_stack()?;
            let mark = self.mark_local();
            self.release_to(mark)?;
        }
        self.store_locals(slot, 0, repr, &values);
        self.ins().i32_const(status::READY).return_();
        Ok(())
    }

    fn cancelled(&mut self) -> Result {
        self.detach();
        let head = self.word(HEAD);
        self.ins().local_get(head);
        self.call_runtime(tero_abi::RuntimeImport::MapperRelease)?;
        let mark = self.mark_local();
        self.release_to(mark)?;
        self.ins().i32_const(status::CANCELLED).return_();
        Ok(())
    }
}

impl Emitter<'_> {
    pub(crate) fn start_or_resume(&mut self, sink: &mut InstructionSink<'_>, entry: u32) -> Result {
        let (task, frame, code) = (4, 5, 6);
        let g = self.globals;
        sink.global_get(g.registers)
            .i32_load(mem(offset::REGISTERS_TASK))
            .local_tee(task)
            .i32_load(mem(TOP))
            .i32_eqz()
            .if_(BlockType::Empty)
            .local_get(task)
            .global_get(g.sp)
            .i32_store(mem(TASK_RESULT))
            .global_get(g.sp)
            .global_get(g.sp)
            .i32_const(8)
            .i32_add()
            .global_set(g.sp)
            .i32_const(0)
            .call(entry)
            .local_set(code)
            .else_()
            .local_get(task)
            .i32_load(mem(offset_of!(TaskControlBlock, resume_code) as u32))
            .local_set(code)
            .local_get(task)
            .i32_const(0)
            .i32_store(mem(offset_of!(TaskControlBlock, resume_code) as u32));
        #[cfg(feature = "probes")]
        self.cancel_probe(sink, code)?;
        sink.end();
        self.resume_frames(sink, task, frame, code);
        sink.local_get(code)
            .i32_const(status::CANCELLED)
            .i32_eq()
            .if_(BlockType::Empty);
        self.sync_out(sink);
        sink.i32_const(status::READY)
            .return_()
            .end()
            .local_get(task)
            .i32_load(mem(TASK_RESULT))
            .i32_load(mem(0))
            .local_set(0);
        if !self.program.function(self.program.entry).fails.is_empty() {
            sink.local_get(code);
        }
        Ok(())
    }

    pub(crate) fn resume_frames(
        &mut self,
        sink: &mut InstructionSink<'_>,
        task: u32,
        frame: u32,
        code: u32,
    ) {
        let sig = self.module.signature(&[ValType::I32; 3], &[ValType::I32]);
        sink.block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(code)
            .i32_const(status::PENDING)
            .i32_eq()
            .if_(BlockType::Empty);
        self.sync_out(sink);
        sink.i32_const(status::PENDING)
            .return_()
            .end()
            .local_get(task)
            .i32_load(mem(TOP))
            .local_tee(frame)
            .i32_eqz()
            .br_if(1)
            .local_get(frame)
            .local_get(frame)
            .i32_load(mem(offset::FRAME_RESUME_POINT))
            .local_get(code)
            .local_get(frame)
            .i32_load(mem(offset::FRAME_BODY))
            .call_indirect(0, sig)
            .local_set(code)
            .br(0)
            .end()
            .end();
    }
}
