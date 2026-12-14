use std::collections::HashMap;

use tero_abi::{HostImport, Stream, VIEW_MAX_LEN, offset};
use tero_core::{
    Call, CapabilityId, EvidenceRef, HandlerId, HandlerKind, OperationSig, TypeKind, With,
};
use tero_library::HostCapability;
use wasm_encoder::ValType;

use crate::EmitError;
use crate::function::{Code, FunctionEmitter};
use crate::layout::{Repr, Shape};
use crate::program::{Emitter, memory_argument};

const HANDLER_RECORD_SIZE: usize = 8;
const HANDLER_RECORD_ALIGN: u32 = 4;
const NEWLINE: &str = "\n";

#[derive(Default)]
pub(crate) struct HostState {
    records: HashMap<HandlerId, u32>,
    tables: HashMap<CapabilityId, u32>,
    pub patches: Vec<(u32, u32)>,
}

impl Emitter<'_> {
    fn host_record(&mut self, handler: HandlerId) -> Result<u32, EmitError> {
        if let Some(&record) = self.host.records.get(&handler) {
            return Ok(record);
        }
        let definition = self.program.handler(handler);
        let HandlerKind::Host(host) = &definition.kind else {
            return Err(EmitError::Internal(format!(
                "handler {} is not a host handler",
                definition.name
            )));
        };
        if *host != HostCapability::Console {
            return Err(EmitError::NotImplemented {
                feature: "host handlers other than Console",
                span: Some(definition.span),
            });
        }
        let first_slot = self.console_operations(definition.capability, definition.span)?;
        let record = self
            .module
            .add_static(&[0; HANDLER_RECORD_SIZE], HANDLER_RECORD_ALIGN);
        self.host.patches.push((record, first_slot));
        self.host.records.insert(handler, record);
        Ok(record)
    }

    fn console_operations(
        &mut self,
        capability: CapabilityId,
        span: tero_base::Span,
    ) -> Result<u32, EmitError> {
        if let Some(&first) = self.host.tables.get(&capability) {
            return Ok(first);
        }
        let program = self.program;
        let mut first = None;
        for signature in &program.capabilities[capability.0 as usize].operations {
            let function = self.console_operation(signature, span)?;
            let slot = self.module.add_table_entry(function);
            first.get_or_insert(slot);
        }
        let first = first.unwrap_or_else(|| self.module.table_len());
        self.host.tables.insert(capability, first);
        Ok(first)
    }

    fn console_operation(
        &mut self,
        signature: &OperationSig,
        span: tero_base::Span,
    ) -> Result<u32, EmitError> {
        match signature.name.as_str() {
            "print" => self.console_write(signature, Stream::Stdout, true),
            "write" => self.console_write(signature, Stream::Stdout, false),
            "print_error" => self.console_write(signature, Stream::Stderr, true),
            "write_error" => self.console_write(signature, Stream::Stderr, false),
            "read_line" => self.console_read_line(signature),
            _ => Err(EmitError::NotImplemented {
                feature: "a Console operation the backend does not know",
                span: Some(span),
            }),
        }
    }

    pub fn operation_type(&mut self, signature: &OperationSig) -> Result<u32, EmitError> {
        let mut params = vec![ValType::I32];
        for &param in &signature.params {
            params.extend_from_slice(self.layouts.repr(param).wasm());
        }
        params.extend(signature.implicit_evidence.iter().map(|_| ValType::I32));
        let mut results = Vec::new();
        if !signature.fails.is_empty() {
            results.push(ValType::I32);
        }
        results.extend_from_slice(self.layouts.repr(signature.result).wasm());
        Ok(self.module.signature(&params, &results))
    }

    fn console_write(
        &mut self,
        signature: &OperationSig,
        stream: Stream,
        newline: bool,
    ) -> Result<u32, EmitError> {
        let takes_text = signature.params.len() == 1
            && self.layouts.get(signature.params[0]).shape == Shape::String
            && self.layouts.repr(signature.result) == Repr::Empty
            && signature.implicit_evidence.is_empty();
        if !takes_text {
            return Err(EmitError::Internal(format!(
                "Console.{} does not take one String and give Unit",
                signature.name
            )));
        }
        let write = self.module.import_host(HostImport::Write)?;
        let newline_address = self.literal(NEWLINE);
        let type_index = self.operation_type(signature)?;
        let index = self.module.declare_function(type_index);
        let mut code = Code::default();
        let mut sink = code.sink();
        sink.i32_const(stream as i32)
            .local_get(1)
            .i32_wrap_i64()
            .local_get(1)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64()
            .i32_const(VIEW_MAX_LEN as i32)
            .i32_and()
            .call(write);
        if newline {
            sink.i32_const(stream as i32)
                .global_get(crate::LINK_GLOBAL_STATIC_BASE)
                .i32_const(newline_address as i32)
                .i32_add()
                .i32_const(NEWLINE.len() as i32)
                .call(write);
        }
        sink.end();
        self.module
            .define_function(index, code.finish(Vec::new()))?;
        Ok(index)
    }

    fn console_read_line(&mut self, signature: &OperationSig) -> Result<u32, EmitError> {
        let none = match &self.program.type_def(signature.result).kind {
            TypeKind::Sum { variants } => variants
                .iter()
                .position(|variant| variant.name == "None" && variant.fields.is_empty()),
            _ => None,
        };
        let (Some(none), true) = (none, signature.params.is_empty()) else {
            return Err(EmitError::Internal(
                "Console.read_line does not give an Option".to_string(),
            ));
        };
        let none_block = self
            .static_variant(signature.result, none as u32, &[])?
            .ok_or_else(|| EmitError::Internal("None has no fields".to_string()))?;
        let type_index = self.operation_type(signature)?;
        let index = self.module.declare_function(type_index);
        let mut code = Code::default();
        code.sink()
            .global_get(crate::LINK_GLOBAL_STATIC_BASE)
            .i32_const(none_block as i32)
            .i32_add()
            .end();
        self.module
            .define_function(index, code.finish(Vec::new()))?;
        Ok(index)
    }
}

