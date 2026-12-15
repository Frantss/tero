use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tero_ast::{FileAst, Import, Program};
use tero_base::{Diagnostic, Diagnostics, FileId, FileKind, Origin, SourceMap, Span};
use tero_library::StdModule;
use tero_rules::{RuleId, modules as rules};

use crate::build::item_name;
use crate::tree::{ancestor, owner, snake, visible};
use crate::{ModuleId, ModuleKind, ProjectGraph, ResolvedImport, UseTarget};

fn reject(diagnostics: &mut Diagnostics, rule: RuleId, span: Span, message: &str) {
    diagnostics.push(Diagnostic::rule(rule, span, message));
}

fn plain(sources: &SourceMap, import: &Import, diagnostics: &mut Diagnostics) -> bool {
    let source = sources.get(import.path_span.file);
    let raw = source
        .text
        .get(import.path_span.start as usize..import.path_span.end as usize)
        .unwrap_or("");
    if raw.starts_with('`') {
        reject(
            diagnostics,
            rules::path::STRING,
            import.path_span,
            "A module path must be a one-line string literal",
        );
        return false;
    }
    if raw.contains(['\\', '{', '}']) || import.path.contains(['{', '}', '\\']) {
        reject(
            diagnostics,
            rules::path::PLAIN,
            import.path_span,
            "A module path cannot contain escapes or interpolation",
        );
        return false;
    }
    if import.path.starts_with('.') {
        reject(
            diagnostics,
            rules::path::RELATIVE,
            import.path_span,
            "A module path is absolute: a path that starts with . is not allowed",
        );
        return false;
    }
    if import.path.contains(',') {
        reject(
            diagnostics,
            rules::import::ONE_MODULE,
            import.path_span,
            "An import must name exactly one module",
        );
        return false;
    }
    if import.path.is_empty() {
        reject(
            diagnostics,
            rules::path::STRING,
            import.path_span,
            "A module path cannot be empty",
        );
        return false;
    }
    let path = import.path.strip_prefix('@').unwrap_or(&import.path);
    if !path.split('/').all(snake) {
        let rule = if import.path.starts_with('/')
            || import.path.contains("//")
            || import.path.ends_with('/')
        {
            if import.path.starts_with('@') {
                rules::path::PACKAGE
            } else {
                rules::path::PROJECT
            }
        } else {
            rules::path::FOLDER_CASE
        };
        reject(
            diagnostics,
            rule,
            import.path_span,
            "A module path must contain snake_case folder names separated by /",
        );
        return false;
    }
    true
}

enum Target {
    Module(ModuleId),
    Package(String),
}

fn target(
    sources: &SourceMap,
    index: &Index,
    graph: &ProjectGraph,
    import: &Import,
    diagnostics: &mut Diagnostics,
) -> Option<Target> {
    if index.names_a_source_or_test_file(&import.path) {
        reject(
            diagnostics,
            rules::file::NOT_IN_PATH,
            import.path_span,
            "This path names a source file, not its module folder",
        );
        return None;
    }
    if index.names_a_module_file(&import.path) {
        reject(
            diagnostics,
            rules::build::APART,
            import.path_span,
            "A module file is not an importable source module",
        );
        return None;
    }
    if !plain(sources, import, diagnostics) {
        return None;
    }
    if import.path.starts_with('@') {
        let Some((package, _)) = import.path[1..].split_once('/') else {
            reject(
                diagnostics,
                rules::path::PACKAGE_ROOT,
                import.path_span,
                "A package name alone is not a module path",
            );
            return None;
        };
        if package != "tero" {
            if !graph.packages.iter().any(|entry| entry.name == package) {
                reject(
                    diagnostics,
                    rules::path::UNKNOWN,
                    import.path_span,
                    "This package is not listed in project.tero",
                );
            } else {
                return Some(Target::Package(package.to_owned()));
            }
            return None;
        }
    }
    if let Some(module) = index.modules.get(import.path.as_str()) {
        return Some(Target::Module(*module));
    }
    let file_path = format!("{}.tero", import.path);
    if index.names_a_source_or_test_file(&file_path) {
        reject(
            diagnostics,
            rules::file::NOT_IN_PATH,
            import.path_span,
            "This path names a source file, not its module folder",
        );
    } else if import.path.ends_with("/mod") || import.path.ends_with("/mod.tero") {
        reject(
            diagnostics,
            rules::build::APART,
            import.path_span,
            "A module file is not an importable source module",
        );
    } else {
        reject(
            diagnostics,
            rules::path::UNKNOWN,
            import.path_span,
            "This path names no module",
        );
    }
    None
}

