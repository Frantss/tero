use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use tero_abi::{HostImport, RuntimeImport, ValKind, module, name};
use wasm_encoder::{
    CodeSection, ConstExpr, CustomSection, DataSection, ElementSection, Elements, EntityType,
    ExportKind, ExportSection, Function, FunctionSection, GlobalSection, GlobalType, ImportSection,
    MemoryType, Module, RefType, TableType, TypeSection, ValType,
};

use crate::EmitError;
use crate::link::LinkInfo;

pub const LINK_GLOBAL_STATIC_BASE: u32 = 0;
pub const LINK_GLOBAL_TABLE_BASE: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportSet {
    host: HashSet<HostImport>,
    runtime: HashSet<RuntimeImport>,
}

pub struct ModuleBuilder {
    types: TypeSection,
    type_indices: HashMap<(Vec<ValType>, Vec<ValType>), u32>,
    imports: ImportSection,
    imported_functions: u32,
    host_imports: HashMap<HostImport, u32>,
    runtime_imports: HashMap<RuntimeImport, u32>,
    functions: FunctionSection,
    bodies: Vec<Option<Function>>,
    globals: GlobalSection,
    global_count: u32,
    exports: ExportSection,
    table_entries: Vec<u32>,
    static_data: Vec<u8>,
    discovered: Option<ImportSet>,
    pub link: LinkInfo,
}

impl Default for ModuleBuilder {
    fn default() -> ModuleBuilder {
        ModuleBuilder::new()
    }
}

impl ModuleBuilder {
    pub fn new() -> ModuleBuilder {
        let mut imports = ImportSection::new();
        imports.import(
            module::MEMORY,
            name::MEMORY,
            EntityType::Memory(MemoryType {
                minimum: 1,
                maximum: None,
                memory64: false,
                shared: false,
                page_size_log2: None,
            }),
        );
        imports.import(
            module::MEMORY,
            name::TABLE,
            EntityType::Table(TableType {
                element_type: RefType::FUNCREF,
                table64: false,
                minimum: 0,
                maximum: None,
                shared: false,
            }),
        );
        for link_global in [name::STATIC_BASE, name::TABLE_BASE] {
            imports.import(
                module::LINK,
                link_global,
                EntityType::Global(GlobalType {
                    val_type: ValType::I32,
                    mutable: false,
                    shared: false,
                }),
            );
        }
        ModuleBuilder {
            types: TypeSection::new(),
            type_indices: HashMap::new(),
            imports,
            imported_functions: 0,
            host_imports: HashMap::new(),
            runtime_imports: HashMap::new(),
            functions: FunctionSection::new(),
            bodies: Vec::new(),
            globals: GlobalSection::new(),
            global_count: 2,
            exports: ExportSection::new(),
            table_entries: Vec::new(),
            static_data: Vec::new(),
            discovered: None,
            link: LinkInfo::default(),
        }
    }

    pub fn discovering() -> ModuleBuilder {
        let mut module = ModuleBuilder::new();
        module.discovered = Some(ImportSet::default());
        module
    }

    pub fn with_imports(imports: &ImportSet) -> Result<ModuleBuilder, EmitError> {
        let mut module = ModuleBuilder::new();
        for import in HostImport::ALL {
            if imports.host.contains(&import) {
                module.import_host(import)?;
            }
        }
        for import in RuntimeImport::ALL {
            if imports.runtime.contains(&import) {
                module.import_runtime(import)?;
            }
        }
        Ok(module)
    }

    pub fn into_discovered(self) -> ImportSet {
        self.discovered.unwrap_or_default()
    }

    pub fn signature(&mut self, params: &[ValType], results: &[ValType]) -> u32 {
        let key = (params.to_vec(), results.to_vec());
        if let Some(&index) = self.type_indices.get(&key) {
            return index;
        }
        let index = self.types.len();
        self.types
            .ty()
            .function(params.iter().copied(), results.iter().copied());
        self.type_indices.insert(key, index);
        index
    }

    pub fn import_host(&mut self, import: HostImport) -> Result<u32, EmitError> {
        if let Some(discovered) = &mut self.discovered {
            discovered.host.insert(import);
            return Ok(0);
        }
        if let Some(&index) = self.host_imports.get(&import) {
            return Ok(index);
        }
        let index = self.import_function(module::HOST, import.spec())?;
        self.host_imports.insert(import, index);
        Ok(index)
    }