impl FunctionEmitter<'_, '_> {
    pub(crate) fn with(&mut self, with: &With) -> Result<Option<Repr>, EmitError> {
        if with.suspends {
            return Err(self.unsupported("with regions that suspend"));
        }
        let program = self.emitter.program;
        match &program.handler(with.handler).kind {
            HandlerKind::Host(_) => {}
            HandlerKind::Defined { .. } => {
                return Err(self.unsupported("handlers defined in Tero"));
            }
            HandlerKind::MachineRun(_) => return Err(self.unsupported("machine regions")),
        }
        let record = self.emitter.host_record(with.handler)?;
        let region = self.region_local(with.region);
        self.static_address(record);
        self.ins().local_set(region);
        self.block(&with.body)
    }

    pub(crate) fn operation_call(
        &mut self,
        call: &Call,
        capability: CapabilityId,
        operation: u32,
        handler: EvidenceRef,
    ) -> Result<Option<Repr>, EmitError> {
        let program = self.emitter.program;
        let signature = program.capabilities[capability.0 as usize]
            .operations
            .get(operation as usize)
            .ok_or_else(|| {
                EmitError::Internal(format!(
                    "operation {operation} of capability {} does not exist",
                    capability.0
                ))
            })?;
        let record = self.evidence_local(handler)?;
        let type_index = self.emitter.operation_type(signature)?;
        self.ins().local_get(record);
        for arg in &call.args {
            self.operand(arg)?;
        }
        self.push_evidence(&call.evidence)?;
        self.ins()
            .local_get(record)
            .i32_load(memory_argument(offset::HANDLER_OPERATIONS, 2))
            .i32_const(operation as i32)
            .i32_add()
            .call_indirect(0, type_index);
        let repr = self.emitter.layouts.repr(signature.result);
        if !signature.fails.is_empty() {
            self.route_failures(&call.on_failure, repr)?;
        }
        Ok(Some(repr))
    }
}
