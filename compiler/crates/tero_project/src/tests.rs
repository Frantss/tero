use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering};

use tero_ast::*;
use tero_base::{
    BuildMode, Code, Diagnostic, Diagnostics, FileId, FileKind, Origin, SourceMap, Span,
    VirtualProject,
};
use tero_library::StdModule;
use tero_rules::{RuleId, modules as rules};

use crate::*;

struct Ast {
    file: FileId,
    offset: u32,
}

impl Ast {
    fn new(file: FileId) -> Self {
        Self { file, offset: 1 }
    }
    fn id(&mut self) -> NodeId {
        static NEXT_NODE: AtomicU32 = AtomicU32::new(0);
        NodeId(NEXT_NODE.fetch_add(1, Ordering::Relaxed))
    }
    fn span(&mut self) -> Span {
        let start = self.offset;
        self.offset += 8;
        Span::new(self.file, start, self.offset)
    }
    fn name(&mut self, text: &str) -> Name {
        Name {
            id: self.id(),
            text: text.to_owned(),
            span: self.span(),
        }
    }
    fn ty(&mut self, text: &str, args: Vec<TypeExpr>) -> TypeExpr {
        TypeExpr {
            id: self.id(),
            kind: TypeExprKind::Named {
                name: self.name(text),
                args,
            },
            span: self.span(),
        }
    }
    fn expr(&mut self, kind: ExprKind) -> Expr {
        Expr {
            id: self.id(),
            kind,
            span: self.span(),
        }
    }
    fn text(&mut self, text: &str) -> Expr {
        let span = self.span();
        self.expr(ExprKind::Literal(Literal::String(Text {
            parts: vec![TextPart::Text(text.to_owned())],
            multi_line: false,
            span,
        })))
    }
    fn variant(&mut self, text: &str) -> Expr {
        let type_name = self.name("Layer");
        let variant = self.name(text);
        self.expr(ExprKind::Variant {
            type_name,
            type_args: Vec::new(),
            variant,
            fields: None,
        })
    }
    fn array(&mut self, items: Vec<Expr>) -> Expr {
        self.expr(ExprKind::Array(
            items.into_iter().map(ArrayItem::Item).collect(),
        ))
    }
    fn texts(&mut self, texts: &[&str]) -> Expr {
        let values = texts.iter().map(|text| self.text(text)).collect();
        self.array(values)
    }
    fn record(&mut self, ty: &str, fields: Vec<(&str, Expr)>) -> Expr {
        let type_name = self.name(ty);
        let fields = fields
            .into_iter()
            .map(|(text, value)| FieldInit::Field {
                name: self.name(text),
                value: Some(value),
            })
            .collect();
        self.expr(ExprKind::Record {
            type_name,
            type_args: Vec::new(),
            fields,
        })
    }
    fn import(&mut self, path: &str, names: &[(&str, Option<&str>)]) -> Import {
        Import {
            path: path.to_owned(),
            path_span: self.span(),
            span: self.span(),
            items: names
                .iter()
                .map(|(text, alias)| ImportItem {
                    name: self.name(text),
                    alias: alias.map(|text| self.name(text)),
                })
                .collect(),
        }
    }
    fn build_function(&mut self, text: &str, ty: &str, value: Expr) -> Item {
        let layer = self.ty("Layer", Vec::new());
        let result = self.ty(ty, vec![layer]);
        Item::Function(FunctionDecl {
            lines: SignatureLines::default(),
            namespace: None,
            name: self.name(text),
            type_params: Vec::new(),
            params: Vec::new(),
            result,
            body: Some(Block {
                statements: vec![Stmt::Return {
                    value,
                    span: self.span(),
                }],
                span: self.span(),
            }),
            span: self.span(),
        })
    }
    fn declaration(&mut self, text: &str) -> Item {
        Item::Type(TypeDecl {
            opaque: false,
            name: self.name(text),
            params: Vec::new(),
            body: Some(TypeBody::Record(Vec::new())),
            span: self.span(),
        })
    }
    fn constant(&mut self, text: &str, value: Expr) -> Item {
        Item::Constant(ConstantDecl {
            name: self.name(text),
            value,
            span: self.span(),
        })
    }
    fn project(&mut self) -> FileAst {
        let imports = vec![self.import("@tero/build", &[("Project", None), ("Package", None)])];
        let variants = ["App", "Adapters", "Domain"]
            .into_iter()
            .map(|text| VariantDecl {
                name: self.name(text),
                fields: None,
                span: self.span(),
            })
            .collect();
        let layer = Item::Type(TypeDecl {
            opaque: false,
            name: self.name("Layer"),
            params: Vec::new(),
            body: Some(TypeBody::Sum(variants)),
            span: self.span(),
        });
        let name = self.text("project fixture");
        let layers = ["App", "Adapters", "Domain"]
            .into_iter()
            .map(|text| self.variant(text))
            .collect();
        let layers = self.array(layers);
        let packages = self.array(Vec::new());
        let value = self.record(
            "Project",
            vec![("name", name), ("layers", layers), ("packages", packages)],
        );
        let function = self.build_function("project", "Project", value);
        FileAst {
            file: self.file,
            imports,
            items: vec![layer, function],
        }
    }
    fn module(&mut self, layer: &str, uses: &[&str], exports: &[&str]) -> FileAst {
        let imports = vec![
            self.import("@tero/build", &[("Module", None)]),
            self.import("project", &[("Layer", None)]),
        ];
        let layer = self.variant(layer);
        let uses = self.texts(uses);
        let exports = self.texts(exports);
        let value = self.record(
            "Module",
            vec![("layer", layer), ("uses", uses), ("exports", exports)],
        );
        let function = self.build_function("module", "Module", value);
        FileAst {
            file: self.file,
            imports,
            items: vec![function],
        }
    }
}

struct Fixture {
    sources: SourceMap,
    program: Program,
}

