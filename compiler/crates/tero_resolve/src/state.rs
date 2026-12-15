use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tero_ast::Program;
use tero_base::{Diagnostic, Diagnostics, FileId, Origin, SourceMap, Span};
use tero_project::{ModuleId, ModuleKind, ProjectGraph};
use tero_rules::RuleId;

use crate::{Def, DefId, DefKind, ItemRef, Resolved};

#[derive(Clone, Copy, Default)]
pub(crate) struct LocalFlags {
    pub used: bool,
    pub quiet: bool,
}

pub(crate) struct Resolver<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub diagnostics: &'a mut Diagnostics,
    pub out: Resolved,
    pub tops: Vec<HashMap<String, Vec<DefId>>>,
    pub top_owners: HashMap<String, Vec<ModuleId>>,
    pub internal_tops: HashMap<ModuleId, HashMap<String, DefId>>,
    pub scope_cache: RefCell<HashMap<FileId, Rc<Vec<DefId>>>>,
    pub imports: HashMap<FileId, HashMap<String, DefId>>,
    pub failed_imports: HashMap<FileId, HashSet<String>>,
    pub used_imports: RefCell<HashSet<(FileId, String)>>,
    pub file_modules: HashMap<FileId, ModuleId>,
    pub module_files: HashMap<ModuleId, Vec<FileId>>,
    pub children: HashMap<DefId, Vec<DefId>>,
    pub item_defs: HashMap<(usize, usize), DefId>,
    pub namespace_functions: HashMap<(DefId, String), Vec<DefId>>,
    pub prelude: Option<ModuleId>,
    pub flags: Vec<LocalFlags>,
}

#[derive(Clone, Copy)]
pub(crate) struct Site {
    pub module: ModuleId,
    pub file: FileId,
    pub item: ItemRef,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(
        sources: &'a SourceMap,
        program: &'a Program,
        graph: &'a ProjectGraph,
        diagnostics: &'a mut Diagnostics,
    ) -> Resolver<'a> {
        let mut file_modules = HashMap::new();
        let mut module_files: HashMap<ModuleId, Vec<FileId>> = HashMap::new();
        for (file, module) in &graph.file_modules {
            file_modules.insert(*file, *module);
            module_files.entry(*module).or_default().push(*file);
        }
        Resolver {
            sources,
            program,
            graph,
            diagnostics,
            out: Resolved::default(),
            tops: vec![HashMap::new(); graph.modules.len()],
            top_owners: HashMap::new(),
            internal_tops: HashMap::new(),
            scope_cache: RefCell::new(HashMap::new()),
            imports: HashMap::new(),
            failed_imports: HashMap::new(),
            used_imports: RefCell::new(HashSet::new()),
            file_modules,
            module_files,
            children: HashMap::new(),
            item_defs: HashMap::new(),
            namespace_functions: HashMap::new(),
            prelude: graph.standard(tero_library::StdModule::Prelude),
            flags: Vec::new(),
        }
    }

    pub(crate) fn report(&mut self, rule: RuleId, span: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::rule(rule, span, message));
    }

    pub(crate) fn report_with_label(
        &mut self,
        rule: RuleId,
        span: Span,
        message: impl Into<String>,
        label: Span,
        label_message: &str,
    ) {
        self.diagnostics
            .push(Diagnostic::rule(rule, span, message).with_label(label, label_message));
    }

    pub(crate) fn is_library(&self, file: FileId) -> bool {
        self.sources.get(file).origin == Origin::Library
    }

    pub(crate) fn def(&self, id: DefId) -> &Def {
        &self.out.defs[id.0 as usize]
    }

    pub(crate) fn add_def(
        &mut self,
        kind: DefKind,
        name: &str,
        namespace: Option<DefId>,
        site: Site,
        span: Span,
        intrinsic_key: Option<String>,
    ) -> DefId {
        let id = DefId(self.out.defs.len() as u32);
        let intrinsic = match (&self.graph.module(site.module).kind, intrinsic_key) {
            (ModuleKind::Standard(module), Some(key)) => tero_library::intrinsic(*module, &key),
            _ => None,
        };
        self.out.defs.push(Def {
            id,
            kind,
            name: name.to_string(),
            namespace,
            module: site.module,
            file: site.file,
            item: site.item,
            span,
            intrinsic,
        });
        id
    }

    pub(crate) fn add_function_top(&mut self, module: ModuleId, name: &str, def: DefId) {
        let internal = match self.graph.module(module).kind {
            ModuleKind::Standard(standard) => tero_library::is_internal(standard, name),
            _ => false,
        };
        if internal {
            self.internal_tops
                .entry(module)
                .or_default()
                .insert(name.to_string(), def);
        } else {
            self.add_top(module, name, def);
        }
    }

    pub(crate) fn add_top(&mut self, module: ModuleId, name: &str, def: DefId) {
        let owners = self.top_owners.entry(name.to_string()).or_default();
        if owners.last() != Some(&module) {
            owners.push(module);
        }
        self.tops[module.0 as usize]
            .entry(name.to_string())
            .or_default()
            .push(def);
    }

    pub(crate) fn add_child(&mut self, parent: DefId, name: &str, child: DefId) {
        self.children.entry(parent).or_default().push(child);
        self.out
            .members
            .entry((parent, name.to_string()))
            .or_insert(child);
    }

    pub(crate) fn lookup_top(&self, file: FileId, module: ModuleId, text: &str) -> Option<DefId> {
        if let Some(def) = self.first_top(module, text) {
            return Some(def);
        }
        if let Some(def) = self.imports.get(&file).and_then(|table| table.get(text)) {
            self.used_imports
                .borrow_mut()
                .insert((file, text.to_string()));
            return Some(*def);
        }
        if let Some(def) = self
            .prelude
            .and_then(|prelude| self.first_top(prelude, text))
        {
            return Some(def);
        }
        self.internal_top(file, module, text)
    }

    fn internal_top(&self, file: FileId, module: ModuleId, text: &str) -> Option<DefId> {
        if !self.is_library(file) {
            return None;
        }
        [Some(module), self.prelude]
            .into_iter()
            .flatten()
            .find_map(|owner| self.internal_tops.get(&owner)?.get(text).copied())
    }

    pub(crate) fn first_top(&self, module: ModuleId, text: &str) -> Option<DefId> {
        self.tops[module.0 as usize]
            .get(text)
            .and_then(|defs| defs.first())
            .copied()
    }

    pub(crate) fn defs_in_scope(&self, file: FileId, module: ModuleId) -> Rc<Vec<DefId>> {
        if let Some(cached) = self.scope_cache.borrow().get(&file) {
            return Rc::clone(cached);
        }
        let computed = Rc::new(self.collect_defs_in_scope(file, module));
        self.scope_cache
            .borrow_mut()
            .insert(file, Rc::clone(&computed));
        computed
    }

    fn collect_defs_in_scope(&self, file: FileId, module: ModuleId) -> Vec<DefId> {
        let mut defs: Vec<DefId> = self.tops[module.0 as usize]
            .values()
            .filter_map(|list| list.first().copied())
            .collect();
        if let Some(table) = self.imports.get(&file) {
            defs.extend(table.values().copied());
        }
        if let Some(prelude) = self.prelude {
            defs.extend(
                self.tops[prelude.0 as usize]
                    .values()
                    .filter_map(|list| list.first().copied()),
            );
        }
        defs.sort();
        defs.dedup();
        defs
    }

    pub(crate) fn finish(mut self) -> Resolved {
        self.out.locals.sort_by_key(|local| local.id);
        self.out
    }
}
