use std::collections::HashMap;

use crate::diagnostic::Diagnostic;
use crate::project::{ModuleOrigin, SourceSet};
use crate::resolve::{
    BuiltinConstraint, BuiltinType, Definition, DefinitionId, DefinitionKind, FileRole, ItemIndex,
    ModuleId, ModuleInfo, ParsedFile, ResolvedProgram, Scope,
};
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::{self, Item};

const BUILTIN_TYPES: [(BuiltinType, &str); 11] = [
    (BuiltinType::Bool, "Bool"),
    (BuiltinType::Int, "Int"),
    (BuiltinType::Float, "Float"),
    (BuiltinType::Decimal, "Decimal"),
    (BuiltinType::String, "String"),
    (BuiltinType::Unit, "Unit"),
    (BuiltinType::Never, "Never"),
    (BuiltinType::NonZero, "NonZero"),
    (BuiltinType::Array, "Array"),
    (BuiltinType::Map, "Map"),
    (BuiltinType::Set, "Set"),
];

const BUILTIN_CONSTRAINTS: [(BuiltinConstraint, &str); 5] = [
    (BuiltinConstraint::Effects, "Effects"),
    (BuiltinConstraint::Key, "Key"),
    (BuiltinConstraint::Ordered, "Ordered"),
    (BuiltinConstraint::Printable, "Printable"),
    (BuiltinConstraint::Number, "Number"),
];

struct PendingNamespace {
    function: DefinitionId,
    module: ModuleId,
    type_name: String,
    member: String,
    span: Span,
}

