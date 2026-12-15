use std::collections::HashMap;

use tero_abi::{HostImport, InternalError, RuntimeImport, VIEW_STORAGE_START, status};
use tero_base::Span;
use tero_core::{
    Block, BlockEnd, Call, Callee, EvidenceRef, Expr, Function, FunctionId, FunctionKind, Literal,
    LocalId, Operand, Ownership, RegionId, Stmt, TailCall, TypeId,
};
use tero_rules::RuleId;
use wasm_encoder::{BlockType, InstructionSink, ValType};

use crate::EmitError;
use crate::constants::Immediate;
use crate::failures::FailureState;
use crate::layout::Repr;
use crate::program::Emitter;

#[derive(Default)]
pub(crate) struct Code {
    bytes: Vec<u8>,
}

impl Code {
    pub fn sink(&mut self) -> InstructionSink<'_> {
        InstructionSink::new(&mut self.bytes)
    }

    pub fn finish(self, locals: Vec<ValType>) -> wasm_encoder::Function {
        let mut function = wasm_encoder::Function::new_with_locals_types(locals);
        function.raw(self.bytes);
        function
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Size {
    Constant(u32),
    Local(u32),
}

pub(crate) struct FunctionEmitter<'e, 'p> {
    pub emitter: &'e mut Emitter<'p>,
    pub function: &'p Function,
    pub id: FunctionId,
    pub(crate) code: Code,
    pub(crate) machine: crate::suspend::Machine,
    pub(crate) extra_locals: Vec<ValType>,
    pub(crate) parameter_locals: u32,
    pub local_map: Vec<u32>,
    pub evidence_start: u32,
    base_local: Option<u32>,
    pub(crate) kept: Option<u32>,
    pub(crate) pinned: Option<crate::frame::Pinned>,
    mark: Option<u32>,
    may_allocate: bool,
    pub(crate) regions: HashMap<RegionId, u32>,
    pub failures: FailureState,
    pub depth: u32,
    loop_depth: Option<u32>,
    pub span: Span,
    construct: Option<Span>,
}

pub(crate) fn emit_function(emitter: &mut Emitter<'_>, id: FunctionId) -> Result<(), EmitError> {
    let program = emitter.program;
    let function = program.function(id);
    let entry = emitter.functions[id.0 as usize];
    if function.suspends {
        return crate::suspend::emit(emitter, id, entry);
    }
    match entry.inner {
        None => {
            let body = FunctionEmitter::new(emitter, id, false).emit()?;
            emitter.module.define_function(entry.entry, body)
        }
        Some(inner) => {
            let body = FunctionEmitter::new(emitter, id, true).emit()?;
            emitter.module.define_function(inner, body)?;
            let wrapper = FunctionEmitter::new(emitter, id, false).group_entry(inner)?;
            emitter.module.define_function(entry.entry, wrapper)
        }
    }
}

impl<'e, 'p> FunctionEmitter<'e, 'p> {
    fn group_entry(mut self, inner: u32) -> Result<wasm_encoder::Function, EmitError> {
        let base = self.new_local(ValType::I32);
        let sp = self.emitter.globals.sp;
        self.ins().global_get(sp).local_set(base);
        if self.function.kind == FunctionKind::FunctionValue {
            self.ins().local_get(0);
        }
        for &param in &self.function.params {
            let decl = &self.function.locals[param.0 as usize];
            let start = self.local_map[param.0 as usize];
            for index in 0..self.emitter.layouts.repr(decl.ty).wasm().len() as u32 {
                self.ins().local_get(start + index);
            }
            if decl.ownership == Ownership::Owned
                && self.emitter.mutation != Some(crate::Mutation::OuterEntryCopy)
            {
                self.independent_copy(decl.ty)?;
            }
        }
        for index in self.evidence_start..self.parameter_locals {
            self.ins().local_get(index);
        }
        let scope = self
            .emitter
            .group_status(self.function)
            .then(|| self.mapper_scope());
        self.ins().local_get(base).call(inner);
        if let Some(scope) = scope {
            self.apply_mappers(scope)?;
        }
        self.ins().end();
        Ok(self.code.finish(self.extra_locals))
    }
    pub(crate) fn new(
        emitter: &'e mut Emitter<'p>,
        id: FunctionId,
        inner: bool,
    ) -> FunctionEmitter<'e, 'p> {
        let program: &'p tero_core::Program = emitter.program;
        let function = program.function(id);
        let closure = function.kind == FunctionKind::FunctionValue;
        let mut local_map = vec![u32::MAX; function.locals.len()];
        let mut next = u32::from(closure);
        for param in &function.params {
            local_map[param.0 as usize] = next;
            let ty = function.locals[param.0 as usize].ty;
            next += emitter.layouts.repr(ty).wasm().len() as u32;
        }
        let mut evidence_start = next;
        if !closure {
            next += function.evidence.len() as u32;
        }
        let base_local = inner.then(|| {
            next += 1;
            next - 1
        });
        let parameter_locals = next;
        let mut extra_locals = Vec::new();
        if closure {
            evidence_start = parameter_locals;
            extra_locals.resize(function.evidence.len(), ValType::I32);
        }
        for (index, decl) in function.locals.iter().enumerate() {
            if local_map[index] == u32::MAX {
                local_map[index] = parameter_locals + extra_locals.len() as u32;
                extra_locals.extend_from_slice(emitter.layouts.repr(decl.ty).wasm());
            }
        }
        FunctionEmitter {
            emitter,
            function,
            id,
            code: Code::default(),
            machine: Default::default(),
            extra_locals,
            parameter_locals,
            local_map,
            evidence_start,
            base_local,
            kept: None,
            pinned: None,
            mark: base_local,
            may_allocate: false,
            regions: HashMap::new(),
            failures: FailureState::default(),
            depth: 0,
            loop_depth: None,
            span: function.body.span,
            construct: None,
        }
    }

    pub fn ins(&mut self) -> InstructionSink<'_> {
        self.code.sink()
    }

    pub fn new_local(&mut self, ty: ValType) -> u32 {
        self.extra_locals.push(ty);
        self.parameter_locals + self.extra_locals.len() as u32 - 1
    }

    pub fn here(&self) -> Span {
        self.construct.unwrap_or(self.span)
    }

    pub fn within<T>(&mut self, span: Span, body: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.construct.replace(span);
        let result = body(self);
        self.construct = saved;
        result
    }

    pub fn unsupported(&self, feature: &'static str) -> EmitError {
        EmitError::NotImplemented {
            feature,
            span: Some(self.here()),
        }
    }

    fn emit(mut self) -> Result<wasm_encoder::Function, EmitError> {
        let function = self.function;
        let result = self.emitter.layouts.repr(function.result);
        if function.instance.source == "$copy" {
            self.ins().local_get(0);
            self.independent_copy(function.result)?;
            self.ins().end();
            return Ok(self.code.finish(self.extra_locals));
        }
        self.load_closure_state()?;
        let looped = self.base_local.is_some();
        let incremental = looped && self.compacts_incrementally();
        if incremental {
            self.pinned = Some(crate::frame::Pinned {
                grown: self.new_local(ValType::I32),
                live: self.new_local(ValType::I32),
            });
        }
        if looped {
            let results = self.emitter.inner_results(function);
            let block_type = self.emitter.block_type(&results);
            self.loop_depth = Some(0);
            self.ins().loop_(block_type);
            self.depth = 1;
            if incremental
                || function.params.iter().any(|p| {
                    let decl = &function.locals[p.0 as usize];
                    decl.ownership == Ownership::Owned
                        && matches!(
                            self.emitter.layouts.get(decl.ty).shape,
                            crate::Shape::Sum { .. }
                        )
                })
            {
                let kept = self.new_local(ValType::I32);
                let sp = self.emitter.globals.sp;
                self.ins().global_get(sp).local_set(kept);
                self.kept = Some(kept);
            }
        }
        let produced = self.block(&function.body)?;
        if let (Some(repr), true) = (produced, self.emitter.group_status(function)) {
            let values = self.keep_values(repr);
            self.ins().i32_const(status::READY);
            self.restore_values(&values);
        }
        if looped {
            self.ins().end();
            self.depth = 0;
        }
        if produced.is_some() && (function.kind != FunctionKind::Entry || self.may_allocate) {
            if result.holds_addresses() {
                let value = self.keep_values(result)[0];
                self.release_result(value)?;
                self.ins().local_get(value);
            } else if self.emitter.mutation != Some(crate::Mutation::ResultRelease) {
                self.observe_stack()?;
                let mark = self.mark_local();
                self.release_to(mark)?;
            }
        }
        self.ins().end();

        let mut prologue = Code::default();
        if let (Some(mark), None) = (self.mark, self.base_local) {
            let sp = self.emitter.globals.sp;
            prologue.sink().global_get(sp).local_set(mark);
        }
        prologue.bytes.extend_from_slice(&self.code.bytes);
        Ok(prologue.finish(self.extra_locals))
    }

    fn release_result(&mut self, value: u32) -> Result<(), EmitError> {
        let result = self.function.result;
        let mut owned = self
            .function
            .params
            .iter()
            .filter(|p| self.function.locals[p.0 as usize].ownership == Ownership::Owned);
        if let (Some(kept), Some(param), None) = (self.kept, owned.next(), owned.next())
            && self.function.locals[param.0 as usize].ty == result
            && matches!(
                self.emitter.layouts.repr(result),
                Repr::Pointer | Repr::View
            )
        {
            let sp = self.emitter.globals.sp;
            let argument = self.local_map[param.0 as usize];
            self.ins()
                .global_get(sp)
                .local_get(kept)
                .i32_ne()
                .local_get(argument)
                .local_get(value);
            if self.emitter.layouts.repr(result) == Repr::View {
                self.ins().i64_ne();
            } else {
                self.ins().i32_ne();
            }
            self.ins().i32_or().if_(BlockType::Empty);
            self.release_value(result, value, crate::Mutation::ResultRelease)?;
            self.ins().end();
            Ok(())
        } else {
            self.release_value(result, value, crate::Mutation::ResultRelease)
        }
    }

    pub(crate) fn mark_local(&mut self) -> u32 {
        if self.machine.active {
            return self.frame_mark();
        }
        match self.mark {
            Some(mark) => mark,
            None => {
                let mark = self.new_local(ValType::I32);
                self.mark = Some(mark);
                mark
            }
        }
    }

    pub fn block(&mut self, block: &Block) -> Result<Option<Repr>, EmitError> {
        let saved = self.span;
        let saved_construct = self.construct.take();
        self.span = block.span;
        let produced = if let Some((prefix, local, source, tail)) = self.fused_tail(block) {
            let mut pinned = None;
            for (i, statement) in prefix.iter().enumerate() {
                if i + 1 == prefix.len()
                    && let Some(kept) = self.kept
                    && self.extends_owned_spine(statement, source, tail)
                {
                    let clean = self.new_local(ValType::I32);
                    let sp = self.emitter.globals.sp;
                    self.ins()
                        .global_get(sp)
                        .local_get(kept)
                        .i32_eq()
                        .local_set(clean);
                    pinned = Some(clean);
                }
                self.statement(statement)?;
            }
            let repr = self.operand(source)?;
            self.store_local(local, repr)?;
            self.tail_call(tail, true, pinned)?;
            None
        } else if let Some((tail, spine)) = self.transferred_spine(block) {
            let (variant, prefix) = block
                .statements
                .split_last()
                .unwrap_or_else(|| unreachable!());
            for statement in prefix {
                self.statement(statement)?;
            }
            let clean = self.new_local(ValType::I32);
            let sp = self.emitter.globals.sp;
            self.ins()
                .global_get(sp)
                .local_get(spine)
                .i32_eq()
                .local_set(clean);
            self.statement(variant)?;
            self.tail_call(tail, false, Some(clean))?;
            None
        } else {
            for statement in &block.statements {
                self.statement(statement)?;
            }
            self.block_end(&block.end)?
        };
        self.span = saved;
        self.construct = saved_construct;
        Ok(produced)
    }

    fn statement(&mut self, statement: &Stmt) -> Result<(), EmitError> {
        match statement {
            Stmt::Let { local, value, span } => {
                let saved = self.span;
                self.span = *span;
                if let Some(repr) = self.expr(value)? {
                    self.store_local(*local, repr)?;
                }
                self.span = saved;
            }
            Stmt::Do { value, span } => {
                let saved = self.span;
                self.span = *span;
                if let Some(repr) = self.expr(value)? {
                    for _ in repr.wasm() {
                        self.ins().drop();
                    }
                }
                self.span = saved;
            }
        }
        Ok(())
    }

    pub fn store_local(&mut self, local: LocalId, repr: Repr) -> Result<(), EmitError> {
        let declared = self
            .emitter
            .layouts
            .repr(self.function.locals[local.0 as usize].ty);
        if declared.wasm() != repr.wasm() {
            return Err(EmitError::Internal(format!(
                "local {} holds {declared:?} but is given {repr:?}",
                local.0
            )));
        }
        let first = self.local_map[local.0 as usize];
        for index in (0..repr.wasm().len() as u32).rev() {
            self.ins().local_set(first + index);
        }
        Ok(())
    }

    pub(crate) fn block_end(&mut self, end: &BlockEnd) -> Result<Option<Repr>, EmitError> {
        match end {
            BlockEnd::Yield(expr) => self.expr(expr),
            BlockEnd::TailCall(tail) => {
                self.tail_call(tail, false, None)?;
                Ok(None)
            }
            BlockEnd::Fail {
                value,
                failure,
                exit,
                span,
            } => {
                let saved = self.span;
                self.span = *span;
                self.fail_block(value, *failure, *exit)?;
                self.span = saved;
                Ok(None)
            }
            BlockEnd::Unreachable(span) => {
                let saved = self.span;
                self.span = *span;
                let internal_error = self.emitter.module.import_host(HostImport::InternalError)?;
                self.ins()
                    .i32_const(InternalError::Unreachable as i32)
                    .call(internal_error)
                    .unreachable();
                self.span = saved;
                Ok(None)
            }
        }
    }

    pub(crate) fn expr(&mut self, expr: &Expr) -> Result<Option<Repr>, EmitError> {
        match expr {
            Expr::Operand(operand) => self.operand(operand).map(Some),
            Expr::Prim { op, args, defect } if self.is_structural_operation(*op) => {
                let span = defect.map_or(self.here(), |site| site.span);
                self.within(span, |emitter| {
                    emitter.structural_operation(*op, args, *defect).map(Some)
                })
            }
            Expr::Record { ty, fields } => self.record(*ty, fields).map(Some),
            Expr::Variant {
                ty,
                variant,
                fields,
            } => self.variant(*ty, *variant, fields).map(Some),
            Expr::InjectUnion { member, value, .. } => self.inject_union(*member, value).map(Some),
            Expr::TimeField { value, ty, field } => self.time_field(value, *ty, *field).map(Some),
            Expr::Field { value, ty, field } => self.field_read(value, *ty, *field).map(Some),
            Expr::VariantField {
                value,
                ty,
                variant,
                field,
            } => self
                .variant_field_read(value, *ty, *variant, *field)
                .map(Some),
            Expr::UnionMember { value, ty, member } => {
                self.union_member_read(value, *ty, *member).map(Some)
            }
            Expr::ArrayItem { value, ty, index } => self.array_item(value, *ty, *index).map(Some),
            Expr::ArraySlice {
                value,
                ty,
                skip_front,
                skip_back,
            } => self
                .array_slice(value, *ty, *skip_front, *skip_back)
                .map(Some),
            Expr::Array { ty, items }
                if items
                    .iter()
                    .any(|element| matches!(element, tero_core::Element::Spread(_))) =>
            {
                self.spread_array_literal(*ty, items).map(Some)
            }
            Expr::Array { ty, items } => self.array_literal(*ty, items).map(Some),
            Expr::RecordUpdate {
                ty,
                base,
                fields,
                consumes,
            } => self.record_update(*ty, base, fields, *consumes).map(Some),
            Expr::Switch(switch) => self.switch(switch).map(Some),
            Expr::Interpolate { parts } => self.interpolate(parts).map(Some),
            Expr::Prim { op, args, defect } => {
                let span = defect.map_or(self.here(), |site| site.span);
                self.within(span, |emitter| emitter.prim(*op, args, *defect).map(Some))
            }
            Expr::Call(call) => self.within(call.span, |emitter| emitter.call(call)),
            Expr::Closure {
                function,
                captures,
                evidence,
            } => self.closure(*function, captures, evidence).map(Some),
            Expr::If {
                condition,
                then,
                otherwise,
                result,
            } => self.if_expr(condition, then, otherwise, *result).map(Some),
            Expr::Block(block) => self.block(block),
            Expr::With(with) => self.within(with.span, |emitter| emitter.with(with)),
            Expr::Grow {
                op,
                ty,
                base,
                args,
                consumes,
            } => self.grow(*op, *ty, base, args, *consumes).map(Some),
            Expr::Map { ty, entries } => self.map_literal(*ty, entries).map(Some),
            Expr::Set { ty, items } => self.set_literal(*ty, items).map(Some),
            Expr::MatchTemplate {
                value,
                pieces,
                result,
            } => self.match_template(value, pieces, *result).map(Some),
            Expr::Catch(catch) => self.catch(catch),
            Expr::Undecided { rule, span, .. } => {
                self.stop(HostImport::Undecided, *rule, *span)?;
                Ok(None)
            }
            other => Err(self.unsupported(unsupported_name(other))),
        }
    }

    pub fn operand(&mut self, operand: &Operand) -> Result<Repr, EmitError> {
        match operand {
            Operand::Local { local, .. } => {
                let ty = self.function.locals[local.0 as usize].ty;
                let repr = self.emitter.layouts.repr(ty);
                let first = self.local_map[local.0 as usize];
                if self.machine.active {
                    self.ins().local_get(0);
                    self.load_top(repr, first);
                    return Ok(repr);
                }
                for index in 0..repr.wasm().len() as u32 {
                    self.ins().local_get(first + index);
                }
                Ok(repr)
            }
            Operand::Literal(literal) => self.literal(literal),
            Operand::Constant(constant) => self.constant(*constant),
        }
    }

    fn constant(&mut self, constant: tero_core::ConstantId) -> Result<Repr, EmitError> {
        let immediate = self.emitter.constant_immediate(constant)?;
        let ty = self.emitter.program.constants[constant.0 as usize].ty;
        let repr = self.emitter.layouts.repr(ty);
        match immediate {
            Immediate::Empty => {}
            Immediate::Bool(value) => {
                self.ins().i32_const(i32::from(value));
            }
            Immediate::Int(value) => {
                self.ins().i64_const(value);
            }
            Immediate::Float(value) => {
                self.ins().f64_const(value.into());
            }
            Immediate::Decimal(low, high) => {
                self.ins().i64_const(low).i64_const(high);
            }
            Immediate::Tag(index) => {
                self.ins().i32_const(index as i32);
            }
            Immediate::Pointer(offset) => self.static_address(offset),
            Immediate::View(0) => {
                self.ins().i64_const(0);
            }
            Immediate::View(view) => {
                self.ins()
                    .global_get(crate::LINK_GLOBAL_STATIC_BASE)
                    .i64_extend_i32_u()
                    .i64_const(view)
                    .i64_add();
            }
        }
        Ok(repr)
    }

    fn literal(&mut self, literal: &Literal) -> Result<Repr, EmitError> {
        match literal {
            Literal::Bool(value) => {
                self.ins().i32_const(i32::from(*value));
                Ok(Repr::Bool)
            }
            Literal::Int(value) => {
                self.ins().i64_const(*value);
                Ok(Repr::Int)
            }
            Literal::Float(value) => {
                self.ins().f64_const((*value).into());
                Ok(Repr::Float)
            }
            Literal::String(text) => {
                self.string_constant(text);
                Ok(Repr::View)
            }
            Literal::Unit => Ok(Repr::Empty),
            Literal::Decimal(value) => Ok(self.decimal_literal(*value)),
            Literal::Time(value) => self.time_literal(value),
        }
    }

    pub fn static_address(&mut self, offset: u32) {
        self.ins()
            .global_get(crate::LINK_GLOBAL_STATIC_BASE)
            .i32_const(offset as i32)
            .i32_add();
    }

    pub fn string_constant(&mut self, text: &str) {
        if text.is_empty() {
            self.ins().i64_const(0);
            return;
        }
        let address = self.emitter.literal(text);
        let view = i64::from(address) + (i64::from(text.len() as u32 | VIEW_STORAGE_START) << 32);
        self.ins()
            .global_get(crate::LINK_GLOBAL_STATIC_BASE)
            .i64_extend_i32_u()
            .i64_const(view)
            .i64_add();
    }

    fn if_expr(
        &mut self,
        condition: &Operand,
        then: &Block,
        otherwise: &Block,
        result: TypeId,
    ) -> Result<Repr, EmitError> {
        let repr = self.emitter.layouts.repr(result);
        let block_type = self.emitter.block_type(repr.wasm());
        self.operand(condition)?;
        self.ins().if_(block_type);
        self.depth += 1;
        self.block(then)?;
        self.ins().else_();
        self.block(otherwise)?;
        self.ins().end();
        self.depth -= 1;
        Ok(repr)
    }

    pub(crate) fn call(&mut self, call: &Call) -> Result<Option<Repr>, EmitError> {
        self.may_allocate |= !matches!(&call.callee, Callee::Operation { .. })
            || self.emitter.holds_addresses(call.result);
        #[cfg(feature = "probes")]
        if let Some(repr) = self.probe(call)? {
            return Ok(Some(repr));
        }
        match &call.callee {
            Callee::Function(target) => {
                for arg in &call.args {
                    self.operand(arg)?;
                }
                self.push_evidence(&call.evidence)?;
                let entry = self.emitter.functions[target.0 as usize].entry;
                self.ins().call(entry);
                let repr = self.emitter.layouts.repr(call.result);
                if !self.emitter.program.function(*target).fails.is_empty() {
                    self.route_failures(&call.on_failure, repr)?;
                }
                Ok(Some(repr))
            }
            Callee::Operation {
                capability,
                operation,
                handler,
            } => self.operation_call(call, *capability, *operation, *handler),
            Callee::Intrinsic(function) => match self.numeric_intrinsic(call, *function)? {
                Some(repr) => Ok(Some(repr)),
                None => self.intrinsic_call(call, *function),
            },
            Callee::Closure(closure) => self.closure_call(call, closure),
            Callee::Machine {
                machine,
                operation,
                handler,
            } => {
                let repr = self.machine_call(call, *machine, *operation, *handler, None)?;
                if !call.on_failure.is_empty() {
                    self.route_failures(&call.on_failure, repr)?;
                }
                Ok(Some(repr))
            }
        }
    }

    pub fn evidence_local(&mut self, evidence: EvidenceRef) -> Result<u32, EmitError> {
        if self.machine.active {
            return self.frame_evidence(evidence);
        }
        match evidence {
            EvidenceRef::Param(index) if (index as usize) < self.function.evidence.len() => {
                Ok(self.evidence_start + index)
            }
            EvidenceRef::Param(index) => Err(EmitError::Internal(format!(
                "evidence parameter {index} does not exist in {}",
                self.function.name
            ))),
            EvidenceRef::Installed(region) => self.regions.get(&region).copied().ok_or_else(|| {
                EmitError::Internal(format!("region {} is used outside its with", region.0))
            }),
        }
    }

    pub fn region_local(&mut self, region: RegionId) -> u32 {
        if let Some(&local) = self.regions.get(&region) {
            return local;
        }
        let local = self.new_local(ValType::I32);
        self.regions.insert(region, local);
        local
    }

    pub fn push_evidence(&mut self, evidence: &[EvidenceRef]) -> Result<(), EmitError> {
        for &reference in evidence {
            let local = self.evidence_local(reference)?;
            self.ins().local_get(local);
        }
        Ok(())
    }

    fn tail_call(
        &mut self,
        tail: &TailCall,
        independent: bool,
        pinned: Option<u32>,
    ) -> Result<(), EmitError> {
        let span = tail.call.span;
        self.within(span, |emitter| {
            emitter.tail_transfer(tail, independent, pinned)
        })
    }

    fn tail_transfer(
        &mut self,
        tail: &TailCall,
        independent: bool,
        pinned: Option<u32>,
    ) -> Result<(), EmitError> {
        let call = &tail.call;
        if let Callee::Closure(closure) = &call.callee {
            let mark = self.mark_local();
            return self.tail_closure(tail, closure, mark, None);
        }
        let Callee::Function(target) = &call.callee else {
            return Err(self.unsupported("a tail call that is not to a function"));
        };
        let args = self.tail_arguments(tail, *target, independent, pinned)?;
        for arg in args {
            self.restore_values(&arg);
        }
        self.push_evidence(&call.evidence)?;
        let mark = self.mark_local();
        let entry = self.emitter.functions[target.0 as usize];
        match self.loop_depth {
            Some(loop_depth) if *target == self.id => {
                for index in (0..self.function.evidence.len() as u32).rev() {
                    let local = self.evidence_start + index;
                    self.ins().local_set(local);
                }
                for &param in self.function.params.iter().rev() {
                    let ty = self.function.locals[param.0 as usize].ty;
                    let width = self.emitter.layouts.repr(ty).wasm().len() as u32;
                    for index in (0..width).rev() {
                        let local = self.local_map[param.0 as usize] + index;
                        self.ins().local_set(local);
                    }
                }
                let relative = self.depth - 1 - loop_depth;
                self.ins().br(relative);
            }
            _ => {
                self.ins().local_get(mark);
                let inner = entry.inner.ok_or_else(|| {
                    EmitError::Internal("a tail group member has no inner function".to_string())
                })?;
                if self.needs_never_bridge(call) {
                    self.ins().call(inner);
                    if call.on_failure.is_empty() {
                        self.ins().unreachable();
                    } else {
                        self.push_zeros(self.emitter.layouts.repr(self.function.result));
                        self.ins().return_();
                    }
                } else {
                    self.ins().return_call(inner);
                }
            }
        }
        Ok(())
    }

    pub(super) fn needs_never_bridge(&self, call: &Call) -> bool {
        matches!(
            self.emitter.program.type_def(call.result).kind,
            tero_core::TypeKind::Never
        ) && self.emitter.layouts.repr(self.function.result) != Repr::Empty
    }

    pub fn sync_out(&mut self) {
        let mut sink = self.code.sink();
        self.emitter.sync_out(&mut sink);
    }

    pub fn sync_in(&mut self) {
        let mut sink = self.code.sink();
        self.emitter.sync_in(&mut sink);
    }

    pub fn release_to(&mut self, mark: u32) -> Result<(), EmitError> {
        let reset = self
            .emitter
            .module
            .import_runtime(RuntimeImport::StackReset)?;
        let globals = self.emitter.globals;
        self.ins()
            .local_get(mark)
            .global_get(globals.base)
            .i32_ge_u()
            .local_get(mark)
            .global_get(globals.sp)
            .i32_le_u()
            .i32_and()
            .if_(BlockType::Empty)
            .local_get(mark)
            .global_set(globals.sp)
            .else_();
        self.sync_out();
        self.ins().local_get(mark).call(reset);
        self.sync_in();
        self.ins().end();
        Ok(())
    }

    fn push_size(&mut self, size: Size) {
        match size {
            Size::Constant(bytes) => self.ins().i32_const(bytes as i32),
            Size::Local(local) => self.ins().local_get(local),
        };
    }

    pub fn allocate(&mut self, size: Size, site: i32) -> Result<u32, EmitError> {
        self.may_allocate = true;
        let grow = self
            .emitter
            .module
            .import_runtime(RuntimeImport::StackGrow)?;
        let globals = self.emitter.globals;
        let block = self.new_local(ValType::I32);
        self.push_size(size);
        self.ins()
            .global_get(globals.limit)
            .global_get(globals.sp)
            .i32_sub()
            .i32_gt_u()
            .if_(BlockType::Empty);
        self.push_size(size);
        self.ins().i32_const(site);
        self.sync_out();
        self.ins().call(grow).local_set(block);
        self.sync_in();
        self.ins().else_().global_get(globals.sp).local_tee(block);
        self.push_size(size);
        self.ins().i32_add().global_set(globals.sp).end();
        Ok(block)
    }

    pub fn defect(&mut self, rule: RuleId, span: Span) -> Result<(), EmitError> {
        self.stop(HostImport::Defect, rule, span)
    }

    fn stop(&mut self, kind: HostImport, rule: RuleId, span: Span) -> Result<(), EmitError> {
        let defect = self.emitter.module.import_host(kind)?;
        let rule = self.emitter.module.link.rule(rule);
        let site = self.emitter.site(span);
        self.ins()
            .i32_const(rule)
            .i32_const(site)
            .call(defect)
            .unreachable();
        Ok(())
    }
}

