mod embedded;
mod load;

use std::path::PathBuf;

use crate::source::{FileId, SourceMap};

pub use embedded::LIBRARY;
pub use load::{LoadFailure, load_path, load_standalone};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSet {
    pub sources: SourceMap,
    pub project: Option<ProjectFile>,
    pub modules: Vec<SourceModule>,
    pub entry: EntryModule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub root: PathBuf,
    pub file: FileId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceModule {
    pub path: ModulePath,
    pub origin: ModuleOrigin,
    pub module_file: Option<FileId>,
    pub files: Vec<FileId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModulePath(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleOrigin {
    Project,
    Standalone,
    Std,
    Host,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryModule {
    Standalone,
    Project(ModulePath),
}
