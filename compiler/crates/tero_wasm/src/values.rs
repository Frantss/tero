use tero_abi::{
    DURATION_UNORDERED, HostImport, InternalError, STORAGE_HEADER_SIZE, SUM_TAG_OFFSET,
    VIEW_MAX_LEN, VIEW_STORAGE_START, offset,
};
use tero_core::{
    ArrayIndex, CaseTest, DefectSite, Element, Operand, PrimOp, Switch, TimeKind, TypeId,
};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::{FunctionEmitter, Size};
use crate::layout::{BlockLayout, Repr, Shape};
use crate::program::memory_argument;

fn alignment_exponent(repr: Repr) -> u32 {
    match repr {
        Repr::Empty | Repr::Bool => 0,
        Repr::Tag | Repr::Pointer => 2,
        _ => 3,
    }
}

impl FunctionEmitter<'_, '_> {
    fn record_layout(&self, ty: TypeId) -> Result<BlockLayout, EmitError> {
        match &self.emitter.layouts.get(ty).shape {
            Shape::Record(layout) => Ok(layout.clone()),
            _ => Err(EmitError::Internal(format!(
                "type {} is not a record",
                ty.0
            ))),
        }
    }

    pub(crate) fn variant_layout(
        &self,
        ty: TypeId,
        variant: u32,
    ) -> Result<BlockLayout, EmitError> {
        match &self.emitter.layouts.get(ty).shape {
            Shape::Sum { variants } => variants.get(variant as usize).cloned().ok_or_else(|| {
                EmitError::Internal(format!("variant {variant} of type {} is missing", ty.0))
            }),
            _ => Err(EmitError::Internal(format!(
                "type {} is not a sum type",
                ty.0
            ))),
        }
    }

    fn allocate_block(&mut self, bytes: u32) -> Result<u32, EmitError> {
        let site = self.emitter.site(self.span);
        self.allocate(Size::Constant(bytes.next_multiple_of(8).max(8)), site)
    }

    pub(crate) fn store_operand(
        &mut self,
        block: u32,
        at: u32,
        repr: Repr,
        operand: &Operand,
    ) -> Result<(), EmitError> {
        match repr {
            Repr::Empty => Ok(()),
            Repr::Decimal => {
                let produced = self.operand(operand)?;
                let high = self.new_local(ValType::I64);
                let low = self.new_local(ValType::I64);
                self.check_repr(produced, repr)?;
                self.ins()
                    .local_set(high)
                    .local_set(low)
                    .local_get(block)
                    .local_get(low)
                    .i64_store(memory_argument(at, 3))
                    .local_get(block)
                    .local_get(high)
                    .i64_store(memory_argument(at + 8, 3));
                Ok(())
            }
            _ => {
                self.ins().local_get(block);
                let produced = self.operand(operand)?;
                self.check_repr(produced, repr)?;
                let memory = memory_argument(at, alignment_exponent(repr));
                match repr {
                    Repr::Bool => self.ins().i32_store8(memory),
                    Repr::Tag | Repr::Pointer => self.ins().i32_store(memory),
                    Repr::Float => self.ins().f64_store(memory),
                    _ => self.ins().i64_store(memory),
                };
                Ok(())
            }
        }
    }

    fn check_repr(&self, produced: Repr, wanted: Repr) -> Result<(), EmitError> {
        if produced.wasm() == wanted.wasm() {
            Ok(())
        } else {
            Err(EmitError::Internal(format!(
                "a field of representation {wanted:?} is given {produced:?}"
            )))
        }
    }

    pub(crate) fn load_top(&mut self, repr: Repr, at: u32) {
        let memory = memory_argument(at, alignment_exponent(repr));
        match repr {
            Repr::Empty => {
                self.ins().drop();
            }
            Repr::Bool => {
                self.ins().i32_load8_u(memory);
            }
            Repr::Tag | Repr::Pointer => {
                self.ins().i32_load(memory);
            }
            Repr::Float => {
                self.ins().f64_load(memory);
            }
            Repr::Int | Repr::View | Repr::Union | Repr::Address => {
                self.ins().i64_load(memory);
            }
            Repr::Decimal => {
                let address = self.new_local(ValType::I32);
                self.ins()
                    .local_set(address)
                    .local_get(address)
                    .i64_load(memory_argument(at, 3))
                    .local_get(address)
                    .i64_load(memory_argument(at + 8, 3));
            }
        }
    }

