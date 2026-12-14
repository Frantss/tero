mod tasks;
use std::collections::{HashMap, HashSet};

use tero_abi::{HANDLER_EVIDENCE_OFFSET, HostImport, Stream, VIEW_MAX_LEN, offset};
use tero_core::{
    Call, CapabilityId, EvidenceRef, FunctionId, HandlerId, HandlerKind, OperationSig, TypeId,
    TypeKind, With,
};
use tero_library::HostCapability;
use wasm_encoder::ValType;

use crate::EmitError;
use crate::failures::{Cleanup, Scope};
use crate::function::{Code, FunctionEmitter, Size};
use crate::layout::{Repr, Shape};
use crate::program::{Emitter, memory_argument};

const HANDLER_RECORD_SIZE: usize = 8;
const HANDLER_RECORD_ALIGN: u32 = 4;
const NEWLINE: &str = "\n";

#[derive(Default)]
pub(crate) struct HostState {
    clock_site: Option<u32>,
    pub native_tasks: bool,
    deadlines: bool,
    pub waiting: HashSet<(CapabilityId, u32)>,
    records: HashMap<HandlerId, u32>,
    tables: HashMap<CapabilityId, u32>,
    defined: HashMap<HandlerId, u32>,
    pub patches: Vec<(u32, u32)>,
}

impl HostState {
    pub fn new(program: &tero_core::Program) -> Self {
        let mut state = Self::default();
        for handler in &program.handlers {
            if let HandlerKind::Host(host @ (HostCapability::Clock | HostCapability::Tasks)) =
                &handler.kind
            {
                state.native_tasks |= *host == HostCapability::Tasks;
                for (i, op) in program.capabilities[handler.capability.0 as usize]
                    .operations
                    .iter()
                    .enumerate()
                {
                    if tero_core::host_operation_waits(*host, &op.name) {
                        state.waiting.insert((handler.capability, i as u32));
                    }
                }
            }
            if let HandlerKind::Defined { operations, .. } = &handler.kind {
                for (i, &target) in operations.iter().enumerate() {
                    if program.function(target).suspends {
                        state.waiting.insert((handler.capability, i as u32));
                    }
                }
            }
        }
        state.deadlines = state.native_tasks
            && program.capabilities.iter().any(|cap| {
                cap.host == Some(HostCapability::Tasks)
                    && cap.operations.iter().any(|op| op.name == "within")
            });
        if state.deadlines
            || program
                .machines
                .iter()
                .any(|m| m.states.iter().any(|s| !s.timers.is_empty()))
        {
            for (id, cap) in program.capabilities.iter().enumerate() {
                if cap.host == Some(HostCapability::Clock)
                    && let Some(slot) = cap.operations.iter().position(|op| op.name == "wait")
                {
                    state.waiting.insert((CapabilityId(id as u32), slot as u32));
                }
            }
        }
        state
    }
}

