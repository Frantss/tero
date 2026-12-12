use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::diagnostic::Diagnostic;
use crate::project::{self, SourceSet};
use crate::resolve::{self, ResolvedProgram};
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::*;

static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

pub fn span() -> Span {
    Span::new(FileId(0), 0, 0)
}

pub fn identifier(name: &str) -> Identifier {
    Identifier {
        name: name.to_string(),
        span: span(),
    }
}

pub fn named(name: &str) -> TypeExpression {
    TypeExpression {
        kind: TypeExpressionKind::Named {
            name: identifier(name),
            arguments: Vec::new(),
        },
        span: span(),
    }
}

fn parameter(name: &str, parameter_type: &str) -> Parameter {
    Parameter {
        id: NodeId(0),
        pattern: Pattern {
            id: NodeId(0),
            kind: PatternKind::Binding(identifier(name)),
            span: span(),
        },
        parameter_type: named(parameter_type),
        span: span(),
    }
}

fn empty_block() -> Block {
    Block {
        id: NodeId(0),
        statements: Vec::new(),
        span: span(),
    }
}

fn effect_reference(name: &str) -> EffectReference {
    EffectReference {
        name: identifier(name),
        arguments: Vec::new(),
        span: span(),
    }
}

pub fn ast_file(id: FileId, items: Vec<Item>) -> File {
    File {
        id,
        items,
        span: Span::new(id, 0, 0),
    }
}

pub fn import(path: &str, names: &[(&str, Option<&str>)]) -> Item {
    Item::Import(Import {
        path: path.to_string(),
        path_span: span(),
        names: names
            .iter()
            .map(|(name, alias)| ImportName {
                name: identifier(name),
                alias: alias.map(identifier),
            })
            .collect(),
        span: span(),
    })
}

pub fn plain_import(path: &str, names: &[&str]) -> Item {
    let names: Vec<(&str, Option<&str>)> = names.iter().map(|name| (*name, None)).collect();
    import(path, &names)
}

pub fn layer(name: &str) -> Item {
    Item::Layer(LayerDeclaration {
        name: identifier(name),
        span: span(),
    })
}

pub fn layers(names: &[&str]) -> Item {
    Item::Layers(LayersDeclaration {
        names: names.iter().map(|name| identifier(name)).collect(),
        span: span(),
    })
}

pub fn export(names: &[&str]) -> Item {
    Item::Export(ExportDeclaration {
        names: names.iter().map(|name| qualified(name)).collect(),
        span: span(),
    })
}

fn qualified(name: &str) -> QualifiedName {
    match name.split_once('.') {
        Some((namespace, member)) => QualifiedName {
            namespace: Some(identifier(namespace)),
            name: identifier(member),
            span: span(),
        },
        None => QualifiedName {
            namespace: None,
            name: identifier(name),
            span: span(),
        },
    }
}

pub fn record_type(name: &str) -> Item {
    Item::Type(TypeDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        definition: TypeDefinition::Record(Vec::new()),
        span: span(),
    })
}

pub fn brand_type(name: &str) -> Item {
    Item::Type(TypeDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        definition: TypeDefinition::Brand(named("Int")),
        span: span(),
    })
}

pub fn sum_type(name: &str, variants: &[&str]) -> Item {
    Item::Type(TypeDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        definition: TypeDefinition::Sum(
            variants
                .iter()
                .map(|variant| VariantDeclaration {
                    id: NodeId(0),
                    name: identifier(variant),
                    payload: VariantPayload::None,
                    span: span(),
                })
                .collect(),
        ),
        span: span(),
    })
}

pub fn effect_type(name: &str) -> Item {
    Item::Effect(EffectDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        operations: Vec::new(),
        span: span(),
    })
}

pub fn alias(name: &str) -> Item {
    Item::TypeAlias(TypeAliasDeclaration {
        id: NodeId(0),
        name: identifier(name),
        target: AliasTarget::Effects(Vec::new()),
        span: span(),
    })
}

pub fn function(name: &str, parameters: &[(&str, &str)], result: &str) -> Item {
    function_item(name, parameters, result, true)
}

pub fn native_function(name: &str, parameters: &[(&str, &str)], result: &str) -> Item {
    function_item(name, parameters, result, false)
}

fn function_item(name: &str, parameters: &[(&str, &str)], result: &str, with_body: bool) -> Item {
    function_shape(name, Vec::new(), parameters, None, result, with_body)
}