    pub(crate) fn record(&mut self, ty: TypeId, fields: &[Operand]) -> Result<Repr, EmitError> {
        let layout = self.record_layout(ty)?;
        if layout.size == 0 {
            let block = self.emitter.empty_block();
            self.static_address(block);
            return Ok(Repr::Pointer);
        }
        let block = self.allocate_block(layout.size)?;
        for (field, operand) in layout.fields.iter().zip(fields) {
            self.store_operand(block, field.offset, field.repr, operand)?;
        }
        self.ins().local_get(block);
        Ok(Repr::Pointer)
    }

    pub(crate) fn variant(
        &mut self,
        ty: TypeId,
        variant: u32,
        fields: &[Operand],
    ) -> Result<Repr, EmitError> {
        let repr = self.emitter.layouts.repr(ty);
        if repr == Repr::Tag {
            self.ins().i32_const(variant as i32);
            return Ok(repr);
        }
        if let Some(block) = self.emitter.static_variant(ty, variant, fields)? {
            self.static_address(block);
            return Ok(repr);
        }
        let layout = self.variant_layout(ty, variant)?;
        let block = self.allocate_block(layout.size)?;
        self.ins()
            .local_get(block)
            .i32_const(variant as i32)
            .i32_store(memory_argument(SUM_TAG_OFFSET, 2));
        for (field, operand) in layout.fields.iter().zip(fields) {
            self.store_operand(block, field.offset, field.repr, operand)?;
        }
        self.ins().local_get(block);
        Ok(repr)
    }

    pub(crate) fn inject_union(&mut self, member: u32, value: &Operand) -> Result<Repr, EmitError> {
        let repr = self.operand(value)?;
        if repr.wasm() != [ValType::I32] {
            return Err(self.unsupported("failure unions with members wider than 32 bits"));
        }
        self.ins()
            .i64_extend_i32_u()
            .i64_const(i64::from(member) << 32)
            .i64_or();
        Ok(Repr::Union)
    }

    pub(crate) fn union_member_read(
        &mut self,
        value: &Operand,
        ty: TypeId,
        member: u32,
    ) -> Result<Repr, EmitError> {
        self.operand(value)?;
        self.ins().i32_wrap_i64();
        let Shape::Union { members } = &self.emitter.layouts.get(ty).shape else {
            return Err(EmitError::Internal(format!("type {} is not a union", ty.0)));
        };
        let member_type = *members.get(member as usize).ok_or_else(|| {
            EmitError::Internal(format!("member {member} of type {} is missing", ty.0))
        })?;
        Ok(self.emitter.layouts.repr(member_type))
    }

    pub(crate) fn field_read(
        &mut self,
        value: &Operand,
        ty: TypeId,
        field: u32,
    ) -> Result<Repr, EmitError> {
        let layout = self.record_layout(ty)?;
        let field = layout.fields.get(field as usize).ok_or_else(|| {
            EmitError::Internal(format!("field {field} of type {} is missing", ty.0))
        })?;
        self.operand(value)?;
        self.load_top(field.repr, field.offset);
        Ok(field.repr)
    }

    pub(crate) fn variant_field_read(
        &mut self,
        value: &Operand,
        ty: TypeId,
        variant: u32,
        field: u32,
    ) -> Result<Repr, EmitError> {
        let layout = self.variant_layout(ty, variant)?;
        let field = layout.fields.get(field as usize).ok_or_else(|| {
            EmitError::Internal(format!(
                "field {field} of variant {variant} of type {} is missing",
                ty.0
            ))
        })?;
        self.operand(value)?;
        self.load_top(field.repr, field.offset);
        Ok(field.repr)
    }