impl Fixture {
    fn new(paths: &[&str]) -> Self {
        let mut project = VirtualProject::new().with_file("project.tero", &" ".repeat(16_384));
        for path in paths {
            project.insert(path, &" ".repeat(16_384));
        }
        let sources = SourceMap::from_project(&project, BuildMode::Tests { integration: true });
        let program = Program {
            files: sources
                .files()
                .iter()
                .map(|source| {
                    let mut ast = Ast::new(source.id);
                    if source.kind == FileKind::Project {
                        ast.project()
                    } else if source.kind == FileKind::Module {
                        let (layer, uses, exports): (&str, &[&str], &[&str]) =
                            match source.path.as_str() {
                                "app/mod.tero" => ("App", &["billing", "mail", "@tero/host"], &[]),
                                "mail/mod.tero" => ("Adapters", &["billing", "@tero/host"], &[]),
                                "billing/mod.tero" => ("Domain", &[], &["invoices", "reminders"]),
                                _ => ("Domain", &[], &[]),
                            };
                        ast.module(layer, uses, exports)
                    } else {
                        FileAst {
                            file: source.id,
                            imports: Vec::new(),
                            items: Vec::new(),
                        }
                    }
                })
                .collect(),
        };
        Self { sources, program }
    }
    fn base() -> Self {
        Self::new(&[
            "app/mod.tero",
            "app/main.tero",
            "billing/mod.tero",
            "billing/invoices/invoice.tero",
            "billing/reminders/reminder.tero",
            "billing/pricing/price.tero",
            "mail/mod.tero",
            "mail/send.tero",
        ])
    }
    fn file(&mut self, path: &str) -> &mut FileAst {
        let id = self.sources.find(path).unwrap().id;
        self.program
            .files
            .iter_mut()
            .find(|file| file.file == id)
            .unwrap()
    }
    fn ast(&self, path: &str) -> Ast {
        Ast::new(self.sources.find(path).unwrap().id)
    }
    fn module(&mut self, path: &str, layer: &str, uses: &[&str], exports: &[&str]) {
        let file = self.ast(path).module(layer, uses, exports);
        *self.file(path) = file;
    }
    fn import(&mut self, path: &str, target: &str, names: &[(&str, Option<&str>)]) -> Span {
        let import = self.ast(path).import(target, names);
        let span = import.path_span;
        self.file(path).imports.push(import);
        span
    }
    fn declaration(&mut self, path: &str, name: &str) {
        let item = self.ast(path).declaration(name);
        self.file(path).items.push(item);
    }
    fn run(&self) -> (ProjectGraph, Vec<Diagnostic>) {
        let mut diagnostics = Diagnostics::new();
        let graph = build_graph(&self.sources, &self.program, &mut diagnostics);
        (graph, diagnostics.into_vec())
    }
    fn valid(&self) -> ProjectGraph {
        let (graph, diagnostics) = self.run();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        graph
    }
    fn rejects(&self, rule: RuleId) -> Vec<Diagnostic> {
        let (_, diagnostics) = self.run();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.rule_id() == Some(rule)),
            "Missing {rule}: {diagnostics:#?}"
        );
        for diagnostic in &diagnostics {
            let source = self.sources.get(diagnostic.span.file);
            assert!(diagnostic.span.start <= diagnostic.span.end);
            assert!((diagnostic.span.end as usize) <= source.text.len());
            assert!(!diagnostic.message.is_empty());
            assert!(diagnostic.rule_id().is_some());
        }
        diagnostics
    }
    fn package(&mut self, name: &str, version: &str) {
        let mut ast = self.ast("project.tero");
        let name = ast.text(name);
        let version = ast.text(version);
        let package = ast.record("Package", vec![("name", name), ("version", version)]);
        let value = field(build_value(self.file("project.tero")), "packages");
        if let ExprKind::Array(items) = &mut value.kind {
            items.push(ArrayItem::Item(package));
        }
    }
}

fn build_value(file: &mut FileAst) -> &mut Expr {
    let function = file
        .items
        .iter_mut()
        .find_map(|item| match item {
            Item::Function(value) => Some(value),
            _ => None,
        })
        .unwrap();
    if let Stmt::Return { value, .. } = &mut function.body.as_mut().unwrap().statements[0] {
        value
    } else {
        panic!()
    }
}

fn field<'a>(record: &'a mut Expr, text: &str) -> &'a mut Expr {
    if let ExprKind::Record { fields, .. } = &mut record.kind {
        fields
            .iter_mut()
            .find_map(|field| match field {
                FieldInit::Field { name, value } if name.text == text => value.as_mut(),
                _ => None,
            })
            .unwrap()
    } else {
        panic!()
    }
}

#[test]
fn modules_module_shared_and_build_apart() {
    let mut fixture = Fixture::base();
    fixture.declaration("billing/invoices/invoice.tero", "Invoice");
    let graph = fixture.valid();
    let id = fixture
        .sources
        .find("billing/invoices/invoice.tero")
        .unwrap()
        .id;
    let module = graph.module(graph.module_of_file(id).unwrap());
    assert_eq!(module.path, "billing/invoices");
    assert_eq!(module.layer, Some(LayerIndex(2)));
    assert_eq!(module.uses, Vec::new());
    assert!(
        graph
            .module_of_file(fixture.sources.find("billing/mod.tero").unwrap().id)
            .is_none()
    );
    fixture.import(
        "billing/invoices/invoice.tero",
        "billing/invoices",
        &[("Invoice", None)],
    );
    fixture.rejects(rules::module::SHARED);
}

#[test]
fn modules_file_name() {
    Fixture::base().valid();
    Fixture::new(&["bad-name/mod.tero", "bad-name/Wrong.tero"]).rejects(rules::file::NAME);
    assert!(crate::tree::snake("utf8_2"));
}

#[test]
fn modules_module_root() {
    Fixture::base().valid();
    Fixture::new(&["main.tero"]).rejects(rules::module::ROOT);
    Fixture::new(&["mod.tero"]).rejects(rules::module::ROOT);
}