struct Index<'a> {
    files: HashMap<FileId, &'a FileAst>,
    paths: HashMap<&'a str, FileKind>,
    modules: HashMap<String, ModuleId>,
    declarations: HashMap<ModuleId, BTreeMap<&'a str, Span>>,
    imported_names: HashMap<ModuleId, HashSet<&'a str>>,
}

impl<'a> Index<'a> {
    fn new(sources: &'a SourceMap, program: &'a Program, graph: &ProjectGraph) -> Index<'a> {
        let mut index = Index {
            files: HashMap::new(),
            paths: HashMap::new(),
            modules: HashMap::new(),
            declarations: HashMap::new(),
            imported_names: HashMap::new(),
        };
        for file in sources.files() {
            index.paths.entry(file.path.as_str()).or_insert(file.kind);
        }
        for module in &graph.modules {
            if module.kind != ModuleKind::Standard(StdModule::Prelude) {
                index
                    .modules
                    .entry(module.path.clone())
                    .or_insert(module.id);
            }
        }
        for file in &program.files {
            index.files.insert(file.file, file);
            let Some(module) = graph.module_of_file(file.file) else {
                continue;
            };
            let declarations = index.declarations.entry(module).or_default();
            for name in file.items.iter().filter_map(item_name) {
                declarations.insert(name.text.as_str(), name.span);
            }
            let imported = index.imported_names.entry(module).or_default();
            for item in file.imports.iter().flat_map(|import| &import.items) {
                imported.insert(item.alias.as_ref().unwrap_or(&item.name).text.as_str());
            }
        }
        index
    }

    fn names_a_source_or_test_file(&self, path: &str) -> bool {
        matches!(
            self.paths.get(path),
            Some(FileKind::Source | FileKind::Test)
        )
    }

    fn names_a_module_file(&self, path: &str) -> bool {
        self.paths.get(path) == Some(&FileKind::Module)
    }
}

fn collisions(index: &Index, graph: &ProjectGraph, file: &FileAst, diagnostics: &mut Diagnostics) {
    let own = graph.module_of_file(file.file);
    let own_declarations;
    let declarations = match own.and_then(|module| index.declarations.get(&module)) {
        Some(shared) => shared,
        None => {
            own_declarations = file
                .items
                .iter()
                .filter_map(item_name)
                .map(|name| (name.text.as_str(), name.span))
                .collect::<BTreeMap<_, _>>();
            &own_declarations
        }
    };
    let mut imported = BTreeMap::new();
    let mut paths = BTreeSet::new();
    let mut originals = BTreeSet::new();
    for import in &file.imports {
        if !paths.insert(import.path.as_str()) {
            reject(
                diagnostics,
                rules::import::REPEAT,
                import.path_span,
                "A module is imported once in a file: list every name in one import",
            );
        }
        if import.items.is_empty() {
            reject(
                diagnostics,
                rules::import::BY_NAME,
                import.span,
                "An import must list the names it imports",
            );
        }
        for item in &import.items {
            if !originals.insert((import.path.as_str(), item.name.text.as_str())) {
                reject(
                    diagnostics,
                    rules::import::REPEAT,
                    item.name.span,
                    "A name is imported once in a file",
                );
                continue;
            }
            if item.name.text == "*" || item.name.text == "_" {
                reject(
                    diagnostics,
                    rules::import::BY_NAME,
                    item.name.span,
                    "A wildcard is not an explicit imported name",
                );
                continue;
            }
            let name = item.alias.as_ref().unwrap_or(&item.name);
            if let Some(previous) = declarations.get(name.text.as_str()) {
                diagnostics.push(Diagnostic::rule(rules::import::COLLISION_KIND, name.span,
                    "This imported name collides with a declaration of this module; rename the import")
                    .with_label(*previous, "The module declares this name"));
            }
            if let Some(previous) = imported.insert(name.text.as_str(), name.span) {
                diagnostics.push(
                    Diagnostic::rule(
                        rules::import::COLLISION_WHICH,
                        name.span,
                        "These imports have the same local name; rename at least one",
                    )
                    .with_label(previous, "The earlier import uses this name"),
                );
            }
        }
    }
}

