use std::collections::{BTreeMap, BTreeSet};

use tero_ast::*;
use tero_base::{Diagnostic, Diagnostics, FileId, FileKind, Origin, SourceMap, Span};
use tero_rules::{RuleId, modules as rules};

use crate::{LayerIndex, Package, ProjectGraph};

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct ModuleBuild {
    pub layer: Option<LayerIndex>,
    pub uses: Vec<Entry>,
    pub exports: Vec<Entry>,
}

fn error(diagnostics: &mut Diagnostics, rule: RuleId, span: Span, message: impl Into<String>) {
    diagnostics.push(Diagnostic::rule(rule, span, message));
}

pub(crate) fn item_name(item: &Item) -> Option<&Name> {
    match item {
        Item::Type(value) => Some(&value.name),
        Item::Function(value) if value.namespace.is_none() => Some(&value.name),
        Item::Constant(value) => Some(&value.name),
        Item::Effect(value) => Some(&value.name),
        Item::Handler(value) => Some(&value.name),
        Item::HandlerGroup(value) => Some(&value.name),
        Item::Machine(value) => Some(&value.name),
        Item::Suite(value) => Some(&value.name),
        _ => None,
    }
}

pub(crate) fn item_span(item: &Item) -> Span {
    match item {
        Item::Type(value) => value.span,
        Item::Function(value) => value.span,
        Item::Constant(value) => value.span,
        Item::Effect(value) => value.span,
        Item::Handler(value) => value.span,
        Item::HandlerGroup(value) => value.span,
        Item::Machine(value) => value.span,
        Item::Test(value) => value.span,
        Item::Suite(value) => value.span,
    }
}

fn imported(file: &FileAst, path: &str, name: &str, local: &str) -> bool {
    file.imports.iter().any(|import| {
        import.path == path
            && import.items.iter().any(|item| {
                item.name.text == name && item.alias.as_ref().unwrap_or(&item.name).text == local
            })
    })
}

fn build_type(file: &FileAst, name: &Name, expected: &str) -> bool {
    imported(file, "@tero/build", expected, &name.text)
}

fn layer_type(file: &FileAst, name: &Name, project: bool) -> bool {
    if project {
        name.text == "Layer"
    } else {
        imported(file, "project", "Layer", &name.text)
    }
}

fn function_value<'a>(
    sources: &SourceMap,
    file: &'a FileAst,
    diagnostics: &mut Diagnostics,
) -> Option<&'a Expr> {
    let source = sources.get(file.file);
    let project = source.kind == FileKind::Project;
    let function_name = if project { "project" } else { "module" };
    let return_type = if project { "Project" } else { "Module" };
    for import in &file.imports {
        if import.path != "@tero/build" && !(import.path == "project" && !project) {
            error(
                diagnostics,
                rules::build::IMPORTS,
                import.path_span,
                "This build file cannot import from this module",
            );
        }
        for item in &import.items {
            let valid = match import.path.as_str() {
                "@tero/build" => {
                    matches!(item.name.text.as_str(), "Project" | "Module" | "Package")
                }
                "project" => item.name.text == "Layer",
                _ => true,
            };
            if !valid {
                error(
                    diagnostics,
                    rules::build::IMPORTS,
                    item.name.span,
                    "This name is not a build type available from this module",
                );
            }
        }
    }
    let mut function = None;
    for item in &file.items {
        match item {
            Item::Type(_) => {}
            Item::Function(value) if value.name.text == function_name && function.is_none() => {
                function = Some(value);
            }
            _ => error(
                diagnostics,
                rules::build::OTHER,
                item_span(item),
                "A build file can contain only type declarations and its one build function",
            ),
        }
    }
    let Some(function) = function else {
        error(
            diagnostics,
            rules::build::FORM,
            source.whole(),
            format!("This file needs one fn {function_name}() build function"),
        );
        return None;
    };
    let signature_valid = function.namespace.is_none()
        && function.type_params.is_empty()
        && function.params.is_empty()
        && function.lines.needs.is_none()
        && function.lines.fails.is_none()
        && matches!(&function.result.kind,
            TypeExprKind::Named { name, args }
                if build_type(file, name, return_type)
                    && args.len() == 1
                    && matches!(&args[0].kind, TypeExprKind::Named { name, args }
                        if layer_type(file, name, project) && args.is_empty()));
    if !signature_valid {
        error(
            diagnostics,
            rules::build::FORM,
            function.span,
            format!(
                "The build function must have signature fn {function_name}() -> {return_type}<Layer>"
            ),
        );
    }
    let Some(body) = &function.body else {
        error(
            diagnostics,
            rules::build::LITERAL,
            function.span,
            "The build function needs one return of a literal",
        );
        return None;
    };
    let [Stmt::Return { value, .. }] = body.statements.as_slice() else {
        error(
            diagnostics,
            rules::build::OTHER,
            body.span,
            "The build function body must contain only one return",
        );
        return None;
    };
    if !literal(value, diagnostics) {
        return None;
    }
    Some(value)
}

