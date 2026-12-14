use std::collections::BTreeMap;

use crate::span::{FileId, Span};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VirtualProject {
    pub files: BTreeMap<String, String>,
}

impl VirtualProject {
    pub fn new() -> VirtualProject {
        VirtualProject::default()
    }

    pub fn with_file(mut self, path: &str, text: &str) -> VirtualProject {
        self.insert(path, text);
        self
    }

    pub fn insert(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_string(), text.to_string());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuildMode {
    Program,
    Tests { integration: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Roots {
    #[default]
    Entry,
    Every,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    Project,
    Module,
    Source,
    Test,
    Library,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    User,
    Library,
    Missing,
    Excluded,
}

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub id: FileId,
    pub path: String,
    pub text: String,
    pub kind: FileKind,
    pub origin: Origin,
    line_starts: Vec<u32>,
}

impl SourceFile {
    pub fn line_of(&self, offset: u32) -> u32 {
        match self.line_starts.binary_search(&offset) {
            Ok(line) => line as u32,
            Err(next) => next as u32 - 1,
        }
    }

    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let line = self.line_of(offset);
        let start = self.line_starts[line as usize] as usize;
        let column = self.text[start..offset as usize].chars().count() as u32;
        (line + 1, column + 1)
    }

    pub fn whole(&self) -> Span {
        Span::new(self.id, 0, self.text.len() as u32)
    }
}

impl FileKind {
    pub fn of_user_path(path: &str) -> FileKind {
        let name = path.rsplit('/').next().unwrap_or(path);
        if path == "project.tero" {
            FileKind::Project
        } else if name == "mod.tero" {
            FileKind::Module
        } else if name.ends_with("_test.tero") {
            FileKind::Test
        } else {
            FileKind::Source
        }
    }
}

pub const PROJECT_FILE: FileId = FileId(0);

#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn from_project(project: &VirtualProject, mode: BuildMode) -> SourceMap {
        let mut map = SourceMap::default();
        match project.files.get("project.tero") {
            Some(text) => map.add("project.tero", text, FileKind::Project, Origin::User),
            None => map.add("project.tero", "", FileKind::Project, Origin::Missing),
        };
        for (path, text) in &project.files {
            let kind = FileKind::of_user_path(path);
            let wanted = kind != FileKind::Test || matches!(mode, BuildMode::Tests { .. });
            let origin = if wanted {
                Origin::User
            } else {
                Origin::Excluded
            };
            if path != "project.tero" && path.ends_with(".tero") {
                map.add(path, text, kind, origin);
            }
        }
        map
    }

    pub fn add(&mut self, path: &str, text: &str, kind: FileKind, origin: Origin) -> FileId {
        let id = FileId(self.files.len() as u32);
        let mut line_starts = vec![0];
        line_starts.extend(
            text.bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'\n')
                .map(|(index, _)| index as u32 + 1),
        );
        self.files.push(SourceFile {
            id,
            path: path.to_string(),
            text: text.to_string(),
            kind,
            origin,
            line_starts,
        });
        id
    }

    pub fn project_file(&self) -> &SourceFile {
        &self.files[PROJECT_FILE.0 as usize]
    }

    pub fn get(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    pub fn find(&self, path: &str) -> Option<&SourceFile> {
        self.files.iter().find(|file| file.path == path)
    }
}
