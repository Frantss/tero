use std::collections::HashMap;

use tero_ast::{
    Binder, Block, Body, CapabilityRef, Expr, ExprKind, FieldInit, HandlerCall, Item, NodeIdGen,
    Pattern, PatternKind, Program, Stmt, TestStmt, TypeBody, TypeExpr, TypeExprKind, WithClause,
};
use tero_base::{
    BuildMode, Diagnostics, FileId, FileKind, Origin, SourceMap, Span, VirtualProject,
};
use tero_library::{FILES, StdModule, intrinsic};
use tero_project::{ModuleId, ModuleInfo, ModuleKind, ProjectGraph};
use tero_resolve::{
    Def, DefId, DefKind, ItemRef, LocalId, LocalInfo, LocalKind, MachineOp, Res, Resolved,
};
use tero_types::{
    Builtins, CallInfo, CallTarget, CapRef, FieldInfo, FnSig, Ty, TyId, TypeDefInfo, TypeDefKind,
    TypedProgram, VariantInfo, WithInfo, WithSource,
};

use crate::CheckInput;
use crate::failures::catch_result;

use super::shape::{Child, children, clause_arguments};

pub(crate) struct Fixture {
    pub sources: SourceMap,
    pub program: Program,
    pub graph: ProjectGraph,
    pub resolved: Resolved,
    pub typed: TypedProgram,
    pub mode: BuildMode,
}

pub(crate) struct Found {
    pub rule: String,
    pub text: String,
}

impl Fixture {
    pub fn new(files: &[(&str, &str)]) -> Fixture {
        Fixture::with_library(files, &[])
    }

    pub fn with_library(files: &[(&str, &str)], extra: &[(StdModule, &str, &str)]) -> Fixture {
        let mode = BuildMode::Tests { integration: true };
        let mut project = VirtualProject::new();
        for (path, text) in files {
            project.insert(path, text);
        }
        let mut sources = SourceMap::from_project(&project, mode);
        let mut library_modules = HashMap::new();
        for file in FILES {
            let id = sources.add(file.path, file.text, FileKind::Library, Origin::Library);
            library_modules.insert(id, file.module);
        }
        for (module, path, text) in extra {
            let id = sources.add(path, text, FileKind::Library, Origin::Library);
            library_modules.insert(id, *module);
        }
        let mut diagnostics = Diagnostics::new();
        let mut ids = NodeIdGen::default();
        let mut program = Program { files: Vec::new() };
        for file in sources.files() {
            if matches!(file.origin, Origin::Missing | Origin::Excluded) {
                continue;
            }
            let tokens = tero_lexer::lex(file, &mut diagnostics);
            program.files.push(tero_parser::parse(
                file,
                &tokens,
                &mut ids,
                &mut diagnostics,
            ));
        }
        assert!(
            diagnostics.is_empty(),
            "the fixture source doesn't parse:\n{}",
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.render(&sources))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let graph = graph_of(&program, &library_modules);
        let mut fixture = Fixture {
            sources,
            program,
            graph,
            resolved: Resolved::default(),
            typed: TypedProgram::default(),
            mode,
        };
        fixture.resolve();
        fixture.type_program();
        fixture
    }

    pub fn input(&self) -> CheckInput<'_> {
        CheckInput {
            sources: &self.sources,
            program: &self.program,
            graph: &self.graph,
            resolved: &self.resolved,
            mode: self.mode,
            roots: tero_base::Roots::Entry,
        }
    }

    pub fn expr_id(&self, text: &str) -> tero_ast::NodeId {
        struct Finder<'f> {
            fixture: &'f Fixture,
            text: &'f str,
            found: Option<tero_ast::NodeId>,
        }
        impl tero_ast::visit::Visit for Finder<'_> {
            fn expr(&mut self, expr: &Expr) {
                if self.found.is_none() && self.fixture.snippet(expr.span) == self.text {
                    self.found = Some(expr.id);
                }
            }
        }
        let mut finder = Finder {
            fixture: self,
            text,
            found: None,
        };
        tero_ast::visit::walk_program(&mut finder, &self.program);
        finder
            .found
            .unwrap_or_else(|| panic!("no expression reads `{text}`"))
    }

    pub fn def_id(&self, name: &str) -> DefId {
        self.resolved
            .defs
            .iter()
            .find(|def| def.name == name)
            .unwrap_or_else(|| panic!("no definition is named `{name}`"))
            .id
    }

    pub fn snippet(&self, span: Span) -> String {
        self.sources.get(span.file).text[span.start as usize..span.end as usize].to_string()
    }

    pub fn run(
        &mut self,
        passes: &[fn(&CheckInput, &mut TypedProgram, &mut Diagnostics)],
    ) -> Vec<Found> {
        let mut diagnostics = Diagnostics::new();
        let mut typed = std::mem::take(&mut self.typed);
        {
            let input = self.input();
            for pass in passes {
                pass(&input, &mut typed, &mut diagnostics);
            }
        }
        self.typed = typed;
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.rule_id().is_some())
            .map(|diagnostic| Found {
                rule: diagnostic.code.to_string(),
                text: self.snippet(diagnostic.span),
            })
            .collect()
    }
}

fn graph_of(program: &Program, library_modules: &HashMap<FileId, StdModule>) -> ProjectGraph {
    let module = |index: u32, path: &str, kind| ModuleInfo {
        id: ModuleId(index),
        path: path.to_string(),
        kind,
        source_files: Vec::new(),
        test_files: Vec::new(),
        module_file: None,
        parent: None,
        children: Vec::new(),
        layer: None,
        uses: Vec::new(),
        exports: Vec::new(),
    };
    let mut modules = vec![module(0, "app", ModuleKind::Project)];
    for (index, std) in StdModule::ALL.iter().enumerate() {
        modules.push(module(
            index as u32 + 1,
            std.path(),
            ModuleKind::Standard(*std),
        ));
    }
    let file_modules = program
        .files
        .iter()
        .map(|file| {
            (
                file.file,
                module_of(library_modules.get(&file.file).copied()),
            )
        })
        .collect();
    ProjectGraph {
        modules,
        file_modules,
        ..ProjectGraph::default()
    }
}

fn module_of(std: Option<StdModule>) -> ModuleId {
    match std {
        None => ModuleId(0),
        Some(std) => ModuleId(
            StdModule::ALL
                .iter()
                .position(|candidate| *candidate == std)
                .expect("a standard module is in the list") as u32
                + 1,
        ),
    }
}

