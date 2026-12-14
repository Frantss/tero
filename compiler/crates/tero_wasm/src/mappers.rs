use crate::function::FunctionEmitter;
use crate::program::memory_argument;
use crate::{EmitError, Mutation};
use std::mem::offset_of;
use tero_abi::{ClosureDescriptor, MapperFrame, Route, RouteTable, RuntimeImport, offset, status};
use tero_core::{BlockEnd, Call, Expr, FailAction, FailExit, Function, Operand, TypeId};
use wasm_encoder::{BlockType, ValType};

const PREVIOUS: u32 = offset_of!(MapperFrame, previous) as u32;
const BASE: u32 = offset_of!(MapperFrame, base) as u32;
const ROUTES: u32 = offset_of!(MapperFrame, routes) as u32;
const SOURCE: u32 = offset_of!(MapperFrame, source) as u32;
const TARGET: u32 = offset_of!(MapperFrame, target) as u32;
const CLOSURES: u32 = size_of::<MapperFrame>() as u32;

pub(super) struct MapperScope {
    head: u32,
    floor: u32,
}

fn identity(f: &Function) -> bool {
    f.body.statements.is_empty()
        && f.captures.is_empty()
        && f.evidence.is_empty()
        && matches!(&f.body.end,BlockEnd::Yield(expr) if matches!(expr.as_ref(),Expr::Operand(Operand::Local{local,..}) if f.params==[*local]))
}

impl FunctionEmitter<'_, '_> {
    fn failure_list(&mut self, types: &[TypeId]) -> u32 {
        let bytes: Vec<_> = types.iter().flat_map(|ty| ty.0.to_le_bytes()).collect();
        self.emitter.module.add_static(&bytes, 4)
    }

    fn mapper_head(&mut self) -> u32 {
        let registers = self.emitter.globals.registers;
        let head = self.new_local(ValType::I32);
        self.ins()
            .global_get(registers)
            .i32_load(memory_argument(offset::REGISTERS_MAPPERS, 2))
            .local_set(head);
        head
    }

    pub(super) fn mapper_scope(&mut self) -> MapperScope {
        let head = self.mapper_head();
        let floor = self.new_local(ValType::I32);
        let global = self.emitter.globals.mapper_floor;
        self.ins()
            .global_get(global)
            .local_set(floor)
            .local_get(head)
            .global_set(global);
        MapperScope { head, floor }
    }

