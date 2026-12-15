use std::collections::{HashMap, HashSet};
use std::mem::offset_of;

use tero_abi::{
    ABI_VERSION, HostImport, InitArgs, RuntimeImport, STORAGE_HEADER_SIZE, Stream, VIEW_MAX_LEN,
    export, offset, status,
};
use tero_base::{SourceMap, Span};
use tero_core::{Function, FunctionId, FunctionKind, Literal, Operand, Program, TypeId, TypeKind};
use wasm_encoder::{BlockType, ConstExpr, MemArg, MemArgTarget, ValType};

use crate::EmitError;
use crate::closures::Closures;
use crate::function::{self, Code};
use crate::handlers::HostState;
use crate::intrinsics::StorageState;
use crate::layout::{Layouts, Repr, Shape};
use crate::link::Site;
use crate::module::{LINK_GLOBAL_STATIC_BASE, LINK_GLOBAL_TABLE_BASE, ModuleBuilder};
use crate::typefns::TypeFns;

#[derive(Clone, Copy)]
pub(crate) struct Globals {
    pub mapper_floor: u32,
    pub pool: u32,
    pub sp: u32,
    pub limit: u32,
    pub base: u32,
    pub registers: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct FunctionEntry {
    pub entry: u32,
    pub inner: Option<u32>,
}

pub(crate) struct Emitter<'p> {
    pub mutation: Option<crate::Mutation>,
    pub program: &'p Program,
    pub sources: &'p SourceMap,
    pub layouts: Layouts,
    pub module: ModuleBuilder,
    pub globals: Globals,
    pub functions: Vec<FunctionEntry>,
    pub has_suspension: bool,
    failing_groups: HashSet<u32>,
    #[cfg(feature = "probes")]
    pub state_steps: Option<u32>,
    pub machine_tables: HashMap<tero_core::MachineId, u32>,
    pub snapshot_tables: HashMap<tero_core::MachineId, u32>,
    pub host: HostState,
    pub closures: Closures,
    pub typefns: TypeFns,
    pub storage: StorageState,
    literals: HashMap<String, u32>,
    time_blocks: HashMap<Vec<u8>, u32>,
    pub constants: crate::constants::ConstantState,
    variant_blocks: HashMap<(TypeId, Vec<u8>), u32>,
    sites: HashMap<Span, i32>,
}

pub(crate) fn memory_argument(offset: u32, align: u32) -> MemArg {
    MemArg {
        offset: u64::from(offset),
        align,
        target: MemArgTarget::Memory(0),
        ordering: None,
    }
}

pub fn emit(program: &Program, sources: &SourceMap) -> Result<Vec<u8>, EmitError> {
    compile(program, sources, None)
}

pub fn emit_with_mutation(
    program: &Program,
    sources: &SourceMap,
    mutation: crate::Mutation,
) -> Result<Vec<u8>, EmitError> {
    compile(program, sources, Some(mutation))
}

fn compile(
    program: &Program,
    sources: &SourceMap,
    mutation: Option<crate::Mutation>,
) -> Result<Vec<u8>, EmitError> {
    check_program(program)?;
    if !program.tests.is_empty() || !program.suites.is_empty() {
        return Err(EmitError::NotImplemented {
            feature: "[host.test.run] running tests",
            span: program.tests.first().map(|test| test.span),
        });
    }
    if crate::missing_machine_wait(program) {
        return Err(EmitError::NotImplemented {
            feature: "[machines.after.clock] Clock.wait was omitted from Core",
            span: program
                .machines
                .iter()
                .flat_map(|m| &m.states)
                .flat_map(|s| &s.timers)
                .next()
                .map(|t| program.function(t.duration).span),
        });
    }
    let discovered = Emitter::build(program, sources, mutation, ModuleBuilder::discovering())?
        .module
        .into_discovered();
    Emitter::build(
        program,
        sources,
        mutation,
        ModuleBuilder::with_imports(&discovered)?,
    )?
    .module
    .finish()
}

