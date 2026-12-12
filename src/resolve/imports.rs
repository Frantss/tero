use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostic;
use crate::project::{EntryModule, ModuleOrigin, ModulePath};
use crate::resolve::{
    DefinitionId, DefinitionKind, FileRole, ModuleId, ModuleInfo, ParsedFile, ResolvedProgram,
    Scope,
};
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::{self, Item, TypeExpressionKind};

struct ImportContext<'a> {
    spaces: &'a [Scope],
    export_sets: &'a [HashSet<DefinitionId>],
    variants: &'a HashMap<DefinitionId, Vec<DefinitionId>>,
    namespaces: &'a HashMap<DefinitionId, HashMap<String, DefinitionId>>,
    modules: &'a [ModuleInfo],
}

struct ExportContext<'a> {
    module: &'a ModuleInfo,
    space: &'a Scope,
    variants: &'a HashMap<DefinitionId, Vec<DefinitionId>>,
    namespaces: &'a HashMap<DefinitionId, HashMap<String, DefinitionId>>,
    imported_names: &'a HashSet<String>,
}

struct ImportSite {
    module: ModuleId,
    file: FileId,
    path: String,
    path_span: Span,
    names: Vec<ast::ImportName>,
}

pub fn resolve_imports(program: &mut ResolvedProgram) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let spaces = module_spaces(program);
    let variants = variant_definitions(program);
    let declarations = module_declarations(program);
    let exports = validate_exports(program, &declarations, &spaces, &variants, &mut diagnostics);
    for (index, module_exports) in exports.into_iter().enumerate() {
        program.modules[index].exports = module_exports;
    }
    let export_sets: Vec<HashSet<DefinitionId>> = program
        .modules
        .iter()
        .map(|module| module.exports.iter().copied().collect())
        .collect();
    let sites = import_sites(program);
    let targets = resolve_targets(program, &sites, &mut diagnostics);
    let context = ImportContext {
        spaces: &spaces,
        export_sets: &export_sets,
        variants: &variants,
        namespaces: &program.namespaces,
        modules: &program.modules,
    };
    let scopes = build_scopes(
        &program.files,
        &declarations,
        &sites,
        &targets,
        &context,
        &mut diagnostics,
    );
    for (file, scope) in program.files.iter_mut().zip(scopes) {
        file.scope = scope;
    }
    validate_namespace_references(program, &mut diagnostics);
    detect_cycles(program, &sites, &targets, &mut diagnostics);
    set_main(program, &spaces, &mut diagnostics);

    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

fn module_declarations(program: &ResolvedProgram) -> HashMap<ModuleId, FileId> {
    program
        .files
        .iter()
        .filter(|file| file.role == FileRole::ModuleDeclaration)
        .map(|file| (file.module, file.id))
        .collect()
}

fn module_spaces(program: &ResolvedProgram) -> Vec<Scope> {
    let mut spaces = vec![Scope::default(); program.modules.len()];
    for definition in &program.definitions {
        if definition.name.contains('.') {
            continue;
        }
        let space = &mut spaces[definition.module.0 as usize];
        match definition.kind {
            DefinitionKind::Function { .. }
            | DefinitionKind::Handler(_)
            | DefinitionKind::HandlerGroup(_)
            | DefinitionKind::Machine(_)
            | DefinitionKind::Variant { .. } => {
                space
                    .values
                    .entry(definition.name.clone())
                    .or_insert(definition.id);
            }
            DefinitionKind::Type(item) => {
                space
                    .types
                    .entry(definition.name.clone())
                    .or_insert(definition.id);
                let is_sum = matches!(
                    program.item(item),
                    Item::Type(declaration)
                        if matches!(declaration.definition, ast::TypeDefinition::Sum(_))
                );
                if !is_sum {
                    space
                        .values
                        .entry(definition.name.clone())
                        .or_insert(definition.id);
                }
            }
            DefinitionKind::TypeAlias(_)
            | DefinitionKind::Effect(_)
            | DefinitionKind::BuiltinType(_)
            | DefinitionKind::Constraint(_) => {
                space
                    .types
                    .entry(definition.name.clone())
                    .or_insert(definition.id);
            }
        }
    }
    spaces
}

fn variant_definitions(program: &ResolvedProgram) -> HashMap<DefinitionId, Vec<DefinitionId>> {
    let mut grouped: HashMap<DefinitionId, Vec<(u32, DefinitionId)>> = HashMap::new();
    for definition in &program.definitions {
        if let DefinitionKind::Variant { parent, index } = definition.kind {
            grouped
                .entry(parent)
                .or_default()
                .push((index, definition.id));
        }
    }
    grouped
        .into_iter()
        .map(|(parent, mut variants)| {
            variants.sort_by_key(|(index, _)| *index);
            (
                parent,
                variants.into_iter().map(|(_, id)| id).collect::<Vec<_>>(),
            )
        })
        .collect()
}