impl Fixture {
    fn std_of(&self, file: FileId) -> Option<StdModule> {
        let module = self
            .graph
            .file_modules
            .iter()
            .find(|(candidate, _)| *candidate == file)?
            .1;
        match self.graph.modules[module.0 as usize].kind {
            ModuleKind::Standard(std) => Some(std),
            ModuleKind::Project => None,
        }
    }

    fn add_def(
        &mut self,
        kind: DefKind,
        name: &str,
        namespace: Option<DefId>,
        file_index: usize,
        item_index: usize,
        span: Span,
    ) -> DefId {
        let file = self.program.files[file_index].file;
        let id = DefId(self.resolved.defs.len() as u32);
        let module = self
            .graph
            .file_modules
            .iter()
            .find(|(candidate, _)| *candidate == file)
            .expect("every file has a module")
            .1;
        let key = match namespace {
            Some(space) if kind == DefKind::Function => {
                format!("{}.{name}", self.resolved.defs[space.0 as usize].name)
            }
            _ => name.to_string(),
        };
        let intrinsic = self.std_of(file).and_then(|std| intrinsic(std, &key));
        self.resolved.defs.push(Def {
            id,
            kind,
            name: name.to_string(),
            namespace,
            module,
            file,
            item: ItemRef {
                file_index: file_index as u32,
                item_index: item_index as u32,
            },
            span,
            intrinsic,
        });
        id
    }

    fn global(&self, name: &str) -> Option<DefId> {
        self.resolved
            .defs
            .iter()
            .find(|def| {
                def.namespace.is_none()
                    && def.name == name
                    && !matches!(
                        def.kind,
                        DefKind::Variant { .. } | DefKind::Operation { .. }
                    )
            })
            .map(|def| def.id)
    }

    fn resolve(&mut self) {
        let program = self.program.clone();
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let (kind, name, span) = match item {
                    Item::Type(decl) => (DefKind::Type, decl.name.text.clone(), decl.name.span),
                    Item::Function(decl) if decl.namespace.is_none() => {
                        (DefKind::Function, decl.name.text.clone(), decl.name.span)
                    }
                    Item::Constant(decl) => {
                        (DefKind::Constant, decl.name.text.clone(), decl.name.span)
                    }
                    Item::Effect(decl) => (DefKind::Effect, decl.name.text.clone(), decl.name.span),
                    Item::Handler(decl) => {
                        (DefKind::Handler, decl.name.text.clone(), decl.name.span)
                    }
                    Item::HandlerGroup(decl) => (
                        DefKind::HandlerGroup,
                        decl.name.text.clone(),
                        decl.name.span,
                    ),
                    Item::Machine(decl) => {
                        (DefKind::Machine, decl.name.text.clone(), decl.name.span)
                    }
                    Item::Test(decl) => (DefKind::Test, decl.name.clone(), decl.name_span),
                    Item::Suite(decl) => (DefKind::Suite, decl.name.text.clone(), decl.name.span),
                    Item::Function(_) => continue,
                };
                let def = self.add_def(kind, &name, None, file_index, item_index, span);
                match item {
                    Item::Type(decl) => {
                        if let Some(TypeBody::Sum(variants)) = &decl.body {
                            for (index, variant) in variants.iter().enumerate() {
                                let variant_def = self.add_def(
                                    DefKind::Variant {
                                        parent: def,
                                        index: index as u32,
                                    },
                                    &variant.name.text,
                                    Some(def),
                                    file_index,
                                    item_index,
                                    variant.name.span,
                                );
                                self.resolved
                                    .members
                                    .insert((def, variant.name.text.clone()), variant_def);
                            }
                        }
                    }
                    Item::Effect(decl) => {
                        for (index, operation) in decl.operations.iter().enumerate() {
                            let operation_def = self.add_def(
                                DefKind::Operation {
                                    effect: def,
                                    index: index as u32,
                                },
                                &operation.name.text,
                                Some(def),
                                file_index,
                                item_index,
                                operation.name.span,
                            );
                            self.resolved
                                .members
                                .insert((def, operation.name.text.clone()), operation_def);
                        }
                    }
                    _ => {}
                }
            }
        }
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                if let Item::Function(decl) = item
                    && let Some(namespace) = &decl.namespace
                {
                    let space = self
                        .global(&namespace.text)
                        .expect("the namespace type exists");
                    let def = self.add_def(
                        DefKind::Function,
                        &decl.name.text,
                        Some(space),
                        file_index,
                        item_index,
                        decl.name.span,
                    );
                    self.resolved
                        .members
                        .insert((space, decl.name.text.clone()), def);
                }
            }
        }
        let mut resolver = Resolver {
            fixture: self,
            scopes: Vec::new(),
            owner: DefId(0),
            type_params: HashMap::new(),
        };
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                resolver.item(file_index, item_index, item);
            }
        }
    }
}

struct Resolver<'f> {
    fixture: &'f mut Fixture,
    scopes: Vec<HashMap<String, LocalId>>,
    owner: DefId,
    type_params: HashMap<String, (DefId, u32)>,
}

