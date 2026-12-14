use tero_abi::{offset, status};
use tero_core::{
    Call, Catch, FailAction, FailExit, FailRoute, FunctionId, Operand, RegionId, TypeId, TypeKind,
};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::{BlockLayout, Repr, Shape};
use crate::program::memory_argument;

#[derive(Clone)]
pub(crate) struct Cleanup {
    pub function: u32,
    pub environment: Vec<u32>,
    pub evidence: Vec<u32>,
}

#[derive(Clone)]
pub(crate) enum Scope {
    With(Cleanup),
    Catch {
        region: RegionId,
        label: u32,
        error: TypeId,
    },
}

#[derive(Default)]
pub(crate) struct FailureState {
    scopes: Vec<Scope>,
    failure: Option<u32>,
    member: Option<u32>,
    status: Option<u32>,
}

pub(crate) struct ResultVariants {
    pub ok: (u32, BlockLayout),
    pub err: (u32, BlockLayout),
}

impl FailureState {
    pub fn push(&mut self, scope: Scope) {
        self.scopes.push(scope);
    }

    pub fn pop(&mut self) {
        self.scopes.pop();
    }
}

impl FunctionEmitter<'_, '_> {
    fn failure_local(&mut self) -> u32 {
        if let Some(local) = self.failures.failure {
            return local;
        }
        let local = self.new_local(ValType::I32);
        self.failures.failure = Some(local);
        local
    }

    fn member_local(&mut self) -> u32 {
        if let Some(local) = self.failures.member {
            return local;
        }
        let local = self.new_local(ValType::I32);
        self.failures.member = Some(local);
        local
    }

    fn status_local(&mut self) -> u32 {
        if let Some(local) = self.failures.status {
            return local;
        }
        let local = self.new_local(ValType::I32);
        self.failures.status = Some(local);
        local
    }

    pub fn keep_values(&mut self, repr: Repr) -> Vec<u32> {
        let locals: Vec<u32> = repr.wasm().iter().map(|&ty| self.new_local(ty)).collect();
        for &local in locals.iter().rev() {
            self.ins().local_set(local);
        }
        locals
    }

    pub fn restore_values(&mut self, locals: &[u32]) {
        for &local in locals {
            self.ins().local_get(local);
        }
    }

    pub fn push_zeros(&mut self, repr: Repr) {
        for &ty in repr.wasm() {
            match ty {
                ValType::I32 => self.ins().i32_const(0),
                ValType::I64 => self.ins().i64_const(0),
                _ => self.ins().f64_const(0.0.into()),
            };
        }
    }

    pub fn store_locals(&mut self, block: u32, at: u32, repr: Repr, locals: &[u32]) {
        match repr {
            Repr::Empty => {}
            Repr::Decimal => {
                self.ins()
                    .local_get(block)
                    .local_get(locals[0])
                    .i64_store(memory_argument(at, 3))
                    .local_get(block)
                    .local_get(locals[1])
                    .i64_store(memory_argument(at + 8, 3));
            }
            Repr::Bool => {
                self.ins()
                    .local_get(block)
                    .local_get(locals[0])
                    .i32_store8(memory_argument(at, 0));
            }
            Repr::Tag | Repr::Pointer => {
                self.ins()
                    .local_get(block)
                    .local_get(locals[0])
                    .i32_store(memory_argument(at, 2));
            }
            Repr::Float => {
                self.ins()
                    .local_get(block)
                    .local_get(locals[0])
                    .f64_store(memory_argument(at, 3));
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins()
                    .local_get(block)
                    .local_get(locals[0])
                    .i64_store(memory_argument(at, 3));
            }
        }
    }

    pub fn run_cleanup(&mut self, cleanup: &Cleanup) {
        self.restore_values(&cleanup.environment);
        self.restore_values(&cleanup.evidence);
        self.ins().call(cleanup.function);
    }

    fn run_cleanups_from(&mut self, from: usize) {
        let pending: Vec<Cleanup> = self.failures.scopes[from..]
            .iter()
            .rev()
            .filter_map(|scope| match scope {
                Scope::With(cleanup) => Some(cleanup.clone()),
                Scope::Catch { .. } => None,
            })
            .collect();
        for cleanup in &pending {
            self.run_cleanup(cleanup);
        }
    }