fn validate_exports(
    program: &ResolvedProgram,
    declarations: &HashMap<ModuleId, FileId>,
    spaces: &[Scope],
    variants: &HashMap<DefinitionId, Vec<DefinitionId>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Vec<DefinitionId>> {
    let mut exports = Vec::new();
    for module in &program.modules {
        let mut definitions = Vec::new();
        let mut exported_names = HashSet::new();
        let Some(&module_file) = declarations.get(&module.id) else {
            exports.push(definitions);
            continue;
        };
        let mut imported_names = HashSet::new();
        let mut export_declarations = Vec::new();
        for item in &program.files[module_file.0 as usize].ast.items {
            match item {
                Item::Import(import) => {
                    for name in &import.names {
                        imported_names.insert(name.name.name.clone());
                    }
                }
                Item::Export(declaration) => export_declarations.push(declaration),
                _ => {}
            }
        }
        for declaration in export_declarations {
            for name in &declaration.names {
                validate_export(
                    &ExportContext {
                        module,
                        space: &spaces[module.id.0 as usize],
                        variants,
                        namespaces: &program.namespaces,
                        imported_names: &imported_names,
                    },
                    &mut exported_names,
                    &mut definitions,
                    name,
                    diagnostics,
                );
            }
        }
        exports.push(definitions);
    }
    exports
}

fn validate_export(
    context: &ExportContext,
    exported_names: &mut HashSet<String>,
    definitions: &mut Vec<DefinitionId>,
    name: &ast::QualifiedName,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let module = context.module;
    let space = context.space;
    let variants = context.variants;
    let namespaces = context.namespaces;
    let imported_names = context.imported_names;
    let text = match &name.namespace {
        Some(namespace) => format!("{}.{}", namespace.name, name.name.name),
        None => name.name.name.clone(),
    };
    if !exported_names.insert(text.clone()) {
        diagnostics.push(Diagnostic::new(
            format!("`{text}` is exported twice"),
            name.span,
        ));
        return;
    }
    let found: Vec<DefinitionId> = match &name.namespace {
        Some(namespace) => space
            .types
            .get(&namespace.name)
            .and_then(|definition| namespaces.get(definition))
            .and_then(|members| members.get(&name.name.name))
            .copied()
            .into_iter()
            .collect(),
        None => {
            let mut found = Vec::new();
            if let Some(definition) = space.types.get(&text) {
                found.push(*definition);
            }
            if let Some(definition) = space.values.get(&text)
                && !found.contains(definition)
            {
                found.push(*definition);
            }
            found
        }
    };
    if found.is_empty() {
        if name.namespace.is_none() && imported_names.contains(&text) {
            diagnostics.push(Diagnostic::new(
                format!(
                    "module `{}` can't export `{text}`, which it imports; a module exports only its own names",
                    module.path.0
                ),
                name.span,
            ));
        } else {
            diagnostics.push(Diagnostic::new(
                format!("`{text}` is not declared in module `{}`", module.path.0),
                name.span,
            ));
        }
        return;
    }
    for definition in found {
        if !definitions.contains(&definition) {
            definitions.push(definition);
        }
        if let Some(imported_variants) = variants.get(&definition) {
            for &variant in imported_variants {
                if !definitions.contains(&variant) {
                    definitions.push(variant);
                }
            }
        }
    }
}

fn import_sites(program: &ResolvedProgram) -> Vec<ImportSite> {
    let mut sites = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            if let Item::Import(import) = item {
                sites.push(ImportSite {
                    module: file.module,
                    file: file.id,
                    path: import.path.clone(),
                    path_span: import.path_span,
                    names: import.names.clone(),
                });
            }
        }
    }
    sites
}