impl Resolver<'_> {
    fn def_of_item(
        &self,
        file_index: usize,
        item_index: usize,
        name: Option<&str>,
    ) -> Option<DefId> {
        self.fixture
            .resolved
            .defs
            .iter()
            .find(|def| {
                def.item.file_index as usize == file_index
                    && def.item.item_index as usize == item_index
                    && !matches!(
                        def.kind,
                        DefKind::Variant { .. } | DefKind::Operation { .. }
                    )
                    && name.is_none_or(|name| def.name == name)
            })
            .map(|def| def.id)
    }

    fn item(&mut self, file_index: usize, item_index: usize, item: &Item) {
        let Some(def) = self.def_of_item(file_index, item_index, None) else {
            return;
        };
        self.owner = def;
        self.type_params.clear();
        self.scopes = vec![HashMap::new()];
        match item {
            Item::Type(decl) => {
                for (index, param) in decl.params.iter().enumerate() {
                    self.type_params
                        .insert(param.text.clone(), (def, index as u32));
                }
                match &decl.body {
                    Some(TypeBody::Record(fields)) => {
                        for field in fields {
                            self.type_expr(&field.ty);
                        }
                    }
                    Some(TypeBody::Sum(variants)) => {
                        for variant in variants {
                            for field in variant.fields.iter().flatten() {
                                self.type_expr(&field.ty);
                            }
                        }
                    }
                    Some(TypeBody::Brand(inner)) => self.type_expr(inner),
                    None => {}
                }
            }
            Item::Function(decl) => {
                for (index, param) in decl.type_params.iter().enumerate() {
                    self.type_params
                        .insert(param.text.clone(), (def, index as u32));
                }
                for param in &decl.params {
                    self.type_expr(&param.ty);
                    if let Binder::Name(name) = &param.binder {
                        self.local(name, LocalKind::Parameter);
                    }
                }
                self.type_expr(&decl.result);
                self.lines(&decl.lines.needs, &decl.lines.fails);
                if let Some(body) = &decl.body {
                    self.block(body);
                }
            }
            Item::Effect(decl) => {
                for (index, operation) in decl.operations.iter().enumerate() {
                    let operation_def = self
                        .fixture
                        .resolved
                        .member(def, &operation.name.text)
                        .expect("the operation was registered");
                    let _ = index;
                    self.owner = operation_def;
                    self.type_params.clear();
                    for (position, param) in operation.type_params.iter().enumerate() {
                        self.type_params
                            .insert(param.text.clone(), (operation_def, position as u32));
                    }
                    for param in &operation.params {
                        self.type_expr(&param.ty);
                    }
                    self.type_expr(&operation.result);
                    for fail in operation.fails.iter().flatten() {
                        self.type_expr(fail);
                    }
                }
            }
            Item::Handler(decl) => {
                for param in &decl.params {
                    self.type_expr(&param.ty);
                    if let Binder::Name(name) = &param.binder {
                        self.local(name, LocalKind::Parameter);
                    }
                }
                self.name_def(decl.capability.id, &decl.capability.text);
                self.lines(&decl.lines.needs, &decl.lines.fails);
                if let Some(body) = &decl.body {
                    for setup in &body.setup {
                        self.let_statement(setup, LocalKind::HandlerSetup);
                    }
                    for operation in &body.operations {
                        self.scopes.push(HashMap::new());
                        for param in &operation.params {
                            if let Binder::Name(name) = param {
                                self.local(name, LocalKind::OperationParameter);
                            }
                        }
                        self.block(&operation.body);
                        self.scopes.pop();
                    }
                    if let Some(cleanup) = &body.cleanup {
                        self.block(cleanup);
                    }
                }
            }
            Item::HandlerGroup(decl) => {
                for param in &decl.params {
                    self.type_expr(&param.ty);
                    if let Binder::Name(name) = &param.binder {
                        self.local(name, LocalKind::Parameter);
                    }
                }
                self.lines(&decl.lines.needs, &decl.lines.fails);
                for clause in &decl.installs {
                    self.with_clause(clause);
                }
            }
            Item::Test(decl) => {
                for statement in &decl.body.statements {
                    if let TestStmt::Stmt(stmt) = statement {
                        self.stmt(stmt);
                    }
                }
            }
            Item::Constant(_) | Item::Machine(_) | Item::Suite(_) => {}
        }
    }

    fn lines(&mut self, needs: &Option<Vec<CapabilityRef>>, fails: &Option<Vec<TypeExpr>>) {
        for reference in needs.iter().flatten() {
            self.capability_ref(reference);
        }
        for fail in fails.iter().flatten() {
            self.type_expr(fail);
        }
    }

    fn capability_ref(&mut self, reference: &CapabilityRef) {
        self.name_def(reference.name.id, &reference.name.text);
        if let Some(tag) = &reference.tag {
            self.name_def(tag.id, &tag.text);
        }
    }

    fn name_def(&mut self, id: tero_ast::NodeId, text: &str) {
        if let Some(def) = self.fixture.global(text) {
            self.fixture.resolved.names.insert(id, Res::Def(def));
        }
    }

    fn type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeExprKind::Named { name, args } => {
                match self.type_params.get(&name.text) {
                    Some((owner, index)) => {
                        self.fixture.resolved.names.insert(
                            name.id,
                            Res::TypeParam {
                                owner: *owner,
                                index: *index,
                            },
                        );
                    }
                    None => self.name_def(name.id, &name.text),
                }
                for arg in args {
                    self.type_expr(arg);
                }
            }
            TypeExprKind::Function { params, result } => {
                for param in params {
                    self.type_expr(param);
                }
                self.type_expr(result);
            }
            TypeExprKind::Union(members) => {
                for member in members {
                    self.type_expr(member);
                }
            }
        }
    }

    fn local(&mut self, name: &tero_ast::Name, kind: LocalKind) -> LocalId {
        let id = LocalId(self.fixture.resolved.locals.len() as u32);
        self.fixture.resolved.locals.push(LocalInfo {
            id,
            name: name.text.clone(),
            kind,
            owner: self.owner,
            span: name.span,
        });
        self.fixture.resolved.binders.insert(name.id, id);
        self.scopes
            .last_mut()
            .expect("a scope is open")
            .insert(name.text.clone(), id);
        id
    }

    fn lookup(&self, text: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(text).copied())
    }

    fn block(&mut self, block: &Block) {
        self.scopes.push(HashMap::new());
        for stmt in &block.statements {
            self.stmt(stmt);
        }
        self.scopes.pop();
    }

    fn body(&mut self, body: &Body) {
        match body {
            Body::Expr(expr) => self.expr(expr),
            Body::Block(block) => self.block(block),
        }
    }

    fn let_statement(&mut self, binding: &tero_ast::LetStmt, kind: LocalKind) {
        self.body(&binding.value);
        self.pattern(&binding.pattern, kind);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(binding) => self.let_statement(binding, LocalKind::Let),
            Stmt::With(clause) => self.with_clause(clause),
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
                self.expr(value)
            }
        }
    }

    fn with_clause(&mut self, clause: &WithClause) {
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                for arg in args {
                    self.expr(arg);
                }
                self.name_def(name.id, &name.text);
            }
            HandlerCall::MachineRun { machine } => self.name_def(machine.id, &machine.text),
        }
        if let Some(reference) = &clause.for_capability {
            self.capability_ref(reference);
        }
    }

    fn pattern(&mut self, pattern: &Pattern, kind: LocalKind) {
        match &pattern.kind {
            PatternKind::Bind(name) => {
                self.local(name, kind);
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, LocalKind::PatternBinding);
                self.local(name, LocalKind::PatternBinding);
            }
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => {
                self.name_def(type_name.id, &type_name.text);
                if let Some(Res::Def(parent)) =
                    self.fixture.resolved.names.get(&type_name.id).copied()
                    && let Some(member) = self.fixture.resolved.member(parent, &variant.text)
                {
                    self.fixture
                        .resolved
                        .names
                        .insert(variant.id, Res::Def(member));
                }
                if let Some(fields) = fields {
                    self.field_patterns(fields);
                }
            }
            PatternKind::Record { type_name, fields } => {
                self.name_def(type_name.id, &type_name.text);
                self.field_patterns(fields);
            }
            PatternKind::Array { items, rest } => {
                let split = rest.as_ref().map_or(items.len(), |rest| rest.position);
                for item in &items[..split] {
                    self.pattern(item, LocalKind::PatternBinding);
                }
                if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                    self.local(name, LocalKind::PatternBinding);
                }
                for item in &items[split..] {
                    self.pattern(item, LocalKind::PatternBinding);
                }
            }
            PatternKind::Or(alternatives) => {
                for alternative in alternatives {
                    self.pattern(alternative, LocalKind::PatternBinding);
                }
            }
            PatternKind::Type(name) => self.name_def(name.id, &name.text),
            PatternKind::Wildcard
            | PatternKind::Literal { .. }
            | PatternKind::Range { .. }
            | PatternKind::Template(_) => {}
        }
    }

    fn field_patterns(&mut self, fields: &tero_ast::FieldPatterns) {
        for field in &fields.fields {
            match &field.pattern {
                Some(inner) => self.pattern(inner, LocalKind::PatternBinding),
                None => {
                    self.local(&field.name, LocalKind::PatternBinding);
                }
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => match self.lookup(&name.text) {
                Some(local) => {
                    self.fixture
                        .resolved
                        .names
                        .insert(name.id, Res::Local(local));
                }
                None => self.name_def(name.id, &name.text),
            },
            ExprKind::Call(call) => {
                for arg in &call.args {
                    self.expr(arg);
                }
                match &call.namespace {
                    Some(namespace) => {
                        self.name_def(namespace.name.id, &namespace.name.text);
                        for arg in &namespace.type_args {
                            self.type_expr(arg);
                        }
                        if let Some(Res::Def(space)) =
                            self.fixture.resolved.names.get(&namespace.name.id).copied()
                            && let Some(member) =
                                self.fixture.resolved.member(space, &call.name.text)
                        {
                            self.fixture
                                .resolved
                                .names
                                .insert(call.name.id, Res::Def(member));
                        }
                    }
                    None => match self.lookup(&call.name.text) {
                        Some(local) => {
                            self.fixture
                                .resolved
                                .names
                                .insert(call.name.id, Res::Local(local));
                        }
                        None => self.name_def(call.name.id, &call.name.text),
                    },
                }
            }
            ExprKind::Record {
                type_name, fields, ..
            } => {
                self.name_def(type_name.id, &type_name.text);
                self.field_inits(fields);
            }
            ExprKind::Variant {
                type_name,
                variant,
                fields,
                ..
            } => {
                self.name_def(type_name.id, &type_name.text);
                if let Some(Res::Def(parent)) =
                    self.fixture.resolved.names.get(&type_name.id).copied()
                    && let Some(member) = self.fixture.resolved.member(parent, &variant.text)
                {
                    self.fixture
                        .resolved
                        .names
                        .insert(variant.id, Res::Def(member));
                }
                if let Some(fields) = fields {
                    self.field_inits(fields);
                }
            }
            ExprKind::Function { params, body } => {
                self.scopes.push(HashMap::new());
                for param in params {
                    if let Binder::Name(name) = param {
                        self.local(name, LocalKind::FunctionValueParameter);
                    }
                }
                self.body(body);
                self.scopes.pop();
            }
            ExprKind::Match(matched) => {
                for scrutinee in &matched.scrutinees {
                    self.expr(scrutinee);
                }
                for arm in &matched.arms {
                    self.scopes.push(HashMap::new());
                    for pattern in &arm.patterns {
                        self.pattern(pattern, LocalKind::PatternBinding);
                    }
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.body(&arm.body);
                    self.scopes.pop();
                }
            }
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body);
            }
            ExprKind::Catch { failures, call } => {
                for failure in failures {
                    self.type_expr(failure);
                }
                self.expr(call);
            }
            _ => {
                for child in children(expr) {
                    match child {
                        Child::Expr(inner) => self.expr(inner),
                        Child::Body(body, _) => self.body(body),
                        Child::Block(block, _) => self.block(block),
                    }
                }
            }
        }
    }

    fn field_inits(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field {
                    name,
                    value: Some(value),
                } => {
                    let _ = name;
                    self.expr(value);
                }
                FieldInit::Field { name, value: None } => {
                    if let Some(local) = self.lookup(&name.text) {
                        self.fixture
                            .resolved
                            .names
                            .insert(name.id, Res::Local(local));
                    }
                }
                FieldInit::Spread { value, .. } => self.expr(value),
            }
        }
    }
}

