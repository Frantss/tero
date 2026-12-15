use tero_ast::Item;
use tero_rules::{functions, modules, prelude};

use crate::state::Resolver;
use crate::{DefKind, Res};

impl Resolver<'_> {
    pub(crate) fn attach_namespaces(&mut self) {
        let program = self.program;
        for (file_index, file) in program.files.iter().enumerate() {
            let Some(module) = self.module_of(file.file) else {
                continue;
            };
            for (item_index, item) in file.items.iter().enumerate() {
                let Item::Function(decl) = item else { continue };
                let Some(namespace) = &decl.namespace else {
                    continue;
                };
                let function = self.item_defs[&(file_index, item_index)];
                let Some(owner) = self.lookup_top(file.file, module, &namespace.text) else {
                    let rule = if self.declared_elsewhere(module, &namespace.text) {
                        functions::namespace::OWNER_MODULE
                    } else {
                        tero_rules::names::scope::UNKNOWN
                    };
                    self.report(
                        rule,
                        namespace.span,
                        format!(
                            "no type `{}` is in scope for this function's namespace",
                            namespace.text
                        ),
                    );
                    continue;
                };
                self.out.names.insert(namespace.id, Res::Def(owner));
                let owner_def = self.def(owner);
                match owner_def.kind {
                    DefKind::Type if owner_def.module == module => {
                        self.out.defs[function.0 as usize].namespace = Some(owner);
                        self.out
                            .members
                            .entry((owner, decl.name.text.clone()))
                            .or_insert(function);
                        self.namespace_functions
                            .entry((owner, decl.name.text.clone()))
                            .or_default()
                            .push(function);
                    }
                    DefKind::Type => {
                        self.report(
                            functions::namespace::OWNER_MODULE,
                            namespace.span,
                            format!(
                                "only the module that declares `{}` can add functions to its namespace",
                                namespace.text
                            ),
                        );
                    }
                    DefKind::Effect | DefKind::Machine => {
                        self.report(
                            functions::namespace::OTHER_KINDS,
                            namespace.span,
                            format!(
                                "`{}` is a capability or a machine, so it has no namespace for `fn`",
                                namespace.text
                            ),
                        );
                    }
                    _ => {
                        self.report(
                            functions::namespace::OTHER_KINDS,
                            namespace.span,
                            format!(
                                "`{}` is not a type, so it has no namespace for `fn`",
                                namespace.text
                            ),
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn declared_elsewhere(&self, module: tero_project::ModuleId, text: &str) -> bool {
        self.top_owners
            .get(text)
            .is_some_and(|owners| owners.iter().any(|owner| *owner != module))
    }

    pub(crate) fn check_duplicates(&mut self) {
        let mut clashes = Vec::new();
        for table in &self.tops {
            let mut named: Vec<_> = table.iter().filter(|(_, defs)| defs.len() > 1).collect();
            named.sort_by_key(|(name, _)| name.as_str());
            for (name, defs) in named {
                let first = defs[0];
                for later in &defs[1..] {
                    let both_functions = self.def(first).kind == DefKind::Function
                        && self.def(*later).kind == DefKind::Function;
                    clashes.push((first, *later, name.clone(), both_functions));
                }
            }
        }
        for (first, later, name, both_functions) in clashes {
            let rule = if both_functions {
                functions::declaration::NO_OVERLOADING
            } else {
                modules::module::UNIQUE
            };
            let first_span = self.def(first).span;
            let span = self.def(later).span;
            self.report_with_label(
                rule,
                span,
                format!("the module already declares `{name}`"),
                first_span,
                "first declared here",
            );
        }
        let mut overloads: Vec<_> = self
            .namespace_functions
            .iter()
            .filter(|(_, defs)| defs.len() > 1)
            .map(|((owner, name), defs)| (*owner, name.clone(), defs.clone()))
            .collect();
        overloads.sort_by_key(|(owner, name, _)| (*owner, name.clone()));
        for (owner, name, defs) in overloads {
            let owner_name = self.def(owner).name.clone();
            let first_span = self.def(defs[0]).span;
            for later in &defs[1..] {
                let span = self.def(*later).span;
                self.report_with_label(
                    functions::declaration::NO_OVERLOADING,
                    span,
                    format!("`{owner_name}` already has a function named `{name}`"),
                    first_span,
                    "first declared here",
                );
            }
        }
    }

    pub(crate) fn check_prelude_clash(&mut self) {
        let Some(prelude_module) = self.prelude else {
            return;
        };
        let mut clashes = Vec::new();
        for (index, table) in self.tops.iter().enumerate() {
            if index == prelude_module.0 as usize {
                continue;
            }
            let mut named: Vec<_> = table.iter().collect();
            named.sort_by_key(|(name, _)| name.as_str());
            for (name, defs) in named {
                if !self.tops[prelude_module.0 as usize].contains_key(name) {
                    continue;
                }
                for def in defs {
                    if !self.is_library(self.def(*def).file) {
                        clashes.push((*def, name.clone()));
                    }
                }
            }
        }
        for (def, name) in clashes {
            let span = self.def(def).span;
            self.report(
                prelude::NAME_CLASH,
                span,
                format!("`{name}` is a name of the prelude, so a program can't declare it"),
            );
        }
    }

    pub(crate) fn qualified_function_exists(
        &self,
        file: tero_base::FileId,
        module: tero_project::ModuleId,
        text: &str,
    ) -> bool {
        self.defs_in_scope(file, module)
            .iter()
            .copied()
            .any(|def| match self.def(def).kind {
                DefKind::Type | DefKind::Effect => {
                    self.out.members.contains_key(&(def, text.to_string()))
                }
                DefKind::Machine => crate::names::machine_operation(text).is_some(),
                _ => false,
            })
    }
}