fn resolve_targets(
    program: &ResolvedProgram,
    sites: &[ImportSite],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Option<ModuleId>> {
    let layers = project_layers(program);
    sites
        .iter()
        .map(|site| resolve_target(program, &layers, site, diagnostics))
        .collect()
}

fn project_layers(program: &ResolvedProgram) -> Vec<String> {
    program
        .files
        .iter()
        .find(|file| file.role == FileRole::Project)
        .and_then(|file| {
            file.ast.items.iter().find_map(|item| match item {
                Item::Layers(declaration) => Some(
                    declaration
                        .names
                        .iter()
                        .map(|name| name.name.clone())
                        .collect(),
                ),
                _ => None,
            })
        })
        .unwrap_or_default()
}

fn resolve_target(
    program: &ResolvedProgram,
    layers: &[String],
    site: &ImportSite,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ModuleId> {
    let importing = &program.modules[site.module.0 as usize];
    if site.path.starts_with('/') {
        match importing.origin {
            ModuleOrigin::Standalone => {
                diagnostics.push(Diagnostic::new(
                    "a single file can only import `std/...` and `host/...`; run a project directory to use project modules",
                    site.path_span,
                ));
                return None;
            }
            ModuleOrigin::Std | ModuleOrigin::Host => {
                diagnostics.push(Diagnostic::new(
                    "a library module imports only `std/...` and `host/...`",
                    site.path_span,
                ));
                return None;
            }
            ModuleOrigin::Project => {}
        }
    } else if !site.path.starts_with("std/") && !site.path.starts_with("host/") {
        diagnostics.push(Diagnostic::new(
            format!("packages are not supported yet: `{}`", site.path),
            site.path_span,
        ));
        return None;
    }
    let Some(target) = program
        .modules
        .iter()
        .find(|module| module.path == ModulePath(site.path.clone()) && module.path.0 != "/")
    else {
        diagnostics.push(Diagnostic::new(
            format!("unknown module `{}`", site.path),
            site.path_span,
        ));
        return None;
    };
    if target.id == importing.id {
        diagnostics.push(Diagnostic::new(
            "a module doesn't import itself; its names are already visible",
            site.path_span,
        ));
        return None;
    }
    if importing.origin == ModuleOrigin::Project
        && target.origin == ModuleOrigin::Project
        && let (Some(importing_layer), Some(target_layer)) = (&importing.layer, &target.layer)
    {
        let importing_index = layers.iter().position(|layer| layer == importing_layer);
        let target_index = layers.iter().position(|layer| layer == target_layer);
        if let (Some(importing_index), Some(target_index)) = (importing_index, target_index)
            && target_index > importing_index
        {
            diagnostics.push(Diagnostic::new(
                format!(
                    "module `{}` (layer {importing_layer}) can't import `{}` (layer {target_layer}); a module imports only from its own or earlier layers",
                    importing.path.0, target.path.0
                ),
                site.path_span,
            ));
        }
    }
    Some(target.id)
}

fn build_scopes(
    files: &[ParsedFile],
    declarations: &HashMap<ModuleId, FileId>,
    sites: &[ImportSite],
    targets: &[Option<ModuleId>],
    context: &ImportContext,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Scope> {
    let spaces = context.spaces;
    let mut scopes: Vec<Scope> = Vec::with_capacity(files.len());
    for file in files {
        let module_file = declarations.get(&file.module).copied();
        let mut scope = match module_file {
            Some(module_file) if module_file != file.id => scopes[module_file.0 as usize].clone(),
            _ => spaces[file.module.0 as usize].clone(),
        };
        for (site_index, site) in sites.iter().enumerate() {
            if site.file != file.id {
                continue;
            }
            apply_import(site, targets[site_index], &mut scope, context, diagnostics);
        }
        scopes.push(scope);
    }
    scopes
}

fn apply_import(
    site: &ImportSite,
    target: Option<ModuleId>,
    scope: &mut Scope,
    context: &ImportContext,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(target) = target else {
        return;
    };
    let spaces = context.spaces;
    let export_sets = context.export_sets;
    let variants = context.variants;
    let namespaces = context.namespaces;
    let modules = context.modules;
    let target_space = &spaces[target.0 as usize];
    let exported = &export_sets[target.0 as usize];
    let target_path = &modules[target.0 as usize].path.0;
    let mut imported_names = HashSet::new();
    for name in &site.names {
        if !imported_names.insert(name.name.name.clone()) {
            diagnostics.push(Diagnostic::new(
                format!("`{}` is imported twice", name.name.name),
                name.name.span,
            ));
            continue;
        }
        let original = &name.name.name;
        let type_definition = target_space
            .types
            .get(original)
            .copied()
            .filter(|definition| exported.contains(definition));
        let value_definition = target_space
            .values
            .get(original)
            .copied()
            .filter(|definition| exported.contains(definition));
        if type_definition.is_none() && value_definition.is_none() {
            match namespace_type(target_space, namespaces, original) {
                Some(type_name) => diagnostics.push(Diagnostic::new(
                    format!("import the type `{type_name}`; its namespace comes with it"),
                    name.name.span,
                )),
                None => diagnostics.push(Diagnostic::new(
                    format!("module `{target_path}` does not export `{original}`"),
                    name.name.span,
                )),
            }
            continue;
        }
        let mut placed = Vec::new();
        if let Some(definition) = type_definition {
            placed.push(definition);
        }
        if let Some(definition) = value_definition
            && !placed.contains(&definition)
        {
            placed.push(definition);
        }
        let effective = match &name.alias {
            Some(alias) => {
                let alias_needed = would_clash(scope, original, &placed)
                    || type_definition.is_some_and(|definition| variants.contains_key(&definition));
                if !alias_needed {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "`as` is only for names that clash; import `{original}` without `as`"
                        ),
                        alias.span,
                    ));
                }
                alias.name.clone()
            }
            None => original.clone(),
        };
        if let Some(definition) = type_definition {
            insert_imported(
                &mut scope.types,
                &effective,
                definition,
                name.name.span,
                diagnostics,
            );
        }
        if let Some(definition) = value_definition {
            insert_imported(
                &mut scope.values,
                &effective,
                definition,
                name.name.span,
                diagnostics,
            );
        }
    }
}

fn validate_namespace_references(program: &ResolvedProgram, diagnostics: &mut Vec<Diagnostic>) {
    for file in &program.files {
        for item in &file.ast.items {
            validate_item(program, file, item, diagnostics);
        }
    }
}

fn validate_item(
    program: &ResolvedProgram,
    file: &ParsedFile,
    item: &Item,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        Item::Function(declaration) => {
            if let Some(body) = &declaration.body {
                validate_block(program, file, body, diagnostics);
            }
        }
        Item::Handler(declaration) => {
            if let Some(body) = &declaration.body {
                for statement in &body.setup {
                    validate_expression(program, file, &statement.value, diagnostics);
                }
                for operation in &body.operations {
                    validate_block(program, file, &operation.body, diagnostics);
                }
                if let Some(finally) = &body.finally {
                    validate_block(program, file, &finally.body, diagnostics);
                }
            }
        }
        Item::HandlerGroup(declaration) => {
            for application in &declaration.handlers {
                validate_handler_application(program, file, application, diagnostics);
            }
        }
        Item::Machine(declaration) => {
            validate_block(program, file, &declaration.initial.body, diagnostics);
            validate_block(program, file, &declaration.transition.body, diagnostics);
        }
        _ => {}
    }
}

fn validate_block(
    program: &ResolvedProgram,
    file: &ParsedFile,
    block: &ast::Block,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        match statement {
            ast::Statement::Let(statement) => {
                validate_expression(program, file, &statement.value, diagnostics);
            }
            ast::Statement::With(statement) => {
                validate_handler_application(program, file, &statement.handler, diagnostics);
            }
            ast::Statement::Return(statement) => {
                validate_expression(program, file, &statement.value, diagnostics);
            }
            ast::Statement::Expression(statement) => {
                validate_expression(program, file, &statement.expression, diagnostics);
            }
        }
    }
}

