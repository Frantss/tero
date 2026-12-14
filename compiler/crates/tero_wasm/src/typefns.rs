mod copy;
mod equality;
mod literal;
mod static_keys;
mod time;
mod walk;

use std::collections::HashMap;

use tero_abi::{RuntimeImport, VIEW_MAX_LEN, VIEW_STORAGE_START};
use tero_base::Span;
use tero_core::TypeId;
use tero_rules::RuleId;
use wasm_encoder::{BlockType, InstructionSink, ValType};

use crate::EmitError;
use crate::function::{Code, Size};
use crate::layout::Repr;
use crate::program::{Emitter, memory_argument};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Copy,
    Relocate,
    Equal,
    Compare,
    Hash,
    Literal,
    LiteralBound,
    LiteralText,
}

struct Pending {
    walk: bool,
    kind: Kind,
    ty: TypeId,
    index: u32,
    span: Span,
}

#[derive(Default)]
pub(crate) struct TypeFns {
    walks: walk::Walks,
    declared: HashMap<(Kind, TypeId, bool), u32>,
    pending: Vec<Pending>,
    empty_block: Option<u32>,
    static_key: Option<u32>,
}

impl<'p> Emitter<'p> {
    pub(crate) fn holds_addresses(&self, ty: TypeId) -> bool {
        let layout = self.layouts.get(ty);
        match &layout.shape {
            crate::layout::Shape::Union { members } => members
                .iter()
                .any(|member| self.layouts.repr(*member).holds_addresses()),
            _ => layout.repr.holds_addresses(),
        }
    }

    pub(crate) fn empty_block(&mut self) -> u32 {
        if let Some(block) = self.typefns.empty_block {
            return block;
        }
        let block = self.module.add_static(&[0; 8], 8);
        self.typefns.empty_block = Some(block);
        block
    }

    pub(crate) fn copy_function(&mut self, ty: TypeId, span: Span) -> Option<u32> {
        self.holds_addresses(ty)
            .then(|| self.request(Kind::Copy, ty, span))
    }

    #[cfg(feature = "probes")]
    pub(crate) fn relocate_function(&mut self, ty: TypeId, span: Span) -> Option<u32> {
        self.holds_addresses(ty)
            .then(|| self.request(Kind::Relocate, ty, span))
    }

    pub(crate) fn equal_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::Equal, ty, span)
    }

    pub(crate) fn compare_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::Compare, ty, span)
    }

    pub(crate) fn hash_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::Hash, ty, span)
    }

    pub(crate) fn literal_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::Literal, ty, span)
    }

    #[allow(dead_code)]
    pub(crate) fn literal_text_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::LiteralText, ty, span)
    }

    pub(crate) fn literal_bound_function(&mut self, ty: TypeId, span: Span) -> u32 {
        self.request(Kind::LiteralBound, ty, span)
    }

    fn request(&mut self, kind: Kind, ty: TypeId, span: Span) -> u32 {
        let walk = !matches!(kind, Kind::Compare | Kind::LiteralText) && self.compound(ty);
        self.declare_typefn(kind, ty, span, walk)
    }

    fn step(&mut self, kind: Kind, ty: TypeId, span: Span) -> u32 {
        self.declare_typefn(kind, ty, span, false)
    }

    fn declare_typefn(&mut self, kind: Kind, ty: TypeId, span: Span, walk: bool) -> u32 {
        let key = (kind, ty, walk);
        if let Some(&index) = self.typefns.declared.get(&key) {
            return index;
        }
        let (params, results) = self.typefn_signature(kind, ty);
        let signature = self.module.signature(&params, &results);
        let index = self.module.declare_function(signature);
        self.typefns.declared.insert(key, index);
        self.typefns.pending.push(Pending {
            walk,
            kind,
            ty,
            index,
            span,
        });
        index
    }

    fn typefn_signature(&self, kind: Kind, ty: TypeId) -> (Vec<ValType>, Vec<ValType>) {
        let value = self.layouts.repr(ty).wasm();
        let mut params = value.to_vec();
        let results = match kind {
            Kind::Copy | Kind::Relocate => {
                params.extend([ValType::I32; 3]);
                value.to_vec()
            }
            Kind::Equal | Kind::Compare => {
                params.extend_from_slice(value);
                vec![ValType::I32]
            }
            Kind::Hash => {
                params.push(ValType::I64);
                vec![ValType::I64]
            }
            Kind::Literal => Vec::new(),
            Kind::LiteralBound | Kind::LiteralText => vec![ValType::I64],
        };
        (params, results)
    }

    pub(crate) fn emit_pending_typefns(&mut self) -> Result<(), EmitError> {
        while let Some(pending) = self.typefns.pending.pop() {
            let (params, _) = self.typefn_signature(pending.kind, pending.ty);
            let mut generator = Gen {
                emitter: self,
                body: Body::new(params.len() as u32),
                span: pending.span,
            };
            if pending.walk {
                generator.walk(pending.kind, pending.ty)?;
                generator.ins().end();
            } else {
                generator.generate(pending.kind, pending.ty)?;
            }
            let function = generator.body.finish();
            self.module.define_function(pending.index, function)?;
        }
        Ok(())
    }
}