#[test]
fn modules_module_gap_and_mod_top_level() {
    Fixture::base().valid();
    Fixture::new(&["parent/child/code.tero"]).rejects(rules::module::GAP);
    Fixture::new(&["app/code.tero"]).rejects(rules::r#mod::TOP_LEVEL);
}

#[test]
fn modules_project_file() {
    Fixture::base().valid();
    let sources = SourceMap::from_project(&VirtualProject::new(), BuildMode::Program);
    let mut diagnostics = Diagnostics::new();
    build_graph(&sources, &Program { files: Vec::new() }, &mut diagnostics);
    let diagnostics = diagnostics.into_vec();
    assert_eq!(diagnostics[0].code, Code::Rule(rules::project::FILE));
    assert_eq!(diagnostics[0].span, Span::start_of(FileId(0)));
}

#[test]
fn modules_path_project_reserved_and_folder_case() {
    Fixture::base().valid();
    Fixture::new(&["project/mod.tero"]).rejects(rules::path::PROJECT_RESERVED);
    Fixture::new(&["Wrong/mod.tero"]).rejects(rules::path::FOLDER_CASE);
}

#[test]
fn modules_paths_and_uses() {
    let mut fixture = Fixture::base();
    let span = fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    let graph = fixture.valid();
    assert_eq!(graph.imports.len(), 1);
    assert_eq!(
        graph.module(graph.imports[0].module).path,
        "billing/invoices"
    );
    for (path, rule) in [
        ("billing/invoices/invoice", rules::file::NOT_IN_PATH),
        ("billing/{part}", rules::path::PLAIN),
        ("", rules::path::STRING),
        ("/billing", rules::path::PROJECT),
        ("@/charges", rules::path::FOLDER_CASE),
        ("@stripe//charges", rules::path::PACKAGE),
        ("billing/Nope", rules::path::FOLDER_CASE),
        ("missing", rules::path::UNKNOWN),
        ("@stripe", rules::path::PACKAGE_ROOT),
        ("billing,mail", rules::import::ONE_MODULE),
        ("project", rules::path::PROJECT_FILE),
    ] {
        fixture.file("mail/send.tero").imports[0].path = path.to_owned();
        let diagnostics = fixture.rejects(rule);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.rule_id() == Some(rule) && diagnostic.span == span)
        );
    }
}

#[test]
fn modules_path_plain_checks_original_spelling() {
    let mut fixture = Fixture::base();
    let span = fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    let file = fixture.sources.get(span.file);
    let mut text = file.text.clone();
    text.replace_range(span.start as usize..span.start as usize + 1, "\\");
    let mut project = VirtualProject::new();
    for file in fixture.sources.files() {
        project.insert(
            &file.path,
            if file.id == span.file {
                &text
            } else {
                &file.text
            },
        );
    }
    fixture.module("app/mod.tero", "App", &[], &[]);
    fixture.sources = SourceMap::from_project(&project, BuildMode::Program);
    fixture.rejects(rules::path::PLAIN);
}

#[test]
fn modules_visible_near_chain_and_ancestor() {
    let mut fixture = Fixture::new(&[
        "app/mod.tero",
        "app/main.tero",
        "billing/mod.tero",
        "billing/invoices/mod.tero",
        "billing/invoices/invoice.tero",
        "billing/invoices/lines/line.tero",
        "billing/pricing/price.tero",
        "mail/mod.tero",
        "mail/send.tero",
        "billing/reminders/reminder.tero",
    ]);
    fixture.module("billing/invoices/mod.tero", "Domain", &[], &["lines"]);
    fixture.import(
        "mail/send.tero",
        "billing/invoices/lines",
        &[("Line", None)],
    );
    fixture.import(
        "billing/pricing/price.tero",
        "billing/reminders",
        &[("Reminder", None)],
    );
    fixture.valid();
    fixture.module("billing/invoices/mod.tero", "Domain", &[], &[]);
    fixture.rejects(rules::visible::EXPORT);
    fixture.file("mail/send.tero").imports.clear();
    fixture.import(
        "billing/invoices/invoice.tero",
        "billing",
        &[("Parent", None)],
    );
    fixture.rejects(rules::visible::ANCESTOR);
}

#[test]
fn modules_visible_internal_and_export() {
    let mut fixture = Fixture::base();
    let graph = fixture.valid();
    let from = graph
        .modules
        .iter()
        .find(|module| module.path == "mail")
        .unwrap()
        .id;
    let target = graph
        .modules
        .iter()
        .find(|module| module.path == "billing/pricing")
        .unwrap()
        .id;
    assert!(
        !crate::tree::visible(&graph, from, target),
        "[modules.visible.internal]"
    );
    fixture.import("mail/send.tero", "billing/pricing", &[("Price", None)]);
    fixture.rejects(rules::visible::EXPORT);
}

#[test]
fn modules_uses_check_downward_and_import() {
    Fixture::base().valid();
    for entry in [
        "unknown",
        "billing/pricing",
        "@not_listed",
        "@tero/missing",
        "@stripe/charges",
    ] {
        let mut fixture = Fixture::base();
        fixture.module("mail/mod.tero", "Adapters", &[entry], &[]);
        fixture.rejects(rules::uses::CHECK);
    }
    let mut fixture = Fixture::base();
    fixture.module(
        "billing/mod.tero",
        "Domain",
        &["mail"],
        &["invoices", "reminders"],
    );
    fixture.rejects(rules::layer::DOWNWARD);
    let mut fixture = Fixture::base();
    fixture.module("mail/mod.tero", "Adapters", &[], &[]);
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.rejects(rules::uses::IMPORT);
}