fn function_shape(
    name: &str,
    type_parameters: Vec<TypeParameter>,
    parameters: &[(&str, &str)],
    needs: Option<Needs>,
    result: &str,
    with_body: bool,
) -> Item {
    Item::Function(FunctionDeclaration {
        id: NodeId(0),
        name: qualified(name),
        type_parameters,
        parameters: parameters
            .iter()
            .map(|(name, parameter_type)| parameter(name, parameter_type))
            .collect(),
        needs,
        result: named(result),
        body: with_body.then(empty_block),
        span: span(),
    })
}

pub fn generic_function(name: &str) -> Item {
    let type_parameter = TypeParameter {
        id: NodeId(0),
        name: identifier("T"),
        constraint: None,
        span: span(),
    };
    function_shape(name, vec![type_parameter], &[], None, "Unit", true)
}

pub fn function_needing(name: &str) -> Item {
    let needs = Needs {
        effects: vec![effect_reference("Log")],
        span: span(),
    };
    function_shape(name, Vec::new(), &[], Some(needs), "Unit", true)
}

pub fn library_imports() -> Vec<Item> {
    let mut items = Vec::new();
    for (path, text) in crate::project::LIBRARY {
        let (directory, name) = path.rsplit_once('/').unwrap();
        if name != "mod.tero" {
            continue;
        }
        let file = library_file(FileId(0), text);
        for item in file.items {
            if let Item::Export(declaration) = item {
                let names: Vec<&str> = declaration
                    .names
                    .iter()
                    .filter(|name| name.namespace.is_none())
                    .map(|name| name.name.name.as_str())
                    .collect();
                if !names.is_empty() {
                    items.push(plain_import(directory, &names));
                }
            }
        }
    }
    items
}

pub fn main_function() -> Item {
    function("main", &[], "Unit")
}

pub fn handler(name: &str, effect: &str) -> Item {
    handler_item(name, effect, true)
}

pub fn native_handler(name: &str, effect: &str) -> Item {
    handler_item(name, effect, false)
}

fn handler_item(name: &str, effect: &str, with_body: bool) -> Item {
    Item::Handler(HandlerDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: effect_reference(effect),
        body: with_body.then(|| HandlerBody {
            setup: Vec::new(),
            operations: Vec::new(),
            finally: None,
        }),
        span: span(),
    })
}

pub fn group(name: &str, members: &[&str]) -> Item {
    Item::HandlerGroup(HandlerGroupDeclaration {
        id: NodeId(0),
        name: identifier(name),
        parameters: Vec::new(),
        handlers: members
            .iter()
            .map(|member| HandlerApplication {
                id: NodeId(0),
                handler: identifier(member),
                type_arguments: Vec::new(),
                arguments: Vec::new(),
                span: span(),
            })
            .collect(),
        span: span(),
    })
}

pub fn machine(name: &str, effect: &str) -> Item {
    let operation = |name: &str| MachineOperation {
        id: NodeId(0),
        name: identifier(name),
        parameters: Vec::new(),
        body: empty_block(),
        span: span(),
    };
    Item::Machine(MachineDeclaration {
        id: NodeId(0),
        name: identifier(name),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        machine: effect_reference(effect),
        initial: operation("initial"),
        transition: operation("transition"),
        span: span(),
    })
}

pub fn library_file(id: FileId, text: &str) -> File {
    ast_file(id, scan(text))
}

fn scan(text: &str) -> Vec<Item> {
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let starts_declaration = !line.starts_with(' ')
            && !line.starts_with('\t')
            && !trimmed.starts_with('}')
            && !trimmed.starts_with('|');
        if starts_declaration {
            chunks.push(Vec::new());
        }
        if let Some(chunk) = chunks.last_mut() {
            chunk.push(trimmed);
        }
    }
    chunks
        .iter()
        .filter_map(|chunk| scan_chunk(chunk))
        .collect()
}

fn scan_chunk(chunk: &[&str]) -> Option<Item> {
    let text = chunk.join(" ");
    if text.starts_with("from ") {
        return scan_import(&text);
    }
    if text.starts_with("export") {
        return scan_export(&text);
    }
    if let Some(rest) = text.strip_prefix("type alias ") {
        return Some(alias(take_name(rest)));
    }
    if let Some(rest) = text.strip_prefix("type ") {
        let name = take_name(rest).to_string();
        if chunk.iter().any(|line| line.starts_with('|')) {
            let variants: Vec<&str> = chunk
                .iter()
                .filter(|line| line.starts_with('|'))
                .map(|line| variant_name(line))
                .collect();
            return Some(sum_type(&name, &variants));
        }
        if text.contains('{') {
            return Some(record_type(&name));
        }
        return Some(brand_type(&name));
    }
    if let Some(rest) = text.strip_prefix("effect ") {
        return Some(effect_type(take_name(rest)));
    }
    if let Some(rest) = text.strip_prefix("handler ") {
        return Some(handler_item(
            take_name(rest),
            "Effect",
            !text.ends_with(';'),
        ));
    }
    if let Some(rest) = text.strip_prefix("fn ") {
        return Some(function_item(
            take_name(rest),
            &[],
            "Unit",
            !text.ends_with(';'),
        ));
    }
    None
}