pub(crate) struct Body {
    code: Code,
    params: u32,
    locals: Vec<ValType>,
}

impl Body {
    fn new(params: u32) -> Body {
        Body {
            code: Code::default(),
            params,
            locals: Vec::new(),
        }
    }

    fn finish(self) -> wasm_encoder::Function {
        self.code.finish(self.locals)
    }
}

pub(crate) struct Gen<'a, 'p> {
    pub emitter: &'a mut Emitter<'p>,
    pub body: Body,
    pub span: Span,
}

type Each<'e, 'a, 'p> = &'e mut dyn FnMut(&mut Gen<'a, 'p>, usize) -> Result<(), EmitError>;

impl<'a, 'p> Gen<'a, 'p> {
    pub(crate) fn begin(emitter: &'a mut Emitter<'p>, params: u32, span: Span) -> Gen<'a, 'p> {
        Gen {
            emitter,
            body: Body::new(params),
            span,
        }
    }

    pub(crate) fn finish(mut self) -> wasm_encoder::Function {
        self.ins().end();
        self.body.finish()
    }

    fn generate(&mut self, kind: Kind, ty: TypeId) -> Result<(), EmitError> {
        match kind {
            Kind::Copy => self.copy(ty)?,
            Kind::Relocate => self.relocate(ty)?,
            Kind::Equal => self.equal(ty)?,
            Kind::Compare => self.compare(ty)?,
            Kind::Hash => self.hash(ty)?,
            Kind::Literal => self.literal(ty)?,
            Kind::LiteralBound => self.literal_bound(ty)?,
            Kind::LiteralText => self.literal_text(ty)?,
        }
        self.ins().end();
        Ok(())
    }