    pub(super) fn push_mappers(
        &mut self,
        call: &Call,
        callee: &Function,
        low: u32,
        high: u32,
    ) -> Result<(), EmitError> {
        let mut closures = Vec::new();
        let mut table = (call.on_failure.len() as u32).to_le_bytes().to_vec();
        for route in &call.on_failure {
            let mut index = -1;
            let ty = match &route.action {
                FailAction::Exit(FailExit::Function) => route.failure,
                FailAction::Map {
                    mapper,
                    captures,
                    evidence,
                    mapped,
                    exit: FailExit::Function,
                    suspends: false,
                } => {
                    let f = self.emitter.program.function(*mapper);
                    if !f.fails.is_empty() {
                        return Err(self.unsupported(
                            "a tail mapper without a non-failing function signature",
                        ));
                    }
                    if !identity(f) {
                        index = closures.len() as i32;
                        closures.push((*mapper, captures, evidence));
                    }
                    *mapped
                }
                _ => {
                    return Err(
                        self.unsupported("a tail mapper without a synchronous function exit")
                    );
                }
            };
            let target = self
                .function
                .fails
                .iter()
                .position(|&t| t == ty)
                .ok_or_else(|| EmitError::Internal("missing mapped failure".into()))?;
            table.extend_from_slice(&index.to_le_bytes());
            table.extend_from_slice(&(target as u32).to_le_bytes());
        }
        let mark = self.mark_local();
        let head = self.mapper_head();
        let source = self.failure_list(&callee.fails);
        let target = self.failure_list(&self.function.fails);
        let g = self.emitter.globals;
        let collapse =
            closures.is_empty() && self.emitter.mutation != Some(Mutation::IdentityCollapse);
        if collapse {
            self.ins()
                .block(BlockType::Empty)
                .local_get(head)
                .global_get(g.mapper_floor)
                .i32_ne()
                .if_(BlockType::Empty)
                .local_get(head)
                .i32_load(memory_argument(BASE, 2))
                .local_get(mark)
                .i32_eq()
                .local_get(head)
                .i32_load(memory_argument(ROUTES, 2))
                .i32_eqz()
                .i32_and()
                .if_(BlockType::Empty)
                .local_get(head);
            self.static_address(source);
            self.ins()
                .i32_store(memory_argument(SOURCE, 2))
                .br(2)
                .end()
                .end();
        }
        let frame = self.new_local(ValType::I32);
        let size = (CLOSURES + 4 * closures.len() as u32).next_multiple_of(8);
        let site = self.emitter.site(call.span);
        self.ins().i32_const(size as i32).i32_const(site);
        self.call_runtime(RuntimeImport::MapperFrame)?;
        self.ins()
            .local_tee(frame)
            .local_get(head)
            .i32_store(memory_argument(PREVIOUS, 2))
            .local_get(frame)
            .local_get(mark)
            .i32_store(memory_argument(BASE, 2));
        for (at, list) in [(SOURCE, source), (TARGET, target)] {
            self.ins().local_get(frame);
            self.static_address(list);
            self.ins().i32_store(memory_argument(at, 2));
        }
        self.ins().local_get(frame);
        if closures.is_empty() {
            self.ins()
                .i32_const(0)
                .i32_store(memory_argument(ROUTES, 2));
        } else {
            let offset = self.emitter.module.add_static(&table, 4);
            self.static_address(offset);
            self.ins().i32_store(memory_argument(ROUTES, 2));
            self.call_runtime(RuntimeImport::MapperEnter)?;
            let range =
                (self.emitter.mutation != Some(Mutation::MapperCopyOut)).then_some((low, high));
            for (i, (mapper, captures, evidence)) in closures.into_iter().enumerate() {
                self.ins().local_get(frame);
                self.build_closure(mapper, captures, evidence, range)?;
                self.ins()
                    .i32_store(memory_argument(CLOSURES + 4 * i as u32, 2));
            }
            self.call_runtime(RuntimeImport::CopyEnd)?;
            self.call_runtime(RuntimeImport::MapperLeave)?;
        }
        self.ins()
            .global_get(g.registers)
            .local_get(frame)
            .i32_store(memory_argument(offset::REGISTERS_MAPPERS, 2));
        if collapse {
            self.ins().end();
        }
        Ok(())
    }

    pub(super) fn apply_mappers(&mut self, scope: MapperScope) -> Result<(), EmitError> {
        let repr = self.emitter.layouts.repr(self.function.result);
        let values = self.keep_values(repr);
        let code = self.new_local(ValType::I32);
        self.ins().local_set(code);
        let g = self.emitter.globals;
        let frame = self.mapper_head();
        self.ins()
            .local_get(frame)
            .local_get(scope.head)
            .i32_ne()
            .if_(BlockType::Empty)
            .local_get(code)
            .i32_eqz()
            .if_(BlockType::Empty);
        self.release_mappers(scope.head, Mutation::MapperReleaseOnSuccess)?;
        self.ins().else_();
        let index = self.new_local(ValType::I32);
        let routes = self.new_local(ValType::I32);
        self.ins()
            .local_get(code)
            .i32_const(status::FAILED_BASE)
            .i32_sub()
            .local_set(index)
            .loop_(BlockType::Empty)
            .local_get(frame)
            .i32_load(memory_argument(ROUTES, 2))
            .local_tee(routes)
            .if_(BlockType::Empty);
        self.apply_route(frame, routes, index)?;
        self.ins().else_();
        self.renumber(frame, index);
        self.ins()
            .end()
            .local_get(frame)
            .i32_load(memory_argument(PREVIOUS, 2))
            .local_tee(frame)
            .local_get(scope.head)
            .i32_ne()
            .br_if(0)
            .end()
            .local_get(index)
            .i32_const(status::FAILED_BASE)
            .i32_add()
            .local_set(code);
        self.release_mappers(scope.head, Mutation::MapperReleaseOnFailure)?;
        self.ins()
            .end()
            .end()
            .local_get(scope.floor)
            .global_set(g.mapper_floor);
        if !self.function.fails.is_empty() {
            self.ins().local_get(code);
        }
        self.restore_values(&values);
        Ok(())
    }