impl Fixture {
    fn type_program(&mut self) {
        let builtins = self.builtins();
        self.typed.builtins = Some(builtins);
        let program = self.program.clone();
        let mut typer = Typer {
            fixture: self,
            builtins,
        };
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                typer.declare(file_index, item_index, item);
            }
        }
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                typer.body(file_index, item_index, item);
            }
        }
    }

    fn builtins(&self) -> Builtins {
        let get = |name: &str| {
            self.global(name)
                .unwrap_or_else(|| panic!("the library has no `{name}`"))
        };
        Builtins {
            bool: get("Bool"),
            int: get("Int"),
            float: get("Float"),
            decimal: get("Decimal"),
            string: get("String"),
            unit: get("Unit"),
            never: get("Never"),
            array: get("Array"),
            map: get("Map"),
            set: get("Set"),
            non_zero: get("NonZero"),
            option: get("Option"),
            result: get("Result"),
            ordering: get("Ordering"),
            exit_code: get("ExitCode"),
            instant: get("Instant"),
            zoned_date_time: get("ZonedDateTime"),
            date_time: get("DateTime"),
            date: get("Date"),
            time: get("Time"),
            year_month: get("YearMonth"),
            month_day: get("MonthDay"),
            duration: get("Duration"),
            time_zone: get("TimeZone"),
            machine: get("Machine"),
            address: get("Address"),
            snapshot: get("Snapshot"),
            final_snapshot: get("FinalSnapshot"),
            tasks: get("Tasks"),
            timed_out: get("TimedOut"),
            machine_ended: get("MachineEnded"),
            temporal_failure: get("TemporalFailure"),
        }
    }
}