    pub fn ins(&mut self) -> InstructionSink<'_> {
        self.body.code.sink()
    }

    pub fn unsupported(&self, feature: &'static str) -> EmitError {
        EmitError::NotImplemented {
            feature,
            span: Some(self.span),
        }
    }

    pub fn local(&mut self, ty: ValType) -> u32 {
        self.body.locals.push(ty);
        self.body.params + self.body.locals.len() as u32 - 1
    }

    pub fn temps(&mut self, repr: Repr) -> u32 {
        let first = self.body.params + self.body.locals.len() as u32;
        for &ty in repr.wasm() {
            self.local(ty);
        }
        first
    }

    pub fn push(&mut self, first: u32, repr: Repr) {
        for index in 0..repr.wasm().len() as u32 {
            self.ins().local_get(first + index);
        }
    }

    pub fn pop_into(&mut self, first: u32, repr: Repr) {
        for index in (0..repr.wasm().len() as u32).rev() {
            self.ins().local_set(first + index);
        }
    }

    pub fn load(&mut self, address: u32, offset: u32, repr: Repr, into: u32) {
        match repr {
            Repr::Empty => {}
            Repr::Bool => {
                self.ins()
                    .local_get(address)
                    .i32_load8_u(memory_argument(offset, 0))
                    .local_set(into);
            }
            Repr::Tag | Repr::Pointer => {
                self.ins()
                    .local_get(address)
                    .i32_load(memory_argument(offset, 2))
                    .local_set(into);
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins()
                    .local_get(address)
                    .i64_load(memory_argument(offset, 3))
                    .local_set(into);
            }
            Repr::Float => {
                self.ins()
                    .local_get(address)
                    .f64_load(memory_argument(offset, 3))
                    .local_set(into);
            }
            Repr::Decimal => {
                self.ins()
                    .local_get(address)
                    .i64_load(memory_argument(offset, 3))
                    .local_set(into)
                    .local_get(address)
                    .i64_load(memory_argument(offset + 8, 3))
                    .local_set(into + 1);
            }
        }
    }

    pub fn store(&mut self, address: u32, offset: u32, repr: Repr, from: u32) {
        match repr {
            Repr::Empty => {}
            Repr::Bool => {
                self.ins()
                    .local_get(address)
                    .local_get(from)
                    .i32_store8(memory_argument(offset, 0));
            }
            Repr::Tag | Repr::Pointer => {
                self.ins()
                    .local_get(address)
                    .local_get(from)
                    .i32_store(memory_argument(offset, 2));
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins()
                    .local_get(address)
                    .local_get(from)
                    .i64_store(memory_argument(offset, 3));
            }
            Repr::Float => {
                self.ins()
                    .local_get(address)
                    .local_get(from)
                    .f64_store(memory_argument(offset, 3));
            }
            Repr::Decimal => {
                self.ins()
                    .local_get(address)
                    .local_get(from)
                    .i64_store(memory_argument(offset, 3))
                    .local_get(address)
                    .local_get(from + 1)
                    .i64_store(memory_argument(offset + 8, 3));
            }
        }
    }

    pub fn view_length(&mut self, view: u32) {
        self.ins()
            .local_get(view)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64()
            .i32_const(VIEW_MAX_LEN as i32)
            .i32_and();
    }

    pub fn view_address(&mut self, view: u32) {
        self.ins().local_get(view).i32_wrap_i64();
    }

    pub fn view_of(&mut self, address: u32, length: u32) {
        self.ins()
            .local_get(length)
            .i64_extend_i32_u()
            .i64_const(i64::from(VIEW_STORAGE_START))
            .i64_or()
            .i64_const(32)
            .i64_shl()
            .local_get(address)
            .i64_extend_i32_u()
            .i64_or();
    }

    pub fn in_range(&mut self, address: u32, low: u32, high: u32) {
        self.ins()
            .local_get(address)
            .local_get(low)
            .i32_ge_u()
            .local_get(address)
            .local_get(high)
            .i32_lt_u()
            .i32_and();
    }

    pub fn allocate(&mut self, size: Size, site: i32) -> Result<u32, EmitError> {
        let grow = self
            .emitter
            .module
            .import_runtime(RuntimeImport::StackGrow)?;
        let globals = self.emitter.globals;
        let block = self.local(ValType::I32);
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

    fn push_size(&mut self, size: Size) {
        match size {
            Size::Constant(bytes) => self.ins().i32_const(bytes as i32),
            Size::Local(local) => self.ins().local_get(local),
        };
    }

    pub fn sync_out(&mut self) {
        let mut sink = self.body.code.sink();
        self.emitter.sync_out(&mut sink);
    }

    pub fn sync_in(&mut self) {
        let mut sink = self.body.code.sink();
        self.emitter.sync_in(&mut sink);
    }

    pub fn defect(&mut self, rule: RuleId, site: i32) -> Result<(), EmitError> {
        self.stop(tero_abi::HostImport::Defect, rule, site)
    }
    fn stop(
        &mut self,
        kind: tero_abi::HostImport,
        rule: RuleId,
        site: i32,
    ) -> Result<(), EmitError> {
        let defect = self.emitter.module.import_host(kind)?;
        let rule = self.emitter.module.link.rule(rule);
        self.ins()
            .i32_const(rule)
            .i32_const(site)
            .call(defect)
            .unreachable();
        Ok(())
    }

    pub fn branch_on(
        &mut self,
        tag: u32,
        indices: &[usize],
        result: BlockType,
        each: Each<'_, 'a, 'p>,
        otherwise: &mut dyn FnMut(&mut Gen<'a, 'p>) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        for &index in indices {
            self.ins()
                .local_get(tag)
                .i32_const(index as i32)
                .i32_eq()
                .if_(result);
            each(self, index)?;
            self.ins().else_();
        }
        otherwise(self)?;
        for _ in indices {
            self.ins().end();
        }
        Ok(())
    }

    pub fn counted_loop(
        &mut self,
        length: u32,
        body: &mut dyn FnMut(&mut Gen<'a, 'p>, u32) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let index = self.local(ValType::I32);
        self.ins()
            .i32_const(0)
            .local_set(index)
            .block(BlockType::Empty)
            .loop_(BlockType::Empty)
            .local_get(index)
            .local_get(length)
            .i32_ge_u()
            .br_if(1);
        body(self, index)?;
        self.ins()
            .local_get(index)
            .i32_const(1)
            .i32_add()
            .local_set(index)
            .br(0)
            .end()
            .end();
        Ok(())
    }

    pub fn unions(&self, ty: TypeId) -> Result<Vec<TypeId>, EmitError> {
        match &self.emitter.layouts.get(ty).shape {
            crate::layout::Shape::Union { members } => {
                for member in members {
                    if self.emitter.layouts.repr(*member).wasm().len() != 1
                        || self.emitter.layouts.repr(*member).wasm()[0] != ValType::I32
                    {
                        return Err(
                            self.unsupported("failure unions with members wider than 32 bits")
                        );
                    }
                }
                Ok(members.clone())
            }
            _ => Err(EmitError::Internal(format!("type {} is not a union", ty.0))),
        }
    }

    pub fn union_member(&mut self, union: u32) -> u32 {
        let member = self.local(ValType::I32);
        self.ins()
            .local_get(union)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64()
            .local_set(member);
        member
    }

    pub fn union_payload(&mut self, union: u32) -> u32 {
        let payload = self.local(ValType::I32);
        self.ins()
            .local_get(union)
            .i32_wrap_i64()
            .local_set(payload);
        payload
    }

    pub fn union_of(&mut self, member: u32, payload: u32) {
        self.ins()
            .local_get(member)
            .i64_extend_i32_u()
            .i64_const(32)
            .i64_shl()
            .local_get(payload)
            .i64_extend_i32_u()
            .i64_or();
    }
}