#[test]
fn modules_uses_own_covers_and_standard_modules() {
    let mut fixture = Fixture::base();
    fixture.import(
        "billing/invoices/invoice.tero",
        "billing/pricing",
        &[("Price", None)],
    );
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.import("app/main.tero", "@tero/host", &[("Console", None)]);
    let graph = fixture.valid();
    assert_eq!(graph.imports.len(), 3);
    assert!(graph.standard(StdModule::Prelude).is_some());
    assert_eq!(
        graph.module(graph.standard(StdModule::Host).unwrap()).layer,
        None
    );
    fixture.module(
        "billing/mod.tero",
        "Domain",
        &[],
        &["invoices", "reminders"],
    );
    fixture.module("mail/mod.tero", "Adapters", &[], &[]);
    fixture.rejects(rules::uses::IMPORT);
}

#[test]
fn modules_export_children_and_no_names() {
    let mut fixture = Fixture::base();
    fixture.declaration("billing/invoices/invoice.tero", "Invoice");
    fixture.valid();
    fixture.module("billing/mod.tero", "Domain", &[], &["invoices/lines"]);
    fixture.rejects(rules::export::CHILDREN);
    fixture.module("billing/mod.tero", "Domain", &[], &["Invoice"]);
    fixture.rejects(rules::export::CHILDREN);
    fixture.module(
        "billing/mod.tero",
        "Domain",
        &[],
        &["invoices", "reminders"],
    );
    fixture.import("mail/send.tero", "billing", &[("Invoice", None)]);
    fixture.rejects(rules::export::NO_NAMES);
}

#[test]
fn modules_build_form_other_and_literal() {
    Fixture::base().valid();
    let mut fixture = Fixture::base();
    fixture
        .file("project.tero")
        .items
        .retain(|item| !matches!(item, Item::Function(_)));
    fixture.rejects(rules::build::FORM);
    let mut fixture = Fixture::base();
    let duplicate = fixture.file("mail/mod.tero").items[0].clone();
    fixture.file("mail/mod.tero").items.push(duplicate);
    fixture.rejects(rules::build::OTHER);
    let mut fixture = Fixture::base();
    let mut ast = fixture.ast("mail/mod.tero");
    let call = Call {
        namespace: None,
        name: ast.name("make"),
        type_args: Vec::new(),
        args: Vec::new(),
    };
    *field(build_value(fixture.file("mail/mod.tero")), "uses") = ast.expr(ExprKind::Call(call));
    fixture.rejects(rules::build::LITERAL);
}

#[test]
fn modules_build_imports_and_apart() {
    Fixture::base().valid();
    let mut fixture = Fixture::base();
    fixture.import("project.tero", "billing", &[("Invoice", None)]);
    fixture.rejects(rules::build::IMPORTS);
    let mut fixture = Fixture::base();
    fixture.declaration("billing/mod.tero", "BuildOnly");
    fixture.import("mail/send.tero", "billing", &[("BuildOnly", None)]);
    fixture.rejects(rules::build::APART);
}

#[test]
fn modules_project_layer_type_and_variants() {
    Fixture::base().valid();
    let mut fixture = Fixture::base();
    fixture.file("project.tero").items.remove(0);
    fixture.rejects(rules::project::LAYER_TYPE);
    let mut fixture = Fixture::base();
    if let Item::Type(ty) = &mut fixture.file("project.tero").items[0]
        && let Some(TypeBody::Sum(variants)) = &mut ty.body
    {
        variants[0].fields = Some(Vec::new());
    }
    fixture.rejects(rules::project::LAYER_VARIANTS);
    let mut fixture = Fixture::base();
    let layers = field(build_value(fixture.file("project.tero")), "layers");
    if let ExprKind::Array(items) = &mut layers.kind {
        items.push(items[0].clone());
    }
    fixture.rejects(rules::project::LAYER_VARIANTS);
}

#[test]
fn modules_packages_exact_unique_reserved_and_source() {
    let mut fixture = Fixture::base();
    fixture.package("stripe", "2.4.1");
    fixture.module("mail/mod.tero", "Adapters", &["billing", "@stripe"], &[]);
    assert_eq!(
        fixture.valid().packages[0],
        Package {
            name: "stripe".into(),
            version: "2.4.1".into()
        }
    );
    fixture.import("mail/send.tero", "@stripe/charges", &[("Charge", None)]);
    let diagnostics = fixture.rejects(rules::project::SOURCE);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == Code::Undecided(rules::project::SOURCE))
    );
    fixture.file("mail/send.tero").imports.clear();
    fixture.package("stripe", "2.4.1");
    fixture.rejects(rules::project::PACKAGE_UNIQUE);
    let mut fixture = Fixture::base();
    fixture.package("tero", "2.4.1");
    fixture.rejects(rules::path::TERO_RESERVED);
    for version in ["2.4", "^2.4.1", "*", "2.4.1-beta"] {
        let mut fixture = Fixture::base();
        fixture.package("stripe", version);
        let diagnostics = fixture.rejects(rules::project::VERSION_FORM);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Code::Undecided(rules::project::VERSION_FORM)),
            "[modules.project.exact]"
        );
    }
    let mut fixture = Fixture::base();
    fixture.package("stripe", "2.4.1");
    let package = field(build_value(fixture.file("project.tero")), "packages");
    if let ExprKind::Array(items) = &mut package.kind
        && let ArrayItem::Item(Expr {
            kind: ExprKind::Record { fields, .. },
            ..
        }) = &mut items[0]
    {
        fields.pop();
    }
    fixture.rejects(rules::project::PACKAGES);
}