fn unsupported_name(expr: &Expr) -> &'static str {
    match expr {
        Expr::Operand(_) => "operands",
        Expr::Prim { .. } => "primitive operations",
        Expr::Record { .. } => "record construction",
        Expr::Variant { .. } => "variants with fields",
        Expr::InjectUnion { .. } => "union injection",
        Expr::Field { .. } | Expr::VariantField { .. } | Expr::UnionMember { .. } => {
            "field and member reads"
        }
        Expr::TimeField { .. } => "time getter",
        Expr::ArrayItem { .. } | Expr::ArraySlice { .. } => "array reads",
        Expr::MatchTemplate { .. } => "template matching",
        Expr::Array { .. } => "array literals",
        Expr::Grow { .. } => "collection growth",
        Expr::RecordUpdate { .. } => "record update",
        Expr::Map { .. } | Expr::Set { .. } => "map and set literals",
        Expr::Interpolate { .. } => "interpolation",
        Expr::Closure { .. } => "function values",
        Expr::Call(_) => "calls",
        Expr::Switch(_) => "switch",
        Expr::If { .. } => "conditions",
        Expr::Block(_) => "blocks",
        Expr::With(_) => "with",
        Expr::Catch(_) => "catch",
        Expr::Check { .. } => "suite checks",
        Expr::Undecided { .. } => "undecided operations",
    }
}