    pub(crate) fn own_failure_status(&self, failure: TypeId) -> Result<i32, EmitError> {
        self.function
            .fails
            .iter()
            .position(|candidate| *candidate == failure)
            .map(|index| status::FAILED_BASE + index as i32)
            .ok_or_else(|| {
                EmitError::Internal(format!(
                    "failure t{} leaves {} whose fails line lacks it",
                    failure.0, self.function.name
                ))
            })
    }

    fn load_failure(&mut self) {
        let registers = self.emitter.globals.registers;
        let local = self.failure_local();
        self.ins()
            .global_get(registers)
            .i32_load(memory_argument(offset::REGISTERS_FAILURE, 2))
            .local_set(local);
    }

    fn exit_failure(&mut self, exit: FailExit, failure: TypeId) -> Result<(), EmitError> {
        let value = self.failure_local();
        match exit {
            FailExit::Function => {
                let code = self.own_failure_status(failure)?;
                self.run_cleanups_from(0);
                self.release_value(failure, value, crate::Mutation::FailureRelease)?;
                let registers = self.emitter.globals.registers;
                self.ins()
                    .global_get(registers)
                    .local_get(value)
                    .i32_store(memory_argument(offset::REGISTERS_FAILURE, 2))
                    .i32_const(code);
                let result = self.emitter.layouts.repr(self.function.result);
                self.push_zeros(result);
                self.ins().return_();
            }
            FailExit::Catch(region) => {
                let position = self
                    .failures
                    .scopes
                    .iter()
                    .rposition(
                        |scope| matches!(scope, Scope::Catch { region: r, .. } if *r == region),
                    )
                    .ok_or_else(|| {
                        EmitError::Internal(format!("catch region {} is not open", region.0))
                    })?;
                let Scope::Catch { label, error, .. } = self.failures.scopes[position].clone()
                else {
                    return Err(EmitError::Internal(
                        "a catch scope was expected".to_string(),
                    ));
                };
                self.run_cleanups_from(position + 1);
                if let Some(member) = self.error_member(error, failure)? {
                    let local = self.member_local();
                    self.ins().i32_const(member as i32).local_set(local);
                }
                let relative = self.depth - label;
                self.ins().br(relative);
            }
        }
        Ok(())
    }

    pub(crate) fn error_member(
        &self,
        error: TypeId,
        failure: TypeId,
    ) -> Result<Option<u32>, EmitError> {
        match &self.emitter.program.type_def(error).kind {
            TypeKind::Union { members } => members
                .iter()
                .position(|member| *member == failure)
                .map(|index| Some(index as u32))
                .ok_or_else(|| {
                    EmitError::Internal(format!(
                        "failure t{} is not a member of the catch error type",
                        failure.0
                    ))
                }),
            _ => Ok(None),
        }
    }

    pub fn fail_block(
        &mut self,
        value: &Operand,
        failure: TypeId,
        exit: FailExit,
    ) -> Result<(), EmitError> {
        let produced = self.operand(value)?;
        if produced.wasm() != [ValType::I32] {
            return Err(EmitError::Internal(format!(
                "failure value of representation {produced:?} is wider than 32 bits"
            )));
        }
        let local = self.failure_local();
        self.ins().local_set(local);
        self.exit_failure(exit, failure)
    }

    pub fn route_failures(&mut self, routes: &[FailRoute], result: Repr) -> Result<(), EmitError> {
        let values = self.keep_values(result);
        let status_local = self.status_local();
        self.ins().local_set(status_local);
        self.ins().block(BlockType::Empty);
        self.depth += 1;
        self.ins().local_get(status_local).i32_eqz().br_if(0);
        self.load_failure();
        for (index, route) in routes.iter().enumerate() {
            self.ins()
                .local_get(status_local)
                .i32_const(status::FAILED_BASE + index as i32)
                .i32_eq()
                .if_(BlockType::Empty);
            self.depth += 1;
            self.failure_action(route)?;
            self.ins().end();
            self.depth -= 1;
        }
        self.ins().unreachable().end();
        self.depth -= 1;
        self.restore_values(&values);
        Ok(())
    }