impl Emitter<'_> {
    pub(crate) fn host_record(&mut self, handler: HandlerId) -> Result<u32, EmitError> {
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
        if !matches!(
            host,
            HostCapability::Console | HostCapability::Clock | HostCapability::Tasks
        ) {
            return Err(EmitError::NotImplemented {
                feature: "host handlers other than Console, Clock and Tasks",
                span: Some(definition.span),
            });
        }
        let first_slot = self.host_operations(*host, definition.capability, definition.span)?;
        let record = self
            .module
            .add_static(&[0; HANDLER_RECORD_SIZE], HANDLER_RECORD_ALIGN);
        self.host.patches.push((record, first_slot));
        self.host.records.insert(handler, record);
        Ok(record)
    }

    fn host_operations(
        &mut self,
        host: HostCapability,
        capability: CapabilityId,
        span: tero_base::Span,
    ) -> Result<u32, EmitError> {
        if let Some(&first) = self.host.tables.get(&capability) {
            return Ok(first);
        }
        let program = self.program;
        let mut operations = Vec::new();
        for (i, signature) in program.capabilities[capability.0 as usize]
            .operations
            .iter()
            .enumerate()
        {
            let wait = matches!(host, HostCapability::Clock | HostCapability::Tasks)
                && tero_core::host_operation_waits(host, &signature.name);
            let function = if host == HostCapability::Clock {
                self.clock_operation(signature, wait)?
            } else if host == HostCapability::Tasks {
                self.task_operation(signature, span)?
            } else {
                self.console_operation(signature, span)?
            };
            operations.push((i, signature, function, wait));
        }
        let first = self.module.table_len();
        for (i, signature, function, wait) in operations {
            self.operation_slot(capability, i, signature, function, wait)?;
        }
        self.clock_deadline_slot(capability, false, span)?;
        self.host.tables.insert(capability, first);
        Ok(first)
    }

    pub(crate) fn clock_site(&mut self) -> u32 {
        *self.host.clock_site.get_or_insert_with(|| {
            self.module.add_global(
                ValType::I32,
                true,
                &wasm_encoder::ConstExpr::i32_const(tero_abi::NO_SITE),
            )
        })
    }

    fn clock_operation(&mut self, signature: &OperationSig, wait: bool) -> Result<u32, EmitError> {
        use tero_abi::{RuntimeImport, TimeOp, status};
        let mut code = Code::default();
        let mut sink = code.sink();
        let site = self.clock_site();
        let ty = if wait {
            let mut params = self.operation_params(signature);
            params.extend([ValType::I32; 2]);
            let start = self.module.import_runtime(RuntimeImport::Wait)?;
            let stop = self.module.import_host(HostImport::Undecided)?;
            let rule = self.module.link.rule(tero_rules::host::clock::NOT_POSITIVE);
            sink.local_get(1)
                .global_get(site)
                .call(start)
                .i32_eqz()
                .if_(wasm_encoder::BlockType::Empty)
                .i32_const(rule)
                .global_get(site)
                .call(stop)
                .unreachable()
                .end()
                .i32_const(status::PENDING)
                .end();
            self.module.signature(&params, &[ValType::I32])
        } else {
            let op = match signature.name.as_str() {
                "instant" => TimeOp::ClockInstant,
                "date_time" => TimeOp::ClockDateTime,
                "zoned_date_time" => TimeOp::ClockZonedDateTime,
                "date" => TimeOp::ClockDate,
                "time" => TimeOp::ClockTime,
                _ => {
                    return Err(EmitError::Internal(format!(
                        "unknown Clock operation {}",
                        signature.name
                    )));
                }
            };
            let now = self.module.import_host(HostImport::WallNow)?;
            let time = self.module.import_runtime(RuntimeImport::Time)?;
            self.sync_out(&mut sink);
            sink.i32_const(op as i32).call(now);
            if op == TimeOp::ClockInstant {
                sink.i64_const(0);
            } else {
                sink.local_get(1).i64_extend_i32_u();
            }
            sink.i32_const(0).global_get(site).call(time);
            self.sync_in(&mut sink);
            sink.end();
            self.operation_type(signature)?
        };
        let entry = self.module.declare_function(ty);
        self.module
            .define_function(entry, code.finish(Vec::new()))?;
        Ok(entry)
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
        let params = self.operation_params(signature);
        let mut results = Vec::new();
        if !signature.fails.is_empty() {
            results.push(ValType::I32);
        }
        results.extend_from_slice(self.layouts.repr(signature.result).wasm());
        Ok(self.module.signature(&params, &results))
    }

    pub(crate) fn defined_operations(&mut self, handler: HandlerId) -> Result<u32, EmitError> {
        if let Some(&first) = self.host.defined.get(&handler) {
            return Ok(first);
        }
        let program = self.program;
        let definition = program.handler(handler);
        let HandlerKind::Defined { operations, .. } = &definition.kind else {
            return Err(EmitError::Internal(format!(
                "handler {} is not defined in Tero",
                definition.name
            )));
        };
        let signatures = &program.capabilities[definition.capability.0 as usize].operations;
        if signatures.len() != operations.len() {
            return Err(EmitError::Internal(format!(
                "handler {} implements {} of {} operations",
                definition.name,
                operations.len(),
                signatures.len()
            )));
        }
        let mut first = None;
        for (i, (signature, function)) in signatures.iter().zip(operations).enumerate() {
            let wrapper = self.operation_wrapper(signature, *function)?;
            let slot = self.operation_slot(
                definition.capability,
                i,
                signature,
                wrapper,
                program.function(*function).suspends,
            )?;
            first.get_or_insert(slot);
        }
        let first = first.unwrap_or_else(|| self.module.table_len());
        self.clock_deadline_slot(definition.capability, true, definition.span)?;
        self.host.defined.insert(handler, first);
        Ok(first)
    }

    fn operation_slot(
        &mut self,
        capability: CapabilityId,
        index: usize,
        signature: &OperationSig,
        entry: u32,
        suspends: bool,
    ) -> Result<u32, EmitError> {
        let target = if !suspends && self.host.waiting.contains(&(capability, index as u32)) {
            self.async_adapter(
                entry,
                self.operation_params(signature),
                self.layouts.repr(signature.result),
                !signature.fails.is_empty(),
            )?
        } else {
            entry
        };
        Ok(self.module.add_table_entry(target))
    }

    fn operation_wrapper(
        &mut self,
        signature: &OperationSig,
        function: FunctionId,
    ) -> Result<u32, EmitError> {
        let program = self.program;
        let target = program.function(function);
        let type_index = if target.suspends {
            let mut params = self.operation_params(signature);
            params.extend([ValType::I32; 2]);
            self.module.signature(&params, &[ValType::I32])
        } else {
            self.operation_type(signature)?
        };
        let index = self.module.declare_function(type_index);
        let environment = target
            .params
            .first()
            .map(|param| self.layouts.repr(target.locals[param.0 as usize].ty))
            .ok_or_else(|| {
                EmitError::Internal(format!("operation {} has no environment", target.name))
            })?;
        let given: u32 = 1
            + signature
                .params
                .iter()
                .map(|&param| self.layouts.repr(param).wasm().len() as u32)
                .sum::<u32>()
            + signature.implicit_evidence.len() as u32;
        let entry = self.functions[function.0 as usize].entry;
        let mut code = Code::default();
        let mut sink = code.sink();
        if environment == Repr::Pointer {
            sink.local_get(0)
                .i32_load(memory_argument(offset::HANDLER_ENVIRONMENT, 2));
        }
        for local in 1..given - signature.implicit_evidence.len() as u32 {
            sink.local_get(local);
        }
        for position in 0..target.evidence.len() as u32 {
            sink.local_get(0)
                .i32_load(memory_argument(HANDLER_EVIDENCE_OFFSET + 4 * position, 2));
        }
        if target.suspends {
            sink.local_get(given).local_get(given + 1);
        }
        sink.return_call(entry).end();
        self.module
            .define_function(index, code.finish(Vec::new()))?;
        Ok(index)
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
        let program = self.emitter.program;
        match &program.handler(with.handler).kind {
            HandlerKind::Host(_) => {}
            HandlerKind::Defined {
                setup,
                environment,
                cleanup,
                ..
            } => return self.defined_with(with, *setup, *environment, *cleanup),
            HandlerKind::MachineRun(_) => return Err(self.unsupported("machine regions")),
        }
        let record = self.emitter.host_record(with.handler)?;
        let region = self.region_local(with.region);
        self.static_address(record);
        self.ins().local_set(region);
        self.block(&with.body)
    }

    fn defined_with(
        &mut self,
        with: &With,
        setup: FunctionId,
        environment: TypeId,
        cleanup: Option<FunctionId>,
    ) -> Result<Option<Repr>, EmitError> {
        let program = self.emitter.program;
        let site = self.emitter.site(with.span);
        for arg in &with.args {
            self.operand(arg)?;
        }
        self.push_evidence(&with.evidence)?;
        let setup_entry = self.emitter.functions[setup.0 as usize].entry;
        self.ins().call(setup_entry);
        let environment_repr = self.emitter.layouts.repr(environment);
        if !program.function(setup).fails.is_empty() {
            self.route_failures(&with.setup_failure, environment_repr)?;
        }
        let environment_locals = self.keep_values(environment_repr);

        let first_slot = self.emitter.defined_operations(with.handler)?;
        let evidence_locals = with
            .evidence
            .iter()
            .map(|&reference| self.evidence_local(reference))
            .collect::<Result<Vec<u32>, EmitError>>()?;
        let size = HANDLER_EVIDENCE_OFFSET + 4 * evidence_locals.len() as u32;
        let record = self.allocate(Size::Constant(size.next_multiple_of(8)), site)?;
        self.ins()
            .local_get(record)
            .global_get(crate::LINK_GLOBAL_TABLE_BASE)
            .i32_const(first_slot as i32)
            .i32_add()
            .i32_store(memory_argument(offset::HANDLER_OPERATIONS, 2))
            .local_get(record);
        match environment_locals.first() {
            Some(&local) if environment_repr == Repr::Pointer => self.ins().local_get(local),
            _ => self.ins().i32_const(0),
        };
        self.ins()
            .i32_store(memory_argument(offset::HANDLER_ENVIRONMENT, 2));
        for (position, &local) in evidence_locals.iter().enumerate() {
            self.ins()
                .local_get(record)
                .local_get(local)
                .i32_store(memory_argument(
                    HANDLER_EVIDENCE_OFFSET + 4 * position as u32,
                    2,
                ));
        }
        let region = self.region_local(with.region);
        self.ins().local_get(record).local_set(region);

        let cleanup = cleanup.map(|function| Cleanup {
            function: self.emitter.functions[function.0 as usize].entry,
            environment: environment_locals,
            evidence: evidence_locals,
        });
        if let Some(cleanup) = &cleanup {
            self.failures.push(Scope::With(cleanup.clone()));
        }
        let produced = self.block(&with.body);
        if cleanup.is_some() {
            self.failures.pop();
        }
        let produced = produced?;
        if let (Some(repr), Some(cleanup)) = (produced, &cleanup) {
            let values = self.keep_values(repr);
            self.run_cleanup(cleanup);
            self.restore_values(&values);
        }
        Ok(produced)
    }

    pub(crate) fn set_clock_site(&mut self, capability: CapabilityId, call: &Call) {
        if matches!(
            self.emitter.program.capabilities[capability.0 as usize].host,
            Some(HostCapability::Clock | HostCapability::Tasks)
        ) {
            let site = self.emitter.site(call.span);
            let global = self.emitter.clock_site();
            self.ins().i32_const(site).global_set(global);
        }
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
        self.set_clock_site(capability, call);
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