pub fn declare(
    sources: SourceSet,
    files: Vec<ast::File>,
    modules: Vec<ModuleInfo>,
    node_count: u32,
) -> Result<ResolvedProgram, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut definitions: Vec<Definition> = Vec::new();
    let mut spaces: Vec<Scope> = modules.iter().map(|_| Scope::default()).collect();
    let mut namespaces: HashMap<DefinitionId, HashMap<String, DefinitionId>> = HashMap::new();
    let mut pending: Vec<PendingNamespace> = Vec::new();

    let roles = file_roles(
        sources.project.as_ref().map(|project| project.file),
        &modules,
    );

    if let Some(module) = modules
        .iter()
        .find(|module| module.path.0 == "std/core")
        .map(|module| module.id)
    {
        for (builtin, name) in BUILTIN_TYPES {
            let definition = add_definition(
                &mut definitions,
                name.to_string(),
                module,
                DefinitionKind::BuiltinType(builtin),
                None,
            );
            spaces[module.0 as usize]
                .types
                .insert(name.to_string(), definition);
        }
        for (constraint, name) in BUILTIN_CONSTRAINTS {
            let definition = add_definition(
                &mut definitions,
                name.to_string(),
                module,
                DefinitionKind::Constraint(constraint),
                None,
            );
            spaces[module.0 as usize]
                .types
                .insert(name.to_string(), definition);
        }
    }

    for file in &files {
        let module = roles[&file.id].0;
        let module_info = &modules[module.0 as usize];
        for (index, item) in file.items.iter().enumerate() {
            let item_index = ItemIndex {
                file: file.id,
                index,
            };
            match item {
                Item::Type(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::Type(item_index),
                        Some(declaration.span),
                    );
                    let duplicate = spaces[module.0 as usize].types.contains_key(name);
                    insert_name(
                        &mut spaces[module.0 as usize].types,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                    if !duplicate {
                        match &declaration.definition {
                            ast::TypeDefinition::Sum(variants) => {
                                for (variant_index, variant) in variants.iter().enumerate() {
                                    let variant_name = &variant.name.name;
                                    let variant_definition = add_definition(
                                        &mut definitions,
                                        variant_name.clone(),
                                        module,
                                        DefinitionKind::Variant {
                                            parent: definition,
                                            index: variant_index as u32,
                                        },
                                        Some(variant.span),
                                    );
                                    insert_name(
                                        &mut spaces[module.0 as usize].values,
                                        variant_name,
                                        variant_definition,
                                        variant.span,
                                        module_info,
                                        &mut diagnostics,
                                    );
                                }
                            }
                            _ => insert_name(
                                &mut spaces[module.0 as usize].values,
                                name,
                                definition,
                                declaration.span,
                                module_info,
                                &mut diagnostics,
                            ),
                        }
                    }
                }
                Item::TypeAlias(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::TypeAlias(item_index),
                        Some(declaration.span),
                    );
                    insert_name(
                        &mut spaces[module.0 as usize].types,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                }
                Item::Effect(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::Effect(item_index),
                        Some(declaration.span),
                    );
                    insert_name(
                        &mut spaces[module.0 as usize].types,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                }
                Item::Function(declaration) => {
                    let member = &declaration.name.name;
                    let full_name = match &declaration.name.namespace {
                        Some(namespace) => format!("{}.{}", namespace.name, member.name),
                        None => member.name.clone(),
                    };
                    let definition = add_definition(
                        &mut definitions,
                        full_name,
                        module,
                        DefinitionKind::Function {
                            item: item_index,
                            namespace: None,
                        },
                        Some(declaration.span),
                    );
                    match &declaration.name.namespace {
                        Some(namespace) => pending.push(PendingNamespace {
                            function: definition,
                            module,
                            type_name: namespace.name.clone(),
                            member: member.name.clone(),
                            span: declaration.name.span,
                        }),
                        None => insert_name(
                            &mut spaces[module.0 as usize].values,
                            &member.name,
                            definition,
                            declaration.span,
                            module_info,
                            &mut diagnostics,
                        ),
                    }
                }
                Item::Handler(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::Handler(item_index),
                        Some(declaration.span),
                    );
                    insert_name(
                        &mut spaces[module.0 as usize].values,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                }
                Item::HandlerGroup(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::HandlerGroup(item_index),
                        Some(declaration.span),
                    );
                    insert_name(
                        &mut spaces[module.0 as usize].values,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                }
                Item::Machine(declaration) => {
                    let name = &declaration.name.name;
                    let definition = add_definition(
                        &mut definitions,
                        name.clone(),
                        module,
                        DefinitionKind::Machine(item_index),
                        Some(declaration.span),
                    );
                    insert_name(
                        &mut spaces[module.0 as usize].values,
                        name,
                        definition,
                        declaration.span,
                        module_info,
                        &mut diagnostics,
                    );
                }
                Item::Import(_) | Item::Layer(_) | Item::Layers(_) | Item::Export(_) => {}
            }
        }
    }

    for pending_namespace in &pending {
        let target = spaces[pending_namespace.module.0 as usize]
            .types
            .get(&pending_namespace.type_name)
            .copied()
            .filter(|definition| {
                matches!(
                    definitions[definition.0 as usize].kind,
                    DefinitionKind::Type(_)
                        | DefinitionKind::BuiltinType(_)
                        | DefinitionKind::Effect(_)
                )
            });
        match target {
            Some(target) => {
                if let DefinitionKind::Function { namespace, .. } =
                    &mut definitions[pending_namespace.function.0 as usize].kind
                {
                    *namespace = Some(target);
                }
                let members = namespaces.entry(target).or_default();
                if members.contains_key(&pending_namespace.member) {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "`{}.{}` is declared twice in module `{}`",
                            pending_namespace.type_name,
                            pending_namespace.member,
                            modules[pending_namespace.module.0 as usize].path.0
                        ),
                        pending_namespace.span,
                    ));
                } else {
                    members.insert(pending_namespace.member.clone(), pending_namespace.function);
                }
            }
            None => diagnostics.push(Diagnostic::new(
                format!(
                    "`{}.{}` must be declared in the module that declares `{}`",
                    pending_namespace.type_name,
                    pending_namespace.member,
                    pending_namespace.type_name
                ),
                pending_namespace.span,
            )),
        }
    }

    for definition in &definitions {
        let Some(span) = definition.span else {
            continue;
        };
        let native = match definition.kind {
            DefinitionKind::Function { item, .. } => matches!(
                files[item.file.0 as usize].items.get(item.index),
                Some(Item::Function(declaration)) if declaration.body.is_none()
            ),
            DefinitionKind::Handler(item) => matches!(
                files[item.file.0 as usize].items.get(item.index),
                Some(Item::Handler(declaration)) if declaration.body.is_none()
            ),
            _ => false,
        };
        if native
            && !matches!(
                modules[definition.module.0 as usize].origin,
                ModuleOrigin::Std | ModuleOrigin::Host
            )
        {
            diagnostics.push(Diagnostic::new(
                "only std and host modules declare functions and handlers without a body",
                span,
            ));
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let parsed_files = files
        .into_iter()
        .map(|file| {
            let (module, role) = roles[&file.id];
            let scope = spaces[module.0 as usize].clone();
            ParsedFile {
                id: file.id,
                module,
                role,
                ast: file,
                scope,
            }
        })
        .collect();

    Ok(ResolvedProgram {
        sources: sources.sources,
        entry: sources.entry,
        files: parsed_files,
        modules,
        definitions,
        namespaces,
        main: DefinitionId(0),
        node_count,
    })
}

fn file_roles(
    project_file: Option<FileId>,
    modules: &[ModuleInfo],
) -> HashMap<FileId, (ModuleId, FileRole)> {
    let mut roles = HashMap::new();
    for module in modules {
        for file in &module.files {
            let role = if Some(*file) == project_file {
                FileRole::Project
            } else if module.origin != ModuleOrigin::Standalone
                && module.files.first() == Some(file)
            {
                FileRole::ModuleDeclaration
            } else {
                FileRole::Code
            };
            roles.insert(*file, (module.id, role));
        }
    }
    roles
}

fn add_definition(
    definitions: &mut Vec<Definition>,
    name: String,
    module: ModuleId,
    kind: DefinitionKind,
    span: Option<Span>,
) -> DefinitionId {
    let id = DefinitionId(definitions.len() as u32);
    definitions.push(Definition {
        id,
        name,
        module,
        kind,
        span,
    });
    id
}

fn insert_name(
    space: &mut HashMap<String, DefinitionId>,
    name: &str,
    definition: DefinitionId,
    span: Span,
    module: &ModuleInfo,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if space.contains_key(name) {
        diagnostics.push(Diagnostic::new(
            format!("`{name}` is declared twice in module `{}`", module.path.0),
            span,
        ));
    } else {
        space.insert(name.to_string(), definition);
    }
}

#[cfg(test)]
mod tests {
    use crate::resolve::modules::fixture;
    use crate::resolve::{BuiltinConstraint, BuiltinType, DefinitionId, DefinitionKind};
    use crate::source::FileId;
    use fixture::{
        brand_type, export, function, layers, main_function, native_function, native_handler,
        record_type, sum_type,
    };

    #[test]
    fn injects_the_builtins_into_std_core() {
        let program = fixture::standalone(vec![main_function()]).program();
        assert_eq!(program.definition(DefinitionId(0)).name, "Bool");
        assert_eq!(
            program.definition(DefinitionId(0)).kind,
            DefinitionKind::BuiltinType(BuiltinType::Bool)
        );
        assert_eq!(program.definition(DefinitionId(10)).name, "Set");
        assert_eq!(program.definition(DefinitionId(11)).name, "Effects");
        assert_eq!(
            program.definition(DefinitionId(15)).kind,
            DefinitionKind::Constraint(BuiltinConstraint::Number)
        );
        assert_eq!(
            program.modules[program.definition(DefinitionId(0)).module.0 as usize]
                .path
                .0,
            "std/core"
        );
        let main = program.definition(DefinitionId(16));
        assert_eq!(main.name, "main");
        assert_eq!(program.main, DefinitionId(16));
    }

    #[test]
    fn places_a_sums_variants_right_after_its_type() {
        let program = fixture::standalone(vec![
            sum_type("Shape", &["Circle", "Square"]),
            main_function(),
        ])
        .program();
        let scope = program.file(FileId(0)).scope.clone();
        let shape = scope.types["Shape"];
        assert_eq!(program.definition(shape).name, "Shape");
        assert_eq!(
            program.definition(DefinitionId(shape.0 + 1)).kind,
            DefinitionKind::Variant {
                parent: shape,
                index: 0
            }
        );
        assert_eq!(
            program.definition(DefinitionId(shape.0 + 2)).kind,
            DefinitionKind::Variant {
                parent: shape,
                index: 1
            }
        );
        assert_eq!(scope.values["Circle"], DefinitionId(shape.0 + 1));
        assert_eq!(scope.values["Square"], DefinitionId(shape.0 + 2));
        assert!(!scope.values.contains_key("Shape"));
    }

    #[test]
    fn a_sum_and_a_variant_can_share_a_name() {
        fixture::standalone(vec![sum_type("Primary", &["Primary"]), main_function()])
            .assert_resolves();
    }

    #[test]
    fn record_and_brand_names_are_constructors() {
        let program = fixture::standalone(vec![
            record_type("Invoice"),
            brand_type("InvoiceId"),
            main_function(),
        ])
        .program();
        let scope = program.file(FileId(0)).scope.clone();
        assert_eq!(scope.types["Invoice"], scope.values["Invoice"]);
        assert_eq!(scope.types["InvoiceId"], scope.values["InvoiceId"]);
    }

    #[test]
    fn namespace_functions_attach_to_their_type() {
        let fixture = fixture::standalone(vec![
            record_type("Duration"),
            function("Duration.seconds", &[("count", "Int")], "Duration"),
            main_function(),
        ]);
        let program = fixture.program();
        let scope = program.file(FileId(0)).scope.clone();
        let duration = scope.types["Duration"];
        let seconds = program.namespaces[&duration]["seconds"];
        assert_eq!(program.definition(seconds).name, "Duration.seconds");
        assert_eq!(
            program.definition(seconds).kind,
            DefinitionKind::Function {
                item: crate::resolve::ItemIndex {
                    file: FileId(0),
                    index: 1
                },
                namespace: Some(duration)
            }
        );
        assert!(!scope.values.contains_key("seconds"));
        assert!(!scope.values.contains_key("Duration.seconds"));
    }

    #[test]
    fn builtin_namespaces_attach_to_builtins() {
        let program = fixture::standalone(vec![main_function()]).program();
        let array = program
            .definitions
            .iter()
            .find(|definition| {
                definition.name == "Array"
                    && matches!(
                        definition.kind,
                        DefinitionKind::BuiltinType(BuiltinType::Array)
                    )
            })
            .unwrap()
            .id;
        let members = &program.namespaces[&array];
        assert!(members.contains_key("map"));
        assert!(members.contains_key("length"));
    }

    #[test]
    fn reports_duplicate_declarations_in_a_module() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![fixture::layer("domain"), export(&["main"])],
                ),
                ("app/a.tero", vec![function("load", &[], "Unit")]),
                ("app/b.tero", vec![function("load", &[], "Unit")]),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("`load` is declared twice in module `/app`");
    }

    #[test]
    fn reports_namespace_functions_in_another_module() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![fixture::layer("domain"), export(&["main"])],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "app/time.tero",
                    vec![function("Duration.seconds", &[], "Int")],
                ),
            ],
        );
        fixture.assert_error(
            "`Duration.seconds` must be declared in the module that declares `Duration`",
        );
    }

    #[test]
    fn reports_a_namespace_function_declared_twice() {
        let fixture = fixture::standalone(vec![
            record_type("Duration"),
            function("Duration.seconds", &[], "Int"),
            function("Duration.seconds", &[], "Int"),
            main_function(),
        ]);
        fixture.assert_error("`Duration.seconds` is declared twice");
    }

    #[test]
    fn reports_native_functions_outside_library_modules() {
        let fixture =
            fixture::standalone(vec![native_function("fetch", &[], "Unit"), main_function()]);
        fixture.assert_error(
            "only std and host modules declare functions and handlers without a body",
        );
    }

    #[test]
    fn reports_native_handlers_outside_library_modules() {
        let fixture =
            fixture::standalone(vec![native_handler("quiet_log", "Log"), main_function()]);
        fixture.assert_error(
            "only std and host modules declare functions and handlers without a body",
        );
    }
}
