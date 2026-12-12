use crate::diagnostic::Diagnostic;
use crate::project::{ModuleOrigin, ModulePath, SourceSet};
use crate::resolve::{ModuleId, ModuleInfo};
use crate::syntax::ast::{self, Item};

pub fn build(sources: &SourceSet, files: &[ast::File]) -> Result<Vec<ModuleInfo>, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut modules: Vec<ModuleInfo> = sources
        .modules
        .iter()
        .enumerate()
        .map(|(index, module)| ModuleInfo {
            id: ModuleId(index as u32),
            path: module.path.clone(),
            origin: module.origin,
            layer: None,
            files: module.files.clone(),
            exports: Vec::new(),
        })
        .collect();

    let layers = match &sources.project {
        Some(project) => {
            let project_file = file(files, project.file);
            project_layers(&project_file.items, project_file.span, &mut diagnostics)
        }
        None => Vec::new(),
    };

    for (index, source_module) in sources.modules.iter().enumerate() {
        let module_file = source_module.module_file;
        match module_file {
            Some(module_file) => {
                let items = &file(files, module_file).items;
                check_module_declaration(items, &mut diagnostics);
                match source_module.origin {
                    ModuleOrigin::Project => apply_layer(
                        &mut modules[index],
                        items,
                        &layers,
                        file(files, module_file).span,
                        &mut diagnostics,
                    ),
                    ModuleOrigin::Std | ModuleOrigin::Host => {
                        for item in items {
                            if let Item::Layer(layer) = item {
                                diagnostics.push(Diagnostic::new(
                                    "only project modules declare a layer",
                                    layer.span,
                                ));
                            }
                        }
                    }
                    ModuleOrigin::Standalone => {}
                }
                for file_id in &source_module.files {
                    if *file_id == module_file {
                        continue;
                    }
                    check_code_file(&file(files, *file_id).items, false, &mut diagnostics);
                }
            }
            None => {
                for file_id in &source_module.files {
                    check_code_file(&file(files, *file_id).items, true, &mut diagnostics);
                }
            }
        }
    }

    if let Some(project) = &sources.project {
        modules.push(ModuleInfo {
            id: ModuleId(modules.len() as u32),
            path: ModulePath("/".to_string()),
            origin: ModuleOrigin::Project,
            layer: None,
            files: vec![project.file],
            exports: Vec::new(),
        });
    }

    if diagnostics.is_empty() {
        Ok(modules)
    } else {
        Err(diagnostics)
    }
}

fn file(files: &[ast::File], id: crate::source::FileId) -> &ast::File {
    &files[id.0 as usize]
}

fn project_layers(
    items: &[Item],
    file_span: crate::span::Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<String> {
    let declarations: Vec<&ast::LayersDeclaration> = items
        .iter()
        .filter_map(|item| match item {
            Item::Layers(declaration) => Some(declaration),
            _ => None,
        })
        .collect();
    let Some(declaration) = declarations.first() else {
        diagnostics.push(Diagnostic::new(
            "project.tero must declare `layers [...]`",
            file_span,
        ));
        return Vec::new();
    };
    if items.len() != 1 {
        diagnostics.push(Diagnostic::new(
            "project.tero holds only `layers [...]`",
            items.get(1).map_or(file_span, item_span),
        ));
    }
    let mut layers = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for name in &declaration.names {
        if !seen.insert(name.name.clone()) {
            diagnostics.push(Diagnostic::new(
                format!("layer `{}` is listed twice", name.name),
                name.span,
            ));
        }
        layers.push(name.name.clone());
    }
    layers
}

fn apply_layer(
    module: &mut ModuleInfo,
    items: &[Item],
    layers: &[String],
    file_span: crate::span::Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let declarations: Vec<&ast::LayerDeclaration> = items
        .iter()
        .filter_map(|item| match item {
            Item::Layer(declaration) => Some(declaration),
            _ => None,
        })
        .collect();
    match declarations.as_slice() {
        [declaration] => {
            let name = &declaration.name.name;
            if layers.contains(name) {
                module.layer = Some(name.clone());
            } else {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "unknown layer `{name}`; the project's layers are [{}]",
                        layers.join(", ")
                    ),
                    declaration.span,
                ));
            }
        }
        [] => diagnostics.push(Diagnostic::new(
            format!(
                "module `{}` must declare its layer with `layer name;`",
                module.path.0
            ),
            file_span,
        )),
        [_, second, ..] => diagnostics.push(Diagnostic::new(
            "mod.tero holds only `layer`, imports and `export`",
            second.span,
        )),
    }
}

fn check_module_declaration(items: &[Item], diagnostics: &mut Vec<Diagnostic>) {
    let mut exports = 0;
    for item in items {
        match item {
            Item::Import(_) | Item::Layer(_) => {}
            Item::Export(declaration) => {
                exports += 1;
                if exports > 1 {
                    diagnostics.push(Diagnostic::new(
                        "mod.tero holds only `layer`, imports and `export`",
                        declaration.span,
                    ));
                }
            }
            other => diagnostics.push(Diagnostic::new(
                "mod.tero holds only `layer`, imports and `export`",
                item_span(other),
            )),
        }
    }
}