fn scan_import(text: &str) -> Option<Item> {
    let after_from = text.strip_prefix("from ")?;
    let (path, rest) = quoted(after_from)?;
    let open = rest.find('{')?;
    let close = rest[open..].find('}')? + open;
    Some(import(&path, &parse_names(&rest[open + 1..close])))
}

fn scan_export(text: &str) -> Option<Item> {
    let open = text.find('{')?;
    let close = text[open..].find('}')? + open;
    let names: Vec<&str> = text[open + 1..close]
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    Some(export(&names))
}

fn quoted(text: &str) -> Option<(String, &str)> {
    let start = text.find('"')?;
    let end = text[start + 1..].find('"')? + start + 1;
    Some((text[start + 1..end].to_string(), &text[end + 1..]))
}

fn parse_names(text: &str) -> Vec<(&str, Option<&str>)> {
    text.split(',')
        .filter_map(|part| {
            let mut words = part.split_whitespace();
            let name = words.next()?;
            let alias = match words.next() {
                Some("as") => words.next(),
                _ => None,
            };
            Some((name, alias))
        })
        .collect()
}

fn variant_name(line: &str) -> &str {
    take_name(line.trim_start_matches('|').trim())
}

fn take_name(text: &str) -> &str {
    let end = text
        .find(|character: char| character.is_whitespace() || "<({:;=".contains(character))
        .unwrap_or(text.len());
    &text[..end]
}

pub struct Fixture {
    sources: SourceSet,
    asts: HashMap<String, Vec<Item>>,
    directory: Option<PathBuf>,
}

impl Fixture {
    pub fn set_file(&mut self, path: &str, items: Vec<Item>) {
        self.asts.insert(path.to_string(), items);
    }

    pub fn resolve(&self) -> Result<ResolvedProgram, Vec<Diagnostic>> {
        let mut files = Vec::new();
        for file in &self.sources.sources.files {
            let parsed = match self.asts.get(&file.path) {
                Some(items) => ast_file(file.id, items.clone()),
                None => library_file(file.id, &file.text),
            };
            files.push(parsed);
        }
        resolve::resolve(self.sources.clone(), files, 0)
    }

    pub fn program(&self) -> ResolvedProgram {
        match self.resolve() {
            Ok(program) => program,
            Err(diagnostics) => panic!(
                "expected a resolved program, found:\n{}",
                messages(&diagnostics)
            ),
        }
    }

    pub fn diagnostics(&self) -> Vec<crate::diagnostic::Diagnostic> {
        match self.resolve() {
            Ok(_) => panic!("expected diagnostics, found a resolved program"),
            Err(diagnostics) => diagnostics,
        }
    }

    pub fn errors(&self) -> Vec<String> {
        self.diagnostics()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    pub fn assert_error(&self, expected: &str) {
        let errors = self.errors();
        assert!(
            errors.iter().any(|message| message.contains(expected)),
            "expected `{expected}`, found:\n{}",
            errors.join("\n")
        );
    }

    pub fn assert_resolves(&self) -> ResolvedProgram {
        self.program()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(directory) = &self.directory {
            let _ = fs::remove_dir_all(directory);
        }
    }
}

pub fn standalone(items: Vec<Item>) -> Fixture {
    let sources = project::load_standalone("", "main.tero").expect("standalone source loads");
    let mut asts = HashMap::new();
    asts.insert("main.tero".to_string(), items);
    Fixture {
        sources,
        asts,
        directory: None,
    }
}

pub fn project(entry: &str, files: &[(&str, Vec<Item>)]) -> Fixture {
    let directory = fresh_directory();
    for (path, _) in files {
        let full = directory.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create directories");
        }
        fs::write(&full, "").expect("write file");
    }
    let sources = project::load_path(&directory.join(entry)).expect("project loads");
    let mut asts = HashMap::new();
    for (path, items) in files {
        asts.insert(directory.join(path).display().to_string(), items.clone());
    }
    Fixture {
        sources,
        asts,
        directory: Some(directory),
    }
}

pub fn fresh_directory() -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "tero-project-resolve-{}-{}",
        std::process::id(),
        NEXT_DIRECTORY.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("create the temporary directory");
    directory
}

pub fn messages(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect::<Vec<_>>()
        .join("\n")
}