#[test]
fn modules_import_collisions_repeat_and_by_name() {
    let mut fixture = Fixture::base();
    fixture.declaration("mail/send.tero", "Invoice");
    fixture.import(
        "mail/send.tero",
        "billing/invoices",
        &[("Invoice", Some("BillingInvoice"))],
    );
    fixture.valid();
    fixture.file("mail/send.tero").imports[0].items[0].alias = None;
    fixture.rejects(rules::import::COLLISION_KIND);
    let mut fixture = Fixture::base();
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.import("mail/send.tero", "billing/reminders", &[("Invoice", None)]);
    fixture.rejects(rules::import::COLLISION_WHICH);
    fixture.file("mail/send.tero").imports[1].items[0].alias =
        Some(fixture.ast("mail/send.tero").name("OtherInvoice"));
    fixture.valid();
    fixture.import("mail/send.tero", "billing/invoices", &[("Other", None)]);
    fixture.rejects(rules::import::REPEAT);
    let mut fixture = Fixture::base();
    fixture.import("mail/send.tero", "billing/invoices", &[]);
    fixture.rejects(rules::import::BY_NAME);
}

#[test]
fn modules_import_free_and_by_name_references() {
    for (text, rule) in [
        ("charge", rules::import::FREE),
        ("Invoice", rules::import::BY_NAME),
    ] {
        let mut fixture = Fixture::base();
        let mut ast = fixture.ast("billing/invoices/invoice.tero");
        let item = if text == "Invoice" {
            ast.declaration(text)
        } else {
            let value = ast.text("charge");
            ast.constant(text, value)
        };
        fixture
            .file("billing/invoices/invoice.tero")
            .items
            .push(item);
        let mut ast = fixture.ast("mail/send.tero");
        let name = ast.name(text);
        let value = ast.expr(ExprKind::Name(name));
        let item = ast.constant("copied", value);
        fixture.file("mail/send.tero").items.push(item);
        fixture.rejects(rule);
        fixture.import("mail/send.tero", "billing/invoices", &[(text, None)]);
        fixture.valid();
    }
}

#[test]
fn modules_cycles_are_one_diagnostic_that_labels_the_other_imports() {
    let mut fixture = Fixture::base();
    fixture.import(
        "billing/invoices/invoice.tero",
        "billing/reminders",
        &[("Reminder", None)],
    );
    fixture.valid();
    fixture.import(
        "billing/reminders/reminder.tero",
        "billing/invoices",
        &[("Invoice", None)],
    );
    let diagnostics = fixture.rejects(rules::cycle::NONE);
    let cycle: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.rule_id() == Some(rules::cycle::NONE))
        .collect();
    assert_eq!(cycle.len(), 1);
    assert_eq!(cycle[0].labels.len(), 1);
}

#[test]
fn host_test_form_and_build_modes() {
    let project = VirtualProject::new()
        .with_file("project.tero", &" ".repeat(16_384))
        .with_file("app/mod.tero", &" ".repeat(16_384))
        .with_file("app/main.tero", &" ".repeat(16_384))
        .with_file("app/specs/check_test.tero", "test invalid bytes excluded");
    let mut fixture = Fixture::new(&["app/mod.tero", "app/main.tero", "app/specs/check_test.tero"]);
    fixture.module("app/mod.tero", "App", &[], &[]);
    fixture.sources = SourceMap::from_project(&project, BuildMode::Program);
    fixture
        .program
        .files
        .retain(|file| fixture.sources.get(file.file).origin != Origin::Excluded);
    let excluded = fixture.sources.find("app/specs/check_test.tero").unwrap();
    assert_eq!(excluded.origin, Origin::Excluded);
    let graph = fixture.valid();
    assert_eq!(
        graph
            .module(graph.module_of_file(excluded.id).unwrap())
            .test_files,
        vec![excluded.id]
    );
    fixture.import("app/main.tero", "app/specs", &[("Spec", None)]);
    fixture.rejects(tero_rules::host::test::FORM);
}

#[test]
fn modules_path_relative_is_an_error() {
    let mut fixture = Fixture::base();
    fixture.import("mail/send.tero", "billing/invoices", &[("Unused", None)]);
    fixture.valid();
    for path in ["./billing", "../billing"] {
        fixture.file("mail/send.tero").imports[0].path = path.to_owned();
        let diagnostics = fixture.rejects(rules::path::RELATIVE);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Code::Rule(rules::path::RELATIVE))
        );
    }
}

#[test]
fn modules_standard_library_files_are_grouped() {
    let mut fixture = Fixture::base();
    for library in tero_library::FILES {
        fixture.sources.add(
            library.path,
            library.text,
            FileKind::Library,
            Origin::Library,
        );
    }
    let graph = fixture.valid();
    for standard in StdModule::ALL {
        let id = graph.standard(standard).unwrap();
        assert!(graph.module(id).module_file.is_none());
        for file in &graph.module(id).source_files {
            assert_eq!(graph.module_of_file(*file), Some(id));
        }
    }
    let ids: BTreeSet<_> = graph.modules.iter().map(|module| module.id).collect();
    assert_eq!(ids.len(), graph.modules.len());
}

#[test]
fn modules_build_literal_rejects_computation_at_any_depth() {
    for kind in [
        "name",
        "paren",
        "binary",
        "lambda",
        "spread",
        "shorthand",
        "interpolation",
    ] {
        let mut fixture = Fixture::base();
        fixture.valid();
        let mut ast = fixture.ast("mail/mod.tero");
        let name = ast.name("input");
        let expr = match kind {
            "name" => ast.expr(ExprKind::Name(name)),
            "paren" => {
                let inner = ast.text("billing");
                ast.expr(ExprKind::Paren(Box::new(inner)))
            }
            "binary" => {
                let left = ast.text("bill");
                let right = ast.text("ing");
                let op_span = ast.span();
                ast.expr(ExprKind::Binary {
                    op: BinaryOp::Add,
                    op_span,
                    left: Box::new(left),
                    right: Box::new(right),
                })
            }
            "lambda" => {
                let body = ast.text("billing");
                ast.expr(ExprKind::Function {
                    params: Vec::new(),
                    body: Body::Expr(Box::new(body)),
                })
            }
            "spread" => {
                let value = ast.text("billing");
                let span = ast.span();
                ast.expr(ExprKind::Array(vec![ArrayItem::Spread { value, span }]))
            }
            "shorthand" => ast.expr(ExprKind::Record {
                type_name: name.clone(),
                type_args: Vec::new(),
                fields: vec![FieldInit::Field { name, value: None }],
            }),
            _ => {
                let span = ast.span();
                ast.expr(ExprKind::Literal(Literal::String(Text {
                    parts: vec![TextPart::Interpolation {
                        root: name,
                        fields: Vec::new(),
                        span,
                    }],
                    multi_line: false,
                    span,
                })))
            }
        };
        *field(build_value(fixture.file("mail/mod.tero")), "uses") = expr;
        fixture.rejects(rules::build::LITERAL);
    }
}