    fn array_parts(&self, ty: TypeId) -> Result<(TypeId, u32), EmitError> {
        match &self.emitter.layouts.get(ty).shape {
            Shape::Array { item, stride } => Ok((*item, *stride)),
            _ => Err(EmitError::Internal(format!(
                "type {} is not an array",
                ty.0
            ))),
        }
    }

    pub(crate) fn array_item(
        &mut self,
        value: &Operand,
        ty: TypeId,
        index: ArrayIndex,
    ) -> Result<Repr, EmitError> {
        let (item, stride) = self.array_parts(ty)?;
        let repr = self.emitter.layouts.repr(item);
        let view = self.new_local(ValType::I64);
        self.operand(value)?;
        self.ins().local_set(view);
        self.ins().local_get(view).i32_wrap_i64();
        match index {
            ArrayIndex::FromFront(position) => {
                self.ins().i32_const((position * stride) as i32).i32_add();
            }
            ArrayIndex::FromBack(position) => {
                self.ins()
                    .local_get(view)
                    .i64_const(32)
                    .i64_shr_u()
                    .i32_wrap_i64()
                    .i32_const(VIEW_MAX_LEN as i32)
                    .i32_and()
                    .i32_const(position as i32 + 1)
                    .i32_sub()
                    .i32_const(stride as i32)
                    .i32_mul()
                    .i32_add();
            }
        }
        self.load_top(repr, 0);
        Ok(repr)
    }

    pub(crate) fn array_slice(
        &mut self,
        value: &Operand,
        ty: TypeId,
        skip_front: u32,
        skip_back: u32,
    ) -> Result<Repr, EmitError> {
        let (_, stride) = self.array_parts(ty)?;
        self.operand(value)?;

        let view = self.new_local(ValType::I64);
        self.ins()
            .local_set(view)
            .local_get(view)
            .i64_const(0xFFFF_FFFF)
            .i64_and()
            .i64_const(i64::from(skip_front) * i64::from(stride))
            .i64_add()
            .local_get(view)
            .i64_const(32)
            .i64_shr_u()
            .i64_const(i64::from(VIEW_MAX_LEN))
            .i64_and()
            .i64_const(i64::from(skip_front) + i64::from(skip_back))
            .i64_sub()
            .i64_const(32)
            .i64_shl()
            .i64_or();
        Ok(Repr::View)
    }

    pub(crate) fn array_literal(
        &mut self,
        ty: TypeId,
        items: &[Element],
    ) -> Result<Repr, EmitError> {
        let (item, stride) = self.array_parts(ty)?;
        let repr = self.emitter.layouts.repr(item);
        let mut operands = Vec::new();
        for element in items {
            match element {
                Element::Item(operand) => operands.push(operand),
                Element::Spread(_) => {
                    return Err(self.unsupported("array literals with a spread (track B8)"));
                }
            }
        }
        if operands.is_empty() {
            self.ins().i64_const(0);
            return Ok(Repr::View);
        }
        let count = operands.len() as u32;
        let block = self.allocate_block(STORAGE_HEADER_SIZE + count * stride)?;
        self.ins()
            .local_get(block)
            .i32_const(count as i32)
            .i32_store(memory_argument(offset::STORAGE_CAPACITY, 2))
            .local_get(block)
            .i32_const(count as i32)
            .i32_store(memory_argument(offset::STORAGE_USED, 2));
        for (position, operand) in operands.iter().enumerate() {
            let at = STORAGE_HEADER_SIZE + position as u32 * stride;
            self.store_operand(block, at, repr, operand)?;
        }
        self.ins()
            .local_get(block)
            .i32_const(STORAGE_HEADER_SIZE as i32)
            .i32_add()
            .i64_extend_i32_u()
            .i64_const(i64::from(count | VIEW_STORAGE_START) << 32)
            .i64_or();
        Ok(Repr::View)
    }

