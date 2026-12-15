#![allow(dead_code)]

mod kit;

use std::cell::Cell;

use tero_ast::{FileAst, Import, Item, Program};
use tero_base::{Diagnostic, Diagnostics, FileId, FileKind, Origin, SourceMap, Span};
use tero_library::StdModule;
use tero_project::{ModuleId, ModuleInfo, ModuleKind, ProjectGraph, ResolvedImport};
use tero_resolve::{DefId, DefKind, Res, Resolved, resolve};
use tero_rules::RuleId;

pub use kit::Kit;

pub type Imports<'a> = &'a [(ModuleId, &'a [(&'a str, Option<&'a str>)])];

pub struct World {
    pub sources: SourceMap,
    pub graph: ProjectGraph,
    pub files: Vec<FileAst>,
    ids: Cell<u32>,
    cursor: Cell<u32>,
    pub prelude: ModuleId,
}

pub struct Outcome {
    pub resolved: Resolved,
    pub diagnostics: Vec<Diagnostic>,
}

impl Outcome {
    pub fn rules(&self) -> Vec<RuleId> {
        self.diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.rule_id())
            .collect()
    }

    pub fn only_rule(&self) -> RuleId {
        let rules = self.rules();
        assert_eq!(
            rules.len(),
            1,
            "expected one diagnostic, got {:#?}",
            self.diagnostics
        );
        rules[0]
    }

    pub fn assert_clean(&self) {
        assert!(
            self.diagnostics.is_empty(),
            "expected no diagnostic, got {:#?}",
            self.diagnostics
        );
    }

    pub fn span_of_only(&self) -> Span {
        assert_eq!(self.diagnostics.len(), 1, "{:#?}", self.diagnostics);
        self.diagnostics[0].span
    }

    pub fn def(&self, name: &str) -> DefId {
        let found: Vec<_> = self
            .resolved
            .defs
            .iter()
            .filter(|def| def.name == name && def.namespace.is_none())
            .collect();
        assert_eq!(found.len(), 1, "no single definition named {name}");
        found[0].id
    }

    pub fn member(&self, owner: &str, name: &str) -> DefId {
        self.resolved
            .member(self.def(owner), name)
            .unwrap_or_else(|| panic!("{owner} has no member {name}"))
    }

    pub fn res(&self, node: tero_ast::NodeId) -> Option<Res> {
        self.resolved.res(node)
    }

    pub fn kind(&self, def: DefId) -> DefKind {
        self.resolved.def(def).kind
    }
}

impl World {
    pub fn new() -> World {
        let mut world = World {
            sources: SourceMap::default(),
            graph: ProjectGraph::default(),
            files: Vec::new(),
            ids: Cell::new(0),
            cursor: Cell::new(0),
            prelude: ModuleId(0),
        };
        world
            .sources
            .add("project.tero", "", FileKind::Project, Origin::User);
        world.prelude = world.add_module("#prelude", ModuleKind::Standard(StdModule::Prelude));
        let prelude = world.prelude;
        world.library(prelude, "#prelude/core.tero", |k| {
            vec![
                k.opaque_type("Bool", &[]),
                k.opaque_type("Int", &[]),
                k.opaque_type("String", &[]),
                k.opaque_type("Unit", &[]),
                k.opaque_type("Never", &[]),
                k.opaque_type("Duration", &[]),
                k.opaque_type("Array", &["T"]),
                k.sum_type(
                    "Option",
                    &["T"],
                    &[("Some", &[("value", "T")]), ("None", &[])],
                ),
                k.sum_type(
                    "Result",
                    &["T", "E"],
                    &[("Ok", &[("value", "T")]), ("Err", &[("error", "E")])],
                ),
                k.bodiless(Some("Int"), "abs", &[("value", "Int")], "Int"),
                k.bodiless(
                    Some("Array"),
                    "map",
                    &[("items", "Array"), ("run", "Int")],
                    "Array",
                ),
                k.effect("Tasks", &[("all", &[("limit", "Int")], "Unit")]),
            ]
        });
        world
    }

    fn add_module(&mut self, path: &str, kind: ModuleKind) -> ModuleId {
        let id = ModuleId(self.graph.modules.len() as u32);
        self.graph.modules.push(ModuleInfo {
            id,
            path: path.to_string(),
            kind,
            source_files: Vec::new(),
            test_files: Vec::new(),
            module_file: None,
            parent: None,
            children: Vec::new(),
            layer: None,
            uses: Vec::new(),
            exports: Vec::new(),
        });
        id
    }

    pub fn module(&mut self, path: &str) -> ModuleId {
        self.add_module(path, ModuleKind::Project)
    }

    pub fn standard(&mut self, module: StdModule) -> ModuleId {
        self.add_module(module.path(), ModuleKind::Standard(module))
    }

    fn add_file(
        &mut self,
        module: ModuleId,
        path: &str,
        kind: FileKind,
        origin: Origin,
        imports: Imports,
        build: impl FnOnce(&Kit) -> Vec<Item>,
    ) -> FileId {
        let file = self.sources.add(path, "", kind, origin);
        self.graph.file_modules.push((file, module));
        let kit = Kit::new(file, &self.ids, &self.cursor);
        let mut written = Vec::new();
        for (index, (target, items)) in imports.iter().enumerate() {
            written.push(Import {
                path: self.graph.module(*target).path.clone(),
                path_span: kit.span(1),
                items: items
                    .iter()
                    .map(|(name, alias)| kit.import_item(name, *alias))
                    .collect(),
                span: kit.span(1),
            });
            self.graph.imports.push(ResolvedImport {
                file,
                import_index: index as u32,
                module: *target,
            });
        }
        let items = build(&kit);
        self.files.push(FileAst {
            file,
            imports: written,
            items,
        });
        file
    }

    pub fn source(
        &mut self,
        module: ModuleId,
        path: &str,
        imports: Imports,
        build: impl FnOnce(&Kit) -> Vec<Item>,
    ) -> FileId {
        self.add_file(module, path, FileKind::Source, Origin::User, imports, build)
    }

    pub fn test_file(
        &mut self,
        module: ModuleId,
        path: &str,
        imports: Imports,
        build: impl FnOnce(&Kit) -> Vec<Item>,
    ) -> FileId {
        self.add_file(module, path, FileKind::Test, Origin::User, imports, build)
    }

    pub fn library(
        &mut self,
        module: ModuleId,
        path: &str,
        build: impl FnOnce(&Kit) -> Vec<Item>,
    ) -> FileId {
        self.add_file(module, path, FileKind::Library, Origin::Library, &[], build)
    }

    pub fn app(&mut self, build: impl FnOnce(&Kit) -> Vec<Item>) -> Outcome {
        let module = self.module("app");
        self.source(module, "app/main.tero", &[], build);
        self.run()
    }

    /// Resolves the world and leaves out [modules.import.unused], so a test of one rule needn't use every import it writes. `run_all` keeps it.
    pub fn run(&self) -> Outcome {
        let mut outcome = self.run_all();
        outcome
            .diagnostics
            .retain(|diagnostic| diagnostic.rule_id() != Some(tero_rules::modules::import::UNUSED));
        outcome
    }

    pub fn run_all(&self) -> Outcome {
        let program = Program {
            files: self.files.clone(),
        };
        let mut diagnostics = Diagnostics::new();
        let resolved = resolve(&self.sources, &program, &self.graph, &mut diagnostics);
        Outcome {
            resolved,
            diagnostics: diagnostics.into_vec(),
        }
    }
}