#[test]
fn modules_build_form_checks_signature_and_schema() {
    for change in [
        "return",
        "generic",
        "namespace",
        "params",
        "needs",
        "body",
        "record",
        "field",
        "type",
        "layer",
    ] {
        let mut fixture = Fixture::base();
        fixture.valid();
        let mut ast = fixture.ast("mail/mod.tero");
        let Item::Function(function) = &mut fixture.file("mail/mod.tero").items[0] else {
            panic!()
        };
        match change {
            "return" => function.result = ast.ty("Wrong", Vec::new()),
            "generic" => function.type_params.push(ast.name("T")),
            "namespace" => function.namespace = Some(ast.name("Module")),
            "params" => {
                let ty = ast.ty("Int", Vec::new());
                function.params.push(Param {
                    binder: Binder::Name(ast.name("arg")),
                    ty,
                });
            }
            "needs" => function.lines.needs = Some(Vec::new()),
            "body" => function.body = None,
            "record" => *build_value(fixture.file("mail/mod.tero")) = ast.text("wrong"),
            "field" => {
                if let ExprKind::Record { fields, .. } =
                    &mut build_value(fixture.file("mail/mod.tero")).kind
                {
                    fields.pop();
                }
            }
            "type" => {
                if let ExprKind::Record { type_name, .. } =
                    &mut build_value(fixture.file("mail/mod.tero")).kind
                {
                    type_name.text = "Project".to_owned();
                }
            }
            _ => {
                *field(build_value(fixture.file("mail/mod.tero")), "layer") = ast.variant("Unknown")
            }
        }
        fixture.rejects(if change == "body" {
            rules::build::LITERAL
        } else {
            rules::build::FORM
        });
    }
}

#[test]
fn modules_build_other_rejects_statements_and_declarations() {
    for change in ["extra", "name", "stmt", "constant"] {
        let mut fixture = Fixture::base();
        fixture.valid();
        let mut ast = fixture.ast("mail/mod.tero");
        let Item::Function(function) = &mut fixture.file("mail/mod.tero").items[0] else {
            panic!()
        };
        match change {
            "extra" => {
                let duplicate = Item::Function(function.clone());
                fixture.file("mail/mod.tero").items.push(duplicate);
            }
            "name" => function.name.text = "other".to_owned(),
            "stmt" => function
                .body
                .as_mut()
                .unwrap()
                .statements
                .insert(0, Stmt::Expr(ast.text("before"))),
            _ => {
                let value = ast.text("constant");
                let item = ast.constant("other", value);
                fixture.file("mail/mod.tero").items.push(item);
            }
        }
        fixture.rejects(rules::build::OTHER);
    }
}

#[test]
fn modules_layer_variants_missing_wrong_and_duplicate() {
    for change in [
        "missing",
        "wrong",
        "duplicate",
        "fields",
        "generic",
        "brand",
    ] {
        let mut fixture = Fixture::base();
        fixture.valid();
        let mut ast = fixture.ast("project.tero");
        match change {
            "missing" => {
                if let ExprKind::Array(items) =
                    &mut field(build_value(fixture.file("project.tero")), "layers").kind
                {
                    items.pop();
                }
            }
            "wrong" => {
                if let ExprKind::Array(items) =
                    &mut field(build_value(fixture.file("project.tero")), "layers").kind
                {
                    items[0] = ArrayItem::Item(ast.variant("Unknown"));
                }
            }
            "duplicate" => {
                if let Item::Type(ty) = &mut fixture.file("project.tero").items[0]
                    && let Some(TypeBody::Sum(variants)) = &mut ty.body
                {
                    variants.push(variants[0].clone());
                }
            }
            "fields" => {
                if let Item::Type(ty) = &mut fixture.file("project.tero").items[0]
                    && let Some(TypeBody::Sum(variants)) = &mut ty.body
                {
                    variants[0].fields = Some(Vec::new());
                }
            }
            "generic" => {
                if let Item::Type(ty) = &mut fixture.file("project.tero").items[0] {
                    ty.params.push(ast.name("T"));
                }
            }
            _ => {
                if let Item::Type(ty) = &mut fixture.file("project.tero").items[0] {
                    ty.body = Some(TypeBody::Brand(ast.ty("Package", Vec::new())));
                }
            }
        }
        fixture.rejects(if matches!(change, "generic" | "brand") {
            rules::project::LAYER_TYPE
        } else {
            rules::project::LAYER_VARIANTS
        });
    }
}