fn literal(expr: &Expr, diagnostics: &mut Diagnostics) -> bool {
    let mut valid = true;
    match &expr.kind {
        ExprKind::Literal(Literal::Int { .. } | Literal::Float(_) | Literal::Decimal(_)) => {}
        ExprKind::Literal(Literal::String(text)) => {
            for part in &text.parts {
                if let TextPart::Interpolation { span, .. } = part {
                    error(
                        diagnostics,
                        rules::build::LITERAL,
                        *span,
                        "Build values cannot interpolate names",
                    );
                    valid = false;
                }
            }
        }
        ExprKind::Record {
            fields, type_args, ..
        } => {
            if !type_args.is_empty() {
                diagnostics.push(Diagnostic::undecided(
                    tero_rules::types::generic::EXPLICIT,
                    expr.span,
                    "Explicit type arguments on a build record",
                ));
                valid = false;
            }
            valid &= literal_fields(fields, diagnostics);
        }
        ExprKind::Variant {
            fields, type_args, ..
        } => {
            if !type_args.is_empty() {
                error(
                    diagnostics,
                    rules::build::LITERAL,
                    expr.span,
                    "A build variant has no explicit type arguments",
                );
                valid = false;
            }
            if let Some(fields) = fields {
                valid &= literal_fields(fields, diagnostics);
            }
        }
        ExprKind::Array(items) => {
            for item in items {
                match item {
                    ArrayItem::Item(value) => valid &= literal(value, diagnostics),
                    ArrayItem::Spread { span, .. } => {
                        error(
                            diagnostics,
                            rules::build::LITERAL,
                            *span,
                            "A build array cannot contain a spread",
                        );
                        valid = false;
                    }
                }
            }
        }
        _ => {
            error(
                diagnostics,
                rules::build::LITERAL,
                expr.span,
                "A build value must be a literal, not an expression or a call",
            );
            valid = false;
        }
    }
    valid
}

fn literal_fields(fields: &[FieldInit], diagnostics: &mut Diagnostics) -> bool {
    let mut valid = true;
    for field in fields {
        match field {
            FieldInit::Field {
                value: Some(value), ..
            } => valid &= literal(value, diagnostics),
            FieldInit::Field { name, value: None } => {
                error(
                    diagnostics,
                    rules::build::LITERAL,
                    name.span,
                    "A build field needs an explicit literal value",
                );
                valid = false;
            }
            FieldInit::Spread { span, .. } => {
                error(
                    diagnostics,
                    rules::build::LITERAL,
                    *span,
                    "A build record cannot contain a spread",
                );
                valid = false;
            }
        }
    }
    valid
}

