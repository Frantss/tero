use tero_abi::{offset, status};
use tero_core::{Call, Literal, Operand, TypeId, TypeKind};
use wasm_encoder::{BlockType, ValType};

use crate::EmitError;
use crate::function::FunctionEmitter;
use crate::layout::Repr;
use crate::program::memory_argument;

const UNSUPPORTED_TYPE: &str = "Expect.equal on a type other than Int, Bool and String";

impl FunctionEmitter<'_, '_> {
    pub(crate) fn expect_equal(&mut self, call: &Call) -> Result<Option<Repr>, EmitError> {
        let [actual, expected] = call.args.as_slice() else {
            return Err(EmitError::Internal(
                "Expect.equal takes two arguments".to_string(),
            ));
        };
        let ty = self.compared_type(call)?;
        let route = call.on_failure.first().ok_or_else(|| {
            EmitError::Internal("Expect.equal has no route for its failure".to_string())
        })?;
        let site = self.emitter.site(call.span);
        let equal = self.emitter.equal_function(ty, call.span);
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
        self.ins().call(equal).if_(BlockType::Result(ValType::I32));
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

    fn compared_type(&self, call: &Call) -> Result<TypeId, EmitError> {
        let mut literal = None;
        for argument in &call.args {
            match argument {
                Operand::Literal(value) => literal = literal.or(Some(value)),
                _ => {
                    let ty = self.operand_type(argument)?;
                    return self.supported_type(ty, call);
                }
            }
        }
        let kind = match literal {
            Some(Literal::Int(_)) => TypeKind::Int,
            Some(Literal::Bool(_)) => TypeKind::Bool,
            Some(Literal::String(_)) => TypeKind::String,
            _ => return Err(self.expect_unsupported(call)),
        };
        let program = self.emitter.program;
        program
            .types
            .iter()
            .enumerate()
            .find(|(index, def)| {
                def.kind == kind
                    && !program
                        .brands
                        .iter()
                        .any(|(brand, _)| brand.0 as usize == *index)
            })
            .map(|(index, _)| TypeId(index as u32))
            .ok_or_else(|| EmitError::Internal(format!("the program has no {kind:?} type")))
    }

    fn supported_type(&self, ty: TypeId, call: &Call) -> Result<TypeId, EmitError> {
        match self.emitter.program.type_def(ty).kind {
            TypeKind::Int | TypeKind::Bool | TypeKind::String => Ok(ty),
            _ => Err(self.expect_unsupported(call)),
        }
    }

    fn expect_unsupported(&self, call: &Call) -> EmitError {
        EmitError::NotImplemented {
            feature: UNSUPPORTED_TYPE,
            span: Some(call.span),
        }
    }
}