    pub fn failures_pass_through(&self, call: &Call, target: FunctionId) -> bool {
        let callee = self.emitter.program.function(target);
        callee.fails == self.function.fails
            && call.on_failure.len() == callee.fails.len()
            && call
                .on_failure
                .iter()
                .all(|route| matches!(route.action, FailAction::Exit(FailExit::Function)))
    }

    fn failure_action(&mut self, route: &FailRoute) -> Result<(), EmitError> {
        match &route.action {
            FailAction::Exit(exit) => self.exit_failure(*exit, route.failure),
            FailAction::Map {
                mapper,
                captures,
                evidence,
                mapped,
                exit,
                ..
            } => {
                let value = self.failure_local();
                self.closure(*mapper, captures, evidence)?;
                self.ins().local_get(value);
                let entry = self.emitter.functions[mapper.0 as usize].entry;
                self.ins().call(entry).local_set(value);
                self.exit_failure(*exit, *mapped)
            }
        }
    }

    pub(crate) fn result_variants(&self, result: TypeId) -> Result<ResultVariants, EmitError> {
        let broken = || EmitError::Internal("a catch does not give a Result".to_string());
        let TypeKind::Sum { variants } = &self.emitter.program.type_def(result).kind else {
            return Err(broken());
        };
        let Shape::Sum { variants: layouts } = &self.emitter.layouts.get(result).shape else {
            return Err(broken());
        };
        let find = |name: &str| {
            variants
                .iter()
                .position(|variant| variant.name == name && variant.fields.len() == 1)
                .ok_or_else(broken)
        };
        let ok = find("Ok")?;
        let err = find("Err")?;
        Ok(ResultVariants {
            ok: (ok as u32, layouts[ok].clone()),
            err: (err as u32, layouts[err].clone()),
        })
    }

    pub(crate) fn allocate_variant(
        &mut self,
        variant: u32,
        layout: &BlockLayout,
        site: i32,
    ) -> Result<u32, EmitError> {
        let block = self.allocate(Size::Constant(layout.size.next_multiple_of(8).max(8)), site)?;
        self.ins()
            .local_get(block)
            .i32_const(variant as i32)
            .i32_store(memory_argument(tero_abi::SUM_TAG_OFFSET, 2));
        Ok(block)
    }

    pub fn catch(&mut self, catch: &Catch) -> Result<Option<Repr>, EmitError> {
        let variants = self.result_variants(catch.result)?;
        let result = self.emitter.layouts.repr(catch.result);
        let site = self.emitter.site(self.span);
        let done_type = self.emitter.block_type(result.wasm());
        self.ins().block(done_type);
        self.depth += 1;
        self.ins().block(BlockType::Empty);
        self.depth += 1;
        let label = self.depth;
        self.failures.push(Scope::Catch {
            region: catch.region,
            label,
            error: catch.error,
        });
        let produced = self.block(&catch.body);
        self.failures.pop();
        if let Some(repr) = produced? {
            let field = &variants.ok.1.fields[0];
            if field.repr.wasm() != repr.wasm() {
                return Err(EmitError::Internal(format!(
                    "a catch body gives {repr:?} but Result.Ok holds {:?}",
                    field.repr
                )));
            }
            let values = self.keep_values(repr);
            let block = self.allocate_variant(variants.ok.0, &variants.ok.1, site)?;
            self.store_locals(block, field.offset, field.repr, &values);
            self.ins().local_get(block).br(1);
        }
        self.ins().end();
        self.depth -= 1;

        let field = &variants.err.1.fields[0];
        let failure = self.failure_local();
        let block = self.allocate_variant(variants.err.0, &variants.err.1, site)?;
        let union = matches!(
            self.emitter.program.type_def(catch.error).kind,
            TypeKind::Union { .. }
        );
        self.ins().local_get(block).local_get(failure);
        if union {
            let member = self.member_local();
            self.ins()
                .i64_extend_i32_u()
                .local_get(member)
                .i64_extend_i32_u()
                .i64_const(32)
                .i64_shl()
                .i64_or()
                .i64_store(memory_argument(field.offset, 3));
        } else {
            self.ins().i32_store(memory_argument(field.offset, 2));
        }
        self.ins().local_get(block).end();
        self.depth -= 1;
        Ok(Some(result))
    }
}