fn record<'a>(
    file: &FileAst,
    expr: &'a Expr,
    expected: &str,
    keys: &[&str],
    rule: RuleId,
    diagnostics: &mut Diagnostics,
) -> Option<BTreeMap<&'a str, &'a Expr>> {
    let ExprKind::Record {
        type_name, fields, ..
    } = &expr.kind
    else {
        error(
            diagnostics,
            rule,
            expr.span,
            format!("This value must be a {expected} record"),
        );
        return None;
    };
    if !build_type(file, type_name, expected) {
        error(
            diagnostics,
            rule,
            type_name.span,
            format!("This record must use {expected} imported from @tero/build"),
        );
        return None;
    }
    let mut values = BTreeMap::new();
    for field in fields {
        if let FieldInit::Field {
            name,
            value: Some(value),
        } = field
        {
            if !keys.contains(&name.text.as_str()) {
                error(
                    diagnostics,
                    rule,
                    name.span,
                    format!("{expected} has no field named {}", name.text),
                );
            } else if values.insert(name.text.as_str(), value).is_some() {
                error(
                    diagnostics,
                    rule,
                    name.span,
                    format!("The field {} occurs twice", name.text),
                );
            }
        }
    }
    if keys.iter().any(|key| !values.contains_key(key)) {
        error(
            diagnostics,
            rule,
            expr.span,
            format!("{expected} needs the fields {}", keys.join(", ")),
        );
        return None;
    }
    Some(values)
}

fn string(expr: &Expr, rule: RuleId, diagnostics: &mut Diagnostics) -> Option<Entry> {
    if let ExprKind::Literal(Literal::String(text)) = &expr.kind {
        let mut value = String::new();
        for part in &text.parts {
            if let TextPart::Text(part) = part {
                value.push_str(part);
            } else {
                error(
                    diagnostics,
                    rule,
                    expr.span,
                    "This field needs a literal string",
                );
                return None;
            }
        }
        Some(Entry {
            text: value,
            span: expr.span,
        })
    } else {
        error(
            diagnostics,
            rule,
            expr.span,
            "This field needs a literal string",
        );
        None
    }
}

fn array<'a>(expr: &'a Expr, rule: RuleId, diagnostics: &mut Diagnostics) -> Vec<&'a Expr> {
    if let ExprKind::Array(items) = &expr.kind {
        items
            .iter()
            .filter_map(|item| match item {
                ArrayItem::Item(value) => Some(value),
                _ => None,
            })
            .collect()
    } else {
        error(
            diagnostics,
            rule,
            expr.span,
            "This field needs a literal array",
        );
        Vec::new()
    }
}

fn strings(expr: &Expr, rule: RuleId, diagnostics: &mut Diagnostics) -> Vec<Entry> {
    array(expr, rule, diagnostics)
        .into_iter()
        .filter_map(|expr| string(expr, rule, diagnostics))
        .collect()
}

fn layer<'a>(file: &FileAst, expr: &'a Expr, project: bool) -> Option<&'a Name> {
    match &expr.kind {
        ExprKind::Variant {
            type_name,
            variant,
            fields: None,
            type_args,
        } if layer_type(file, type_name, project) && type_args.is_empty() => Some(variant),
        _ => None,
    }
}

