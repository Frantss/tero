use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tero_base::{Diagnostic, Diagnostics, FileId, FileKind, Origin, SourceMap, Span};
use tero_library::StdModule;
use tero_rules::modules as rules;

use crate::build::ModuleBuild;
use crate::{ModuleId, ModuleInfo, ModuleKind, ProjectGraph, UseEntry, UseTarget};

pub(crate) fn snake(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name.split('_').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn empty_module(id: ModuleId, path: String, kind: ModuleKind) -> ModuleInfo {
    ModuleInfo {
        id,
        path,
        kind,
        source_files: Vec::new(),
        test_files: Vec::new(),
        module_file: None,
        parent: None,
        children: Vec::new(),
        layer: None,
        uses: Vec::new(),
        exports: Vec::new(),
    }
}

pub(crate) fn discover(sources: &SourceMap, diagnostics: &mut Diagnostics) -> ProjectGraph {
    let mut paths: BTreeMap<&str, Vec<FileId>> = BTreeMap::new();
    let mut reserved_folders = BTreeSet::new();
    let mut misspelled_folders = BTreeSet::new();
    for file in sources.files() {
        if matches!(file.origin, Origin::Library | Origin::Missing)
            || file.kind == FileKind::Project
        {
            continue;
        }
        let (folder, name) = file
            .path
            .rsplit_once('/')
            .unwrap_or(("", file.path.as_str()));
        if folder.is_empty() {
            diagnostics.push(Diagnostic::rule(
                rules::module::ROOT,
                Span::start_of(file.id),
                "Only project.tero may be in the project root",
            ));
            continue;
        }
        if folder.split('/').next() == Some("project") && reserved_folders.insert("project") {
            diagnostics.push(Diagnostic::rule(
                rules::path::PROJECT_RESERVED,
                Span::start_of(file.id),
                "The top-level module name project is reserved for the project file",
            ));
        }
        let misspelled = folder
            .split('/')
            .position(|segment| !snake(segment))
            .map(|position| {
                folder
                    .split('/')
                    .take(position + 1)
                    .collect::<Vec<_>>()
                    .join("/")
            });
        if let Some(prefix) = misspelled
            && misspelled_folders.insert(prefix)
        {
            diagnostics.push(Diagnostic::rule(
                rules::path::FOLDER_CASE,
                Span::start_of(file.id),
                "Every module folder name must be snake_case",
            ));
        }
        if !name.strip_suffix(".tero").is_some_and(snake) {
            diagnostics.push(Diagnostic::rule(
                rules::file::NAME,
                Span::start_of(file.id),
                "A source file name must be snake_case followed by .tero",
            ));
        }
        paths.entry(folder).or_default().push(file.id);
    }
    let mut graph = ProjectGraph::default();
    let mut ids = BTreeMap::new();
    for (path, files) in &paths {
        let id = ModuleId(graph.modules.len() as u32);
        ids.insert(*path, id);
        let mut module = empty_module(id, (*path).to_owned(), ModuleKind::Project);
        for file in files {
            match sources.get(*file).kind {
                FileKind::Module => module.module_file = Some(*file),
                FileKind::Test => {
                    module.test_files.push(*file);
                    graph.file_modules.push((*file, id));
                }
                _ => {
                    module.source_files.push(*file);
                    graph.file_modules.push((*file, id));
                }
            }
        }
        graph.modules.push(module);
    }
    for index in 0..graph.modules.len() {
        let module = &graph.modules[index];
        if let Some((parent, _)) = module.path.rsplit_once('/') {
            if let Some(parent) = ids.get(parent) {
                graph.modules[index].parent = Some(*parent);
                graph.modules[parent.0 as usize]
                    .children
                    .push(ModuleId(index as u32));
            } else {
                let file = module
                    .module_file
                    .or_else(|| module.source_files.first().copied())
                    .or_else(|| module.test_files.first().copied())
                    .unwrap();
                diagnostics.push(Diagnostic::rule(
                    rules::module::GAP,
                    Span::start_of(file),
                    "This module's parent folder is not a module",
                ));
            }
        } else if module.module_file.is_none() {
            let file = module
                .source_files
                .first()
                .or(module.test_files.first())
                .copied()
                .unwrap();
            diagnostics.push(Diagnostic::rule(
                rules::r#mod::TOP_LEVEL,
                Span::start_of(file),
                "A top-level module needs a mod.tero file",
            ));
        }
    }
    for standard in StdModule::ALL {
        let id = ModuleId(graph.modules.len() as u32);
        let mut module = empty_module(
            id,
            standard.path().to_owned(),
            ModuleKind::Standard(standard),
        );
        for file in sources
            .files()
            .iter()
            .filter(|file| file.origin == Origin::Library)
        {
            if tero_library::FILES
                .iter()
                .any(|library| library.path == file.path && library.module == standard)
            {
                module.source_files.push(file.id);
                graph.file_modules.push((file.id, id));
            }
        }
        graph.modules.push(module);
    }
    graph.file_modules.sort_unstable();
    graph
}

pub(crate) fn owner(graph: &ProjectGraph, mut module: ModuleId) -> Option<FileId> {
    loop {
        let info = graph.module(module);
        if let Some(file) = info.module_file {
            return Some(file);
        }
        module = info.parent?;
    }
}

pub(crate) fn ancestor(graph: &ProjectGraph, parent: ModuleId, mut child: ModuleId) -> bool {
    while let Some(next) = graph.module(child).parent {
        if next == parent {
            return true;
        }
        child = next;
    }
    false
}

pub(crate) fn visible(graph: &ProjectGraph, from: ModuleId, target: ModuleId) -> bool {
    if matches!(graph.module(target).kind, ModuleKind::Standard(_)) {
        return true;
    }
    if target == from || ancestor(graph, target, from) {
        return false;
    }
    let mut near_parents = BTreeSet::from([None, Some(from)]);
    let mut current = from;
    while let Some(parent) = graph.module(current).parent {
        near_parents.insert(Some(parent));
        current = parent;
    }
    let mut current = target;
    loop {
        let info = graph.module(current);
        if near_parents.contains(&info.parent) && current != from && !ancestor(graph, current, from)
        {
            return true;
        }
        let Some(parent) = info.parent else {
            return false;
        };
        let name = info.path.rsplit('/').next().unwrap();
        if !graph
            .module(parent)
            .exports
            .iter()
            .any(|export| export == name)
        {
            return false;
        }
        current = parent;
    }
}

pub(crate) fn configure(
    builds: &BTreeMap<FileId, ModuleBuild>,
    graph: &mut ProjectGraph,
    diagnostics: &mut Diagnostics,
) {
    for index in 0..graph.modules.len() {
        let module = &graph.modules[index];
        if module.kind != ModuleKind::Project {
            continue;
        }
        if let Some(file) = module.module_file {
            if let Some(build) = builds.get(&file) {
                graph.modules[index].layer = build.layer;
                let child_names: HashSet<&str> = graph.modules[index]
                    .children
                    .iter()
                    .filter_map(|child| graph.module(*child).path.rsplit('/').next())
                    .collect();
                let mut exported = Vec::new();
                for entry in &build.exports {
                    let child = child_names.contains(entry.text.as_str());
                    if !child || !snake(&entry.text) {
                        diagnostics.push(Diagnostic::rule(
                            rules::export::CHILDREN,
                            entry.span,
                            "An export must be the folder name of a direct child module",
                        ));
                    } else {
                        exported.push(entry.text.clone());
                    }
                }
                graph.modules[index].exports.extend(exported);
            }
        } else if let Some(parent) = module.parent {
            graph.modules[index].layer = graph.module(parent).layer;
        }
    }
    if !diagnostics.is_empty() {
        return;
    }
    let project_modules: HashMap<String, ModuleId> = graph
        .modules
        .iter()
        .filter(|info| info.kind == ModuleKind::Project)
        .map(|info| (info.path.clone(), info.id))
        .collect();
    for index in 0..graph.modules.len() {
        let module = ModuleId(index as u32);
        let Some(file) = owner(graph, module) else {
            continue;
        };
        let Some(build) = builds.get(&file) else {
            continue;
        };
        if graph.module(module).module_file.is_none() {
            if let Some(parent) = graph.module(module).parent {
                graph.modules[index].uses = graph.module(parent).uses.clone();
            }
            continue;
        }
        for entry in &build.uses {
            let target = if let Some(standard) =
                StdModule::from_path(&entry.text).filter(|standard| standard.importable())
            {
                Some(UseTarget::Standard(standard))
            } else if let Some(package) = entry.text.strip_prefix('@') {
                graph
                    .packages
                    .iter()
                    .any(|item| item.name == package)
                    .then(|| UseTarget::Package(package.to_owned()))
            } else {
                project_modules
                    .get(entry.text.as_str())
                    .filter(|target| visible(graph, module, **target))
                    .map(|target| UseTarget::Module(*target))
            };
            let Some(target) = target else {
                diagnostics.push(Diagnostic::rule(
                    rules::uses::CHECK,
                    entry.span,
                    "This uses entry names no visible module, listed package, or standard module",
                ));
                continue;
            };
            if let UseTarget::Module(target) = target
                && let (Some(from), Some(to)) =
                    (graph.module(module).layer, graph.module(target).layer)
                && to < from
            {
                diagnostics.push(Diagnostic::rule(
                    rules::layer::DOWNWARD,
                    entry.span,
                    "This uses entry names a module in a higher layer",
                ));
            }
            graph.modules[index].uses.push(UseEntry {
                text: entry.text.clone(),
                span: entry.span,
                target,
            });
        }
    }
}
