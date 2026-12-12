mod imports;
mod modules;
mod scopes;

use std::collections::HashMap;

use crate::diagnostic::Diagnostic;
use crate::project::{EntryModule, ModuleOrigin, ModulePath, SourceSet};
use crate::source::{FileId, SourceMap};
use crate::span::Span;
use crate::syntax::ast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefinitionId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemIndex {
    pub file: FileId,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedProgram {
    pub sources: SourceMap,
    pub entry: EntryModule,
    pub files: Vec<ParsedFile>,
    pub modules: Vec<ModuleInfo>,
    pub definitions: Vec<Definition>,
    pub namespaces: HashMap<DefinitionId, HashMap<String, DefinitionId>>,
    pub main: DefinitionId,
    pub node_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedFile {
    pub id: FileId,
    pub module: ModuleId,
    pub role: FileRole,
    pub ast: ast::File,
    pub scope: Scope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRole {
    Project,
    ModuleDeclaration,
    Code,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    pub types: HashMap<String, DefinitionId>,
    pub values: HashMap<String, DefinitionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    pub id: ModuleId,
    pub path: ModulePath,
    pub origin: ModuleOrigin,
    pub layer: Option<String>,
    pub files: Vec<FileId>,
    pub exports: Vec<DefinitionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub id: DefinitionId,
    pub name: String,
    pub module: ModuleId,
    pub kind: DefinitionKind,
    pub span: Option<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionKind {
    BuiltinType(BuiltinType),
    Constraint(BuiltinConstraint),
    Type(ItemIndex),
    Variant {
        parent: DefinitionId,
        index: u32,
    },
    TypeAlias(ItemIndex),
    Effect(ItemIndex),
    Function {
        item: ItemIndex,
        namespace: Option<DefinitionId>,
    },
    Handler(ItemIndex),
    HandlerGroup(ItemIndex),
    Machine(ItemIndex),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinType {
    Bool,
    Int,
    Float,
    Decimal,
    String,
    Unit,
    Never,
    NonZero,
    Array,
    Map,
    Set,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinConstraint {
    Effects,
    Key,
    Ordered,
    Printable,
    Number,
}

impl ResolvedProgram {
    pub fn definition(&self, id: DefinitionId) -> &Definition {
        &self.definitions[id.0 as usize]
    }

    pub fn module(&self, id: ModuleId) -> &ModuleInfo {
        &self.modules[id.0 as usize]
    }

    pub fn file(&self, id: FileId) -> &ParsedFile {
        &self.files[id.0 as usize]
    }

    pub fn item(&self, index: ItemIndex) -> &ast::Item {
        &self.file(index.file).ast.items[index.index]
    }

    pub fn is_library(&self, id: DefinitionId) -> bool {
        matches!(
            self.module(self.definition(id).module).origin,
            ModuleOrigin::Std | ModuleOrigin::Host
        )
    }

    pub fn is_host(&self, id: DefinitionId) -> bool {
        self.module(self.definition(id).module).origin == ModuleOrigin::Host
    }
}

pub fn resolve(
    sources: SourceSet,
    files: Vec<ast::File>,
    node_count: u32,
) -> Result<ResolvedProgram, Vec<Diagnostic>> {
    let modules = modules::build(&sources, &files)?;
    let mut program = scopes::declare(sources, files, modules, node_count)?;
    imports::resolve_imports(&mut program)?;
    Ok(program)
}