fn check_program(program: &Program) -> Result<(), EmitError> {
    tero_core::validate(program).map_err(EmitError::Internal)
}

impl<'p> Emitter<'p> {
    fn build(
        program: &'p Program,
        sources: &'p SourceMap,
        mutation: Option<crate::Mutation>,
        mut module: ModuleBuilder,
    ) -> Result<Emitter<'p>, EmitError> {
        let mutable_zero = ConstExpr::i32_const(0);
        let globals = Globals {
            mapper_floor: module.add_global(ValType::I32, true, &mutable_zero),
            pool: module.add_global(ValType::I32, true, &mutable_zero),
            sp: module.add_global(ValType::I32, true, &mutable_zero),
            limit: module.add_global(ValType::I32, true, &mutable_zero),
            base: module.add_global(ValType::I32, true, &mutable_zero),
            registers: module.add_global(ValType::I32, true, &mutable_zero),
        };
        let mut emitter = Emitter {
            mutation,
            program,
            sources,
            layouts: Layouts::compute(program),
            #[cfg(feature = "probes")]
            state_steps: program
                .functions
                .iter()
                .any(|f| f.name == "probe_state_steps")
                .then(|| module.add_global(ValType::I32, true, &mutable_zero)),
            module,
            globals,
            functions: Vec::new(),
            has_suspension: program.functions.iter().any(|f| f.suspends),
            machine_tables: HashMap::new(),
            snapshot_tables: HashMap::new(),
            host: HostState::new(program),
            failing_groups: program
                .functions
                .iter()
                .filter(|f| !f.fails.is_empty())
                .filter_map(|f| f.tail_group)
                .collect(),
            closures: Closures::default(),
            typefns: TypeFns::default(),
            storage: StorageState::default(),
            literals: HashMap::new(),
            time_blocks: HashMap::new(),
            constants: crate::constants::ConstantState::default(),
            variant_blocks: HashMap::new(),
            sites: HashMap::new(),
        };
        let init_args = emitter
            .module
            .add_static(&[0; size_of::<InitArgs>()], align_of::<InitArgs>() as u32);
        emitter.declare_functions()?;
        for index in 0..program.functions.len() {
            function::emit_function(&mut emitter, FunctionId(index as u32))?;
        }
        emitter.index_shared_keys()?;
        emitter.emit_pending_typefns()?;
        emitter.emit_shell(init_args)?;
        Ok(emitter)
    }

    fn declare_functions(&mut self) -> Result<(), EmitError> {
        for function in &self.program.functions {
            let (mut params, mut results) = self.function_signature(function);
            if function.suspends {
                params.extend([ValType::I32; 2]);
                results = vec![ValType::I32];
            }
            let entry_type = self.module.signature(&params, &results);
            let entry = self.module.declare_function(entry_type);
            let inner = if function.tail_group.is_some() {
                let mut inner_params = params;
                inner_params.push(ValType::I32);
                let inner_results = if function.suspends {
                    vec![ValType::I32]
                } else {
                    self.inner_results(function)
                };
                let inner_type = self.module.signature(&inner_params, &inner_results);
                Some(self.module.declare_function(inner_type))
            } else {
                None
            };
            self.functions.push(FunctionEntry { entry, inner });
        }
        Ok(())
    }

    pub fn group_status(&self, function: &Function) -> bool {
        !function.fails.is_empty()
            || function
                .tail_group
                .is_some_and(|g| self.failing_groups.contains(&g))
    }

    pub fn inner_results(&self, function: &Function) -> Vec<ValType> {
        let mut results = Vec::new();
        if self.group_status(function) {
            results.push(ValType::I32);
        }
        results.extend_from_slice(self.layouts.repr(function.result).wasm());
        results
    }

    pub fn function_signature(&self, function: &Function) -> (Vec<ValType>, Vec<ValType>) {
        let mut params = Vec::new();
        let closure = function.kind == FunctionKind::FunctionValue;
        if closure {
            params.push(ValType::I32);
        }
        for &param in &function.params {
            let ty = function.locals[param.0 as usize].ty;
            params.extend_from_slice(self.layouts.repr(ty).wasm());
        }
        if !closure {
            params.extend(function.evidence.iter().map(|_| ValType::I32));
        }
        let mut results = Vec::new();
        if !function.fails.is_empty() {
            results.push(ValType::I32);
        }
        results.extend_from_slice(self.layouts.repr(function.result).wasm());
        (params, results)
    }

    pub fn block_type(&mut self, results: &[ValType]) -> BlockType {
        match results {
            [] => BlockType::Empty,
            [single] => BlockType::Result(*single),
            _ => BlockType::FunctionType(self.module.signature(&[], results)),
        }
    }

    pub fn site(&mut self, span: Span) -> i32 {
        if let Some(&site) = self.sites.get(&span) {
            return site;
        }
        let files = self.sources.files();
        let site = match files.get(span.file.0 as usize) {
            Some(file)
                if span.start as usize <= file.text.len()
                    && file.text.is_char_boundary(span.start as usize) =>
            {
                self.module.link.site(Site::of(span, self.sources))
            }
            _ => tero_abi::NO_SITE,
        };
        self.sites.insert(span, site);
        site
    }

    pub fn time_template(&mut self, bytes: &[u8]) -> u32 {
        if let Some(&address) = self.time_blocks.get(bytes) {
            return address;
        }
        let address = self.module.add_static(bytes, 8);
        self.time_blocks.insert(bytes.to_vec(), address);
        address
    }

    pub fn literal(&mut self, text: &str) -> u32 {
        if let Some(&address) = self.literals.get(text) {
            return address;
        }
        let length = text.len() as u32;
        let mut storage = Vec::with_capacity(STORAGE_HEADER_SIZE as usize + text.len());
        storage.extend_from_slice(&length.to_le_bytes());
        storage.extend_from_slice(&length.to_le_bytes());
        storage.extend_from_slice(text.as_bytes());
        let start = self.module.add_static(&storage, STORAGE_HEADER_SIZE);
        let address = start + STORAGE_HEADER_SIZE;
        self.literals.insert(text.to_string(), address);
        address
    }

    pub fn static_variant(
        &mut self,
        ty: TypeId,
        variant: u32,
        fields: &[Operand],
    ) -> Result<Option<u32>, EmitError> {
        let Shape::Sum { variants } = &self.layouts.get(ty).shape else {
            return Err(EmitError::Internal(format!(
                "type {} is not a sum type",
                ty.0
            )));
        };
        let layout = variants.get(variant as usize).ok_or_else(|| {
            EmitError::Internal(format!("variant {variant} of type {} is missing", ty.0))
        })?;
        if layout.fields.len() != fields.len() {
            return Err(EmitError::Internal(format!(
                "variant {variant} of type {} takes {} fields, not {}",
                ty.0,
                layout.fields.len(),
                fields.len()
            )));
        }
        let mut bytes = vec![0u8; layout.size as usize];
        bytes[..4].copy_from_slice(&variant.to_le_bytes());
        for (field, operand) in layout.fields.iter().zip(fields) {
            let at = field.offset as usize;
            match (field.repr, operand) {
                (Repr::Bool, Operand::Literal(Literal::Bool(value))) => {
                    bytes[at] = u8::from(*value)
                }
                (Repr::Int, Operand::Literal(Literal::Int(value))) => {
                    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
                }
                (Repr::Float, Operand::Literal(Literal::Float(value))) => {
                    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
                }
                _ => return Ok(None),
            }
        }
        let align = layout.align;
        let key = (ty, bytes);
        if let Some(&address) = self.variant_blocks.get(&key) {
            return Ok(Some(address));
        }
        let address = self.module.add_static(&key.1, align);
        self.variant_blocks.insert(key, address);
        Ok(Some(address))
    }

    pub fn sync_out(&self, sink: &mut wasm_encoder::InstructionSink<'_>) {
        let globals = self.globals;
        for (global, field) in [
            (globals.sp, offset::REGISTERS_SP),
            (globals.limit, offset::REGISTERS_LIMIT),
            (globals.base, offset::REGISTERS_BASE),
        ] {
            sink.global_get(globals.registers)
                .global_get(global)
                .i32_store(memory_argument(field, 2));
        }
    }

    pub fn sync_in(&self, sink: &mut wasm_encoder::InstructionSink<'_>) {
        let globals = self.globals;
        for (global, field) in [
            (globals.sp, offset::REGISTERS_SP),
            (globals.limit, offset::REGISTERS_LIMIT),
            (globals.base, offset::REGISTERS_BASE),
        ] {
            sink.global_get(globals.registers)
                .i32_load(memory_argument(field, 2))
                .global_set(global);
        }
    }

    fn emit_shell(&mut self, init_args: u32) -> Result<(), EmitError> {
        let main_task = self.emit_main_task()?;
        self.emit_pending_typefns()?;
        let main_slot = self.module.add_table_entry(main_task);

        let run_type = self.module.signature(&[ValType::I32], &[ValType::I32]);
        let status_type = self.module.signature(&[], &[ValType::I32]);

        let run_import = self.module.import_runtime(RuntimeImport::Run)?;
        let run = self.module.declare_function(run_type);
        let mut code = Code::default();
        code.sink().local_get(0).return_call(run_import).end();
        self.module.define_function(run, code.finish(Vec::new()))?;

        let exit_import = self.module.import_runtime(RuntimeImport::ExitCode)?;
        let exit_code = self.module.declare_function(status_type);
        let mut code = Code::default();
        code.sink().return_call(exit_import).end();
        self.module
            .define_function(exit_code, code.finish(Vec::new()))?;

        let init = self.emit_init(init_args, main_slot)?;
        self.module.export_function(export::INIT, init);
        self.module.export_function(export::RUN, run);
        self.module.export_function(export::EXIT_CODE, exit_code);
        if self.has_suspension {
            for (name, import) in [
                (export::NEXT_DEADLINE, RuntimeImport::NextDeadline),
                (export::OP_BUFFER, RuntimeImport::OpBuffer),
                (export::OP_COMPLETE, RuntimeImport::OpComplete),
            ] {
                let entry = self.module.import_runtime(import)?;
                self.module.export_function(name, entry);
            }
        }
        Ok(())
    }

    fn emit_main_task(&mut self) -> Result<u32, EmitError> {
        let program = self.program;
        let main = program.function(program.entry);
        let exit_code = self.exit_code_layout(main)?;
        let main_entry = self.functions[program.entry.0 as usize].entry;
        let set_exit = self.module.import_runtime(RuntimeImport::SetExit)?;
        let defect = self.module.import_host(HostImport::Defect)?;
        let rule = self.module.link.rule(tero_rules::host::entry::EXIT_CODE);
        let site = self.site(main.span);

        let status_type = self.module.signature(&[], &[ValType::I32]);
        let index = self.module.declare_function(status_type);
        let mut code = Code::default();
        let mut sink = code.sink();
        self.sync_in(&mut sink);
        if main.suspends {
            self.start_or_resume(&mut sink, main_entry)?;
        } else {
            sink.call(main_entry).local_set(0);
        }
        if !main.fails.is_empty() {
            sink.local_set(2).local_get(2).if_(BlockType::Empty);
            self.emit_main_failure_report(&mut sink, main)?;
            sink.else_();
        }
        sink.local_get(0)
            .i32_load(memory_argument(0, 2))
            .i32_const(exit_code.success as i32)
            .i32_eq()
            .if_(BlockType::Empty)
            .i32_const(0)
            .call(set_exit)
            .else_()
            .local_get(0)
            .i64_load(memory_argument(exit_code.code_offset, 3))
            .local_tee(1)
            .i64_const(1)
            .i64_sub()
            .i64_const(255)
            .i64_ge_u()
            .if_(BlockType::Empty)
            .i32_const(rule)
            .i32_const(site)
            .call(defect)
            .unreachable()
            .end()
            .local_get(1)
            .i32_wrap_i64()
            .call(set_exit)
            .end();
        if !main.fails.is_empty() {
            sink.end();
        }
        self.sync_out(&mut sink);
        sink.i32_const(status::READY).end();
        let mut locals = vec![ValType::I32, ValType::I64, ValType::I32, ValType::I64];
        if main.suspends {
            locals.extend([ValType::I32; 3]);
        }
        let body = code.finish(locals);
        self.module.define_function(index, body)?;
        Ok(index)
    }

    fn emit_main_failure_report(
        &mut self,
        sink: &mut wasm_encoder::InstructionSink<'_>,
        main: &Function,
    ) -> Result<(), EmitError> {
        let write = self.module.import_host(HostImport::Write)?;
        let set_exit = self.module.import_runtime(RuntimeImport::SetExit)?;
        let newline = self.literal("\n");
        let registers = self.globals.registers;
        for (index, &failure) in main.fails.iter().enumerate() {
            let literal = self.literal_text_function(failure, main.span);
            sink.local_get(2)
                .i32_const(status::FAILED_BASE + index as i32)
                .i32_eq()
                .if_(BlockType::Empty)
                .global_get(registers)
                .i32_load(memory_argument(offset::REGISTERS_FAILURE, 2))
                .call(literal)
                .local_set(3)
                .i32_const(Stream::Stderr as i32)
                .local_get(3)
                .i32_wrap_i64()
                .local_get(3)
                .i64_const(32)
                .i64_shr_u()
                .i32_wrap_i64()
                .i32_const(VIEW_MAX_LEN as i32)
                .i32_and()
                .call(write)
                .end();
        }
        sink.i32_const(Stream::Stderr as i32)
            .global_get(LINK_GLOBAL_STATIC_BASE)
            .i32_const(newline as i32)
            .i32_add()
            .i32_const(1)
            .call(write)
            .i32_const(1)
            .call(set_exit);
        Ok(())
    }

    fn exit_code_layout(&self, main: &Function) -> Result<ExitCodeLayout, EmitError> {
        let broken = || EmitError::Internal("main does not return an ExitCode".to_string());
        let ty = self.program.type_def(main.result);
        let TypeKind::Sum { variants } = &ty.kind else {
            return Err(broken());
        };
        let Shape::Sum { variants: layouts } = &self.layouts.get(main.result).shape else {
            return Err(broken());
        };
        let success = variants
            .iter()
            .position(|variant| variant.name == "Success" && variant.fields.is_empty())
            .ok_or_else(broken)?;
        let failure = variants
            .iter()
            .position(|variant| variant.name == "Failure" && variant.fields.len() == 1)
            .ok_or_else(broken)?;
        let code_offset = layouts[failure].fields[0].offset;
        Ok(ExitCodeLayout {
            success: success as u32,
            code_offset,
        })
    }

    fn emit_init(&mut self, init_args: u32, main_slot: u32) -> Result<u32, EmitError> {
        let rt_init = self.module.import_runtime(RuntimeImport::Init)?;
        let relocations = self.relocation_table();
        let static_end = self.module.static_len();
        let table_size = self.module.table_len();
        let globals = self.globals;
        let static_base = LINK_GLOBAL_STATIC_BASE;
        let table_base = LINK_GLOBAL_TABLE_BASE;

        let status_type = self.module.signature(&[], &[ValType::I32]);
        let index = self.module.declare_function(status_type);
        let mut code = Code::default();
        let mut sink = code.sink();
        sink.global_get(static_base)
            .i32_const((static_end + tero_abi::SEGMENT_SIZE - 1) as i32)
            .i32_add()
            .i32_const(-(tero_abi::SEGMENT_SIZE as i32))
            .i32_and()
            .global_set(globals.pool);
        let field = |name: u32| memory_argument(init_args + name, 2);
        sink.global_get(static_base)
            .i32_const(ABI_VERSION as i32)
            .i32_store(field(offset_of!(InitArgs, abi_version) as u32));
        sink.global_get(static_base)
            .global_get(static_base)
            .i32_store(field(offset_of!(InitArgs, static_base) as u32));
        sink.global_get(static_base)
            .global_get(static_base)
            .i32_const(static_end as i32)
            .i32_add()
            .i32_store(field(offset_of!(InitArgs, static_end) as u32));
        sink.global_get(static_base)
            .global_get(table_base)
            .i32_store(field(offset_of!(InitArgs, table_base) as u32));
        sink.global_get(static_base)
            .i32_const(table_size as i32)
            .i32_store(field(offset_of!(InitArgs, table_size) as u32));
        sink.global_get(static_base)
            .global_get(table_base)
            .i32_const(main_slot as i32)
            .i32_add()
            .i32_store(field(offset_of!(InitArgs, main_task) as u32));
        for &(record, first_slot) in &self.host.patches {
            sink.global_get(static_base)
                .global_get(table_base)
                .i32_const(first_slot as i32)
                .i32_add()
                .i32_store(memory_argument(record + offset::HANDLER_OPERATIONS, 2));
        }
        self.emit_closure_patches(&mut sink);
        if let Some((table, count)) = relocations {
            sink.i32_const(0)
                .local_set(1)
                .block(BlockType::Empty)
                .loop_(BlockType::Empty)
                .local_get(1)
                .i32_const(count as i32)
                .i32_ge_u()
                .br_if(1)
                .global_get(static_base)
                .global_get(static_base)
                .i32_const(table as i32)
                .i32_add()
                .local_get(1)
                .i32_const(2)
                .i32_shl()
                .i32_add()
                .i32_load(memory_argument(0, 2))
                .i32_add()
                .local_set(2)
                .local_get(2)
                .local_get(2)
                .i32_load(memory_argument(0, 2))
                .global_get(static_base)
                .i32_add()
                .i32_store(memory_argument(0, 2))
                .local_get(1)
                .i32_const(1)
                .i32_add()
                .local_set(1)
                .br(0)
                .end()
                .end();
        }
        sink.global_get(static_base)
            .i32_const(init_args as i32)
            .i32_add()
            .call(rt_init)
            .local_tee(0)
            .global_set(globals.registers);
        let rehash = if self.constants.rehash.is_empty() {
            None
        } else {
            Some(self.module.import_runtime(RuntimeImport::MapRehash)?)
        };
        for constant in &self.constants.rehash {
            sink.global_get(static_base)
                .i64_extend_i32_u()
                .i64_const(constant.view)
                .i64_add()
                .global_get(static_base)
                .i32_const(constant.kind as i32)
                .i32_add();
            for slot in [
                constant.functions.map(|functions| functions.equal_slot),
                constant.functions.map(|functions| functions.hash_slot),
            ] {
                match slot {
                    Some(slot) => {
                        sink.global_get(table_base).i32_const(slot as i32).i32_add();
                    }
                    None => {
                        sink.i32_const(0);
                    }
                }
            }
            if let Some(rehash) = rehash {
                sink.call(rehash);
            }
        }
        sink.local_get(0).i32_eqz().end();
        let body = code.finish(vec![ValType::I32, ValType::I32, ValType::I32]);
        self.module.define_function(index, body)?;
        Ok(index)
    }
}

struct ExitCodeLayout {
    success: u32,
    code_offset: u32,
}
