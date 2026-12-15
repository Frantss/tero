#![allow(dead_code)]

use std::collections::HashMap;

use tero_ast::{
    Arm, ArrayItem, Binder, Block, Body, Expr, ExprKind, FieldInit, FieldPatterns, FileAst,
    HandlerCall, Item, LetStmt, Literal, MatchExpr, Name, NodeIdGen, Pattern, PatternKind, Program,
    Stmt, TemplatePart, TestStmt, TextPart, TypeBody, TypeExpr, TypeExprKind, WithClause,
};
use tero_base::{
    BuildMode, Diagnostic, Diagnostics, FileKind, Origin, SourceMap, Span, VirtualProject,
};
use tero_check::{CheckInput, check};
use tero_library::{FILES, StdModule};
use tero_project::{ModuleId, ModuleInfo, ModuleKind, ProjectGraph};
use tero_resolve::{Def, DefId, DefKind, ItemRef, LocalId, LocalInfo, LocalKind, Res, Resolved};
use tero_types::TypedProgram;

pub struct Outcome {
    pub sources: SourceMap,
    pub program: Program,
    pub graph: ProjectGraph,
    pub resolved: Resolved,
    pub typed: TypedProgram,
    pub diagnostics: Vec<Diagnostic>,
}

impl Outcome {
    pub fn rules(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .map(|diagnostic| match diagnostic.rule_id() {
                Some(rule) => format!(
                    "{}{}",
                    rule,
                    match diagnostic.code {
                        tero_base::Code::Undecided(_) => " undecided",
                        tero_base::Code::Unsupported(_) => " unsupported",
                        _ => "",
                    }
                ),
                None => "none".to_string(),
            })
            .collect()
    }

    pub fn render(&self) -> String {
        self.diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&self.sources))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn check_source(text: &str) -> Outcome {
    check_files(&[("app/example.tero", text)])
}

pub fn check_files(files: &[(&str, &str)]) -> Outcome {
    let mut project = VirtualProject::new();
    for (path, text) in files {
        project.insert(path, text);
    }
    run(&project, BuildMode::Program)
}

pub fn run(project: &VirtualProject, mode: BuildMode) -> Outcome {
    run_with_library(project, mode, &[])
}

pub fn check_with_library(files: &[(&str, &str)], library: &[(StdModule, &str, &str)]) -> Outcome {
    let mut project = VirtualProject::new();
    for (path, text) in files {
        project.insert(path, text);
    }
    run_with_library(&project, BuildMode::Program, library)
}

pub fn run_with_library(
    project: &VirtualProject,
    mode: BuildMode,
    library: &[(StdModule, &str, &str)],
) -> Outcome {
    let mut sources = SourceMap::from_project(project, mode);
    for file in FILES {
        sources.add(file.path, file.text, FileKind::Library, Origin::Library);
    }
    for (_, path, text) in library {
        sources.add(path, text, FileKind::Library, Origin::Library);
    }
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    for file in sources.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        if diagnostics.is_empty() {
            files.push(tero_parser::parse(
                file,
                &tokens,
                &mut ids,
                &mut diagnostics,
            ));
        }
    }
    let program = Program { files };
    if !diagnostics.is_empty() {
        return Outcome {
            sources,
            program,
            graph: ProjectGraph::default(),
            resolved: Resolved::default(),
            typed: TypedProgram::default(),
            diagnostics: diagnostics.into_vec(),
        };
    }
    let (graph, resolved) = flat_resolve(&sources, &program, library);
    let input = CheckInput {
        sources: &sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode,
        roots: tero_base::Roots::Entry,
    };
    let typed = check(&input, &mut diagnostics);
    Outcome {
        sources,
        program,
        graph,
        resolved,
        typed,
        diagnostics: diagnostics
            .into_vec()
            .into_iter()
            .filter(|diagnostic| {
                !matches!(diagnostic.code, tero_base::Code::NotImplemented(_))
                    && diagnostic.rule_id() != Some(tero_rules::host::entry::COUNT)
            })
            .collect(),
    }
}

