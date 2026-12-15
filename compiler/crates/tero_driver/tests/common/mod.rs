#![allow(dead_code)]

use std::path::{Path, PathBuf};

use tero_base::{BuildMode, Code, Roots, VirtualProject};
use tero_driver::{Stop, compile_rooted};

pub fn programs_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs")
}

pub fn program_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(programs_root())
        .expect("programs folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.is_dir())
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    names.sort();
    selected_programs(names, std::env::var("TERO_PROGRAMS").ok().as_deref())
}

pub fn selected_programs(mut names: Vec<String>, selection: Option<&str>) -> Vec<String> {
    if let Some(list) = selection {
        let wanted: Vec<&str> = list.split(',').map(str::trim).collect();
        names.retain(|name| wanted.contains(&name.as_str()));
    }
    names
}

fn read_tree(root: &Path, folder: &Path, project: &mut VirtualProject) {
    for entry in std::fs::read_dir(folder).expect("folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            read_tree(root, &path, project);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "tero")
        {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            project.insert(&relative, &std::fs::read_to_string(&path).expect("source"));
        }
    }
}

pub fn program(name: &str) -> VirtualProject {
    let root = programs_root().join(name);
    let mut project = VirtualProject::new();
    read_tree(&root, &root, &mut project);
    project
}

pub fn broken_rules(name: &str) -> Vec<String> {
    broken_rules_with(name, Roots::Entry)
}

pub fn broken_rules_with(name: &str, roots: Roots) -> Vec<String> {
    let compilation = compile_rooted(&program(name), BuildMode::Program, Stop::AfterLower, roots);
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect()
}