fn validate_handler_application(
    program: &ResolvedProgram,
    file: &ParsedFile,
    application: &ast::HandlerApplication,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for argument in &application.arguments {
        validate_expression(program, file, argument, diagnostics);
    }
}

fn validate_body(
    program: &ResolvedProgram,
    file: &ParsedFile,
    body: &ast::Body,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match body {
        ast::Body::Expression(expression) => {
            validate_expression(program, file, expression, diagnostics);
        }
        ast::Body::Block(block) => validate_block(program, file, block, diagnostics),
    }
}

fn validate_expression(
    program: &ResolvedProgram,
    file: &ParsedFile,
    expression: &ast::Expression,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &expression.kind {
        ast::ExpressionKind::Integer(_)
        | ast::ExpressionKind::Float(_)
        | ast::ExpressionKind::Decimal(_)
        | ast::ExpressionKind::Boolean(_)
        | ast::ExpressionKind::Unit
        | ast::ExpressionKind::Name(_)
        | ast::ExpressionKind::Constructor(_) => {}
        ast::ExpressionKind::Qualified { namespace, name } => {
            validate_namespace_member(program, file, namespace, name, diagnostics);
        }
        ast::ExpressionKind::String(parts) => {
            for part in parts {
                if let ast::StringPart::Interpolation(value) = part {
                    validate_expression(program, file, value, diagnostics);
                }
            }
        }
        ast::ExpressionKind::Field { record, .. } => {
            validate_expression(program, file, record, diagnostics);
        }
        ast::ExpressionKind::Call { callee, arguments } => {
            validate_callee(program, file, callee, diagnostics);
            for argument in arguments {
                validate_expression(program, file, argument, diagnostics);
            }
        }
        ast::ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    ast::FieldInitializer::Field { value, .. } => {
                        validate_expression(program, file, value, diagnostics);
                    }
                    ast::FieldInitializer::Spread(value) => {
                        validate_expression(program, file, value, diagnostics);
                    }
                }
            }
        }
        ast::ExpressionKind::Array(elements) | ast::ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    ast::Element::Item(value) | ast::Element::Spread(value) => {
                        validate_expression(program, file, value, diagnostics);
                    }
                }
            }
        }
        ast::ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    ast::MapElement::Entry { key, value } => {
                        validate_expression(program, file, key, diagnostics);
                        validate_expression(program, file, value, diagnostics);
                    }
                    ast::MapElement::Spread(value) => {
                        validate_expression(program, file, value, diagnostics);
                    }
                }
            }
        }
        ast::ExpressionKind::Unary { operand, .. } => {
            validate_expression(program, file, operand, diagnostics);
        }
        ast::ExpressionKind::Binary { left, right, .. } => {
            validate_expression(program, file, left, diagnostics);
            validate_expression(program, file, right, diagnostics);
        }
        ast::ExpressionKind::Pipe { head, steps } => {
            validate_expression(program, file, head, diagnostics);
            for step in steps {
                validate_callee(program, file, &step.callee, diagnostics);
                for argument in &step.arguments {
                    validate_expression(program, file, argument, diagnostics);
                }
            }
        }
        ast::ExpressionKind::Lambda(lambda) => {
            validate_body(program, file, &lambda.body, diagnostics);
        }
        ast::ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                validate_expression(program, file, scrutinee, diagnostics);
            }
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    validate_expression(program, file, guard, diagnostics);
                }
                validate_body(program, file, &arm.body, diagnostics);
            }
        }
        ast::ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                validate_handler_application(program, file, handler, diagnostics);
            }
            validate_block(program, file, body, diagnostics);
        }
        ast::ExpressionKind::Abort(value) => {
            validate_expression(program, file, value, diagnostics);
        }
        ast::ExpressionKind::Then { state, action } => {
            validate_expression(program, file, state, diagnostics);
            validate_expression(program, file, action, diagnostics);
        }
    }
}

fn validate_callee(
    program: &ResolvedProgram,
    file: &ParsedFile,
    callee: &ast::Callee,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let ast::Callee::Qualified {
        namespace, name, ..
    } = callee
    {
        validate_namespace_member(program, file, namespace, name, diagnostics);
    }
}

fn validate_namespace_member(
    program: &ResolvedProgram,
    file: &ParsedFile,
    namespace: &ast::Identifier,
    name: &ast::Identifier,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(type_definition) = file.scope.types.get(&namespace.name).copied() else {
        return;
    };
    if !matches!(
        program.definition(type_definition).kind,
        DefinitionKind::Type(_) | DefinitionKind::BuiltinType(_)
    ) {
        return;
    }
    let Some(member) = program
        .namespaces
        .get(&type_definition)
        .and_then(|members| members.get(&name.name))
        .copied()
    else {
        return;
    };
    let member_definition = program.definition(member);
    if member_definition.module == file.module {
        return;
    }
    let module = program.module(member_definition.module);
    if !module.exports.contains(&member) {
        diagnostics.push(Diagnostic::new(
            format!(
                "module `{}` does not export `{}.{}`",
                module.path.0, namespace.name, name.name
            ),
            name.span,
        ));
    }
}
fn namespace_type(
    space: &Scope,
    namespaces: &HashMap<DefinitionId, HashMap<String, DefinitionId>>,
    member: &str,
) -> Option<String> {
    let mut candidates: Vec<&String> = space
        .types
        .iter()
        .filter(|(_, definition)| {
            namespaces
                .get(definition)
                .is_some_and(|members| members.contains_key(member))
        })
        .map(|(name, _)| name)
        .collect();
    candidates.sort();
    candidates.first().map(|name| (*name).clone())
}