fn available(graph: &ProjectGraph, from: ModuleId, target: ModuleId) -> bool {
    if graph.module(target).kind == ModuleKind::Project
        && owner(graph, from) == owner(graph, target)
    {
        return true;
    }
    graph
        .module(from)
        .uses
        .iter()
        .any(|entry| match entry.target {
            UseTarget::Module(module) => module == target || ancestor(graph, module, target),
            UseTarget::Standard(standard) => {
                graph.module(target).kind == ModuleKind::Standard(standard)
            }
            UseTarget::Package(_) => false,
        })
}

fn exported_name(index: &Index, target: ModuleId, name: &str) -> bool {
    index
        .declarations
        .get(&target)
        .is_some_and(|declarations| declarations.contains_key(name))
}

fn no_reexports(
    index: &Index,
    graph: &ProjectGraph,
    import: &Import,
    target: ModuleId,
    diagnostics: &mut Diagnostics,
) {
    for item in &import.items {
        if exported_name(index, target, &item.name.text) {
            continue;
        }
        let info = graph.module(target);
        let from_build = info
            .module_file
            .and_then(|id| index.files.get(&id))
            .is_some_and(|file| {
                file.items
                    .iter()
                    .filter_map(item_name)
                    .any(|name| name.text == item.name.text)
            });
        if from_build {
            reject(
                diagnostics,
                rules::build::APART,
                item.name.span,
                "This name belongs to mod.tero, not to the source module",
            );
            continue;
        }
        let from_child = info
            .children
            .iter()
            .any(|child| exported_name(index, *child, &item.name.text));
        let from_import = index
            .imported_names
            .get(&target)
            .is_some_and(|names| names.contains(item.name.text.as_str()));
        if from_child || from_import {
            reject(
                diagnostics,
                rules::export::NO_NAMES,
                item.name.span,
                "A module does not re-export names from its children or its imports",
            );
        }
    }
}

pub(crate) fn resolve(
    sources: &SourceMap,
    program: &Program,
    graph: &mut ProjectGraph,
    diagnostics: &mut Diagnostics,
) {
    let lookup = Index::new(sources, program, graph);
    for file in &program.files {
        let source = sources.get(file.file);
        if matches!(source.origin, Origin::Excluded | Origin::Missing) {
            continue;
        }
        collisions(&lookup, graph, file, diagnostics);
        for (index, import) in file.imports.iter().enumerate() {
            if import.path == "project" {
                if source.kind != FileKind::Module {
                    reject(
                        diagnostics,
                        rules::path::PROJECT_FILE,
                        import.path_span,
                        "Only a mod.tero file may import project",
                    );
                }
                continue;
            }
            if matches!(source.kind, FileKind::Project | FileKind::Module) {
                plain(sources, import, diagnostics);
                continue;
            }
            let Some(target) = target(sources, &lookup, graph, import, diagnostics) else {
                continue;
            };
            let Some(from) = graph.module_of_file(file.file) else {
                continue;
            };
            let target = match target {
                Target::Module(module) => module,
                Target::Package(package) => {
                    if source.kind != FileKind::Library
                        && !graph
                            .module(from)
                            .uses
                            .iter()
                            .any(|entry| entry.target == UseTarget::Package(package.clone()))
                    {
                        reject(
                            diagnostics,
                            rules::uses::IMPORT,
                            import.path_span,
                            "This package import is not covered by the module's uses",
                        );
                    } else {
                        diagnostics.push(Diagnostic::undecided(
                            rules::project::SOURCE,
                            import.path_span,
                            "Importing source from a package",
                        ));
                    }
                    continue;
                }
            };
            if from == target {
                reject(
                    diagnostics,
                    rules::module::SHARED,
                    import.path_span,
                    "Files in a module already share declarations and cannot import their own module",
                );
                continue;
            }
            if ancestor(graph, target, from) {
                reject(
                    diagnostics,
                    rules::visible::ANCESTOR,
                    import.path_span,
                    "A module cannot import its parent or another ancestor",
                );
                continue;
            }
            if !visible(graph, from, target) {
                reject(
                    diagnostics,
                    rules::visible::EXPORT,
                    import.path_span,
                    "A parent module does not export a child on this module's path",
                );
                continue;
            }
            if source.kind != FileKind::Library && !available(graph, from, target) {
                reject(
                    diagnostics,
                    rules::uses::IMPORT,
                    import.path_span,
                    "This import is not covered by the module's uses or its shared module file",
                );
                continue;
            }
            let info = graph.module(target);
            if source.kind == FileKind::Source
                && info.source_files.is_empty()
                && !info.test_files.is_empty()
            {
                reject(
                    diagnostics,
                    tero_rules::host::test::FORM,
                    import.path_span,
                    "A source file cannot import a module that contains only test files",
                );
                continue;
            }
            no_reexports(&lookup, graph, import, target, diagnostics);
            graph.imports.push(ResolvedImport {
                file: file.file,
                import_index: index as u32,
                module: target,
            });
        }
    }
    cycles(graph, &lookup, diagnostics);
}

