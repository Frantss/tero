use tero_ast::Program;
use tero_base::{Diagnostics, FileId, Origin, SourceMap, Span};
use tero_library::StdModule;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerIndex(pub u32);

#[derive(Clone, Debug, Default)]
pub struct ProjectGraph {
    pub name: String,
    pub layers: Vec<String>,
    pub packages: Vec<Package>,
    pub modules: Vec<ModuleInfo>,
    pub imports: Vec<ResolvedImport>,
    pub file_modules: Vec<(FileId, ModuleId)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    Project,
    Standard(StdModule),
}

#[derive(Clone, Debug)]
pub struct ModuleInfo {
    pub id: ModuleId,
    pub path: String,
    pub kind: ModuleKind,
    pub source_files: Vec<FileId>,
    pub test_files: Vec<FileId>,
    pub module_file: Option<FileId>,
    pub parent: Option<ModuleId>,
    pub children: Vec<ModuleId>,
    pub layer: Option<LayerIndex>,
    pub uses: Vec<UseEntry>,
    pub exports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UseEntry {
    pub text: String,
    pub span: Span,
    pub target: UseTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UseTarget {
    Module(ModuleId),
    Package(String),
    Standard(StdModule),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedImport {
    pub file: FileId,
    pub import_index: u32,
    pub module: ModuleId,
}

impl ProjectGraph {
    pub fn module(&self, id: ModuleId) -> &ModuleInfo {
        &self.modules[id.0 as usize]
    }

    pub fn module_of_file(&self, file: FileId) -> Option<ModuleId> {
        let at = self
            .file_modules
            .partition_point(|(candidate, _)| *candidate < file);
        self.file_modules
            .get(at)
            .filter(|(candidate, _)| *candidate == file)
            .map(|(_, module)| *module)
    }

    pub fn standard(&self, module: StdModule) -> Option<ModuleId> {
        self.modules
            .iter()
            .find(|info| info.kind == ModuleKind::Standard(module))
            .map(|info| info.id)
    }

    pub fn import_target(&self, file: FileId, import_index: u32) -> Option<ModuleId> {
        self.imports
            .iter()
            .find(|import| import.file == file && import.import_index == import_index)
            .map(|import| import.module)
    }
}

mod build;
mod imports;
mod references;
mod tree;

#[cfg(test)]
mod tests;

pub fn build_graph(
    sources: &SourceMap,
    program: &Program,
    diagnostics: &mut Diagnostics,
) -> ProjectGraph {
    if sources.project_file().origin == Origin::Missing {
        let mut graph = ProjectGraph::default();
        build::read(sources, program, &mut graph, diagnostics);
        return graph;
    }
    let mut graph = tree::discover(sources, diagnostics);
    if !diagnostics.is_empty() {
        return graph;
    }
    let builds = build::read(sources, program, &mut graph, diagnostics);
    if !diagnostics.is_empty() {
        return graph;
    }
    tree::configure(&builds, &mut graph, diagnostics);
    if !diagnostics.is_empty() {
        return graph;
    }
    imports::resolve(sources, program, &mut graph, diagnostics);
    if !diagnostics.is_empty() {
        return graph;
    }
    references::check(sources, program, &graph, diagnostics);
    graph
}
