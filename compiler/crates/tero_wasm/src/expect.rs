use tero_abi::{DURATION_UNORDERED, offset, status};
use tero_core::{Call, TimeKind, TypeId, TypeKind};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::FunctionEmitter;
use crate::layout::Repr;
use crate::program::memory_argument;

#[derive(Clone, Copy)]
pub(crate) enum Check {
    Equal,
    NotEqual,
    AtMost,
    AtLeast,
}

impl Check {
    fn name(self) -> &'static str {
        match self {
            Check::Equal => "Expect.equal",
            Check::NotEqual => "Expect.not_equal",
            Check::AtMost => "Expect.at_most",
            Check::AtLeast => "Expect.at_least",
        }
    }

    fn unsupported_type(self) -> &'static str {
        match self {
            Check::Equal => {
                "Expect.equal on a type other than Int, Bool, String, Unit, the time types and sums without fields"
            }
            Check::NotEqual => {
                "Expect.not_equal on a type other than Int, Bool, String, Unit, the time types and sums without fields"
            }
            Check::AtMost => {
                "Expect.at_most on a type other than Int, String and the ordered time types"
            }
            Check::AtLeast => {
                "Expect.at_least on a type other than Int, String and the ordered time types"
            }
        }
    }

    fn accepts(self, kind: &TypeKind) -> bool {
        match self {
            Check::Equal | Check::NotEqual => match kind {
                TypeKind::Int
                | TypeKind::Bool
                | TypeKind::String
                | TypeKind::Unit
                | TypeKind::Time(_) => true,
                TypeKind::Sum { variants } => {
                    variants.iter().all(|variant| variant.fields.is_empty())
                }
                _ => false,
            },
            Check::AtMost | Check::AtLeast => match kind {
                TypeKind::Int | TypeKind::String => true,
                TypeKind::Time(time) => !matches!(time, TimeKind::MonthDay | TimeKind::TimeZone),
                _ => false,
            },
        }
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn expect_check(
        &mut self,
        call: &Call,
        check: Check,
    ) -> Result<Option<Repr>, EmitError> {
        let name = check.name();
        let [actual, expected] = call.args.as_slice() else {
            return Err(EmitError::Internal(format!("{name} takes two arguments")));
        };
        let ty = self.compared_type(call, check)?;
        let route = call
            .on_failure
            .first()
            .ok_or_else(|| EmitError::Internal(format!("{name} has no route for its failure")))?;
        let site = self.emitter.site(call.span);
        let decide = match check {
            Check::Equal | Check::NotEqual => self.emitter.equal_function(ty, call.span),
            Check::AtMost | Check::AtLeast => self.emitter.compare_function(ty, call.span),
        };
        let render = self.emitter.literal_text_function(ty, call.span);
        let mismatch = self.emitter.variant_named(route.failure, "Mismatch")?;
        let layout = self.variant_layout(route.failure, mismatch)?;
        let [path, expected_field, actual_field] = layout.fields.as_slice() else {
            return Err(EmitError::Internal(
                "ExpectFailure.Mismatch has three fields".to_string(),
            ));
        };

        let (_, actual_values) = self.spill(actual)?;
        let (_, expected_values) = self.spill(expected)?;
        let expected_text = self.new_local(ValType::I64);
        let actual_text = self.new_local(ValType::I64);

        self.restore_values(&actual_values);
        self.restore_values(&expected_values);
        self.ins().call(decide);
        if matches!(check, Check::AtMost | Check::AtLeast)
            && matches!(
                self.emitter.program.type_def(ty).kind,
                TypeKind::Time(TimeKind::Duration)
            )
        {
            let order = self.new_local(ValType::I32);
            self.ins()
                .local_tee(order)
                .i32_const(DURATION_UNORDERED)
                .i32_eq()
                .if_(BlockType::Empty);
            self.defect(
                tero_rules::expressions::comparison::DURATION_ORDER,
                call.span,
            )?;
            self.ins().end().local_get(order);
        }
        match check {
            Check::Equal => {}
            Check::NotEqual => {
                self.ins().i32_eqz();
            }
            Check::AtMost => {
                self.ins().i32_const(1).i32_lt_s();
            }
            Check::AtLeast => {
                self.ins().i32_const(-1).i32_gt_s();
            }
        }
        self.ins().if_(BlockType::Result(ValType::I32));
        self.depth += 1;
        self.ins().i32_const(status::READY).else_();
        let registers = self.emitter.globals.registers;
        self.ins().global_get(registers);
        self.restore_values(&expected_values);
        self.ins().call(render).local_set(expected_text);
        self.restore_values(&actual_values);
        self.ins().call(render).local_set(actual_text);
        let block = self.allocate_variant(mismatch, &layout, site)?;
        self.ins()
            .local_get(block)
            .i64_const(0)
            .i64_store(memory_argument(path.offset, 3));
        self.store_value(
            expected_field.repr,
            block,
            expected_field.offset,
            &[expected_text],
        );
        self.store_value(
            actual_field.repr,
            block,
            actual_field.offset,
            &[actual_text],
        );
        self.ins()
            .local_get(block)
            .i32_store(memory_argument(offset::REGISTERS_FAILURE, 2))
            .i32_const(status::FAILED_BASE)
            .end();
        self.depth -= 1;
        if !self.function.suspends {
            self.route_failures(&call.on_failure, Repr::Empty)?;
        }
        Ok(Some(Repr::Empty))
    }

    pub(crate) fn expect_literal(&mut self, call: &Call) -> Result<Repr, EmitError> {
        let [ty] = call.type_args.as_slice() else {
            return Err(EmitError::Internal(
                "expect_literal has one type argument".to_string(),
            ));
        };
        if !Check::Equal.accepts(&self.emitter.program.type_def(*ty).kind) {
            return Err(EmitError::NotImplemented {
                feature: "Expect.every and Expect.some on items of a type other than Int, Bool, String, Unit, the time types and sums without fields",
                span: Some(call.span),
            });
        }
        let [item] = call.args.as_slice() else {
            return Err(EmitError::Internal(
                "expect_literal takes one argument".to_string(),
            ));
        };
        let render = self.emitter.literal_text_function(*ty, call.span);
        self.operand(item)?;
        self.ins().call(render);
        Ok(Repr::View)
    }

    fn compared_type(&self, call: &Call, check: Check) -> Result<TypeId, EmitError> {
        let [ty] = call.type_args.as_slice() else {
            return Err(EmitError::Internal(format!(
                "{} has one type argument",
                check.name()
            )));
        };
        if check.accepts(&self.emitter.program.type_def(*ty).kind) {
            Ok(*ty)
        } else {
            Err(EmitError::NotImplemented {
                feature: check.unsupported_type(),
                span: Some(call.span),
            })
        }
    }
}
