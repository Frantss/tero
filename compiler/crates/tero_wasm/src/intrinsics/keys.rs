use tero_base::Span;
use tero_core::TypeId;
use wasm_encoder::{InstructionSink, ValType};

use crate::EmitError;
use crate::function::Code;
use crate::layout::Repr;
use crate::program::{Emitter, memory_argument};

const HASH_SEED: i64 = 0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyFunctions {
    pub equal_slot: u32,
    pub hash_slot: u32,
}

pub(crate) fn load_slot(sink: &mut InstructionSink<'_>, repr: Repr, address: u32) {
    match repr {
        Repr::Empty => {}
        Repr::Bool => {
            sink.local_get(address).i32_load8_u(memory_argument(0, 0));
        }
        Repr::Tag | Repr::Pointer => {
            sink.local_get(address).i32_load(memory_argument(0, 2));
        }
        Repr::Int | Repr::View | Repr::Union | Repr::Address => {
            sink.local_get(address).i64_load(memory_argument(0, 3));
        }
        Repr::Float => {
            sink.local_get(address).f64_load(memory_argument(0, 3));
        }
        Repr::Decimal => {
            sink.local_get(address)
                .i64_load(memory_argument(0, 3))
                .local_get(address)
                .i64_load(memory_argument(8, 3));
        }
    }
}

impl Emitter<'_> {
    pub(crate) fn key_functions(
        &mut self,
        ty: TypeId,
        span: Span,
    ) -> Result<KeyFunctions, EmitError> {
        if let Some(&functions) = self.storage.keys.get(&ty) {
            return Ok(functions);
        }
        let repr = self.layouts.repr(ty);
        let equal = self.equal_function(ty, span);
        let hash = self.hash_function(ty, span);

        let equal_signature = self
            .module
            .signature(&[ValType::I32, ValType::I32], &[ValType::I32]);
        let equal_wrapper = self.module.declare_function(equal_signature);
        let mut code = Code::default();
        let mut sink = code.sink();
        load_slot(&mut sink, repr, 0);
        load_slot(&mut sink, repr, 1);
        sink.call(equal).end();
        self.module
            .define_function(equal_wrapper, code.finish(Vec::new()))?;

        let hash_signature = self.module.signature(&[ValType::I32], &[ValType::I64]);
        let hash_wrapper = self.module.declare_function(hash_signature);
        let mut code = Code::default();
        let mut sink = code.sink();
        load_slot(&mut sink, repr, 0);
        sink.i64_const(HASH_SEED).call(hash).end();
        self.module
            .define_function(hash_wrapper, code.finish(Vec::new()))?;

        let functions = KeyFunctions {
            equal_slot: self.module.add_table_entry(equal_wrapper),
            hash_slot: self.module.add_table_entry(hash_wrapper),
        };
        self.storage.keys.insert(ty, functions);
        Ok(functions)
    }
}
