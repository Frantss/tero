use tero_abi::{
    DECIMAL_COEFFICIENT_HIGH_MASK, DECIMAL_SCALE_SHIFT, DECIMAL_SIGN_BIT, DecimalOp, FloatOp,
    HostImport, InternalError, NumberKind, RuntimeImport, number_status, offset,
};
use tero_base::Decimal;
use tero_core::{Call, DefectSite, Operand, PrimOp, TextPart, TypeId, TypeKind};
use tero_library::IntrinsicFunction as Fun;
use tero_rules::RuleId;
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::FunctionEmitter;
use crate::layout::{Repr, Shape};
use crate::program::memory_argument;

pub(crate) fn decimal_words(value: Decimal) -> (i64, i64) {
    let low = value.coefficient as u64;
    let high = ((value.coefficient >> 64) as u64 & DECIMAL_COEFFICIENT_HIGH_MASK)
        | (u64::from(value.scale) << DECIMAL_SCALE_SHIFT)
        | if value.negative { DECIMAL_SIGN_BIT } else { 0 };
    (low as i64, high as i64)
}

enum Second<'a> {
    Nothing,
    Decimal(&'a Operand),
    Places(&'a Operand),
}

#[derive(Clone, Copy)]
enum Payload {
    Int(u32),
    Float(u32),
    Decimal(u32, u32),
}

#[derive(Clone, Copy)]
enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Comparison {
    fn of(op: PrimOp) -> Option<(Comparison, TypeId)> {
        Some(match op {
            PrimOp::Equal(ty) => (Comparison::Equal, ty),
            PrimOp::NotEqual(ty) => (Comparison::NotEqual, ty),
            PrimOp::Less(ty) => (Comparison::Less, ty),
            PrimOp::LessEqual(ty) => (Comparison::LessEqual, ty),
            PrimOp::Greater(ty) => (Comparison::Greater, ty),
            PrimOp::GreaterEqual(ty) => (Comparison::GreaterEqual, ty),
            _ => return None,
        })
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn prim(
        &mut self,
        op: PrimOp,
        args: &[Operand],
        defect: Option<DefectSite>,
    ) -> Result<Repr, EmitError> {
        match op {
            PrimOp::IntAdd | PrimOp::IntSubtract | PrimOp::IntMultiply | PrimOp::IntDivide => {
                self.int_binary(op, args, defect)?;
                Ok(Repr::Int)
            }
            PrimOp::IntNegate => {
                self.int_negate(args, defect)?;
                Ok(Repr::Int)
            }
            PrimOp::FloatAdd
            | PrimOp::FloatSubtract
            | PrimOp::FloatMultiply
            | PrimOp::FloatDivide => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                match op {
                    PrimOp::FloatAdd => self.ins().f64_add(),
                    PrimOp::FloatSubtract => self.ins().f64_sub(),
                    PrimOp::FloatMultiply => self.ins().f64_mul(),
                    _ => self.ins().f64_div(),
                };
                Ok(Repr::Float)
            }
            PrimOp::FloatNegate => {
                self.operand(&args[0])?;
                self.ins().f64_neg();
                Ok(Repr::Float)
            }
            PrimOp::DecimalAdd
            | PrimOp::DecimalSubtract
            | PrimOp::DecimalMultiply
            | PrimOp::DecimalDivide => {
                let operation = match op {
                    PrimOp::DecimalAdd => DecimalOp::Add,
                    PrimOp::DecimalSubtract => DecimalOp::Subtract,
                    PrimOp::DecimalMultiply => DecimalOp::Multiply,
                    _ => DecimalOp::Divide,
                };
                let rule = defect.map_or(tero_rules::types::decimal::PRECISION, |site| site.rule);
                let span = defect.map_or(self.span, |site| site.span);
                self.decimal_call(operation, &args[0], Second::Decimal(&args[1]), rule, span)?;
                Ok(Repr::Decimal)
            }
            PrimOp::DecimalNegate => {
                self.decimal_negate(&args[0])?;
                Ok(Repr::Decimal)
            }
            PrimOp::Not => {
                self.operand(&args[0])?;
                self.ins().i32_eqz();
                Ok(Repr::Bool)
            }
            other => match Comparison::of(other) {
                Some((comparison, ty)) => {
                    self.compare(comparison, ty, args)?;
                    Ok(Repr::Bool)
                }
                None => Err(self.unsupported("a primitive operation")),
            },
        }
    }

    pub(crate) fn decimal_literal(&mut self, value: Decimal) -> Repr {
        let (low, high) = decimal_words(value);
        self.ins().i64_const(low).i64_const(high);
        Repr::Decimal
    }

    fn overflow_defect(&mut self, defect: Option<DefectSite>) -> Result<(), EmitError> {
        let rule = defect.map_or(tero_rules::memory::defect::OVERFLOW, |site| site.rule);
        let span = defect.map_or(self.span, |site| site.span);
        self.defect(rule, span)
    }

    fn int_binary(
        &mut self,
        op: PrimOp,
        args: &[Operand],
        defect: Option<DefectSite>,
    ) -> Result<(), EmitError> {
        let first = self.new_local(ValType::I64);
        let second = self.new_local(ValType::I64);
        let result = self.new_local(ValType::I64);
        self.operand(&args[0])?;
        self.ins().local_set(first);
        self.operand(&args[1])?;
        self.ins().local_set(second);
        match op {
            PrimOp::IntAdd => {
                self.ins()
                    .local_get(first)
                    .local_get(second)
                    .i64_add()
                    .local_set(result)
                    .local_get(first)
                    .local_get(result)
                    .i64_xor()
                    .local_get(second)
                    .local_get(result)
                    .i64_xor()
                    .i64_and()
                    .i64_const(0)
                    .i64_lt_s()
                    .if_(BlockType::Empty);
                self.overflow_defect(defect)?;
                self.ins().end();
            }
            PrimOp::IntSubtract => {
                self.ins()
                    .local_get(first)
                    .local_get(second)
                    .i64_sub()
                    .local_set(result)
                    .local_get(first)
                    .local_get(second)
                    .i64_xor()
                    .local_get(first)
                    .local_get(result)
                    .i64_xor()
                    .i64_and()
                    .i64_const(0)
                    .i64_lt_s()
                    .if_(BlockType::Empty);
                self.overflow_defect(defect)?;
                self.ins().end();
            }
            PrimOp::IntMultiply => {
                self.minimum_times_minus_one(first, second);
                self.ins().if_(BlockType::Empty);
                self.overflow_defect(defect)?;
                self.ins()
                    .end()
                    .local_get(first)
                    .local_get(second)
                    .i64_mul()
                    .local_set(result)
                    .local_get(second)
                    .i64_const(0)
                    .i64_ne()
                    .if_(BlockType::Empty)
                    .local_get(result)
                    .local_get(second)
                    .i64_div_s()
                    .local_get(first)
                    .i64_ne()
                    .if_(BlockType::Empty);
                self.overflow_defect(defect)?;
                self.ins().end().end();
            }
            _ => {
                self.minimum_times_minus_one(first, second);
                self.ins().if_(BlockType::Empty);
                self.overflow_defect(defect)?;
                self.ins()
                    .end()
                    .local_get(first)
                    .local_get(second)
                    .i64_div_s()
                    .local_set(result);
            }
        }
        self.ins().local_get(result);
        Ok(())
    }

    fn minimum_times_minus_one(&mut self, first: u32, second: u32) {
        self.ins()
            .local_get(first)
            .i64_const(i64::MIN)
            .i64_eq()
            .local_get(second)
            .i64_const(-1)
            .i64_eq()
            .i32_and()
            .local_get(first)
            .i64_const(-1)
            .i64_eq()
            .local_get(second)
            .i64_const(i64::MIN)
            .i64_eq()
            .i32_and()
            .i32_or();
    }

    fn int_negate(
        &mut self,
        args: &[Operand],
        defect: Option<DefectSite>,
    ) -> Result<(), EmitError> {
        let value = self.new_local(ValType::I64);
        self.operand(&args[0])?;
        self.ins()
            .local_tee(value)
            .i64_const(i64::MIN)
            .i64_eq()
            .if_(BlockType::Empty);
        self.overflow_defect(defect)?;
        self.ins().end().i64_const(0).local_get(value).i64_sub();
        Ok(())
    }

    fn decimal_negate(&mut self, operand: &Operand) -> Result<(), EmitError> {
        let low = self.new_local(ValType::I64);
        let high = self.new_local(ValType::I64);
        self.operand(operand)?;
        self.ins()
            .local_set(high)
            .local_set(low)
            .local_get(low)
            .local_get(high)
            .local_get(high)
            .i64_const(DECIMAL_SIGN_BIT as i64)
            .i64_xor()
            .local_get(low)
            .local_get(high)
            .i64_const(DECIMAL_COEFFICIENT_HIGH_MASK as i64)
            .i64_and()
            .i64_or()
            .i64_eqz()
            .select();
        Ok(())
    }

    fn compare(
        &mut self,
        comparison: Comparison,
        ty: TypeId,
        args: &[Operand],
    ) -> Result<(), EmitError> {
        match self.emitter.layouts.repr(ty) {
            Repr::Int => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                match comparison {
                    Comparison::Equal => self.ins().i64_eq(),
                    Comparison::NotEqual => self.ins().i64_ne(),
                    Comparison::Less => self.ins().i64_lt_s(),
                    Comparison::LessEqual => self.ins().i64_le_s(),
                    Comparison::Greater => self.ins().i64_gt_s(),
                    Comparison::GreaterEqual => self.ins().i64_ge_s(),
                };
            }
            Repr::Float => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                match comparison {
                    Comparison::Equal => self.ins().f64_eq(),
                    Comparison::NotEqual => self.ins().f64_ne(),
                    Comparison::Less => self.ins().f64_lt(),
                    Comparison::LessEqual => self.ins().f64_le(),
                    Comparison::Greater => self.ins().f64_gt(),
                    Comparison::GreaterEqual => self.ins().f64_ge(),
                };
            }
            Repr::Bool | Repr::Tag => match comparison {
                Comparison::Equal | Comparison::NotEqual => {
                    self.operand(&args[0])?;
                    self.operand(&args[1])?;
                    if matches!(comparison, Comparison::Equal) {
                        self.ins().i32_eq();
                    } else {
                        self.ins().i32_ne();
                    }
                }
                _ => return Err(self.unsupported("ordering of Bool and enumerations")),
            },
            Repr::Empty => {
                let equal = matches!(
                    comparison,
                    Comparison::Equal | Comparison::LessEqual | Comparison::GreaterEqual
                );
                self.ins().i32_const(i32::from(equal));
            }
            Repr::Decimal => {
                let compare = self
                    .emitter
                    .module
                    .import_runtime(RuntimeImport::DecimalCompare)?;
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().call(compare).i32_const(0);
                match comparison {
                    Comparison::Equal => self.ins().i32_eq(),
                    Comparison::NotEqual => self.ins().i32_ne(),
                    Comparison::Less => self.ins().i32_lt_s(),
                    Comparison::LessEqual => self.ins().i32_le_s(),
                    Comparison::Greater => self.ins().i32_gt_s(),
                    Comparison::GreaterEqual => self.ins().i32_ge_s(),
                };
            }
            _ => {
                return Err(
                    self.unsupported("comparison of values other than numbers and enumerations")
                );
            }
        }
        Ok(())
    }

    fn number_result(&mut self, address: u32) -> (u32, u32, u32) {
        let ok = self.new_local(ValType::I32);
        let low = self.new_local(ValType::I64);
        let high = self.new_local(ValType::I64);
        self.ins()
            .local_get(address)
            .i32_load(memory_argument(offset::NUMBER_RESULT_STATUS, 2))
            .i32_eqz()
            .local_set(ok)
            .local_get(address)
            .i64_load(memory_argument(offset::NUMBER_RESULT_LOW, 3))
            .local_set(low)
            .local_get(address)
            .i64_load(memory_argument(offset::NUMBER_RESULT_HIGH, 3))
            .local_set(high);
        (ok, low, high)
    }

    fn require_number_result(
        &mut self,
        address: u32,
        rule: RuleId,
        span: tero_base::Span,
    ) -> Result<(u32, u32), EmitError> {
        let status = self.new_local(ValType::I32);
        self.ins()
            .local_get(address)
            .i32_load(memory_argument(offset::NUMBER_RESULT_STATUS, 2))
            .local_tee(status)
            .i32_const(number_status::DEFECT)
            .i32_eq()
            .if_(BlockType::Empty);
        self.defect(rule, span)?;
        self.ins().end().local_get(status).if_(BlockType::Empty);
        let internal_error = self.emitter.module.import_host(HostImport::InternalError)?;
        self.ins()
            .i32_const(InternalError::Corrupt as i32)
            .call(internal_error)
            .unreachable()
            .end();
        let (_, low, high) = self.number_result(address);
        Ok((low, high))
    }

    fn decimal_call(
        &mut self,
        operation: DecimalOp,
        first: &Operand,
        second: Second<'_>,
        rule: RuleId,
        span: tero_base::Span,
    ) -> Result<(), EmitError> {
        let call = self.emitter.module.import_runtime(RuntimeImport::Decimal)?;
        self.ins().i32_const(operation as i32);
        self.operand(first)?;
        match second {
            Second::Decimal(second) => {
                self.operand(second)?;
            }
            Second::Places(places) => {
                self.operand(places)?;
                self.ins().i64_const(0);
            }
            Second::Nothing => {
                self.ins().i64_const(0).i64_const(0);
            }
        }
        let address = self.new_local(ValType::I32);
        self.ins().call(call).local_set(address);
        let (low, high) = self.require_number_result(address, rule, span)?;
        self.ins().local_get(low).local_get(high);
        Ok(())
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn numeric_intrinsic(
        &mut self,
        call: &Call,
        function: Fun,
    ) -> Result<Option<Repr>, EmitError> {
        let saved = self.span;
        self.span = call.span;
        let result = self.numeric_call(call, function);
        self.span = saved;
        result
    }

    fn numeric_call(&mut self, call: &Call, function: Fun) -> Result<Option<Repr>, EmitError> {
        let args = &call.args;
        let span = call.span;
        let rule = |fallback: RuleId| call.defects.first().copied().unwrap_or(fallback);
        let repr = match function {
            Fun::IntToString => self.text_of(TypeKind::Int, &args[0])?,
            Fun::FloatToString => self.text_of(TypeKind::Float, &args[0])?,
            Fun::DecimalToString => self.text_of(TypeKind::Decimal, &args[0])?,
            Fun::IntAbs => {
                self.int_abs(&args[0], rule(tero_rules::prelude::int::DEFECTS), span)?;
                Repr::Int
            }
            Fun::IntRemainder => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().i64_rem_s();
                Repr::Int
            }
            Fun::IntToFloat => {
                self.operand(&args[0])?;
                self.ins().f64_convert_i64_s();
                Repr::Float
            }
            Fun::IntToDecimal => {
                self.int_to_decimal(&args[0])?;
                Repr::Decimal
            }
            Fun::IntSum => {
                let (low, _) = self.sum(
                    NumberKind::Int,
                    &args[0],
                    rule(tero_rules::prelude::int::DEFECTS),
                    span,
                )?;
                self.ins().local_get(low);
                Repr::Int
            }
            Fun::DecimalSum => {
                let (low, high) = self.sum(
                    NumberKind::Decimal,
                    &args[0],
                    rule(tero_rules::prelude::decimal::EMPTY),
                    span,
                )?;
                self.ins().local_get(low).local_get(high);
                Repr::Decimal
            }
            Fun::IntParse => self.parse(NumberKind::Int, call)?,
            Fun::FloatParse => self.parse(NumberKind::Float, call)?,
            Fun::DecimalParse => self.parse(NumberKind::Decimal, call)?,
            Fun::FloatAbs => {
                self.operand(&args[0])?;
                self.ins().f64_abs();
                Repr::Float
            }
            Fun::FloatSign => {
                self.float_sign(&args[0])?;
                Repr::Float
            }
            Fun::FloatMin | Fun::FloatMax => {
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                if matches!(function, Fun::FloatMin) {
                    self.ins().f64_min();
                } else {
                    self.ins().f64_max();
                }
                Repr::Float
            }
            Fun::FloatFloor | Fun::FloatCeil | Fun::FloatTruncate | Fun::FloatSqrt => {
                self.operand(&args[0])?;
                match function {
                    Fun::FloatFloor => self.ins().f64_floor(),
                    Fun::FloatCeil => self.ins().f64_ceil(),
                    Fun::FloatTruncate => self.ins().f64_trunc(),
                    _ => self.ins().f64_sqrt(),
                };
                Repr::Float
            }
            Fun::FloatRound | Fun::FloatExp | Fun::FloatLn => {
                let operation = match function {
                    Fun::FloatRound => FloatOp::Round,
                    Fun::FloatExp => FloatOp::Exp,
                    _ => FloatOp::Ln,
                };
                let import = self.emitter.module.import_runtime(RuntimeImport::Float)?;
                self.ins().i32_const(operation as i32);
                self.operand(&args[0])?;
                self.ins().f64_const(0.0f64.into()).call(import);
                Repr::Float
            }
            Fun::FloatPower => {
                let import = self.emitter.module.import_runtime(RuntimeImport::Float)?;
                self.ins().i32_const(FloatOp::Power as i32);
                self.operand(&args[0])?;
                self.operand(&args[1])?;
                self.ins().call(import);
                Repr::Float
            }
            Fun::FloatCompare => {
                self.float_compare(&args[0], &args[1], call.result)?;
                self.emitter.layouts.repr(call.result)
            }
            Fun::FloatToInt => self.float_to_int(&args[0], call.result)?,
            Fun::DecimalRound => {
                self.decimal_call(
                    DecimalOp::Round,
                    &args[0],
                    Second::Places(&args[1]),
                    rule(tero_rules::prelude::decimal::ROUND),
                    span,
                )?;
                Repr::Decimal
            }
            Fun::DecimalFloor | Fun::DecimalCeil | Fun::DecimalTruncate => {
                let operation = match function {
                    Fun::DecimalFloor => DecimalOp::Floor,
                    Fun::DecimalCeil => DecimalOp::Ceil,
                    _ => DecimalOp::Truncate,
                };
                self.decimal_call(
                    operation,
                    &args[0],
                    Second::Nothing,
                    tero_rules::types::decimal::PRECISION,
                    span,
                )?;
                Repr::Decimal
            }
            Fun::DecimalToInt => self.decimal_to_int(&args[0], call.result)?,
            Fun::NonZeroFrom => match self.non_zero_number(call)? {
                Some(repr) => repr,
                None => return Ok(None),
            },
            Fun::NonZeroValue => self.operand(&args[0])?,
            _ => return Ok(None),
        };
        Ok(Some(repr))
    }

    fn type_of_kind(&self, wanted: TypeKind) -> Result<TypeId, EmitError> {
        self.emitter
            .program
            .types
            .iter()
            .position(|ty| ty.kind == wanted)
            .map(|index| TypeId(index as u32))
            .ok_or_else(|| EmitError::Internal(format!("the program has no {wanted:?} type")))
    }

    fn text_of(&mut self, kind: TypeKind, operand: &Operand) -> Result<Repr, EmitError> {
        let ty = self.type_of_kind(kind)?;
        self.interpolate(&[TextPart::Value {
            value: operand.clone(),
            ty,
        }])
    }

    fn int_abs(
        &mut self,
        operand: &Operand,
        rule: RuleId,
        span: tero_base::Span,
    ) -> Result<(), EmitError> {
        let value = self.new_local(ValType::I64);
        let sign = self.new_local(ValType::I64);
        self.operand(operand)?;
        self.ins()
            .local_tee(value)
            .i64_const(i64::MIN)
            .i64_eq()
            .if_(BlockType::Empty);
        self.defect(rule, span)?;
        self.ins()
            .end()
            .local_get(value)
            .i64_const(63)
            .i64_shr_s()
            .local_set(sign)
            .local_get(value)
            .local_get(sign)
            .i64_xor()
            .local_get(sign)
            .i64_sub();
        Ok(())
    }

    fn int_to_decimal(&mut self, operand: &Operand) -> Result<(), EmitError> {
        let value = self.new_local(ValType::I64);
        let sign = self.new_local(ValType::I64);
        self.operand(operand)?;
        self.ins()
            .local_tee(value)
            .i64_const(63)
            .i64_shr_s()
            .local_set(sign)
            .local_get(value)
            .local_get(sign)
            .i64_xor()
            .local_get(sign)
            .i64_sub()
            .local_get(value)
            .i64_const(i64::MIN)
            .i64_and();
        Ok(())
    }

    fn float_sign(&mut self, operand: &Operand) -> Result<(), EmitError> {
        let value = self.new_local(ValType::F64);
        self.operand(operand)?;
        self.ins()
            .local_tee(value)
            .local_get(value)
            .f64_ne()
            .local_get(value)
            .f64_const(0.0f64.into())
            .f64_eq()
            .i32_or()
            .if_(BlockType::Result(ValType::F64))
            .local_get(value)
            .else_()
            .f64_const(1.0.into())
            .local_get(value)
            .f64_copysign()
            .end();
        Ok(())
    }

    fn sum(
        &mut self,
        kind: NumberKind,
        operand: &Operand,
        rule: RuleId,
        span: tero_base::Span,
    ) -> Result<(u32, u32), EmitError> {
        let import = self.emitter.module.import_runtime(RuntimeImport::Sum)?;
        let address = self.new_local(ValType::I32);
        self.ins().i32_const(kind as i32);
        self.operand(operand)?;
        self.ins().call(import).local_set(address);
        self.require_number_result(address, rule, span)
    }

    fn float_compare(
        &mut self,
        first: &Operand,
        second: &Operand,
        ordering: TypeId,
    ) -> Result<(), EmitError> {
        let (less, equal, greater) = self.ordering_variants(ordering)?;
        let import = self
            .emitter
            .module
            .import_runtime(RuntimeImport::FloatCompare)?;
        let order = self.new_local(ValType::I32);
        self.operand(first)?;
        self.operand(second)?;
        self.ins()
            .call(import)
            .local_set(order)
            .i32_const(less)
            .i32_const(greater)
            .i32_const(equal)
            .local_get(order)
            .i32_const(0)
            .i32_gt_s()
            .select()
            .local_get(order)
            .i32_const(0)
            .i32_lt_s()
            .select();
        Ok(())
    }

    fn ordering_variants(&self, ordering: TypeId) -> Result<(i32, i32, i32), EmitError> {
        let TypeKind::Sum { variants } = &self.emitter.program.type_def(ordering).kind else {
            return Err(EmitError::Internal(
                "Ordering is not a sum type".to_string(),
            ));
        };
        let find = |name: &str| {
            variants
                .iter()
                .position(|variant| variant.name == name)
                .map(|index| index as i32)
                .ok_or_else(|| EmitError::Internal(format!("Ordering has no {name}")))
        };
        Ok((find("Less")?, find("Equal")?, find("Greater")?))
    }

    fn parse(&mut self, kind: NumberKind, call: &Call) -> Result<Repr, EmitError> {
        let import = self.emitter.module.import_runtime(RuntimeImport::Parse)?;
        let address = self.new_local(ValType::I32);
        self.ins().i32_const(kind as i32);
        self.operand(&call.args[0])?;
        self.ins().call(import).local_set(address);
        let (ok, low, high) = self.number_result(address);
        let payload = match kind {
            NumberKind::Int => Payload::Int(low),
            NumberKind::Float => {
                let value = self.new_local(ValType::F64);
                self.ins()
                    .local_get(low)
                    .f64_reinterpret_i64()
                    .local_set(value);
                Payload::Float(value)
            }
            NumberKind::Decimal => Payload::Decimal(low, high),
        };
        self.option_of(call.result, ok, payload)
    }

    fn float_to_int(&mut self, operand: &Operand, option: TypeId) -> Result<Repr, EmitError> {
        let value = self.new_local(ValType::F64);
        let ok = self.new_local(ValType::I32);
        let whole = self.new_local(ValType::I64);
        self.operand(operand)?;
        self.ins()
            .local_tee(value)
            .local_get(value)
            .f64_trunc()
            .f64_eq()
            .local_get(value)
            .f64_const((-9_223_372_036_854_775_808.0f64).into())
            .f64_ge()
            .i32_and()
            .local_get(value)
            .f64_const(9_223_372_036_854_775_808.0f64.into())
            .f64_lt()
            .i32_and()
            .local_tee(ok)
            .if_(BlockType::Empty)
            .local_get(value)
            .i64_trunc_sat_f64_s()
            .local_set(whole)
            .end();
        self.option_of(option, ok, Payload::Int(whole))
    }

    fn decimal_to_int(&mut self, operand: &Operand, option: TypeId) -> Result<Repr, EmitError> {
        let import = self.emitter.module.import_runtime(RuntimeImport::Decimal)?;
        let address = self.new_local(ValType::I32);
        self.ins().i32_const(DecimalOp::ToInt as i32);
        self.operand(operand)?;
        self.ins()
            .i64_const(0)
            .i64_const(0)
            .call(import)
            .local_set(address);
        let (ok, low, _) = self.number_result(address);
        self.option_of(option, ok, Payload::Int(low))
    }

    fn non_zero_number(&mut self, call: &Call) -> Result<Option<Repr>, EmitError> {
        let ok = self.new_local(ValType::I32);
        let operand = &call.args[0];
        let payload = match self.some_field_repr(call.result)? {
            Repr::Float => {
                let value = self.new_local(ValType::F64);
                self.operand(operand)?;
                self.ins()
                    .local_tee(value)
                    .f64_const(0.0f64.into())
                    .f64_ne()
                    .local_set(ok);
                Payload::Float(value)
            }
            Repr::Decimal => {
                let low = self.new_local(ValType::I64);
                let high = self.new_local(ValType::I64);
                self.operand(operand)?;
                self.ins()
                    .local_set(high)
                    .local_set(low)
                    .local_get(low)
                    .local_get(high)
                    .i64_const(DECIMAL_COEFFICIENT_HIGH_MASK as i64)
                    .i64_and()
                    .i64_or()
                    .i64_const(0)
                    .i64_ne()
                    .local_set(ok);
                Payload::Decimal(low, high)
            }
            _ => return Ok(None),
        };
        self.option_of(call.result, ok, payload).map(Some)
    }

    fn some_field_repr(&self, option: TypeId) -> Result<Repr, EmitError> {
        let broken = || EmitError::Internal("an Option type without None and Some".to_string());
        let TypeKind::Sum { variants } = &self.emitter.program.type_def(option).kind else {
            return Err(broken());
        };
        let some = variants
            .iter()
            .position(|variant| variant.name == "Some")
            .ok_or_else(broken)?;
        let Shape::Sum { variants: layouts } = &self.emitter.layouts.get(option).shape else {
            return Err(broken());
        };
        layouts[some]
            .fields
            .first()
            .map(|field| field.repr)
            .ok_or_else(broken)
    }

    fn option_of(&mut self, option: TypeId, ok: u32, payload: Payload) -> Result<Repr, EmitError> {
        let site = self.emitter.site(self.span);
        let values: Vec<u32> = match payload {
            Payload::Int(local) | Payload::Float(local) => vec![local],
            Payload::Decimal(low, high) => vec![low, high],
        };
        self.ins()
            .local_get(ok)
            .if_(BlockType::Result(ValType::I32));
        let block = self.some_value(option, &values, site)?;
        self.ins().local_get(block).else_();
        self.none_value(option)?;
        self.ins().end();
        Ok(Repr::Pointer)
    }
}