    fn release_mappers(&mut self, head: u32, mutation: Mutation) -> Result<(), EmitError> {
        if self.emitter.mutation != Some(mutation) {
            self.ins().local_get(head);
            self.call_runtime(RuntimeImport::MapperRelease)?;
        }
        Ok(())
    }

    fn renumber(&mut self, frame: u32, index: u32) {
        let token = self.new_local(ValType::I32);
        self.ins()
            .local_get(frame)
            .i32_load(memory_argument(SOURCE, 2))
            .local_get(index)
            .i32_const(4)
            .i32_mul()
            .i32_add()
            .i32_load(memory_argument(0, 2))
            .local_set(token)
            .i32_const(0)
            .local_set(index)
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(frame)
            .i32_load(memory_argument(TARGET, 2))
            .local_get(index)
            .i32_const(4)
            .i32_mul()
            .i32_add()
            .i32_load(memory_argument(0, 2))
            .local_get(token)
            .i32_eq()
            .br_if(1)
            .local_get(index)
            .i32_const(1)
            .i32_add()
            .local_set(index)
            .br(0)
            .end()
            .end();
    }

    fn apply_route(&mut self, frame: u32, routes: u32, index: u32) -> Result<(), EmitError> {
        let route = self.new_local(ValType::I32);
        let slot = self.new_local(ValType::I32);
        let closure = self.new_local(ValType::I32);
        let g = self.emitter.globals;
        let table = size_of::<RouteTable>() as u32;
        let copy = self
            .emitter
            .module
            .signature(&[ValType::I32; 4], &[ValType::I32]);
        let invoke = self
            .emitter
            .module
            .signature(&[ValType::I32; 2], &[ValType::I32]);
        self.ins()
            .local_get(routes)
            .local_get(index)
            .i32_const(size_of::<Route>() as i32)
            .i32_mul()
            .i32_add()
            .local_tee(route)
            .i32_load(memory_argument(table + offset_of!(Route, mapper) as u32, 2))
            .local_tee(slot)
            .i32_const(0)
            .i32_ge_s()
            .if_(BlockType::Empty)
            .local_get(frame)
            .local_get(slot)
            .i32_const(4)
            .i32_mul()
            .i32_add()
            .i32_load(memory_argument(CLOSURES, 2))
            .local_tee(closure)
            .global_get(g.pool)
            .i32_ge_u()
            .if_(BlockType::Empty)
            .local_get(closure)
            .global_get(g.pool)
            .i32_const(-1)
            .i32_const(0)
            .local_get(closure)
            .i32_load(memory_argument(offset::CLOSURE_DESCRIPTOR, 2))
            .i32_load(memory_argument(
                offset_of!(ClosureDescriptor, copy) as u32,
                2,
            ))
            .call_indirect(0, copy)
            .local_set(closure);
        self.call_runtime(RuntimeImport::CopyEnd)?;
        self.ins()
            .end()
            .global_get(g.registers)
            .local_get(closure)
            .global_get(g.registers)
            .i32_load(memory_argument(offset::REGISTERS_FAILURE, 2))
            .local_get(closure)
            .i32_load(memory_argument(offset::CLOSURE_CODE, 2))
            .call_indirect(0, invoke)
            .i32_store(memory_argument(offset::REGISTERS_FAILURE, 2))
            .end()
            .local_get(route)
            .i32_load(memory_argument(table + offset_of!(Route, target) as u32, 2))
            .local_set(index);
        Ok(())
    }
}