    pub fn import_runtime(&mut self, import: RuntimeImport) -> Result<u32, EmitError> {
        if let Some(discovered) = &mut self.discovered {
            discovered.runtime.insert(import);
            return Ok(0);
        }
        if let Some(&index) = self.runtime_imports.get(&import) {
            return Ok(index);
        }
        let index = self.import_function(module::RUNTIME, import.spec())?;
        self.runtime_imports.insert(import, index);
        Ok(index)
    }

    fn import_function(
        &mut self,
        module_name: &str,
        spec: tero_abi::FunctionSpec,
    ) -> Result<u32, EmitError> {
        if !self.bodies.is_empty() {
            return Err(EmitError::Internal(format!(
                "import {module_name}.{} declared after a defined function",
                spec.name
            )));
        }
        let params: Vec<ValType> = spec.params.iter().map(|&kind| val_type(kind)).collect();
        let results: Vec<ValType> = spec.results.iter().map(|&kind| val_type(kind)).collect();
        let type_index = self.signature(&params, &results);
        self.imports
            .import(module_name, spec.name, EntityType::Function(type_index));
        self.imported_functions += 1;
        Ok(self.imported_functions - 1)
    }

    pub fn declare_function(&mut self, type_index: u32) -> u32 {
        self.functions.function(type_index);
        self.bodies.push(None);
        self.imported_functions + self.bodies.len() as u32 - 1
    }

    pub fn define_function(&mut self, index: u32, body: Function) -> Result<(), EmitError> {
        let slot = index
            .checked_sub(self.imported_functions)
            .and_then(|position| self.bodies.get_mut(position as usize))
            .ok_or_else(|| EmitError::Internal(format!("function {index} was not declared")))?;
        if slot.is_some() {
            return Err(EmitError::Internal(format!(
                "function {index} defined twice"
            )));
        }
        *slot = Some(body);
        Ok(())
    }

    pub fn add_global(&mut self, val_type: ValType, mutable: bool, init: &ConstExpr) -> u32 {
        self.globals.global(
            GlobalType {
                val_type,
                mutable,
                shared: false,
            },
            init,
        );
        self.global_count += 1;
        self.global_count - 1
    }

    pub fn add_static(&mut self, bytes: &[u8], align: u32) -> u32 {
        let offset = self.static_data.len().next_multiple_of(align as usize);
        self.static_data.resize(offset, 0);
        self.static_data.extend_from_slice(bytes);
        offset as u32
    }

    pub fn table_len(&self) -> u32 {
        self.table_entries.len() as u32
    }

    pub fn static_len(&self) -> u32 {
        self.static_data.len().next_multiple_of(16) as u32
    }

    pub fn add_table_entry(&mut self, function: u32) -> u32 {
        self.table_entries.push(function);
        self.table_entries.len() as u32 - 1
    }

    pub fn export_function(&mut self, export_name: &str, function: u32) {
        self.exports.export(export_name, ExportKind::Func, function);
    }

    pub fn finish(mut self) -> Result<Vec<u8>, EmitError> {
        let mut code = CodeSection::new();
        for (position, body) in self.bodies.iter().enumerate() {
            let body = body.as_ref().ok_or_else(|| {
                EmitError::Internal(format!(
                    "function {} declared and never defined",
                    self.imported_functions + position as u32
                ))
            })?;
            code.function(body);
        }
        self.static_data
            .resize(self.static_data.len().next_multiple_of(16), 0);
        self.link.static_size = self.static_data.len() as u32;
        self.link.table_size = self.table_entries.len() as u32;

        let mut elements = ElementSection::new();
        if !self.table_entries.is_empty() {
            elements.active(
                None,
                &ConstExpr::global_get(LINK_GLOBAL_TABLE_BASE),
                Elements::Functions(Cow::Borrowed(&self.table_entries)),
            );
        }
        let mut data = DataSection::new();
        if !self.static_data.is_empty() {
            data.active(
                0,
                &ConstExpr::global_get(LINK_GLOBAL_STATIC_BASE),
                self.static_data.iter().copied(),
            );
        }
        let link_json = self.link.to_json();

        let mut wasm = Module::new();
        wasm.section(&self.types);
        wasm.section(&self.imports);
        wasm.section(&self.functions);
        wasm.section(&self.globals);
        wasm.section(&self.exports);
        wasm.section(&elements);
        wasm.section(&code);
        wasm.section(&data);
        wasm.section(&CustomSection {
            name: Cow::Borrowed(name::LINK_SECTION),
            data: Cow::Borrowed(link_json.as_bytes()),
        });
        Ok(wasm.finish())
    }
}

pub fn val_type(kind: ValKind) -> ValType {
    match kind {
        ValKind::I32 => ValType::I32,
        ValKind::I64 => ValType::I64,
        ValKind::F64 => ValType::F64,
    }
}