fn would_clash(scope: &Scope, name: &str, placed: &[DefinitionId]) -> bool {
    let type_clash = scope
        .types
        .get(name)
        .is_some_and(|existing| !placed.contains(existing));
    let value_clash = scope
        .values
        .get(name)
        .is_some_and(|existing| !placed.contains(existing));
    type_clash || value_clash
}

fn insert_imported(
    space: &mut HashMap<String, DefinitionId>,
    name: &str,
    definition: DefinitionId,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match space.get(name) {
        Some(existing) if *existing != definition => diagnostics.push(Diagnostic::new(
            format!("`{name}` is already defined in this file; rename one import with `as`"),
            span,
        )),
        Some(_) => {}
        None => {
            space.insert(name.to_string(), definition);
        }
    }
}

fn detect_cycles(
    program: &ResolvedProgram,
    sites: &[ImportSite],
    targets: &[Option<ModuleId>],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut edges: Vec<Vec<(ModuleId, Span)>> = vec![Vec::new(); program.modules.len()];
    for (site, target) in sites.iter().zip(targets) {
        if let Some(target) = target {
            let outgoing = &mut edges[site.module.0 as usize];
            if !outgoing.iter().any(|(edge, _)| edge == target) {
                outgoing.push((*target, site.path_span));
            }
        }
    }
    let mut state = vec![0u8; program.modules.len()];
    let mut stack = Vec::new();
    for module in 0..program.modules.len() {
        if state[module] == 0 {
            visit_cycle(module, &edges, &mut state, &mut stack, program, diagnostics);
        }
    }
}

fn visit_cycle(
    module: usize,
    edges: &[Vec<(ModuleId, Span)>],
    state: &mut [u8],
    stack: &mut Vec<usize>,
    program: &ResolvedProgram,
    diagnostics: &mut Vec<Diagnostic>,
) {
    state[module] = 1;
    stack.push(module);
    for (target, span) in &edges[module] {
        let target = target.0 as usize;
        if state[target] == 1 {
            let start = stack
                .iter()
                .position(|current| *current == target)
                .unwrap_or(0);
            let mut cycle: Vec<String> = stack[start..]
                .iter()
                .map(|&current| program.modules[current].path.0.clone())
                .collect();
            cycle.push(program.modules[target].path.0.clone());
            diagnostics.push(Diagnostic::new(
                format!("import cycle: {}", cycle.join(" -> ")),
                *span,
            ));
        } else if state[target] == 0 {
            visit_cycle(target, edges, state, stack, program, diagnostics);
        }
    }
    stack.pop();
    state[module] = 2;
}

fn set_main(program: &mut ResolvedProgram, spaces: &[Scope], diagnostics: &mut Vec<Diagnostic>) {
    let entry = match &program.entry {
        EntryModule::Standalone => program
            .modules
            .iter()
            .find(|module| module.origin == ModuleOrigin::Standalone)
            .map(|module| (module.id, false)),
        EntryModule::Project(path) => program
            .modules
            .iter()
            .find(|module| module.path == *path)
            .map(|module| (module.id, true)),
    };
    let Some((module, must_export)) = entry else {
        diagnostics.push(Diagnostic::without_location("missing `fn main() -> Unit`"));
        return;
    };
    let found = spaces[module.0 as usize].values.get("main").copied();
    let function = found.filter(|definition| {
        matches!(
            program.definition(*definition).kind,
            DefinitionKind::Function {
                namespace: None,
                ..
            }
        )
    });
    let Some(main) = function else {
        report_missing_main(program, module, must_export, diagnostics);
        return;
    };
    if must_export && !program.modules[module.0 as usize].exports.contains(&main) {
        report_missing_main(program, module, must_export, diagnostics);
        return;
    }
    if !valid_main_signature(program, main) {
        diagnostics.push(main_signature_diagnostic(program, main));
    }
    program.main = main;
}

fn main_signature_diagnostic(program: &ResolvedProgram, main: DefinitionId) -> Diagnostic {
    let message = "`main` must take no parameters, need no effects and return Unit";
    match program.definition(main).span {
        Some(span) => Diagnostic::new(message, span),
        None => Diagnostic::without_location(message),
    }
}

fn report_missing_main(
    program: &ResolvedProgram,
    module: ModuleId,
    must_export: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if must_export {
        diagnostics.push(Diagnostic::without_location(format!(
            "the entry module `{}` must export `fn main() -> Unit`",
            program.modules[module.0 as usize].path.0
        )));
    } else {
        diagnostics.push(Diagnostic::without_location("missing `fn main() -> Unit`"));
    }
}

fn valid_main_signature(program: &ResolvedProgram, definition: DefinitionId) -> bool {
    let DefinitionKind::Function { item, .. } = program.definition(definition).kind else {
        return false;
    };
    let Item::Function(declaration) = program.item(item) else {
        return false;
    };
    let unit_result = matches!(
        &declaration.result.kind,
        TypeExpressionKind::Named { name, arguments }
            if name.name == "Unit" && arguments.is_empty()
    );
    declaration.type_parameters.is_empty()
        && declaration.parameters.is_empty()
        && declaration.needs.is_none()
        && unit_result
}

#[cfg(test)]
mod tests {
    use crate::project::{EntryModule, ModulePath};
    use crate::resolve::modules::fixture;
    use crate::resolve::{BuiltinType, DefinitionKind, FileRole};
    use crate::source::FileId;
    use fixture::{
        export, function, function_needing, generic_function, layers, main_function, plain_import,
        record_type,
    };