struct Typer<'f> {
    fixture: &'f mut Fixture,
    builtins: Builtins,
}

impl Typer<'_> {
    fn def_at(&self, file_index: usize, item_index: usize) -> Option<DefId> {
        self.fixture
            .resolved
            .defs
            .iter()
            .find(|def| {
                def.item.file_index as usize == file_index
                    && def.item.item_index as usize == item_index
                    && !matches!(
                        def.kind,
                        DefKind::Variant { .. } | DefKind::Operation { .. }
                    )
            })
            .map(|def| def.id)
    }

    fn intern(&mut self, ty: Ty) -> TyId {
        self.fixture.typed.types.intern(ty)
    }

    fn named(&mut self, def: DefId) -> TyId {
        self.intern(Ty::Named {
            def,
            args: Vec::new(),
        })
    }

    fn ty(&mut self, ty: &TypeExpr) -> TyId {
        match &ty.kind {
            TypeExprKind::Named { name, args } => {
                match self.fixture.resolved.names.get(&name.id).copied() {
                    Some(Res::Def(def)) => {
                        let args = args.iter().map(|arg| self.ty(arg)).collect();
                        self.intern(Ty::Named { def, args })
                    }
                    Some(Res::TypeParam { owner, index }) => {
                        self.intern(Ty::Param { owner, index })
                    }
                    _ => self.intern(Ty::Error),
                }
            }
            TypeExprKind::Function { params, result } => {
                let params = params.iter().map(|param| self.ty(param)).collect();
                let result = self.ty(result);
                self.intern(Ty::Function { params, result })
            }
            TypeExprKind::Union(members) => {
                let members: Vec<TyId> = members.iter().map(|member| self.ty(member)).collect();
                match self.fixture.typed.types.union(&members) {
                    Ok(id) => id,
                    Err(_) => self.intern(Ty::Error),
                }
            }
        }
    }

    fn cap_refs(
        &mut self,
        refs: &Option<Vec<CapabilityRef>>,
    ) -> std::collections::BTreeSet<CapRef> {
        refs.iter()
            .flatten()
            .filter_map(|reference| self.cap_ref(reference))
            .collect()
    }

    fn cap_ref(&self, reference: &CapabilityRef) -> Option<CapRef> {
        let names = &self.fixture.resolved.names;
        let Some(Res::Def(capability)) = names.get(&reference.name.id).copied() else {
            return None;
        };
        let tag = match &reference.tag {
            Some(tag) => match names.get(&tag.id).copied() {
                Some(Res::Def(def)) => Some(def),
                _ => return None,
            },
            None => None,
        };
        Some(CapRef { capability, tag })
    }

    fn fail_types(&mut self, fails: &Option<Vec<TypeExpr>>) -> Vec<TyId> {
        fails.iter().flatten().map(|fail| self.ty(fail)).collect()
    }

    fn declare(&mut self, file_index: usize, item_index: usize, item: &Item) {
        let Some(def) = self.def_at(file_index, item_index) else {
            return;
        };
        let unit = self.named(self.builtins.unit);
        match item {
            Item::Type(decl) => {
                let kind = match &decl.body {
                    None => TypeDefKind::Intrinsic,
                    Some(TypeBody::Record(fields)) => TypeDefKind::Record(
                        fields
                            .iter()
                            .map(|field| FieldInfo {
                                name: field.name.text.clone(),
                                ty: self.ty(&field.ty),
                            })
                            .collect(),
                    ),
                    Some(TypeBody::Brand(inner)) => TypeDefKind::Brand(self.ty(inner)),
                    Some(TypeBody::Sum(variants)) => TypeDefKind::Sum(
                        variants
                            .iter()
                            .map(|variant| VariantInfo {
                                def: self
                                    .fixture
                                    .resolved
                                    .member(def, &variant.name.text)
                                    .expect("the variant was registered"),
                                name: variant.name.text.clone(),
                                fields: variant.fields.as_ref().map(|fields| {
                                    fields
                                        .iter()
                                        .map(|field| FieldInfo {
                                            name: field.name.text.clone(),
                                            ty: self.ty(&field.ty),
                                        })
                                        .collect()
                                }),
                            })
                            .collect(),
                    ),
                };
                self.fixture.typed.type_defs.insert(
                    def,
                    TypeDefInfo {
                        params: decl.params.len() as u32,
                        opaque: decl.opaque,
                        kind,
                    },
                );
            }
            Item::Function(decl) => {
                let function_def = self
                    .fixture
                    .resolved
                    .defs
                    .iter()
                    .find(|candidate| {
                        candidate.item.file_index as usize == file_index
                            && candidate.item.item_index as usize == item_index
                            && candidate.kind == DefKind::Function
                    })
                    .map(|candidate| candidate.id)
                    .expect("the function has a definition");
                let params: Vec<TyId> =
                    decl.params.iter().map(|param| self.ty(&param.ty)).collect();
                for (param, ty) in decl.params.iter().zip(&params) {
                    self.bind_local(&param.binder, *ty);
                }
                let result = self.ty(&decl.result);
                let needs = self.cap_refs(&decl.lines.needs);
                let fails = self.fail_types(&decl.lines.fails);
                self.fixture.typed.signatures.insert(
                    function_def,
                    FnSig {
                        type_params: decl.type_params.len() as u32,
                        params,
                        result,
                        needs,
                        fails,
                    },
                );
            }
            Item::Effect(decl) => {
                for operation in &decl.operations {
                    let operation_def = self
                        .fixture
                        .resolved
                        .member(def, &operation.name.text)
                        .expect("the operation was registered");
                    let params = operation
                        .params
                        .iter()
                        .map(|param| self.ty(&param.ty))
                        .collect();
                    let result = self.ty(&operation.result);
                    let fails = self.fail_types(&operation.fails);
                    self.fixture.typed.signatures.insert(
                        operation_def,
                        FnSig {
                            type_params: operation.type_params.len() as u32,
                            params,
                            result,
                            needs: Default::default(),
                            fails,
                        },
                    );
                }
            }
            Item::Handler(decl) => {
                let params: Vec<TyId> =
                    decl.params.iter().map(|param| self.ty(&param.ty)).collect();
                for (param, ty) in decl.params.iter().zip(&params) {
                    self.bind_local(&param.binder, *ty);
                }
                let needs = self.cap_refs(&decl.lines.needs);
                let fails = self.fail_types(&decl.lines.fails);
                self.fixture.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails,
                    },
                );
            }
            Item::HandlerGroup(decl) => {
                let params: Vec<TyId> =
                    decl.params.iter().map(|param| self.ty(&param.ty)).collect();
                for (param, ty) in decl.params.iter().zip(&params) {
                    self.bind_local(&param.binder, *ty);
                }
                let needs = self.cap_refs(&decl.lines.needs);
                let fails = self.fail_types(&decl.lines.fails);
                self.fixture.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails,
                    },
                );
            }
            _ => {}
        }
    }

    fn bind_local(&mut self, binder: &Binder, ty: TyId) {
        if let Binder::Name(name) = binder
            && let Some(local) = self.fixture.resolved.binders.get(&name.id).copied()
        {
            self.fixture.typed.local_types.insert(local, ty);
        }
    }

    fn body(&mut self, file_index: usize, item_index: usize, item: &Item) {
        match item {
            Item::Function(decl) => {
                if let Some(body) = &decl.body {
                    self.block(body);
                }
            }
            Item::Handler(decl) => {
                if let Some(body) = &decl.body {
                    for setup in &body.setup {
                        self.let_statement(setup);
                    }
                    for operation in &body.operations {
                        self.block(&operation.body);
                    }
                    if let Some(cleanup) = &body.cleanup {
                        self.block(cleanup);
                    }
                }
            }
            Item::HandlerGroup(decl) => {
                for clause in &decl.installs {
                    self.with_clause(clause);
                }
            }
            Item::Test(decl) => {
                for statement in &decl.body.statements {
                    if let TestStmt::Stmt(stmt) = statement {
                        self.stmt(stmt);
                    }
                }
            }
            _ => {}
        }
        let _ = (file_index, item_index);
    }

    fn block(&mut self, block: &Block) -> Option<TyId> {
        let mut last = None;
        for stmt in &block.statements {
            last = self.stmt(stmt);
        }
        last
    }

    fn body_type(&mut self, body: &Body) -> Option<TyId> {
        match body {
            Body::Expr(expr) => self.expr(expr),
            Body::Block(block) => self.block(block),
        }
    }

    fn let_statement(&mut self, binding: &tero_ast::LetStmt) {
        let ty = self.body_type(&binding.value);
        if let (Some(ty), PatternKind::Bind(name)) = (ty, &binding.pattern.kind)
            && let Some(local) = self.fixture.resolved.binders.get(&name.id).copied()
        {
            self.fixture.typed.local_types.insert(local, ty);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) -> Option<TyId> {
        match stmt {
            Stmt::Let(binding) => {
                self.let_statement(binding);
                None
            }
            Stmt::With(clause) => {
                self.with_clause(clause);
                None
            }
            Stmt::Return { value, .. } => self.expr(value),
            Stmt::Fail { value, .. } => {
                self.expr(value);
                None
            }
            Stmt::Expr(value) => {
                self.expr(value);
                None
            }
        }
    }

    fn group_provides(&self, group: DefId) -> Vec<CapRef> {
        let Some(Item::HandlerGroup(decl)) = self
            .fixture
            .program
            .files
            .get(self.fixture.resolved.def(group).item.file_index as usize)
            .and_then(|file| {
                file.items
                    .get(self.fixture.resolved.def(group).item.item_index as usize)
            })
        else {
            return Vec::new();
        };
        decl.installs
            .iter()
            .flat_map(|clause| {
                self.clause_info(clause)
                    .map(|info| info.provides)
                    .unwrap_or_default()
            })
            .collect()
    }

    fn clause_info(&self, clause: &WithClause) -> Option<WithInfo> {
        let resolved = &self.fixture.resolved;
        match &clause.call {
            HandlerCall::Handler { name, .. } => {
                let Some(Res::Def(def)) = resolved.names.get(&name.id).copied() else {
                    return None;
                };
                let setup_fails = self
                    .fixture
                    .typed
                    .signatures
                    .get(&def)
                    .map(|signature| signature.fails.clone())
                    .unwrap_or_default();
                match resolved.def(def).kind {
                    DefKind::Handler => {
                        let Some(Item::Handler(decl)) = self
                            .fixture
                            .program
                            .files
                            .get(resolved.def(def).item.file_index as usize)
                            .and_then(|file| {
                                file.items.get(resolved.def(def).item.item_index as usize)
                            })
                        else {
                            return None;
                        };
                        let provided = match &clause.for_capability {
                            Some(reference) => self.cap_ref(reference)?,
                            None => match resolved.names.get(&decl.capability.id).copied() {
                                Some(Res::Def(capability)) => CapRef {
                                    capability,
                                    tag: None,
                                },
                                _ => return None,
                            },
                        };
                        Some(WithInfo {
                            source: WithSource::Handler(def),
                            provides: vec![provided],
                            setup_fails,
                        })
                    }
                    DefKind::HandlerGroup => Some(WithInfo {
                        source: WithSource::HandlerGroup(def),
                        provides: self.group_provides(def),
                        setup_fails,
                    }),
                    _ => None,
                }
            }
            HandlerCall::MachineRun { machine } => {
                let Some(Res::Def(def)) = resolved.names.get(&machine.id).copied() else {
                    return None;
                };
                Some(WithInfo {
                    source: WithSource::MachineRun(def),
                    provides: vec![CapRef {
                        capability: def,
                        tag: None,
                    }],
                    setup_fails: Vec::new(),
                })
            }
        }
    }

    fn with_clause(&mut self, clause: &WithClause) {
        for argument in clause_arguments(clause) {
            self.expr(argument);
        }
        if let Some(info) = self.clause_info(clause) {
            self.fixture.typed.withs.insert(clause.id, info);
        }
    }

    fn substitute(&mut self, ty: TyId, owner: DefId, bound: &[Option<TyId>]) -> TyId {
        match self.fixture.typed.types.get(ty).clone() {
            Ty::Param {
                owner: param_owner,
                index,
            } if param_owner == owner => bound.get(index as usize).copied().flatten().unwrap_or(ty),
            Ty::Named { def, args } => {
                let args = args
                    .iter()
                    .map(|arg| self.substitute(*arg, owner, bound))
                    .collect();
                self.intern(Ty::Named { def, args })
            }
            _ => ty,
        }
    }

    fn unify(&self, pattern: TyId, actual: TyId, owner: DefId, bound: &mut Vec<Option<TyId>>) {
        match (
            self.fixture.typed.types.get(pattern).clone(),
            self.fixture.typed.types.get(actual).clone(),
        ) {
            (
                Ty::Param {
                    owner: param_owner,
                    index,
                },
                _,
            ) if param_owner == owner => {
                if bound.len() <= index as usize {
                    bound.resize(index as usize + 1, None);
                }
                bound[index as usize].get_or_insert(actual);
            }
            (
                Ty::Named { def, args },
                Ty::Named {
                    def: other,
                    args: other_args,
                },
            ) if def == other => {
                for (left, right) in args.iter().zip(&other_args) {
                    self.unify(*left, *right, owner, bound);
                }
            }
            _ => {}
        }
    }

    fn call(&mut self, expr: &Expr, call: &tero_ast::Call) -> Option<TyId> {
        let argument_types: Vec<Option<TyId>> =
            call.args.iter().map(|arg| self.expr(arg)).collect();
        let names = &self.fixture.resolved.names;
        let callee = names.get(&call.name.id).copied();
        let (target, signature_owner, signature) = match (&call.namespace, callee) {
            (Some(namespace), Some(Res::Def(member))) => {
                let Some(Res::Def(space)) = names.get(&namespace.name.id).copied() else {
                    return None;
                };
                let signature = self.fixture.typed.signatures.get(&member).cloned()?;
                match self.fixture.resolved.def(space).kind {
                    DefKind::Effect => {
                        let tag = match namespace.type_args.first() {
                            Some(tag) => match &tag.kind {
                                TypeExprKind::Named { name, .. } => {
                                    match self.fixture.resolved.names.get(&name.id).copied() {
                                        Some(Res::Def(def)) => Some(def),
                                        _ => None,
                                    }
                                }
                                _ => None,
                            },
                            None => None,
                        };
                        (
                            CallTarget::Operation {
                                operation: member,
                                capability: CapRef {
                                    capability: space,
                                    tag,
                                },
                            },
                            member,
                            signature,
                        )
                    }
                    _ => (CallTarget::Function(member), member, signature),
                }
            }
            (None, Some(Res::Def(def))) => {
                let signature = self.fixture.typed.signatures.get(&def).cloned()?;
                (CallTarget::Function(def), def, signature)
            }
            (None, Some(Res::Local(local))) => {
                let ty = self.fixture.typed.local_types.get(&local).copied()?;
                let Ty::Function { result, .. } = self.fixture.typed.types.get(ty).clone() else {
                    return None;
                };
                self.fixture.typed.calls.insert(
                    expr.id,
                    CallInfo {
                        target: CallTarget::Value(local),
                        type_args: Vec::new(),
                        fails: Vec::new(),
                        implicit_needs: Vec::new(),
                    },
                );
                return Some(result);
            }
            (Some(namespace), None) => {
                let Some(Res::Def(space)) = names.get(&namespace.name.id).copied() else {
                    return None;
                };
                if self.fixture.resolved.def(space).kind != DefKind::Machine {
                    return None;
                }
                let op = match call.name.text.as_str() {
                    "start" => MachineOp::Start,
                    "send" => MachineOp::Send,
                    "wait" => MachineOp::Wait,
                    "snapshot" => MachineOp::Snapshot,
                    "done" => MachineOp::Done,
                    _ => return None,
                };
                self.fixture.typed.calls.insert(
                    expr.id,
                    CallInfo {
                        target: CallTarget::Machine { machine: space, op },
                        type_args: Vec::new(),
                        fails: Vec::new(),
                        implicit_needs: Vec::new(),
                    },
                );
                return None;
            }
            _ => return None,
        };
        let mut bound = Vec::new();
        for (parameter, argument) in signature.params.iter().zip(&argument_types) {
            if let Some(argument) = argument {
                self.unify(*parameter, *argument, signature_owner, &mut bound);
            }
        }
        let fails = signature
            .fails
            .iter()
            .map(|fail| self.substitute(*fail, signature_owner, &bound))
            .collect();
        let result = self.substitute(signature.result, signature_owner, &bound);
        self.fixture.typed.calls.insert(
            expr.id,
            CallInfo {
                target,
                type_args: Vec::new(),
                fails,
                implicit_needs: Vec::new(),
            },
        );
        Some(result)
    }

    fn catch_type(&mut self, expr: &Expr, failures: &[TypeExpr], call: &Expr) -> Option<TyId> {
        let value = self.expr(call)?;
        let call_fails = self.fixture.typed.calls.get(&call.id)?.fails.clone();
        let named: Option<Vec<TyId>> = if failures.is_empty() {
            None
        } else {
            Some(failures.iter().map(|failure| self.ty(failure)).collect())
        };
        let info = catch_result(
            &mut self.fixture.typed.types,
            &self.builtins,
            value,
            &call_fails,
            named.as_deref(),
        )
        .ok()?;
        let result = info.result;
        self.fixture.typed.catches.insert(expr.id, info);
        Some(result)
    }

    fn expr(&mut self, expr: &Expr) -> Option<TyId> {
        let ty = self.expr_type(expr);
        if let Some(ty) = ty {
            self.fixture.typed.expr_types.insert(expr.id, ty);
        }
        ty
    }

    fn expr_type(&mut self, expr: &Expr) -> Option<TyId> {
        match &expr.kind {
            ExprKind::Literal(literal) => {
                let def = match literal {
                    tero_ast::Literal::Int { .. } => self.builtins.int,
                    tero_ast::Literal::Float(_) => self.builtins.float,
                    tero_ast::Literal::Decimal(_) => self.builtins.decimal,
                    tero_ast::Literal::String(_) => self.builtins.string,
                    tero_ast::Literal::Bool(_) => self.builtins.bool,
                    tero_ast::Literal::Unit => self.builtins.unit,
                    tero_ast::Literal::Time(_) => return None,
                };
                Some(self.named(def))
            }
            ExprKind::Name(name) => match self.fixture.resolved.names.get(&name.id).copied() {
                Some(Res::Local(local)) => self.fixture.typed.local_types.get(&local).copied(),
                _ => None,
            },
            ExprKind::Paren(inner) => self.expr(inner),
            ExprKind::Call(call) => self.call(expr, call),
            ExprKind::Record {
                type_name, fields, ..
            } => {
                for field in fields {
                    self.field_init(field);
                }
                match self.fixture.resolved.names.get(&type_name.id).copied() {
                    Some(Res::Def(def)) => Some(self.named(def)),
                    _ => None,
                }
            }
            ExprKind::Variant {
                type_name, fields, ..
            } => {
                for field in fields.iter().flatten() {
                    self.field_init(field);
                }
                match self.fixture.resolved.names.get(&type_name.id).copied() {
                    Some(Res::Def(def))
                        if self
                            .fixture
                            .typed
                            .type_defs
                            .get(&def)
                            .is_some_and(|info| info.params == 0) =>
                    {
                        Some(self.named(def))
                    }
                    _ => None,
                }
            }
            ExprKind::Function { params, body } => {
                let result = self.body_type(body)?;
                let error = self.intern(Ty::Error);
                let params = vec![error; params.len()];
                Some(self.intern(Ty::Function { params, result }))
            }
            ExprKind::Try { call, otherwise } => {
                let ty = self.expr(call);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise);
                }
                if let Some(info) = self.fixture.typed.catches.get(&call.id).cloned() {
                    self.fixture.typed.catches.insert(expr.id, info);
                }
                ty
            }
            ExprKind::Catch { failures, call } => self.catch_type(expr, failures, call),
            ExprKind::Fail(inner) => {
                self.expr(inner);
                Some(self.named(self.builtins.never))
            }
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body)
            }
            ExprKind::Match(matched) => {
                for scrutinee in &matched.scrutinees {
                    self.expr(scrutinee);
                }
                for arm in &matched.arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.body_type(&arm.body);
                }
                None
            }
            _ => {
                for child in children(expr) {
                    match child {
                        Child::Expr(inner) => {
                            self.expr(inner);
                        }
                        Child::Body(body, _) => {
                            self.body_type(body);
                        }
                        Child::Block(block, _) => {
                            self.block(block);
                        }
                    }
                }
                None
            }
        }
    }

    fn field_init(&mut self, field: &FieldInit) {
        match field {
            FieldInit::Field {
                value: Some(value), ..
            }
            | FieldInit::Spread { value, .. } => {
                self.expr(value);
            }
            FieldInit::Field { name, value: None } => {
                if let Some(Res::Local(local)) = self.fixture.resolved.names.get(&name.id).copied()
                {
                    let _ = local;
                }
            }
        }
    }
}