fn strongly_connected(edges: &[Vec<ModuleId>]) -> Vec<usize> {
    const UNVISITED: usize = usize::MAX;
    let count = edges.len();
    let mut index = vec![UNVISITED; count];
    let mut lowest = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut component = vec![UNVISITED; count];
    let mut stack = Vec::new();
    let mut counter = 0;
    let mut components = 0;
    for root in 0..count {
        if index[root] != UNVISITED {
            continue;
        }
        let mut walk = vec![(root, 0)];
        index[root] = counter;
        lowest[root] = counter;
        counter += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&mut (node, ref mut next)) = walk.last_mut() {
            if let Some(&target) = edges[node].get(*next) {
                *next += 1;
                let target = target.0 as usize;
                if index[target] == UNVISITED {
                    index[target] = counter;
                    lowest[target] = counter;
                    counter += 1;
                    stack.push(target);
                    on_stack[target] = true;
                    walk.push((target, 0));
                } else if on_stack[target] {
                    lowest[node] = lowest[node].min(index[target]);
                }
                continue;
            }
            walk.pop();
            if let Some(&(parent, _)) = walk.last() {
                lowest[parent] = lowest[parent].min(lowest[node]);
            }
            if lowest[node] == index[node] {
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    component[member] = components;
                    if member == node {
                        break;
                    }
                }
                components += 1;
            }
        }
    }
    component
}

fn cycles(graph: &ProjectGraph, index: &Index, diagnostics: &mut Diagnostics) {
    let mut edges = vec![Vec::new(); graph.modules.len()];
    for import in &graph.imports {
        if let Some(from) = graph.module_of_file(import.file) {
            edges[from.0 as usize].push(import.module);
        }
    }
    let component = strongly_connected(&edges);
    let mut cycles: Vec<(usize, Vec<Span>)> = Vec::new();
    for import in &graph.imports {
        let Some(from) = graph.module_of_file(import.file) else {
            continue;
        };
        let group = component[from.0 as usize];
        if group != component[import.module.0 as usize] {
            continue;
        }
        let Some(file) = index.files.get(&import.file) else {
            continue;
        };
        let span = file.imports[import.import_index as usize].path_span;
        match cycles.iter_mut().find(|(candidate, _)| *candidate == group) {
            Some((_, spans)) => spans.push(span),
            None => cycles.push((group, vec![span])),
        }
    }
    for (_, spans) in cycles {
        let mut diagnostic = Diagnostic::rule(
            rules::cycle::NONE,
            spans[0],
            "This import is part of a cycle between modules",
        );
        for span in &spans[1..] {
            diagnostic = diagnostic.with_label(*span, "another import of the same cycle");
        }
        diagnostics.push(diagnostic);
    }
}
