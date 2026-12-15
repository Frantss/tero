use std::collections::HashMap;

use tero_ast::{FileAst, Item};
use tero_project::ModuleId;
use tero_rules::{modules, names};

use crate::names::{is_pascal, is_snake};
use crate::state::Resolver;
use crate::{DefId, DefKind, Res};

impl Resolver<'_> {
    pub(crate) fn import_files(&mut self) {
        let program = self.program;
        for file in &program.files {
            if let Some(module) = self.module_of(file.file) {
                self.import_file(file, module);
            }
        }
    }

    pub(crate) fn check_unused_imports(&mut self) {
        let program = self.program;
        for file in &program.files {
            if self.is_library(file.file) {
                continue;
            }
            let Some(table) = self.imports.get(&file.file) else {
                continue;
            };
            let mut unused = Vec::new();
            for import in &file.imports {
                for item in &import.items {
                    let effective = item.alias.as_ref().unwrap_or(&item.name);
                    let used = self
                        .used_imports
                        .borrow()
                        .contains(&(file.file, effective.text.clone()));
                    if !used && table.contains_key(&effective.text) {
                        unused.push((effective.span, effective.text.clone()));
                    }
                }
            }
            for (span, name) in unused {
                self.report(
                    modules::import::UNUSED,
                    span,
                    format!("the import `{name}` is never used"),
                );
            }
        }
    }

    fn declares_member(&self, target: ModuleId, name: &str) -> bool {
        let variant = self.out.defs.iter().any(|def| {
            def.module == target && def.name == name && matches!(def.kind, DefKind::Variant { .. })
        });
        let namespace_function = self.program.files.iter().any(|file| {
            self.module_of(file.file) == Some(target)
                && file.items.iter().any(|item| {
                    matches!(item, Item::Function(decl) if decl.namespace.is_some() && decl.name.text == name)
                })
        });
        variant || namespace_function
    }

    fn import_file(&mut self, file: &FileAst, module: ModuleId) {
        let mut originals: HashMap<&str, usize> = HashMap::new();
        for import in &file.imports {
            for item in &import.items {
                *originals.entry(item.name.text.as_str()).or_default() += 1;
            }
        }
        let mut table: HashMap<String, DefId> = HashMap::new();
        for (index, import) in file.imports.iter().enumerate() {
            let Some(target) = self.graph.import_target(file.file, index as u32) else {
                continue;
            };
            for item in &import.items {
                let def = self.first_top(target, &item.name.text);
                if def.is_none() {
                    let effective = item.alias.as_ref().unwrap_or(&item.name);
                    self.failed_imports
                        .entry(file.file)
                        .or_default()
                        .insert(effective.text.clone());
                }
                match def {
                    Some(def) => {
                        self.out.names.insert(item.name.id, Res::Def(def));
                    }
                    None if self.declares_member(target, &item.name.text) => {
                        self.report(
                            modules::import::MEMBER,
                            item.name.span,
                            format!(
                                "`{}` is a variant or a function in a type's namespace: import the type and write the name after it",
                                item.name.text
                            ),
                        );
                    }
                    None => {
                        let path = self.graph.module(target).path.clone();
                        self.report(
                            modules::visible::DECLARATIONS,
                            item.name.span,
                            format!("module `{path}` declares no `{}` to import", item.name.text),
                        );
                    }
                }
                let effective = match &item.alias {
                    Some(alias) => alias,
                    None => &item.name,
                };
                if let Some(alias) = &item.alias {
                    let collides = originals[item.name.text.as_str()] > 1
                        || self.tops[module.0 as usize].contains_key(&item.name.text);
                    if !collides {
                        self.report(
                            modules::import::RENAME,
                            alias.span,
                            format!(
                                "`{}` collides with nothing, so it needs no rename",
                                item.name.text
                            ),
                        );
                    }
                    let pascal_kind = is_pascal(&item.name.text);
                    let fits = if pascal_kind {
                        is_pascal(&alias.text)
                    } else {
                        is_snake(&alias.text)
                    };
                    if !fits {
                        let wanted = if pascal_kind {
                            "PascalCase"
                        } else {
                            "snake_case"
                        };
                        self.report(
                            names::case::ENFORCED,
                            alias.span,
                            format!(
                                "the name `{}` for `{}` must be {wanted}",
                                alias.text, item.name.text
                            ),
                        );
                    }
                }
                let Some(def) = def else { continue };
                let rule = if is_pascal(&effective.text) {
                    names::space::PASCAL_TOP
                } else {
                    names::space::SNAKE_TOP
                };
                let declared = self.first_top(module, &effective.text);
                let earlier = table.get(&effective.text).copied();
                if let Some(other) = declared.or(earlier)
                    && other != def
                {
                    let first = self.def(other).span;
                    self.report_with_label(
                        rule,
                        effective.span,
                        format!(
                            "the name `{}` already refers to another declaration",
                            effective.text
                        ),
                        first,
                        "the other declaration",
                    );
                    continue;
                }
                table.entry(effective.text.clone()).or_insert(def);
            }
        }
        self.imports.insert(file.file, table);
    }
}