    pub(crate) fn record_update(
        &mut self,
        ty: TypeId,
        base: &Operand,
        fields: &[(u32, Operand)],
        consumes: bool,
    ) -> Result<Repr, EmitError> {
        let layout = self.record_layout(ty)?;
        if layout.size == 0 {
            let block = self.emitter.empty_block();
            self.static_address(block);
            return Ok(Repr::Pointer);
        }
        let source = self.new_local(ValType::I32);
        self.operand(base)?;
        self.ins().local_set(source);
        let mut updates = Vec::new();
        for (index, operand) in fields {
            let field = layout.fields.get(*index as usize).ok_or_else(|| {
                EmitError::Internal(format!("field {index} of type {} is missing", ty.0))
            })?;
            let repr = self.operand(operand)?;
            self.check_repr(repr, field.repr)?;
            updates.push((field, self.keep_values(repr)));
        }
        let block = self.new_local(ValType::I32);
        if consumes {
            let mark = self.mark_local();
            let g = self.emitter.globals;
            self.ins()
                .local_get(source)
                .local_get(mark)
                .i32_ge_u()
                .local_get(source)
                .global_get(g.sp)
                .i32_lt_u()
                .i32_and()
                .local_get(mark)
                .global_get(g.base)
                .i32_ge_u()
                .i32_and()
                .if_(wasm_encoder::BlockType::Empty)
                .local_get(source)
                .local_set(block)
                .else_();
        }
        let fresh = self.allocate_block(layout.size)?;
        self.ins()
            .local_get(fresh)
            .local_tee(block)
            .local_get(source)
            .i32_const(layout.size as i32)
            .memory_copy(0, 0);
        if consumes {
            self.ins().end();
        }
        for (field, values) in updates {
            self.store_locals(block, field.offset, field.repr, &values);
        }
        self.ins().local_get(block);
        Ok(Repr::Pointer)
    }

    pub(crate) fn switch(&mut self, switch: &Switch) -> Result<Repr, EmitError> {
        let on_repr = self.emitter.layouts.repr(switch.on_type);
        let result = self.emitter.layouts.repr(switch.result);
        let block_type = self.emitter.block_type(result.wasm());
        let subject = self.new_local(on_repr.wasm().first().copied().unwrap_or(ValType::I32));
        let produced = self.operand(&switch.on)?;
        self.check_repr(produced, on_repr)?;
        if on_repr != Repr::Empty {
            self.ins().local_set(subject);
        }

        let tested = if switch.default.is_some() {
            switch.cases.len()
        } else {
            switch.cases.len().saturating_sub(1)
        };
        for case in &switch.cases[..tested] {
            self.case_test(&case.test, subject, on_repr, switch.on_type)?;
            self.ins().if_(block_type);
            self.depth += 1;
            self.block(&case.body)?;
            self.ins().else_();
        }
        match (&switch.default, switch.cases.get(tested)) {
            (Some(default), _) => {
                self.block(default)?;
            }
            (None, Some(last)) => {
                self.block(&last.body)?;
            }
            (None, None) => {
                let internal_error = self.emitter.module.import_host(HostImport::InternalError)?;
                self.ins()
                    .i32_const(InternalError::Unreachable as i32)
                    .call(internal_error)
                    .unreachable();
            }
        }
        for _ in 0..tested {
            self.ins().end();
            self.depth -= 1;
        }
        Ok(result)
    }

    pub(crate) fn case_test(
        &mut self,
        test: &CaseTest,
        subject: u32,
        on_repr: Repr,
        on_type: TypeId,
    ) -> Result<(), EmitError> {
        match test {
            CaseTest::Bool(expected) => {
                self.ins().local_get(subject);
                if !expected {
                    self.ins().i32_eqz();
                }
            }
            CaseTest::Variant(variant) => {
                self.ins().local_get(subject);
                if on_repr == Repr::Pointer {
                    self.ins().i32_load(memory_argument(SUM_TAG_OFFSET, 2));
                }
                self.ins().i32_const(*variant as i32).i32_eq();
            }
            CaseTest::UnionMember(member) => {
                self.ins()
                    .local_get(subject)
                    .i64_const(32)
                    .i64_shr_u()
                    .i32_wrap_i64()
                    .i32_const(*member as i32)
                    .i32_eq();
            }
            CaseTest::IntRange { low, high } => self.int_range(subject, *low, *high),
            CaseTest::String(text) => {
                let span = self.here();
                let equal = self.emitter.equal_function(on_type, span);
                self.ins().local_get(subject);
                self.string_constant(text);
                self.ins().call(equal);
            }
            CaseTest::ArrayLength { length, or_more } => {
                self.ins()
                    .local_get(subject)
                    .i64_const(32)
                    .i64_shr_u()
                    .i32_wrap_i64()
                    .i32_const(VIEW_MAX_LEN as i32)
                    .i32_and()
                    .i32_const(*length as i32);
                if *or_more {
                    self.ins().i32_ge_u();
                } else {
                    self.ins().i32_eq();
                }
            }
        }
        Ok(())
    }