    #[test]
    fn standalone_imports_bring_library_names_into_the_scope() {
        let fixture = fixture::standalone(vec![
            plain_import("std/core", &["Int", "Option"]),
            main_function(),
        ]);
        let program = fixture.program();
        let scope = program.file(FileId(0)).scope.clone();
        assert_eq!(
            program.definition(scope.types["Int"]).kind,
            DefinitionKind::BuiltinType(BuiltinType::Int)
        );
        assert!(scope.types.contains_key("Option"));
        assert!(!scope.values.contains_key("Some"));
        assert!(!scope.values.contains_key("None"));
        assert_eq!(program.definition(program.main).name, "main");
    }

    #[test]
    fn imports_a_variant_by_its_own_name() {
        let fixture = fixture::standalone(vec![
            plain_import("std/core", &["Ok", "Err"]),
            main_function(),
        ]);
        let program = fixture.program();
        let scope = program.file(FileId(0)).scope.clone();
        assert!(!scope.types.contains_key("Result"));
        assert!(scope.values.contains_key("Ok"));
        assert!(scope.values.contains_key("Err"));
    }

    #[test]
    fn importing_a_type_brings_its_namespace() {
        let fixture = fixture::standalone(vec![
            plain_import("std/time", &["Duration"]),
            main_function(),
        ]);
        let program = fixture.program();
        let duration = program.file(FileId(0)).scope.types["Duration"];
        let seconds = program.namespaces[&duration]["seconds"];
        assert_eq!(program.definition(seconds).name, "Duration.seconds");
        assert!(
            program.modules[program.definition(seconds).module.0 as usize]
                .exports
                .contains(&seconds)
        );
    }

    #[test]
    fn a_standalone_file_only_imports_library_modules() {
        let fixture =
            fixture::standalone(vec![plain_import("/billing", &["load"]), main_function()]);
        fixture.assert_error(
            "a single file can only import `std/...` and `host/...`; run a project directory to use project modules",
        );
    }

    #[test]
    fn reports_packages() {
        fixture::standalone(vec![
            plain_import("remeda/sort", &["sort"]),
            main_function(),
        ])
        .assert_error("packages are not supported yet: `remeda/sort`");
    }

    #[test]
    fn reports_unknown_modules() {
        fixture::standalone(vec![plain_import("std/nope", &["Thing"]), main_function()])
            .assert_error("unknown module `std/nope`");
    }