fn flat_resolve(
    sources: &SourceMap,
    program: &Program,
    library: &[(StdModule, &str, &str)],
) -> (ProjectGraph, Resolved) {
    let mut graph = ProjectGraph::default();
    let mut module_of_dir: HashMap<String, ModuleId> = HashMap::new();
    for std in StdModule::ALL {
        let id = ModuleId(graph.modules.len() as u32);
        graph
            .modules
            .push(module_info(id, std.path(), ModuleKind::Standard(std)));
        module_of_dir.insert(std.path().to_string(), id);
    }
    let mut file_module: HashMap<u32, ModuleId> = HashMap::new();
    for file in &program.files {
        let source = sources.get(file.file);
        let module = match source.origin {
            Origin::Library => {
                let std = FILES
                    .iter()
                    .find(|file| file.path == source.path)
                    .map(|file| file.module)
                    .or_else(|| {
                        library
                            .iter()
                            .find(|(_, path, _)| *path == source.path)
                            .map(|(module, _, _)| *module)
                    })
                    .expect("library file");
                module_of_dir[std.path()]
            }
            _ => {
                let dir = source
                    .path
                    .rsplit_once('/')
                    .map_or("", |(dir, _)| dir)
                    .to_string();
                *module_of_dir.entry(dir.clone()).or_insert_with(|| {
                    let id = ModuleId(graph.modules.len() as u32);
                    graph
                        .modules
                        .push(module_info(id, &dir, ModuleKind::Project));
                    id
                })
            }
        };
        file_module.insert(file.file.0, module);
        graph.file_modules.push((file.file, module));
    }
    let mut resolver = FlatResolver::new(program, sources, &file_module);
    resolver.define_all();
    resolver.resolve_all();
    (graph, resolver.finish())
}

fn module_info(id: ModuleId, path: &str, kind: ModuleKind) -> ModuleInfo {
    ModuleInfo {
        id,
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
    }
}

struct FlatResolver<'a> {
    program: &'a Program,
    sources: &'a SourceMap,
    file_module: &'a HashMap<u32, ModuleId>,
    defs: Vec<Def>,
    locals: Vec<LocalInfo>,
    names: HashMap<tero_ast::NodeId, Res>,
    binders: HashMap<tero_ast::NodeId, LocalId>,
    members: HashMap<(DefId, String), DefId>,
    types: HashMap<String, DefId>,
    values: HashMap<String, DefId>,
    variants: HashMap<(DefId, String), DefId>,
    variant_by_name: HashMap<String, DefId>,
    scopes: Vec<HashMap<String, LocalId>>,
    type_params: HashMap<String, (DefId, u32)>,
    owner: DefId,
    or_bindings: Option<HashMap<String, LocalId>>,
    main: Option<DefId>,
}

impl<'a> FlatResolver<'a> {
    fn new(
        program: &'a Program,
        sources: &'a SourceMap,
        file_module: &'a HashMap<u32, ModuleId>,
    ) -> Self {
        FlatResolver {
            program,
            sources,
            file_module,
            defs: Vec::new(),
            locals: Vec::new(),
            names: HashMap::new(),
            binders: HashMap::new(),
            members: HashMap::new(),
            types: HashMap::new(),
            values: HashMap::new(),
            variants: HashMap::new(),
            variant_by_name: HashMap::new(),
            scopes: Vec::new(),
            type_params: HashMap::new(),
            owner: DefId(0),
            or_bindings: None,
            main: None,
        }
    }

    fn finish(self) -> Resolved {
        Resolved {
            defs: self.defs,
            locals: self.locals,
            names: self.names,
            members: self.members,
            binders: self.binders,
            main: self.main,
        }
    }