fn check_code_file(items: &[Item], standalone: bool, diagnostics: &mut Vec<Diagnostic>) {
    for item in items {
        match item {
            Item::Export(declaration) => diagnostics.push(Diagnostic::new(
                "`export` belongs in mod.tero",
                declaration.span,
            )),
            Item::Layer(declaration) => {
                let message = if standalone {
                    "only project modules declare a layer"
                } else {
                    "`layer` belongs in mod.tero"
                };
                diagnostics.push(Diagnostic::new(message, declaration.span))
            }
            Item::Layers(declaration) => diagnostics.push(Diagnostic::new(
                "`layers` belongs in project.tero",
                declaration.span,
            )),
            _ => {}
        }
    }
}

fn item_span(item: &Item) -> crate::span::Span {
    match item {
        Item::Import(item) => item.span,
        Item::Layer(item) => item.span,
        Item::Layers(item) => item.span,
        Item::Export(item) => item.span,
        Item::Type(item) => item.span,
        Item::TypeAlias(item) => item.span,
        Item::Effect(item) => item.span,
        Item::Function(item) => item.span,
        Item::Handler(item) => item.span,
        Item::HandlerGroup(item) => item.span,
        Item::Machine(item) => item.span,
    }
}

#[cfg(test)]
pub(crate) mod fixture;

#[cfg(test)]
mod tests {
    use super::fixture;
    use fixture::{export, function, layer, layers, main_function};

    #[test]
    fn requires_layers_in_project_tero() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![]),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("project.tero must declare `layers [...]`");
    }

    #[test]
    fn rejects_extra_items_in_project_tero() {
        let fixture = fixture::project(
            "app",
            &[
                (
                    "project.tero",
                    vec![layers(&["domain"]), function("helper", &[], "Unit")],
                ),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("project.tero holds only `layers [...]`");
    }

    #[test]
    fn mod_tero_holds_only_layers_imports_and_export() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![layer("domain"), function("helper", &[], "Unit")],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("mod.tero holds only `layer`, imports and `export`");
    }

    #[test]
    fn reports_a_second_export_in_mod_tero() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![layer("domain"), export(&["main"]), export(&["main"])],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("mod.tero holds only `layer`, imports and `export`");
    }

    #[test]
    fn reports_export_in_a_code_file() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![main_function(), export(&["main"])]),
            ],
        );
        fixture.assert_error("`export` belongs in mod.tero");
    }

    #[test]
    fn reports_layer_in_a_code_file() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![layer("domain"), main_function()]),
            ],
        );
        fixture.assert_error("`layer` belongs in mod.tero");
    }

    #[test]
    fn reports_layers_in_a_code_file() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![layers(&["domain"]), main_function()]),
            ],
        );
        fixture.assert_error("`layers` belongs in project.tero");
    }

    #[test]
    fn requires_a_layer_in_every_project_module() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", vec![export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("module `/app` must declare its layer with `layer name;`");
    }

    #[test]
    fn reports_unknown_layers() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain", "services"])]),
                ("app/mod.tero", vec![layer("delivery"), export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture
            .assert_error("unknown layer `delivery`; the project's layers are [domain, services]");
    }

    #[test]
    fn reports_a_layer_in_a_library_module() {
        let mut fixture = fixture::standalone(vec![main_function()]);
        fixture.set_file(
            "<library>/std/core/mod.tero",
            vec![layer("domain"), export(&["Int"])],
        );
        fixture.assert_error("only project modules declare a layer");
    }

    #[test]
    fn reports_a_layer_in_a_standalone_file() {
        let fixture = fixture::standalone(vec![layer("domain"), main_function()]);
        fixture.assert_error("only project modules declare a layer");
    }

    #[test]
    fn accepts_a_module_declaration_with_imports_and_exports() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain", "services"])]),
                (
                    "app/mod.tero",
                    vec![layer("services"), export(&["main", "helper"])],
                ),
                (
                    "app/main.tero",
                    vec![main_function(), function("helper", &[], "Unit")],
                ),
            ],
        );
        fixture.assert_resolves();
    }

    #[test]
    fn accepts_a_project_module_without_exports() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", vec![layer("domain"), export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
                ("app/empty/mod.tero", vec![layer("domain")]),
            ],
        );
        fixture.assert_resolves();
    }

    #[test]
    fn reports_a_layer_name_that_is_listed_twice() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain", "app", "domain"])]),
                ("app/mod.tero", vec![layer("app"), export(&["main"])]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("layer `domain` is listed twice");
        assert!(fixture.diagnostics()[0].span.is_some());
    }

    #[test]
    fn reports_the_project_root_as_an_unknown_module() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        layer("domain"),
                        fixture::plain_import("/", &["load"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("unknown module `/`");
    }
}