    #[test]
    fn reports_unknown_project_modules() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/missing", &["load"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("unknown module `/missing`");
    }

    #[test]
    fn a_module_does_not_import_itself() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/app", &["main"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error("a module doesn't import itself; its names are already visible");
    }

    #[test]
    fn reports_import_cycles() {
        let fixture = fixture::project(
            "a",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "a/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/b", &["b_load"]),
                        export(&["a_load", "main"]),
                    ],
                ),
                (
                    "a/code.tero",
                    vec![main_function(), function("a_load", &[], "Unit")],
                ),
                (
                    "b/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/a", &["a_load"]),
                        export(&["b_load"]),
                    ],
                ),
                ("b/code.tero", vec![function("b_load", &[], "Unit")]),
            ],
        );
        fixture.assert_error("import cycle: /a -> /b -> /a");
    }

    #[test]
    fn a_module_imports_only_from_its_layer_or_earlier() {
        let fixture = fixture::project(
            "domain",
            &[
                ("project.tero", vec![layers(&["domain", "app"])]),
                (
                    "domain/mod.tero",
                    vec![fixture::layer("domain"), plain_import("/app", &["main"])],
                ),
                (
                    "app/mod.tero",
                    vec![fixture::layer("app"), export(&["main"])],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_error(
            "module `/domain` (layer domain) can't import `/app` (layer app); a module imports only from its own or earlier layers",
        );
    }

    #[test]
    fn accepts_imports_from_the_same_or_an_earlier_layer() {
        let fixture = fixture::project(
            "services",
            &[
                ("project.tero", vec![layers(&["domain", "services"])]),
                (
                    "domain/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("domain/code.tero", vec![function("load", &[], "Unit")]),
                (
                    "services/mod.tero",
                    vec![
                        fixture::layer("services"),
                        plain_import("/domain", &["load"]),
                        export(&["main"]),
                    ],
                ),
                ("services/main.tero", vec![main_function()]),
            ],
        );
        fixture.assert_resolves();
    }

    #[test]
    fn reports_names_that_the_target_module_does_not_export() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/billing", &["load"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                ("billing/mod.tero", vec![fixture::layer("domain")]),
                ("billing/code.tero", vec![function("load", &[], "Unit")]),
            ],
        );
        fixture.assert_error("module `/billing` does not export `load`");
    }

    #[test]
    fn import_the_type_instead_of_a_namespace_function() {
        fixture::standalone(vec![
            plain_import("std/time", &["seconds"]),
            main_function(),
        ])
        .assert_error("import the type `Duration`; its namespace comes with it");
    }

    #[test]
    fn exports_must_name_own_declarations() {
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
                    "billing/mod.tero",
                    vec![fixture::layer("domain"), export(&["charge"])],
                ),
            ],
        );
        fixture.assert_error("`charge` is not declared in module `/billing`");
    }

    #[test]
    fn exports_have_no_re_exports() {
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
                    "core/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("core/code.tero", vec![function("load", &[], "Unit")]),
                (
                    "billing/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/core", &["load"]),
                        export(&["load"]),
                    ],
                ),
            ],
        );
        fixture.assert_error(
            "module `/billing` can't export `load`, which it imports; a module exports only its own names",
        );
    }

    #[test]
    fn reports_names_that_are_exported_twice() {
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
                    "billing/mod.tero",
                    vec![fixture::layer("domain"), export(&["load", "load"])],
                ),
                ("billing/code.tero", vec![function("load", &[], "Unit")]),
            ],
        );
        fixture.assert_error("`load` is exported twice");
    }

    #[test]
    fn reports_namespace_exports_that_are_missing() {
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
                    "billing/mod.tero",
                    vec![fixture::layer("domain"), export(&["Duration.seconds"])],
                ),
                ("billing/code.tero", vec![record_type("Duration")]),
            ],
        );
        fixture.assert_error("`Duration.seconds` is not declared in module `/billing`");
    }

    #[test]
    fn reports_import_clashes() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/a", &["load"]),
                        plain_import("/b", &["load"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "a/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("a/code.tero", vec![function("load", &[], "Unit")]),
                (
                    "b/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("b/code.tero", vec![function("load", &[], "Unit")]),
            ],
        );
        fixture.assert_error("`load` is already defined in this file; rename one import with `as`");
    }

    #[test]
    fn allows_an_alias_on_a_sum_type() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        fixture::import("/core", &[("Result", Some("StdResult"))]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "core/mod.tero",
                    vec![fixture::layer("domain"), export(&["Result"])],
                ),
                (
                    "core/code.tero",
                    vec![fixture::sum_type("Result", &["Ok", "Err"])],
                ),
            ],
        );
        fixture.assert_resolves();
    }

    #[test]
    fn reports_an_alias_without_a_clash() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        fixture::import("/a", &[("load", Some("load_invoice"))]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "a/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("a/code.tero", vec![function("load", &[], "Unit")]),
            ],
        );
        fixture.assert_error("`as` is only for names that clash; import `load` without `as`");
    }

    #[test]
    fn an_alias_resolves_a_clash() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/a", &["load"]),
                        fixture::import("/b", &[("load", Some("load_invoice"))]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "a/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("a/code.tero", vec![function("load", &[], "Unit")]),
                (
                    "b/mod.tero",
                    vec![fixture::layer("domain"), export(&["load"])],
                ),
                ("b/code.tero", vec![function("load", &[], "Unit")]),
            ],
        );
        let program = fixture.program();
        let app = program
            .modules
            .iter()
            .find(|module| module.path == ModulePath("/app".to_string()))
            .unwrap();
        let module_file = program
            .files
            .iter()
            .find(|file| file.module == app.id && file.role == FileRole::ModuleDeclaration)
            .unwrap();
        assert!(module_file.scope.values.contains_key("load"));
        assert!(module_file.scope.values.contains_key("load_invoice"));
        assert_ne!(
            module_file.scope.values["load"],
            module_file.scope.values["load_invoice"]
        );
    }

    #[test]
    fn code_files_see_the_module_imports() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("std/core", &["Int"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        let program = fixture.program();
        let file = program
            .files
            .iter()
            .find(|file| file.role == FileRole::Code)
            .unwrap();
        assert!(file.scope.types.contains_key("Int"));
    }

    #[test]
    fn the_entry_module_must_export_main() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![fixture::layer("domain"), export(&["helper"])],
                ),
                ("app/main.tero", vec![main_function()]),
                ("app/code.tero", vec![function("helper", &[], "Unit")]),
            ],
        );
        fixture.assert_error("the entry module `/app` must export `fn main() -> Unit`");
    }

    #[test]
    fn reports_a_project_without_main() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![fixture::layer("domain"), export(&["helper"])],
                ),
                ("app/code.tero", vec![function("helper", &[], "Unit")]),
            ],
        );
        fixture.assert_error("the entry module `/app` must export `fn main() -> Unit`");
    }

    #[test]
    fn reports_a_standalone_without_main() {
        fixture::standalone(vec![]).assert_error("missing `fn main() -> Unit`");
    }

    #[test]
    fn reports_a_main_with_parameters() {
        let fixture = fixture::standalone(vec![function("main", &[("args", "Int")], "Unit")]);
        fixture.assert_error("`main` must take no parameters, need no effects and return Unit");
        assert!(fixture.diagnostics()[0].span.is_some());
    }

    #[test]
    fn reports_a_main_with_a_result() {
        let fixture = fixture::standalone(vec![function("main", &[], "Int")]);
        fixture.assert_error("`main` must take no parameters, need no effects and return Unit");
    }

    #[test]
    fn reports_a_main_with_type_parameters() {
        fixture::standalone(vec![generic_function("main")])
            .assert_error("`main` must take no parameters, need no effects and return Unit");
    }

    #[test]
    fn reports_a_main_with_needs() {
        fixture::standalone(vec![function_needing("main")])
            .assert_error("`main` must take no parameters, need no effects and return Unit");
    }

    #[test]
    fn main_is_the_entry_modules_main() {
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
                    "other/mod.tero",
                    vec![fixture::layer("domain"), export(&["main"])],
                ),
                ("other/main.tero", vec![main_function()]),
            ],
        );
        let program = fixture.program();
        assert_eq!(
            program.definition(program.main).module,
            program
                .modules
                .iter()
                .find(|module| module.path == ModulePath("/app".to_string()))
                .unwrap()
                .id
        );
        assert_eq!(
            program.entry,
            EntryModule::Project(ModulePath("/app".to_string()))
        );
    }

    #[test]
    fn library_modules_only_import_library_modules() {
        let mut fixture = fixture::standalone(vec![main_function()]);
        fixture.set_file(
            "<library>/std/time/mod.tero",
            vec![
                plain_import("/app", &["load"]),
                export(&[
                    "Duration",
                    "Instant",
                    "Duration.milliseconds",
                    "Duration.seconds",
                    "Duration.minutes",
                ]),
            ],
        );
        fixture.assert_error("a library module imports only `std/...` and `host/...`");
    }

    #[test]
    fn imports_handlers_groups_and_machines() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/library", &["quiet_log", "production", "counter"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "library/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        export(&["quiet_log", "production", "counter"]),
                    ],
                ),
                (
                    "library/code.tero",
                    vec![
                        fixture::handler("quiet_log", "Log"),
                        fixture::group("production", &["quiet_log"]),
                        fixture::machine("counter", "Machine"),
                    ],
                ),
            ],
        );
        let program = fixture.program();
        let app = program
            .modules
            .iter()
            .find(|module| module.path == ModulePath("/app".to_string()))
            .unwrap();
        let module_file = program
            .files
            .iter()
            .find(|file| file.module == app.id && file.role == FileRole::ModuleDeclaration)
            .unwrap();
        assert!(module_file.scope.values.contains_key("quiet_log"));
        assert!(module_file.scope.values.contains_key("production"));
        assert!(module_file.scope.values.contains_key("counter"));
    }

    #[test]
    fn imports_a_variant_from_a_project_module() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/core", &["Ok"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "core/mod.tero",
                    vec![fixture::layer("domain"), export(&["Result"])],
                ),
                (
                    "core/code.tero",
                    vec![fixture::sum_type("Result", &["Ok", "Err"])],
                ),
            ],
        );
        let program = fixture.program();
        let module_file = module_declaration(&program, "/app");
        assert!(module_file.scope.values.contains_key("Ok"));
        assert!(!module_file.scope.types.contains_key("Result"));
    }

    #[test]
    fn importing_a_sum_type_does_not_import_its_variants() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/core", &["Result"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "core/mod.tero",
                    vec![fixture::layer("domain"), export(&["Result"])],
                ),
                (
                    "core/code.tero",
                    vec![fixture::sum_type("Result", &["Ok", "Err"])],
                ),
            ],
        );
        let program = fixture.program();
        let module_file = module_declaration(&program, "/app");
        assert!(module_file.scope.types.contains_key("Result"));
        assert!(!module_file.scope.values.contains_key("Ok"));
        assert!(!module_file.scope.values.contains_key("Err"));
    }

    #[test]
    fn reports_a_name_that_is_imported_twice() {
        fixture::standalone(vec![
            plain_import("std/core", &["Unit", "Unit"]),
            main_function(),
        ])
        .assert_error("`Unit` is imported twice");
    }

    fn module_declaration<'a>(
        program: &'a crate::resolve::ResolvedProgram,
        path: &str,
    ) -> &'a crate::resolve::ParsedFile {
        let module = program
            .modules
            .iter()
            .find(|module| module.path == ModulePath(path.to_string()))
            .unwrap();
        program
            .files
            .iter()
            .find(|file| file.module == module.id && file.role == FileRole::ModuleDeclaration)
            .unwrap()
    }

    #[test]
    fn a_project_type_brings_its_namespace() {
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                (
                    "app/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        plain_import("/time", &["Duration"]),
                        export(&["main"]),
                    ],
                ),
                ("app/main.tero", vec![main_function()]),
                (
                    "time/mod.tero",
                    vec![
                        fixture::layer("domain"),
                        export(&["Duration", "Duration.seconds"]),
                    ],
                ),
                (
                    "time/code.tero",
                    vec![
                        record_type("Duration"),
                        function("Duration.seconds", &[], "Int"),
                    ],
                ),
            ],
        );
        let program = fixture.program();
        let app = program
            .modules
            .iter()
            .find(|module| module.path == ModulePath("/app".to_string()))
            .unwrap();
        let module_file = program
            .files
            .iter()
            .find(|file| file.module == app.id && file.role == FileRole::ModuleDeclaration)
            .unwrap();
        let duration = module_file.scope.types["Duration"];
        assert_eq!(
            program
                .definition(program.namespaces[&duration]["seconds"])
                .name,
            "Duration.seconds"
        );
    }

    #[test]
    fn the_whole_library_resolves_for_a_project_module() {
        let mut module_items = vec![fixture::layer("domain")];
        module_items.extend(fixture::library_imports());
        module_items.push(export(&["main"]));
        let fixture = fixture::project(
            "app",
            &[
                ("project.tero", vec![layers(&["domain"])]),
                ("app/mod.tero", module_items),
                ("app/main.tero", vec![main_function()]),
            ],
        );
        let program = fixture.program();
        assert_eq!(program.definition(program.main).name, "main");
    }

    #[test]
    fn the_whole_library_resolves_for_a_standalone_program() {
        let mut items = fixture::library_imports();
        items.push(main_function());
        let program = fixture::standalone(items).program();
        let scope = program.file(FileId(0)).scope.clone();
        assert!(scope.types.contains_key("Duration"));
        assert!(scope.values.contains_key("native_http"));
        assert!(scope.types.contains_key("TimedOut"));
        assert!(scope.types.contains_key("Map"));
        assert_eq!(program.definition(program.main).name, "main");
        for (index, file) in program.files.iter().enumerate() {
            assert_eq!(file.id, FileId(index as u32));
        }
    }
}