pub(crate) const WORLD: &str = r#"
type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

type StoreFailure =
  | Missing
  | Locked;

type Primary = {};

type Replica = {};

effect Mailer {
  fails MailFailure
  send(text: String) -> Unit;
}

effect Archive {
  fails StoreFailure
  save(text: String) -> Unit;
}

effect Journal {
  write(text: String) -> Unit;
}

effect Cache {
  get(key: String) -> Int;
}

effect Db {
  fails StoreFailure
  find(id: Int) -> Int;
}

handler memory_journal() -> Journal {
  write(text) {
    let _ = text;
  }
}

handler memory_cache() -> Cache {
  get(key) {
    let _ = key;
    return 0i;
  }
}

handler memory_db() -> Db {
  find(id) {
    return id;
  }
}

needs Journal
fn log(text: String) -> Unit {
  Journal.write(text);
}
"#;

pub(crate) const MAIN: &str = r#"
fn main() -> ExitCode {
  return ExitCode.Success;
}
"#;

pub(crate) fn analyse(files: &[(&str, &str)]) -> Vec<Found> {
    Fixture::new(files).run(&[
        crate::capabilities::check,
        crate::failures::check,
        crate::entry::check,
    ])
}

pub(crate) fn analyse_with_library(
    files: &[(&str, &str)],
    library: &[(StdModule, &str, &str)],
) -> Vec<Found> {
    Fixture::with_library(files, library).run(&[
        crate::capabilities::check,
        crate::failures::check,
        crate::entry::check,
    ])
}