fn project(file: &FileAst, value: &Expr, graph: &mut ProjectGraph, diagnostics: &mut Diagnostics) {
    let Some(fields) = record(
        file,
        value,
        "Project",
        &["name", "layers", "packages"],
        rules::build::FORM,
        diagnostics,
    ) else {
        return;
    };
    if let Some(name) = string(fields["name"], rules::build::FORM, diagnostics) {
        graph.name = name.text;
    }
    let mut variants = BTreeSet::new();
    let layers: Vec<_> = file
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Type(ty) if ty.name.text == "Layer" => Some(ty),
            _ => None,
        })
        .collect();
    if let [ty] = layers.as_slice()
        && !ty.opaque
        && ty.params.is_empty()
        && let Some(TypeBody::Sum(items)) = &ty.body
    {
        for variant in items {
            if variant.fields.is_some() || !variants.insert(variant.name.text.clone()) {
                error(
                    diagnostics,
                    rules::project::LAYER_VARIANTS,
                    variant.span,
                    "Each layer must be a distinct variant without fields",
                );
            }
        }
    } else {
        error(
            diagnostics,
            rules::project::LAYER_TYPE,
            layers
                .last()
                .map_or(Span::start_of(file.file), |ty| ty.name.span),
            "The project must declare a sum type named Layer without type parameters",
        );
        return;
    }
    let mut listed = BTreeSet::new();
    for expr in array(
        fields["layers"],
        rules::project::LAYER_VARIANTS,
        diagnostics,
    ) {
        if let Some(variant) = layer(file, expr, true)
            && variants.contains(&variant.text)
            && listed.insert(variant.text.clone())
        {
            graph.layers.push(variant.text.clone());
        } else {
            error(
                diagnostics,
                rules::project::LAYER_VARIANTS,
                expr.span,
                "The layers array must list each declared Layer variant exactly once",
            );
        }
    }
    if listed != variants {
        error(
            diagnostics,
            rules::project::LAYER_VARIANTS,
            fields["layers"].span,
            "The layers array is missing a declared Layer variant",
        );
    }
    let mut names = BTreeSet::new();
    for expr in array(fields["packages"], rules::project::PACKAGES, diagnostics) {
        let Some(fields) = record(
            file,
            expr,
            "Package",
            &["name", "version"],
            rules::project::PACKAGES,
            diagnostics,
        ) else {
            continue;
        };
        let name = string(fields["name"], rules::project::PACKAGES, diagnostics);
        let version = string(fields["version"], rules::project::PACKAGES, diagnostics);
        if let (Some(name), Some(version)) = (name, version) {
            if name.text == "tero" {
                error(
                    diagnostics,
                    rules::path::TERO_RESERVED,
                    name.span,
                    "The package name tero is reserved for standard modules",
                );
            } else if !crate::tree::snake(&name.text) {
                error(
                    diagnostics,
                    tero_rules::names::case::PACKAGE,
                    name.span,
                    "A package name must be snake_case",
                );
            }
            if !names.insert(name.text.clone()) {
                error(
                    diagnostics,
                    rules::project::PACKAGE_UNIQUE,
                    name.span,
                    "This package name is already listed",
                );
            }
            let parts: Vec<_> = version.text.split('.').collect();
            if parts.len() != 3
                || parts
                    .iter()
                    .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
            {
                diagnostics.push(Diagnostic::undecided(
                    rules::project::VERSION_FORM,
                    version.span,
                    "A version other than three dot-separated decimal numbers",
                ));
            }
            graph.packages.push(Package {
                name: name.text,
                version: version.text,
            });
        }
    }
}

pub(crate) fn read(
    sources: &SourceMap,
    program: &Program,
    graph: &mut ProjectGraph,
    diagnostics: &mut Diagnostics,
) -> BTreeMap<FileId, ModuleBuild> {
    let mut builds = BTreeMap::new();
    if sources.project_file().origin == Origin::Missing {
        error(
            diagnostics,
            rules::project::FILE,
            Span::start_of(sources.project_file().id),
            "This project has no project.tero file",
        );
        return builds;
    }
    for file in &program.files {
        if sources.get(file.file).kind == FileKind::Project
            && let Some(value) = function_value(sources, file, diagnostics)
        {
            project(file, value, graph, diagnostics);
        }
    }
    if !diagnostics.is_empty() {
        return builds;
    }
    for file in &program.files {
        if sources.get(file.file).kind != FileKind::Module {
            continue;
        }
        let Some(value) = function_value(sources, file, diagnostics) else {
            continue;
        };
        let Some(fields) = record(
            file,
            value,
            "Module",
            &["layer", "uses", "exports"],
            rules::build::FORM,
            diagnostics,
        ) else {
            continue;
        };
        let layer_index = layer(file, fields["layer"], false)
            .and_then(|name| graph.layers.iter().position(|layer| layer == &name.text))
            .map(|index| LayerIndex(index as u32));
        if layer_index.is_none() {
            error(
                diagnostics,
                rules::build::FORM,
                fields["layer"].span,
                "The module layer must be a variant of the project's Layer type",
            );
        }
        builds.insert(
            file.file,
            ModuleBuild {
                layer: layer_index,
                uses: strings(fields["uses"], rules::uses::CHECK, diagnostics),
                exports: strings(fields["exports"], rules::export::CHILDREN, diagnostics),
            },
        );
    }
    builds
}