#[test]
fn modules_imports_are_file_scoped_but_declarations_are_module_scoped() {
    let mut fixture = Fixture::new(&[
        "app/mod.tero",
        "app/main.tero",
        "app/other.tero",
        "billing/mod.tero",
        "billing/invoices/invoice.tero",
        "billing/reminders/reminder.tero",
        "mail/mod.tero",
    ]);
    fixture.declaration("billing/invoices/invoice.tero", "Invoice");
    let mut ast = fixture.ast("app/main.tero");
    let name = ast.name("Invoice");
    let value = ast.expr(ExprKind::Name(name));
    let item = ast.constant("invoice", value);
    fixture.file("app/main.tero").items.push(item);
    fixture.import("app/other.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.rejects(rules::import::BY_NAME);
    fixture.import("app/main.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.valid();
    fixture.file("app/main.tero").imports.clear();
    fixture.declaration("app/other.tero", "Invoice");
    fixture.file("app/other.tero").imports.clear();
    fixture.valid();
}

#[test]
fn modules_import_collision_checks_all_source_files_not_build_files() {
    let mut fixture = Fixture::new(&[
        "app/mod.tero",
        "app/main.tero",
        "app/other.tero",
        "billing/mod.tero",
        "billing/invoices/invoice.tero",
        "billing/reminders/reminder.tero",
        "mail/mod.tero",
    ]);
    fixture.import("app/main.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.valid();
    fixture.declaration("app/other.tero", "Invoice");
    fixture.rejects(rules::import::COLLISION_KIND);
    fixture.file("app/other.tero").items.clear();
    fixture.declaration("app/mod.tero", "Invoice");
    fixture.valid();
}

#[test]
fn modules_import_free_respects_lexical_scopes_and_initializer_order() {
    let mut fixture = Fixture::base();
    let mut ast = fixture.ast("billing/invoices/invoice.tero");
    let value = ast.text("external");
    let external = ast.constant("charge", value);
    fixture
        .file("billing/invoices/invoice.tero")
        .items
        .push(external);
    let mut ast = fixture.ast("mail/send.tero");
    let binder = ast.name("charge");
    let value = ast.text("local");
    let local = Stmt::Let(LetStmt {
        pattern: Pattern {
            id: ast.id(),
            kind: PatternKind::Bind(binder),
            span: ast.span(),
        },
        value: Body::Expr(Box::new(value)),
        span: ast.span(),
    });
    let name = ast.name("charge");
    let read = ast.expr(ExprKind::Name(name));
    let result = ast.ty("Unit", Vec::new());
    let function = Item::Function(FunctionDecl {
        lines: SignatureLines::default(),
        namespace: None,
        name: ast.name("send"),
        type_params: Vec::new(),
        params: Vec::new(),
        result,
        body: Some(Block {
            statements: vec![local.clone(), Stmt::Expr(read.clone())],
            span: ast.span(),
        }),
        span: ast.span(),
    });
    fixture.file("mail/send.tero").items.push(function);
    fixture.valid();
    let Item::Function(function) = &mut fixture.file("mail/send.tero").items[0] else {
        panic!()
    };
    function.body.as_mut().unwrap().statements.swap(0, 1);
    fixture.rejects(rules::import::FREE);
    let Item::Function(function) = &mut fixture.file("mail/send.tero").items[0] else {
        panic!()
    };
    let span = ast.span();
    let lambda = ast.expr(ExprKind::Function {
        params: Vec::new(),
        body: Body::Block(Block {
            statements: vec![local],
            span,
        }),
    });
    function.body.as_mut().unwrap().statements = vec![Stmt::Expr(lambda), Stmt::Expr(read)];
    fixture.rejects(rules::import::FREE);
}

#[test]
fn modules_export_names_do_not_reexport_import_aliases() {
    let mut fixture = Fixture::base();
    fixture.declaration("billing/invoices/invoice.tero", "Invoice");
    fixture.import(
        "mail/send.tero",
        "billing/invoices",
        &[("Invoice", Some("LocalInvoice"))],
    );
    fixture.valid();
    fixture.import("app/main.tero", "mail", &[("LocalInvoice", None)]);
    fixture.rejects(rules::export::NO_NAMES);
}

#[test]
fn modules_uses_inheritance_stops_at_explicit_module_file() {
    let mut fixture = Fixture::new(&[
        "app/mod.tero",
        "app/main.tero",
        "billing/mod.tero",
        "billing/invoices/mod.tero",
        "billing/invoices/invoice.tero",
        "billing/pricing/price.tero",
        "billing/reminders/reminder.tero",
        "mail/mod.tero",
    ]);
    fixture.module("billing/invoices/mod.tero", "Domain", &[], &[]);
    fixture.valid();
    fixture.import(
        "billing/invoices/invoice.tero",
        "billing/pricing",
        &[("Price", None)],
    );
    fixture.rejects(rules::uses::IMPORT);
    fixture.module(
        "billing/invoices/mod.tero",
        "Domain",
        &["billing/pricing"],
        &[],
    );
    fixture.valid();
}

#[test]
fn modules_cycles_longer_than_two_and_acyclic_diamond() {
    let mut fixture = Fixture::base();
    fixture.module("app/mod.tero", "App", &["mail", "billing"], &[]);
    fixture.module("mail/mod.tero", "App", &["billing"], &[]);
    fixture.module("billing/mod.tero", "App", &[], &["invoices", "reminders"]);
    fixture.import("app/main.tero", "mail", &[("Mail", None)]);
    fixture.import("app/main.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.valid();
    fixture.module(
        "billing/mod.tero",
        "App",
        &["app"],
        &["invoices", "reminders"],
    );
    fixture.import("billing/invoices/invoice.tero", "app", &[("App", None)]);
    let diagnostics = fixture.rejects(rules::cycle::NONE);
    let cycle: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.rule_id() == Some(rules::cycle::NONE))
        .collect();
    assert_eq!(cycle.len(), 1);
    assert_eq!(cycle[0].labels.len(), 3);
}

#[test]
fn modules_test_imports_and_test_only_targets() {
    let mut fixture = Fixture::new(&[
        "app/mod.tero",
        "app/main.tero",
        "app/main_test.tero",
        "app/specs/check_test.tero",
        "billing/mod.tero",
        "billing/invoices/invoice.tero",
        "billing/reminders/reminder.tero",
        "mail/mod.tero",
    ]);
    fixture.import("app/main_test.tero", "app/specs", &[("Spec", None)]);
    fixture.valid();
    fixture.import("app/main.tero", "app/specs", &[("Spec", None)]);
    fixture.rejects(tero_rules::host::test::FORM);
}

#[test]
fn modules_repeat_same_original_even_with_different_aliases() {
    let mut fixture = Fixture::base();
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.valid();
    let alias = fixture.ast("mail/send.tero").name("Another");
    let mut item = fixture.file("mail/send.tero").imports[0].items[0].clone();
    item.alias = Some(alias);
    fixture.file("mail/send.tero").imports[0].items.push(item);
    fixture.rejects(rules::import::REPEAT);
}

#[test]
fn every_owned_rule_has_accepted_and_rejected_projects() {
    let cases: &[(RuleId, fn())] = &[
        (rules::module::SHARED, modules_module_shared_and_build_apart),
        (rules::file::NAME, modules_file_name),
        (rules::file::NOT_IN_PATH, modules_paths_and_uses),
        (rules::module::GAP, modules_module_gap_and_mod_top_level),
        (rules::module::ROOT, modules_module_root),
        (rules::import::ONE_MODULE, modules_paths_and_uses),
        (
            rules::import::BY_NAME,
            modules_import_free_and_by_name_references,
        ),
        (
            rules::import::FREE,
            modules_import_free_and_by_name_references,
        ),
        (
            rules::import::COLLISION_KIND,
            modules_import_collisions_repeat_and_by_name,
        ),
        (
            rules::import::COLLISION_WHICH,
            modules_import_collisions_repeat_and_by_name,
        ),
        (
            rules::import::REPEAT,
            modules_import_collisions_repeat_and_by_name,
        ),
        (rules::path::STRING, modules_paths_and_uses),
        (rules::path::RELATIVE, modules_path_relative_is_an_error),
        (
            rules::path::PLAIN,
            modules_path_plain_checks_original_spelling,
        ),
        (rules::path::PROJECT, modules_paths_and_uses),
        (rules::path::PACKAGE, modules_paths_and_uses),
        (rules::path::PROJECT_FILE, modules_paths_and_uses),
        (
            rules::path::PROJECT_RESERVED,
            modules_path_project_reserved_and_folder_case,
        ),
        (
            rules::path::TERO_RESERVED,
            modules_packages_exact_unique_reserved_and_source,
        ),
        (
            rules::path::FOLDER_CASE,
            modules_path_project_reserved_and_folder_case,
        ),
        (rules::path::UNKNOWN, modules_paths_and_uses),
        (rules::path::PACKAGE_ROOT, modules_paths_and_uses),
        (
            rules::cycle::NONE,
            modules_cycles_are_one_diagnostic_that_labels_the_other_imports,
        ),
        (
            rules::visible::INTERNAL,
            modules_visible_internal_and_export,
        ),
        (rules::visible::EXPORT, modules_visible_internal_and_export),
        (
            rules::visible::ANCESTOR,
            modules_visible_near_chain_and_ancestor,
        ),
        (
            rules::export::CHILDREN,
            modules_export_children_and_no_names,
        ),
        (
            rules::export::NO_NAMES,
            modules_export_children_and_no_names,
        ),
        (rules::project::FILE, modules_project_file),
        (rules::build::FORM, modules_build_form_other_and_literal),
        (
            rules::build::LITERAL,
            modules_build_literal_rejects_computation_at_any_depth,
        ),
        (
            rules::build::OTHER,
            modules_build_other_rejects_statements_and_declarations,
        ),
        (rules::build::IMPORTS, modules_build_imports_and_apart),
        (rules::build::APART, modules_build_imports_and_apart),
        (
            rules::project::LAYER_TYPE,
            modules_project_layer_type_and_variants,
        ),
        (
            rules::project::LAYER_VARIANTS,
            modules_project_layer_type_and_variants,
        ),
        (
            rules::project::PACKAGES,
            modules_packages_exact_unique_reserved_and_source,
        ),
        (
            rules::project::EXACT,
            modules_packages_exact_unique_reserved_and_source,
        ),
        (
            rules::project::PACKAGE_UNIQUE,
            modules_packages_exact_unique_reserved_and_source,
        ),
        (
            rules::r#mod::TOP_LEVEL,
            modules_module_gap_and_mod_top_level,
        ),
        (rules::uses::CHECK, modules_uses_check_downward_and_import),
        (rules::uses::IMPORT, modules_uses_check_downward_and_import),
        (
            rules::layer::DOWNWARD,
            modules_uses_check_downward_and_import,
        ),
    ];
    let owned: BTreeSet<_> = include_str!("../../../rule-owners.txt")
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            (fields.get(1) == Some(&"T3")).then(|| RuleId::find(fields[0]).unwrap())
        })
        .collect();
    let tested: BTreeSet<_> = cases.iter().map(|(rule, _)| *rule).collect();
    assert_eq!(tested, owned);
    for (_, test) in cases {
        test();
    }
}

#[test]
fn modules_uses_precedes_undecided_package_loading() {
    let mut fixture = Fixture::base();
    fixture.package("stripe", "2.4.1");
    fixture.import(
        "billing/invoices/invoice.tero",
        "@stripe/charges",
        &[("Charge", None)],
    );
    let diagnostics = fixture.rejects(rules::uses::IMPORT);
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.rule_id() == Some(rules::project::SOURCE))
    );
    fixture.module(
        "billing/mod.tero",
        "Domain",
        &["@stripe"],
        &["invoices", "reminders"],
    );
    let diagnostics = fixture.rejects(rules::project::SOURCE);
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.rule_id() == Some(rules::uses::IMPORT))
    );
}

#[test]
fn modules_module_order_does_not_change_the_graph() {
    let mut fixture = Fixture::base();
    fixture.import("mail/send.tero", "billing/invoices", &[("Invoice", None)]);
    fixture.declaration("billing/invoices/invoice.tero", "Invoice");
    let first = fixture.valid();
    fixture.program.files.reverse();
    let second = fixture.valid();
    assert_eq!(first.file_modules, second.file_modules);
    assert_eq!(first.imports, second.imports);
    assert_eq!(first.layers, second.layers);
    for module in &second.modules {
        if module.module_file.is_none() {
            assert!(module.exports.is_empty());
        }
    }
}