pub(crate) fn analyse_app(source: &str) -> Vec<Found> {
    let main = if source.contains("fn main(") {
        ""
    } else {
        MAIN
    };
    let text = format!("{WORLD}\n{source}\n{main}");
    analyse(&[("app/main.tero", &text)])
}

pub(crate) fn analyse_app_with(source: &str, adjust: impl FnOnce(&mut Fixture)) -> Vec<Found> {
    let main = if source.contains("fn main(") {
        ""
    } else {
        MAIN
    };
    let text = format!("{WORLD}\n{source}\n{main}");
    let mut fixture = Fixture::new(&[("app/main.tero", &text)]);
    adjust(&mut fixture);
    fixture.run(&[
        crate::capabilities::check,
        crate::failures::check,
        crate::entry::check,
    ])
}

pub(crate) fn parse_rules(source: &str) -> Vec<String> {
    let mut project = VirtualProject::new();
    project.insert("app/main.tero", source);
    let sources = SourceMap::from_project(&project, BuildMode::Program);
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    for file in sources.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        tero_parser::parse(file, &tokens, &mut ids, &mut diagnostics);
    }
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}

pub(crate) fn expect(found: Vec<Found>, expected: &[(&str, &str)]) {
    let mut actual: Vec<(String, String)> = found
        .into_iter()
        .map(|found| (found.rule, found.text))
        .collect();
    let mut wanted: Vec<(String, String)> = expected
        .iter()
        .map(|(rule, text)| (rule.to_string(), text.to_string()))
        .collect();
    actual.sort();
    wanted.sort();
    assert_eq!(actual, wanted);
}

pub(crate) fn expect_app(source: &str, expected: &[(&str, &str)]) {
    expect(analyse_app(source), expected);
}
