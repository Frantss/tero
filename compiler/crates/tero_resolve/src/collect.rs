use tero_ast::{Item, TypeBody};
use tero_base::FileId;
use tero_project::{ModuleId, ModuleKind};

use crate::state::{Resolver, Site};
use crate::{DefKind, ItemRef};

impl Resolver<'_> {
    pub(crate) fn collect(&mut self) {
        let program = self.program;
        for (file_index, file) in program.files.iter().enumerate() {
            let Some(&module) = self.file_modules.get(&file.file) else {
                continue;
            };
            for (item_index, item) in file.items.iter().enumerate() {
                let site = Site {
                    module,
                    file: file.file,
                    item: ItemRef {
                        file_index: file_index as u32,
                        item_index: item_index as u32,
                    },
                };
                self.collect_item(site, item);
            }
        }
        self.pick_main();
    }

    fn collect_item(&mut self, site: Site, item: &Item) {
        let position = (site.item.file_index as usize, site.item.item_index as usize);
        match item {
            Item::Type(decl) => {
                let def = self.add_def(
                    DefKind::Type,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    Some(decl.name.text.clone()),
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
                if let Some(TypeBody::Sum(variants)) = &decl.body {
                    for (index, variant) in variants.iter().enumerate() {
                        let child = self.add_def(
                            DefKind::Variant {
                                parent: def,
                                index: index as u32,
                            },
                            &variant.name.text,
                            Some(def),
                            site,
                            variant.name.span,
                            None,
                        );
                        self.add_child(def, &variant.name.text, child);
                    }
                }
            }
            Item::Function(decl) => {
                let key = match &decl.namespace {
                    Some(namespace) => format!("{}.{}", namespace.text, decl.name.text),
                    None => decl.name.text.clone(),
                };
                let def = self.add_def(
                    DefKind::Function,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    Some(key),
                );
                if decl.namespace.is_none() {
                    self.add_function_top(site.module, &decl.name.text, def);
                }
                self.item_defs.insert(position, def);
            }
            Item::Constant(decl) => {
                let def = self.add_def(
                    DefKind::Constant,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    None,
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
            }
            Item::Effect(decl) => {
                let def = self.add_def(
                    DefKind::Effect,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    None,
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
                for (index, operation) in decl.operations.iter().enumerate() {
                    let child = self.add_def(
                        DefKind::Operation {
                            effect: def,
                            index: index as u32,
                        },
                        &operation.name.text,
                        Some(def),
                        site,
                        operation.name.span,
                        None,
                    );
                    self.add_child(def, &operation.name.text, child);
                }
            }
            Item::Handler(decl) => {
                let def = self.add_def(
                    DefKind::Handler,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    Some(decl.name.text.clone()),
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
            }
            Item::HandlerGroup(decl) => {
                let def = self.add_def(
                    DefKind::HandlerGroup,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    None,
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
            }
            Item::Machine(decl) => {
                let def = self.add_def(
                    DefKind::Machine,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    None,
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
                for (index, state) in decl.states.iter().enumerate() {
                    let child = self.add_def(
                        DefKind::State {
                            machine: def,
                            index: index as u32,
                        },
                        &state.name.text,
                        Some(def),
                        site,
                        state.name.span,
                        None,
                    );
                    self.add_child(def, &state.name.text, child);
                }
            }
            Item::Test(decl) => {
                let def = self.add_def(DefKind::Test, &decl.name, None, site, decl.name_span, None);
                self.item_defs.insert(position, def);
            }
            Item::Suite(decl) => {
                let def = self.add_def(
                    DefKind::Suite,
                    &decl.name.text,
                    None,
                    site,
                    decl.name.span,
                    None,
                );
                self.add_top(site.module, &decl.name.text, def);
                self.item_defs.insert(position, def);
            }
        }
    }

    fn pick_main(&mut self) {
        let mut candidates = Vec::new();
        for (index, module) in self.graph.modules.iter().enumerate() {
            if module.kind != ModuleKind::Project {
                continue;
            }
            if let Some(defs) = self.tops[index].get("main") {
                candidates.extend(
                    defs.iter()
                        .copied()
                        .filter(|def| self.def(*def).kind == DefKind::Function),
                );
            }
        }
        if let [only] = candidates[..] {
            self.out.main = Some(only);
        }
    }

    pub(crate) fn module_of(&self, file: FileId) -> Option<ModuleId> {
        self.file_modules.get(&file).copied()
    }
}