    fn add_def(
        &mut self,
        kind: DefKind,
        name: &str,
        namespace: Option<DefId>,
        at: (usize, usize),
        span: Span,
        key: Option<String>,
    ) -> DefId {
        let (file_index, item_index) = at;
        let file = &self.program.files[file_index];
        let module = self.file_module[&file.file.0];
        let source = self.sources.get(file.file);
        let intrinsic = match (source.origin, key) {
            (Origin::Library, Some(key)) => FILES
                .iter()
                .find(|library| library.path == source.path)
                .and_then(|library| tero_library::intrinsic(library.module, &key)),
            _ => None,
        };
        let id = DefId(self.defs.len() as u32);
        self.defs.push(Def {
            id,
            kind,
            name: name.to_string(),
            namespace,
            module,
            file: file.file,
            item: ItemRef {
                file_index: file_index as u32,
                item_index: item_index as u32,
            },
            span,
            intrinsic,
        });
        id
    }

    fn define_all(&mut self) {
        let program = self.program;
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                match item {
                    Item::Type(decl) => {
                        let id = self.add_def(
                            DefKind::Type,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            Some(decl.name.text.clone()),
                        );
                        self.types.insert(decl.name.text.clone(), id);
                        if let Some(TypeBody::Sum(variants)) = &decl.body {
                            for (index, variant) in variants.iter().enumerate() {
                                let variant_id = self.add_def(
                                    DefKind::Variant {
                                        parent: id,
                                        index: index as u32,
                                    },
                                    &variant.name.text,
                                    Some(id),
                                    (file_index, item_index),
                                    variant.name.span,
                                    None,
                                );
                                self.variants
                                    .insert((id, variant.name.text.clone()), variant_id);
                                self.variant_by_name
                                    .insert(variant.name.text.clone(), variant_id);
                            }
                        }
                    }
                    Item::Effect(decl) => {
                        let id = self.add_def(
                            DefKind::Effect,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            None,
                        );
                        self.types.insert(decl.name.text.clone(), id);
                        for (index, operation) in decl.operations.iter().enumerate() {
                            let op = self.add_def(
                                DefKind::Operation {
                                    effect: id,
                                    index: index as u32,
                                },
                                &operation.name.text,
                                Some(id),
                                (file_index, item_index),
                                operation.name.span,
                                None,
                            );
                            self.members.insert((id, operation.name.text.clone()), op);
                        }
                    }
                    Item::Machine(decl) => {
                        let id = self.add_def(
                            DefKind::Machine,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            None,
                        );
                        self.types.insert(decl.name.text.clone(), id);
                    }
                    _ => {}
                }
            }
        }
        for (file_index, file) in program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                match item {
                    Item::Function(decl) => {
                        let namespace = decl
                            .namespace
                            .as_ref()
                            .and_then(|namespace| self.types.get(&namespace.text).copied());
                        let key = match &decl.namespace {
                            Some(namespace) => format!("{}.{}", namespace.text, decl.name.text),
                            None => decl.name.text.clone(),
                        };
                        let id = self.add_def(
                            DefKind::Function,
                            &decl.name.text,
                            namespace,
                            (file_index, item_index),
                            decl.name.span,
                            Some(key),
                        );
                        match namespace {
                            Some(namespace) => {
                                self.members.insert((namespace, decl.name.text.clone()), id);
                            }
                            None => {
                                self.values.insert(decl.name.text.clone(), id);
                                if decl.name.text == "main"
                                    && self.sources.get(file.file).origin == Origin::User
                                {
                                    self.main = Some(id);
                                }
                            }
                        }
                    }
                    Item::Constant(decl) => {
                        let id = self.add_def(
                            DefKind::Constant,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            None,
                        );
                        self.values.insert(decl.name.text.clone(), id);
                    }
                    Item::Handler(decl) => {
                        let id = self.add_def(
                            DefKind::Handler,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            Some(decl.name.text.clone()),
                        );
                        self.values.insert(decl.name.text.clone(), id);
                    }
                    Item::HandlerGroup(decl) => {
                        let id = self.add_def(
                            DefKind::HandlerGroup,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            None,
                        );
                        self.values.insert(decl.name.text.clone(), id);
                    }
                    Item::Test(decl) => {
                        self.add_def(
                            DefKind::Test,
                            &decl.name,
                            None,
                            (file_index, item_index),
                            decl.name_span,
                            None,
                        );
                    }
                    Item::Suite(decl) => {
                        let id = self.add_def(
                            DefKind::Suite,
                            &decl.name.text,
                            None,
                            (file_index, item_index),
                            decl.name.span,
                            None,
                        );
                        self.values.insert(decl.name.text.clone(), id);
                    }
                    _ => {}
                }
            }
        }
    }

    fn def_of(
        &self,
        file_index: usize,
        item_index: usize,
        want: impl Fn(DefKind) -> bool,
    ) -> DefId {
        self.defs
            .iter()
            .find(|def| {
                def.item.file_index == file_index as u32
                    && def.item.item_index == item_index as u32
                    && want(def.kind)
            })
            .map(|def| def.id)
            .expect("def of item")
    }

    fn resolve_all(&mut self) {
        let program = self.program;
        for (file_index, file) in program.files.iter().enumerate() {
            self.file(file_index, file);
        }
    }

    fn file(&mut self, file_index: usize, file: &FileAst) {
        for (item_index, item) in file.items.iter().enumerate() {
            self.type_params.clear();
            self.scopes.clear();
            match item {
                Item::Type(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Type);
                    self.owner = id;
                    self.declare_params(id, &decl.params);
                    match &decl.body {
                        Some(TypeBody::Record(fields)) => {
                            for field in fields {
                                self.type_expr(&field.ty);
                            }
                        }
                        Some(TypeBody::Brand(inner)) => self.type_expr(inner),
                        Some(TypeBody::Sum(variants)) => {
                            for variant in variants {
                                for field in variant.fields.iter().flatten() {
                                    self.type_expr(&field.ty);
                                }
                            }
                        }
                        None => {}
                    }
                }
                Item::Function(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Function);
                    self.owner = id;
                    self.declare_params(id, &decl.type_params);
                    self.signature_lines(&decl.lines.needs, &decl.lines.fails);
                    self.scopes.push(HashMap::new());
                    for param in &decl.params {
                        self.type_expr(&param.ty);
                        self.bind_binder(&param.binder, LocalKind::Parameter);
                    }
                    self.type_expr(&decl.result);
                    if let Some(body) = &decl.body {
                        self.block(body);
                    }
                }
                Item::Constant(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Constant);
                    self.owner = id;
                    self.scopes.push(HashMap::new());
                    self.expr(&decl.value);
                }
                Item::Effect(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Effect);
                    for operation in &decl.operations {
                        let op = self.members[&(id, operation.name.text.clone())];
                        self.owner = op;
                        self.type_params.clear();
                        self.declare_params(op, &operation.type_params);
                        for fail in operation.fails.iter().flatten() {
                            self.type_expr(fail);
                        }
                        for param in &operation.params {
                            self.type_expr(&param.ty);
                        }
                        self.type_expr(&operation.result);
                    }
                }
                Item::Handler(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Handler);
                    self.owner = id;
                    self.signature_lines(&decl.lines.needs, &decl.lines.fails);
                    self.scopes.push(HashMap::new());
                    for param in &decl.params {
                        self.type_expr(&param.ty);
                        self.bind_binder(&param.binder, LocalKind::Parameter);
                    }
                    if let Some(def) = self.types.get(&decl.capability.text) {
                        self.names.insert(decl.capability.id, Res::Def(*def));
                    }
                    if let Some(body) = &decl.body {
                        for setup in &body.setup {
                            self.let_stmt(setup, LocalKind::HandlerSetup);
                        }
                        for operation in &body.operations {
                            self.scopes.push(HashMap::new());
                            for binder in &operation.params {
                                self.bind_binder(binder, LocalKind::OperationParameter);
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
                    let id =
                        self.def_of(file_index, item_index, |kind| kind == DefKind::HandlerGroup);
                    self.owner = id;
                    self.signature_lines(&decl.lines.needs, &decl.lines.fails);
                    self.scopes.push(HashMap::new());
                    for param in &decl.params {
                        self.type_expr(&param.ty);
                        self.bind_binder(&param.binder, LocalKind::Parameter);
                    }
                    for install in &decl.installs {
                        self.with_clause(install);
                    }
                }
                Item::Test(decl) => {
                    let id = self.def_of(file_index, item_index, |kind| kind == DefKind::Test);
                    self.owner = id;
                    self.scopes.push(HashMap::new());
                    for stmt in &decl.body.statements {
                        if let TestStmt::Stmt(stmt) = stmt {
                            self.stmt(stmt);
                        }
                    }
                }
                Item::Machine(_) | Item::Suite(_) => {}
            }
        }
    }

    fn declare_params(&mut self, owner: DefId, params: &[Name]) {
        for (index, name) in params.iter().enumerate() {
            self.type_params
                .insert(name.text.clone(), (owner, index as u32));
        }
    }

    fn signature_lines(
        &mut self,
        needs: &Option<Vec<tero_ast::CapabilityRef>>,
        fails: &Option<Vec<TypeExpr>>,
    ) {
        for reference in needs.iter().flatten() {
            self.capability_ref(reference);
        }
        for fail in fails.iter().flatten() {
            self.type_expr(fail);
        }
    }

    fn capability_ref(&mut self, reference: &tero_ast::CapabilityRef) {
        if let Some(def) = self.types.get(&reference.name.text) {
            self.names.insert(reference.name.id, Res::Def(*def));
        }
        if let Some(tag) = &reference.tag
            && let Some(def) = self.types.get(&tag.text)
        {
            self.names.insert(tag.id, Res::Def(*def));
        }
    }

    fn type_expr(&mut self, expr: &TypeExpr) {
        match &expr.kind {
            TypeExprKind::Named { name, args } => {
                if let Some((owner, index)) = self.type_params.get(&name.text) {
                    self.names.insert(
                        name.id,
                        Res::TypeParam {
                            owner: *owner,
                            index: *index,
                        },
                    );
                } else if let Some(def) = self.types.get(&name.text) {
                    self.names.insert(name.id, Res::Def(*def));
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

    fn new_local(&mut self, name: &Name, kind: LocalKind) -> LocalId {
        if let Some(bindings) = &self.or_bindings
            && let Some(existing) = bindings.get(&name.text)
        {
            self.binders.insert(name.id, *existing);
            return *existing;
        }
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(LocalInfo {
            id,
            name: name.text.clone(),
            kind,
            owner: self.owner,
            span: name.span,
        });
        self.binders.insert(name.id, id);
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.text.clone(), id);
        }
        if let Some(bindings) = &mut self.or_bindings {
            bindings.insert(name.text.clone(), id);
        }
        id
    }

    fn bind_binder(&mut self, binder: &Binder, kind: LocalKind) {
        if let Binder::Name(name) = binder {
            self.new_local(name, kind);
        }
    }

    fn lookup_value(&mut self, name: &Name) {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(&name.text) {
                self.names.insert(name.id, Res::Local(*local));
                return;
            }
        }
        if let Some(def) = self.values.get(&name.text) {
            self.names.insert(name.id, Res::Def(*def));
        }
    }

    fn block(&mut self, block: &Block) {
        self.scopes.push(HashMap::new());
        for stmt in &block.statements {
            self.stmt(stmt);
        }
        self.scopes.pop();
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(binding) => self.let_stmt(binding, LocalKind::Let),
            Stmt::With(clause) => self.with_clause(clause),
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } => self.expr(value),
            Stmt::Expr(expr) => self.expr(expr),
        }
    }

    fn let_stmt(&mut self, binding: &LetStmt, kind: LocalKind) {
        match &binding.value {
            Body::Expr(value) => self.expr(value),
            Body::Block(block) => self.block(block),
        }
        self.pattern(&binding.pattern, kind);
    }

    fn with_clause(&mut self, clause: &WithClause) {
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                if let Some(def) = self.values.get(&name.text) {
                    self.names.insert(name.id, Res::Def(*def));
                }
                for arg in args {
                    self.expr(arg);
                }
            }
            HandlerCall::MachineRun { machine } => {
                if let Some(def) = self.types.get(&machine.text) {
                    self.names.insert(machine.id, Res::Def(*def));
                }
            }
        }
        if let Some(reference) = &clause.for_capability {
            self.capability_ref(reference);
        }
    }

    fn type_or_variant(&mut self, name: &Name) {
        if let Some(def) = self.types.get(&name.text) {
            self.names.insert(name.id, Res::Def(*def));
        } else if let Some(variant) = self.variant_by_name.get(&name.text) {
            self.names.insert(name.id, Res::Def(*variant));
        }
    }

    fn field_inits(&mut self, fields: &[FieldInit]) {
        for field in fields {
            match field {
                FieldInit::Field { name, value } => match value {
                    Some(value) => self.expr(value),
                    None => self.lookup_value(name),
                },
                FieldInit::Spread { value, .. } => self.expr(value),
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.lookup_value(root);
                    }
                }
            }
            ExprKind::Literal(_) | ExprKind::Placeholder => {}
            ExprKind::Name(name) => self.lookup_value(name),
            ExprKind::Paren(inner) => self.expr(inner),
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Pipe { head, steps } => {
                self.expr(head);
                for step in steps {
                    self.expr(step);
                }
            }
            ExprKind::Call(call) => {
                for arg in &call.args {
                    self.expr(arg);
                }
                for arg in &call.type_args {
                    self.type_expr(arg);
                }
                match &call.namespace {
                    Some(namespace) => {
                        if let Some((owner, index)) = self.type_params.get(&namespace.name.text) {
                            self.names.insert(
                                namespace.name.id,
                                Res::TypeParam {
                                    owner: *owner,
                                    index: *index,
                                },
                            );
                        } else if let Some(def) = self.types.get(&namespace.name.text).copied() {
                            self.names.insert(namespace.name.id, Res::Def(def));
                            if let Some(member) = self.members.get(&(def, call.name.text.clone())) {
                                self.names.insert(call.name.id, Res::Def(*member));
                            } else if let Some(free) = self.values.get(&call.name.text) {
                                self.names.insert(call.name.id, Res::Def(*free));
                            }
                        }
                        for arg in &namespace.type_args {
                            self.type_expr(arg);
                        }
                    }
                    None => {
                        self.lookup_value(&call.name);
                        if !self.names.contains_key(&call.name.id)
                            && let Some(member) = self.defs.iter().find(|def| {
                                def.kind == DefKind::Function
                                    && def.namespace.is_some()
                                    && def.name == call.name.text
                            })
                        {
                            self.names.insert(call.name.id, Res::Def(member.id));
                        }
                    }
                }
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Record {
                type_name,
                type_args,
                fields,
            } => {
                self.type_or_variant(type_name);
                for arg in type_args {
                    self.type_expr(arg);
                }
                self.field_inits(fields);
            }
            ExprKind::Variant {
                type_name,
                type_args,
                variant,
                fields,
            } => {
                self.type_or_variant(type_name);
                if let Some(Res::Def(parent)) = self.names.get(&type_name.id).copied()
                    && let Some(variant_def) = self.variants.get(&(parent, variant.text.clone()))
                {
                    self.names.insert(variant.id, Res::Def(*variant_def));
                }
                for arg in type_args {
                    self.type_expr(arg);
                }
                if let Some(fields) = fields {
                    self.field_inits(fields);
                }
            }
            ExprKind::Array(items) => {
                for item in items {
                    match item {
                        ArrayItem::Item(value) | ArrayItem::Spread { value, .. } => {
                            self.expr(value)
                        }
                    }
                }
            }
            ExprKind::Map(entries) => {
                for entry in entries {
                    self.expr(&entry.key);
                    self.expr(&entry.value);
                }
            }
            ExprKind::Set(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            ExprKind::Function { params, body } => {
                self.scopes.push(HashMap::new());
                for binder in params {
                    self.bind_binder(binder, LocalKind::FunctionValueParameter);
                }
                match body {
                    Body::Expr(value) => self.expr(value),
                    Body::Block(block) => self.block(block),
                }
                self.scopes.pop();
            }
            ExprKind::Match(matched) => self.match_expr(matched),
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body);
            }
            ExprKind::Fail(value) | ExprKind::Reject(value) => self.expr(value),
            ExprKind::Try { call, otherwise } => {
                self.expr(call);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise);
                }
            }
            ExprKind::Catch { failures, call } => {
                for failure in failures {
                    self.type_expr(failure);
                }
                self.expr(call);
            }
            ExprKind::CatchBlock(block) => self.block(block),
            ExprKind::Transition(_) => {}
        }
    }

    fn match_expr(&mut self, matched: &MatchExpr) {
        for scrutinee in &matched.scrutinees {
            self.expr(scrutinee);
        }
        for arm in &matched.arms {
            self.arm(arm);
        }
    }

    fn arm(&mut self, arm: &Arm) {
        self.scopes.push(HashMap::new());
        for pattern in &arm.patterns {
            self.pattern(pattern, LocalKind::PatternBinding);
        }
        if let Some(guard) = &arm.guard {
            self.expr(guard);
        }
        match &arm.body {
            Body::Expr(value) => self.expr(value),
            Body::Block(block) => self.block(block),
        }
        self.scopes.pop();
    }

    fn field_patterns(&mut self, fields: &FieldPatterns, kind: LocalKind) {
        for field in &fields.fields {
            match &field.pattern {
                Some(pattern) => self.pattern(pattern, kind),
                None => {
                    self.new_local(&field.name, kind);
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern, kind: LocalKind) {
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Literal { .. } | PatternKind::Range { .. } => {}
            PatternKind::Bind(name) => {
                self.new_local(name, kind);
            }
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => {
                self.type_or_variant(type_name);
                if let Some(Res::Def(parent)) = self.names.get(&type_name.id).copied()
                    && let Some(variant_def) = self.variants.get(&(parent, variant.text.clone()))
                {
                    self.names.insert(variant.id, Res::Def(*variant_def));
                }
                if let Some(fields) = fields {
                    self.field_patterns(fields, kind);
                }
            }
            PatternKind::Record { type_name, fields } => {
                self.type_or_variant(type_name);
                self.field_patterns(fields, kind);
            }
            PatternKind::Array { items, rest } => {
                let split = rest.as_ref().map_or(items.len(), |rest| rest.position);
                for item in &items[..split] {
                    self.pattern(item, kind);
                }
                if let Some(name) = rest.as_ref().and_then(|rest| rest.name.as_ref()) {
                    self.new_local(name, kind);
                }
                for item in &items[split..] {
                    self.pattern(item, kind);
                }
            }
            PatternKind::Template(template) => {
                for part in &template.parts {
                    if let TemplatePart::Placeholder(name) = part {
                        self.new_local(name, kind);
                    }
                }
            }
            PatternKind::Type(name) => self.type_or_variant(name),
            PatternKind::Or(alternatives) => {
                let outer = self.or_bindings.take();
                self.or_bindings = Some(HashMap::new());
                for alternative in alternatives {
                    self.pattern(alternative, kind);
                }
                self.or_bindings = outer;
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, kind);
                self.new_local(name, kind);
            }
        }
    }
}

pub const DATA: &str = "type InvoiceId = brand String;

type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date,
  disputed: Bool,
};

type Cents = brand Int;

type Stage =
  | NotDue
  | Gentle
  | Firm
  | Final { sent_on: Date };

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

";

pub fn with_data(body: &str) -> String {
    format!("{DATA}{body}")
}

pub fn accepts(source: &str) {
    let outcome = check_source(source);
    assert!(
        outcome.diagnostics.is_empty(),
        "{}\n---\n{source}",
        outcome.render()
    );
}

pub fn rejects(source: &str, expected: &[&str]) {
    let outcome = check_source(source);
    let want: Vec<String> = expected
        .iter()
        .map(|rule| match rule.split_once(' ') {
            Some((rule, suffix)) => format!("[{rule}] {suffix}"),
            None => format!("[{rule}]"),
        })
        .collect();
    assert_eq!(outcome.rules(), want, "{}\n---\n{source}", outcome.render());
}

pub fn accepts_with_data(body: &str) {
    accepts(&with_data(body));
}

pub fn rejects_with_data(body: &str, expected: &[&str]) {
    rejects(&with_data(body), expected);
}