    pub(crate) fn is_structural_operation(&self, op: PrimOp) -> bool {
        let layouts = &self.emitter.layouts;
        match op {
            PrimOp::Equal(ty) | PrimOp::NotEqual(ty) => !matches!(
                layouts.repr(ty),
                Repr::Int | Repr::Float | Repr::Decimal | Repr::Bool
            ),
            PrimOp::Less(ty)
            | PrimOp::LessEqual(ty)
            | PrimOp::Greater(ty)
            | PrimOp::GreaterEqual(ty) => {
                matches!(layouts.get(ty).shape, Shape::String | Shape::Time(_))
            }
            _ => false,
        }
    }

    pub(crate) fn structural_operation(
        &mut self,
        op: PrimOp,
        args: &[Operand],
        defect: Option<DefectSite>,
    ) -> Result<Repr, EmitError> {
        let span = self.here();
        let [first, second] = args else {
            return Err(EmitError::Internal(
                "a comparison takes two operands".to_string(),
            ));
        };
        let (ty, ordered) = match op {
            PrimOp::Equal(ty) | PrimOp::NotEqual(ty) => (ty, false),
            PrimOp::Less(ty)
            | PrimOp::LessEqual(ty)
            | PrimOp::Greater(ty)
            | PrimOp::GreaterEqual(ty) => (ty, true),
            _ => return Err(EmitError::Internal("not a comparison".to_string())),
        };
        self.operand(first)?;
        self.operand(second)?;
        if ordered {
            let compare = self.emitter.compare_function(ty, span);
            self.ins().call(compare);
            if self.emitter.layouts.get(ty).shape == Shape::Time(TimeKind::Duration) {
                let unordered = self.new_local(ValType::I32);
                self.ins()
                    .local_tee(unordered)
                    .i32_const(DURATION_UNORDERED)
                    .i32_eq()
                    .if_(BlockType::Empty);
                let rule = defect.map_or(
                    tero_rules::expressions::comparison::DURATION_ORDER,
                    |site| site.rule,
                );
                self.defect(rule, defect.map_or(span, |site| site.span))?;
                self.ins().end().local_get(unordered);
            }
            self.ins().i32_const(0);
            match op {
                PrimOp::Less(_) => self.ins().i32_lt_s(),
                PrimOp::LessEqual(_) => self.ins().i32_le_s(),
                PrimOp::Greater(_) => self.ins().i32_gt_s(),
                _ => self.ins().i32_ge_s(),
            };
        } else {
            let equal = self.emitter.equal_function(ty, span);
            self.ins().call(equal);
            if matches!(op, PrimOp::NotEqual(_)) {
                self.ins().i32_eqz();
            }
        }
        Ok(Repr::Bool)
    }

    fn int_range(&mut self, subject: u32, low: i64, high: i64) {
        self.ins().local_get(subject);
        match (low == i64::MIN, high == i64::MAX) {
            (true, true) => {
                self.ins().drop().i32_const(1);
            }
            _ if low == high => {
                self.ins().i64_const(low).i64_eq();
            }
            (true, false) => {
                self.ins().i64_const(high).i64_le_s();
            }
            (false, true) => {
                self.ins().i64_const(low).i64_ge_s();
            }
            (false, false) => {
                self.ins()
                    .i64_const(low)
                    .i64_sub()
                    .i64_const(high.wrapping_sub(low))
                    .i64_le_u();
            }
        }
    }
}
