use std::collections::{BTreeSet, HashMap};

use tero_ast::{
    ArrayItem, Binder, Body, Expr, ExprKind, FieldInit, FieldPatterns, HandlerCall, Item,
    Literal as AstLiteral, NodeIdGen, Pattern, PatternKind, Stmt, TypeBody, TypeExpr, TypeExprKind,
    WithClause,
};
use tero_base::{BuildMode, Diagnostics, FileKind, Origin, SourceMap, Span, Value, VirtualProject};
use tero_library::StdModule;
use tero_project::{ModuleId, ProjectGraph};
use tero_resolve::{Def, DefId, DefKind, ItemRef, LocalId, LocalInfo, LocalKind, Res, Resolved};
use tero_types::{
    CallInfo, CallTarget, CapRef, CatchInfo, DecisionPlan, FieldInfo, FieldRef, FnSig, Ty, TyId,
    TypeDefInfo, TypeDefKind, TypedProgram, VariantInfo, WithInfo, WithSource,
};

use crate::{LowerError, LowerInput};

#[derive(Clone, Debug, PartialEq)]
enum T {
    Named(DefId, Vec<T>),
    Fn(Vec<T>, Box<T>),
    Param(DefId, u32),
    Var(usize),
    Union(Vec<T>),
}

#[derive(Clone)]
struct Sig {
    type_params: u32,
    params: Vec<T>,
    result: T,
    needs: BTreeSet<CapRef>,
    fails: Vec<T>,
}

#[derive(Clone)]
struct PendingCall {
    target: CallTarget,
    type_args: Vec<T>,
    fails: Vec<T>,
}

#[derive(Clone)]
struct PendingCatch {
    handled: Vec<T>,
    rest: Vec<T>,
    ok: T,
}

type VariantShape = (DefId, String, Option<Vec<(String, T)>>);

#[derive(Clone)]
enum TypeShape {
    Record(Vec<(String, T)>),
    Sum(Vec<VariantShape>),
    Brand(T),
    Intrinsic,
}

pub struct Fixture {
    pub sources: SourceMap,
    pub program: tero_ast::Program,
    pub resolved: Resolved,
    pub typed: TypedProgram,
    pub graph: ProjectGraph,
    pub plan_sites: Vec<tero_ast::NodeId>,
}

impl Fixture {
    pub fn lower(&self) -> Result<tero_core::Program, LowerError> {
        crate::lower_to_core(&LowerInput {
            sources: &self.sources,
            program: &self.program,
            graph: &self.graph,
            resolved: &self.resolved,
            typed: &self.typed,
            mode: BuildMode::Program,
        })
    }

    pub fn set_plan(&mut self, site: usize, plan: DecisionPlan) {
        self.typed.matches.insert(self.plan_sites[site], plan);
    }

    pub fn def_named(&self, name: &str) -> DefId {
        self.resolved
            .defs
            .iter()
            .find(|def| def.name == name && def.namespace.is_none())
            .map(|def| def.id)
            .unwrap_or_else(|| panic!("no definition named {name}"))
    }

    pub fn param_ty(&mut self, owner: &str, index: u32) -> TyId {
        let owner = self.def_named(owner);
        self.typed.types.intern(Ty::Param { owner, index })
    }

    pub fn local_named(&self, name: &str) -> LocalId {
        self.resolved
            .locals
            .iter()
            .find(|local| local.name == name)
            .map(|local| local.id)
            .unwrap_or_else(|| panic!("no local named {name}"))
    }

    pub fn ty_of(&mut self, def_name: &str, args: &[TyId]) -> TyId {
        let def = self
            .resolved
            .defs
            .iter()
            .find(|def| def.name == def_name && def.namespace.is_none())
            .map(|def| def.id)
            .expect("a type by that name");
        self.typed.types.intern(Ty::Named {
            def,
            args: args.to_vec(),
        })
    }
}

pub fn build(user: &[(&str, &str)]) -> Fixture {
    build_with(user, &[])
}

pub fn build_with(user: &[(&str, &str)], library: &[(&str, &str)]) -> Fixture {
    let mut project = VirtualProject::new();
    for (path, text) in user {
        project.insert(path, text);
    }
    let mut sources = SourceMap::from_project(&project, BuildMode::Program);
    for file in tero_library::FILES {
        let wanted = matches!(
            file.path,
            "#prelude/core.tero"
                | "#prelude/int.tero"
                | "#prelude/failures.tero"
                | "#prelude/time.tero"
                | "#prelude/machines.tero"
                | "@tero/host/console.tero"
        );
        if wanted {
            sources.add(file.path, file.text, FileKind::Library, Origin::Library);
        }
    }
    for (path, text) in library {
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
        files.push(tero_parser::parse(
            file,
            &tokens,
            &mut ids,
            &mut diagnostics,
        ));
    }
    assert!(
        diagnostics.is_empty(),
        "fixture source does not parse: {}",
        diagnostics
            .iter()
            .map(|d| d.render(&sources))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let program = tero_ast::Program { files };
    let mut checker = Checker::new(&sources, &program);
    checker.define();
    checker.check_all();
    let (resolved, typed, plan_sites) = checker.finish();
    Fixture {
        sources,
        program,
        resolved,
        typed,
        graph: ProjectGraph::default(),
        plan_sites,
    }
}

struct Checker<'a> {
    sources: &'a SourceMap,
    program: &'a tero_ast::Program,
    resolved: Resolved,
    top: HashMap<String, DefId>,
    shapes: HashMap<DefId, (u32, TypeShape)>,
    sigs: HashMap<DefId, Sig>,
    vars: Vec<Option<T>>,
    expr_types: HashMap<tero_ast::NodeId, T>,
    pattern_types: HashMap<tero_ast::NodeId, T>,
    local_types: HashMap<LocalId, T>,
    fields: HashMap<tero_ast::NodeId, FieldRef>,
    calls: HashMap<tero_ast::NodeId, PendingCall>,
    withs: HashMap<tero_ast::NodeId, (WithSource, Vec<CapRef>, Vec<T>)>,
    catches: HashMap<tero_ast::NodeId, PendingCatch>,
    function_values: HashMap<tero_ast::NodeId, BTreeSet<CapRef>>,
    operation_impls: HashMap<tero_ast::NodeId, DefId>,
    constants: HashMap<DefId, (T, Value)>,
    scopes: Vec<HashMap<String, LocalId>>,
    type_scope: HashMap<String, T>,
    owner: DefId,
    collectors: Vec<Vec<T>>,
    uses: Vec<BTreeSet<CapRef>>,
    pipe: Vec<T>,
    plan_sites: Vec<tero_ast::NodeId>,
    checked: Vec<bool>,
}

fn module_of(path: &str) -> Option<StdModule> {
    if path.starts_with("#prelude") {
        Some(StdModule::Prelude)
    } else if path.starts_with("@tero/host") {
        Some(StdModule::Host)
    } else {
        None
    }
}

impl<'a> Checker<'a> {
    fn new(sources: &'a SourceMap, program: &'a tero_ast::Program) -> Checker<'a> {
        Checker {
            sources,
            program,
            resolved: Resolved::default(),
            top: HashMap::new(),
            shapes: HashMap::new(),
            sigs: HashMap::new(),
            vars: Vec::new(),
            expr_types: HashMap::new(),
            pattern_types: HashMap::new(),
            local_types: HashMap::new(),
            fields: HashMap::new(),
            calls: HashMap::new(),
            withs: HashMap::new(),
            catches: HashMap::new(),
            function_values: HashMap::new(),
            operation_impls: HashMap::new(),
            constants: HashMap::new(),
            scopes: Vec::new(),
            type_scope: HashMap::new(),
            owner: DefId(0),
            collectors: Vec::new(),
            uses: Vec::new(),
            pipe: Vec::new(),
            plan_sites: Vec::new(),
            checked: Vec::new(),
        }
    }

    fn add_def(
        &mut self,
        kind: DefKind,
        name: &str,
        namespace: Option<DefId>,
        file: usize,
        item: usize,
        span: Span,
    ) -> DefId {
        let id = DefId(self.resolved.defs.len() as u32);
        let path = &self.sources.get(self.program.files[file].file).path;
        let key = match namespace {
            Some(ns) => format!("{}.{name}", self.resolved.defs[ns.0 as usize].name),
            None => name.to_string(),
        };
        let intrinsic = module_of(path).and_then(|module| tero_library::intrinsic(module, &key));
        self.resolved.defs.push(Def {
            id,
            kind,
            name: name.to_string(),
            namespace,
            module: ModuleId(0),
            file: self.program.files[file].file,
            item: ItemRef {
                file_index: file as u32,
                item_index: item as u32,
            },
            span,
            intrinsic,
        });
        if let Some(ns) = namespace {
            self.resolved.members.insert((ns, name.to_string()), id);
        } else {
            self.top.insert(name.to_string(), id);
        }
        id
    }

    fn define(&mut self) {
        for (file_index, file) in self.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                match item {
                    Item::Type(decl) => {
                        let id = self.add_def(
                            DefKind::Type,
                            &decl.name.text,
                            None,
                            file_index,
                            item_index,
                            decl.span,
                        );
                        if let Some(TypeBody::Sum(variants)) = &decl.body {
                            for (index, variant) in variants.iter().enumerate() {
                                self.add_def(
                                    DefKind::Variant {
                                        parent: id,
                                        index: index as u32,
                                    },
                                    &variant.name.text,
                                    Some(id),
                                    file_index,
                                    item_index,
                                    variant.span,
                                );
                            }
                        }
                    }
                    Item::Effect(decl) => {
                        let id = self.add_def(
                            DefKind::Effect,
                            &decl.name.text,
                            None,
                            file_index,
                            item_index,
                            decl.span,
                        );
                        for (index, operation) in decl.operations.iter().enumerate() {
                            self.add_def(
                                DefKind::Operation {
                                    effect: id,
                                    index: index as u32,
                                },
                                &operation.name.text,
                                Some(id),
                                file_index,
                                item_index,
                                operation.span,
                            );
                        }
                    }
                    Item::Constant(decl) => {
                        self.add_def(
                            DefKind::Constant,
                            &decl.name.text,
                            None,
                            file_index,
                            item_index,
                            decl.span,
                        );
                    }
                    Item::Handler(decl) => {
                        let kind = if decl
                            .body
                            .as_ref()
                            .is_some_and(|b| b.setup.is_empty() && b.operations.is_empty())
                        {
                            DefKind::HandlerGroup
                        } else {
                            DefKind::Handler
                        };
                        let _ = kind;
                        self.add_def(
                            DefKind::Handler,
                            &decl.name.text,
                            None,
                            file_index,
                            item_index,
                            decl.span,
                        );
                    }
                    Item::HandlerGroup(decl) => {
                        self.add_def(
                            DefKind::HandlerGroup,
                            &decl.name.text,
                            None,
                            file_index,
                            item_index,
                            decl.span,
                        );
                    }
                    _ => {}
                }
            }
        }
        for (file_index, file) in self.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                if let Item::Function(decl) = item {
                    let namespace = decl.namespace.as_ref().map(|ns| self.top[&ns.text]);
                    self.add_def(
                        DefKind::Function,
                        &decl.name.text,
                        namespace,
                        file_index,
                        item_index,
                        decl.span,
                    );
                }
            }
        }
        self.checked = vec![false; self.resolved.defs.len()];
        self.collect_shapes();
        self.collect_signatures();
    }

    fn new_var(&mut self) -> T {
        self.vars.push(None);
        T::Var(self.vars.len() - 1)
    }

    fn named(&self, name: &str) -> T {
        T::Named(self.top[name], Vec::new())
    }

    fn resolve_shallow(&self, t: &T) -> T {
        let mut current = t.clone();
        while let T::Var(index) = current {
            match &self.vars[index] {
                Some(next) => current = next.clone(),
                None => return T::Var(index),
            }
        }
        current
    }

    fn zonk(&self, t: &T) -> T {
        match self.resolve_shallow(t) {
            T::Named(def, args) => T::Named(def, args.iter().map(|a| self.zonk(a)).collect()),
            T::Fn(params, result) => T::Fn(
                params.iter().map(|a| self.zonk(a)).collect(),
                Box::new(self.zonk(&result)),
            ),
            T::Union(members) => T::Union(members.iter().map(|a| self.zonk(a)).collect()),
            other => other,
        }
    }

    fn is_never(&self, t: &T) -> bool {
        matches!(self.resolve_shallow(t), T::Named(def, _) if def == self.top["Never"])
    }

    fn unify(&mut self, a: &T, b: &T) {
        let a = self.resolve_shallow(a);
        let b = self.resolve_shallow(b);
        match (&a, &b) {
            (T::Var(x), T::Var(y)) if x == y => {}
            (T::Var(x), other) | (other, T::Var(x)) => self.vars[*x] = Some(other.clone()),
            (T::Named(da, aa), T::Named(db, ab)) if da == db && aa.len() == ab.len() => {
                for (x, y) in aa.iter().zip(ab) {
                    self.unify(x, y);
                }
            }
            (T::Fn(pa, ra), T::Fn(pb, rb)) if pa.len() == pb.len() => {
                for (x, y) in pa.iter().zip(pb) {
                    self.unify(x, y);
                }
                self.unify(ra, rb);
            }
            (T::Union(ma), T::Union(mb)) if ma.len() == mb.len() => {
                for (x, y) in ma.iter().zip(mb) {
                    self.unify(x, y);
                }
            }
            (T::Param(oa, ia), T::Param(ob, ib)) if oa == ob && ia == ib => {}
            _ if self.is_never(&a) || self.is_never(&b) => {}
            _ => panic!("fixture type mismatch: {a:?} against {b:?}"),
        }
    }

    fn subst(&self, t: &T, owner: DefId, args: &[T]) -> T {
        match t {
            T::Param(o, i) if *o == owner => args[*i as usize].clone(),
            T::Named(def, a) => {
                T::Named(*def, a.iter().map(|x| self.subst(x, owner, args)).collect())
            }
            T::Fn(p, r) => T::Fn(
                p.iter().map(|x| self.subst(x, owner, args)).collect(),
                Box::new(self.subst(r, owner, args)),
            ),
            T::Union(m) => T::Union(m.iter().map(|x| self.subst(x, owner, args)).collect()),
            other => other.clone(),
        }
    }

    fn type_expr(&mut self, expr: &TypeExpr) -> T {
        match &expr.kind {
            TypeExprKind::Named { name, args } => {
                if let Some(param) = self.type_scope.get(&name.text) {
                    return param.clone();
                }
                let def = *self
                    .top
                    .get(&name.text)
                    .unwrap_or_else(|| panic!("unknown type {}", name.text));
                self.resolved.names.insert(name.id, Res::Def(def));
                let args = args.iter().map(|a| self.type_expr(a)).collect();
                T::Named(def, args)
            }
            TypeExprKind::Function { params, result } => {
                let params = params.iter().map(|p| self.type_expr(p)).collect();
                T::Fn(params, Box::new(self.type_expr(result)))
            }
            TypeExprKind::Union(members) => {
                T::Union(members.iter().map(|m| self.type_expr(m)).collect())
            }
        }
    }

    fn scope_params(&mut self, owner: DefId, names: &[tero_ast::Name]) {
        self.type_scope.clear();
        for (index, name) in names.iter().enumerate() {
            self.type_scope
                .insert(name.text.clone(), T::Param(owner, index as u32));
        }
    }

    fn collect_shapes(&mut self) {
        let defs: Vec<Def> = self.resolved.defs.clone();
        for def in defs.iter().filter(|d| d.kind == DefKind::Type) {
            let Item::Type(decl) = &self.program.files[def.item.file_index as usize].items
                [def.item.item_index as usize]
            else {
                continue;
            };
            self.scope_params(def.id, &decl.params);
            let shape = match &decl.body {
                None => TypeShape::Intrinsic,
                Some(TypeBody::Record(fields)) => TypeShape::Record(
                    fields
                        .iter()
                        .map(|f| (f.name.text.clone(), self.type_expr(&f.ty)))
                        .collect(),
                ),
                Some(TypeBody::Brand(inner)) => TypeShape::Brand(self.type_expr(inner)),
                Some(TypeBody::Sum(variants)) => TypeShape::Sum(
                    variants
                        .iter()
                        .enumerate()
                        .map(|(index, v)| {
                            let variant_def = self.resolved.members[&(def.id, v.name.text.clone())];
                            let _ = index;
                            let fields = v.fields.as_ref().map(|fields| {
                                fields
                                    .iter()
                                    .map(|f| (f.name.text.clone(), self.type_expr(&f.ty)))
                                    .collect()
                            });
                            (variant_def, v.name.text.clone(), fields)
                        })
                        .collect(),
                ),
            };
            self.shapes
                .insert(def.id, (decl.params.len() as u32, shape));
        }
    }

    fn needs_of(&self, lines: &tero_ast::SignatureLines) -> BTreeSet<CapRef> {
        let mut needs = BTreeSet::new();
        for cap in lines.needs.iter().flatten() {
            needs.insert(CapRef {
                capability: self.top[&cap.name.text],
                tag: cap.tag.as_ref().map(|tag| self.top[&tag.text]),
            });
        }
        needs
    }

    fn collect_signatures(&mut self) {
        let defs: Vec<Def> = self.resolved.defs.clone();
        for def in &defs {
            let item = &self.program.files[def.item.file_index as usize].items
                [def.item.item_index as usize];
            match (def.kind, item) {
                (DefKind::Function, Item::Function(decl)) => {
                    self.scope_params(def.id, &decl.type_params);
                    let params = decl.params.iter().map(|p| self.type_expr(&p.ty)).collect();
                    let result = self.type_expr(&decl.result);
                    let fails = decl
                        .lines
                        .fails
                        .iter()
                        .flatten()
                        .map(|f| self.type_expr(f))
                        .collect();
                    let needs = self.needs_of(&decl.lines);
                    self.sigs.insert(
                        def.id,
                        Sig {
                            type_params: decl.type_params.len() as u32,
                            params,
                            result,
                            needs,
                            fails,
                        },
                    );
                }
                (DefKind::Operation { index, .. }, Item::Effect(decl)) => {
                    let operation = &decl.operations[index as usize];
                    self.scope_params(def.id, &operation.type_params);
                    let params = operation
                        .params
                        .iter()
                        .map(|p| self.type_expr(&p.ty))
                        .collect();
                    let result = self.type_expr(&operation.result);
                    let fails = operation
                        .fails
                        .iter()
                        .flatten()
                        .map(|f| self.type_expr(f))
                        .collect();
                    self.sigs.insert(
                        def.id,
                        Sig {
                            type_params: operation.type_params.len() as u32,
                            params,
                            result,
                            needs: BTreeSet::new(),
                            fails,
                        },
                    );
                }
                (DefKind::Handler, Item::Handler(decl)) => {
                    self.type_scope.clear();
                    let params = decl.params.iter().map(|p| self.type_expr(&p.ty)).collect();
                    let fails = decl
                        .lines
                        .fails
                        .iter()
                        .flatten()
                        .map(|f| self.type_expr(f))
                        .collect();
                    let needs = self.needs_of(&decl.lines);
                    let unit = self.named("Unit");
                    self.sigs.insert(
                        def.id,
                        Sig {
                            type_params: 0,
                            params,
                            result: unit,
                            needs,
                            fails,
                        },
                    );
                }
                (DefKind::HandlerGroup, Item::HandlerGroup(decl)) => {
                    self.type_scope.clear();
                    let params = decl.params.iter().map(|p| self.type_expr(&p.ty)).collect();
                    let fails = decl
                        .lines
                        .fails
                        .iter()
                        .flatten()
                        .map(|f| self.type_expr(f))
                        .collect();
                    let needs = self.needs_of(&decl.lines);
                    let unit = self.named("Unit");
                    self.sigs.insert(
                        def.id,
                        Sig {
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
    }

    fn check_all(&mut self) {
        let defs: Vec<Def> = self.resolved.defs.clone();
        let user: Vec<DefId> = defs
            .iter()
            .filter(|d| self.sources.get(d.file).origin == Origin::User)
            .map(|d| d.id)
            .collect();
        for id in user {
            self.check_def(id);
        }
        self.resolved.main = self.top.get("main").copied();
    }

    fn check_def(&mut self, id: DefId) {
        if self.checked[id.0 as usize] {
            return;
        }
        self.checked[id.0 as usize] = true;
        let saved = (
            std::mem::take(&mut self.scopes),
            std::mem::take(&mut self.type_scope),
            self.owner,
            std::mem::take(&mut self.collectors),
            std::mem::take(&mut self.uses),
            std::mem::take(&mut self.pipe),
        );
        self.check_def_body(id);
        (
            self.scopes,
            self.type_scope,
            self.owner,
            self.collectors,
            self.uses,
            self.pipe,
        ) = saved;
    }

    fn check_def_body(&mut self, id: DefId) {
        let def = self.resolved.defs[id.0 as usize].clone();
        let program = self.program;
        let item = &program.files[def.item.file_index as usize].items[def.item.item_index as usize];
        match (def.kind, item) {
            (DefKind::Function, Item::Function(decl)) => {
                let Some(body) = &decl.body else { return };
                self.begin(id, &decl.type_params);
                let sig = self.sigs[&id].clone();
                for (param, ty) in decl.params.iter().zip(&sig.params) {
                    self.declare_binder(&param.binder, LocalKind::Parameter, ty.clone());
                }
                let result = self.block(body, Some(&sig.result));
                self.unify(&result, &sig.result);
                self.end();
            }
            (DefKind::Constant, Item::Constant(decl)) => {
                self.begin(id, &[]);
                let ty = self.expr(&decl.value, None);
                let value = self.constant_value(&decl.value);
                self.constants.insert(id, (ty, value));
                self.end();
            }
            (DefKind::Handler, Item::Handler(decl)) => {
                let Some(body) = &decl.body else { return };
                self.begin(id, &[]);
                let sig = self.sigs[&id].clone();
                for (param, ty) in decl.params.iter().zip(&sig.params) {
                    self.declare_binder(&param.binder, LocalKind::Parameter, ty.clone());
                }
                for setup in &body.setup {
                    let ty = match &setup.value {
                        Body::Expr(e) => self.expr(e, None),
                        Body::Block(b) => self.block(b, None),
                    };
                    self.pattern(&setup.pattern, &ty, LocalKind::HandlerSetup);
                }
                let effect = self.top[&decl.capability.text];
                for operation in &body.operations {
                    let op_def = self.resolved.members[&(effect, operation.name.text.clone())];
                    self.operation_impls.insert(operation.name.id, op_def);
                    let sig = self.sigs[&op_def].clone();
                    let args: Vec<T> = (0..sig.type_params).map(|i| T::Param(op_def, i)).collect();
                    let _ = args;
                    self.scopes.push(HashMap::new());
                    for (binder, ty) in operation.params.iter().zip(&sig.params) {
                        self.declare_binder(binder, LocalKind::OperationParameter, ty.clone());
                    }
                    let result = self.block(&operation.body, Some(&sig.result));
                    self.unify(&result, &sig.result);
                    self.scopes.pop();
                }
                if let Some(cleanup) = &body.cleanup {
                    self.block(cleanup, None);
                }
                self.end();
            }
            (DefKind::HandlerGroup, Item::HandlerGroup(decl)) => {
                self.begin(id, &[]);
                let sig = self.sigs[&id].clone();
                for (param, ty) in decl.params.iter().zip(&sig.params) {
                    self.declare_binder(&param.binder, LocalKind::Parameter, ty.clone());
                }
                for line in &decl.installs {
                    self.with_clause(line);
                }
                self.end();
            }
            _ => {}
        }
    }

    fn begin(&mut self, owner: DefId, type_params: &[tero_ast::Name]) {
        self.owner = owner;
        self.scope_params(owner, type_params);
        self.scopes = vec![HashMap::new()];
    }

    fn end(&mut self) {
        self.scopes.clear();
    }

    fn constant_value(&self, e: &Expr) -> Value {
        match &e.kind {
            ExprKind::Literal(AstLiteral::Int { magnitude }) => Value::Int(*magnitude as i64),
            ExprKind::Literal(AstLiteral::Bool(b)) => Value::Bool(*b),
            ExprKind::Literal(AstLiteral::String(text)) => {
                let mut s = String::new();
                for part in &text.parts {
                    if let tero_ast::TextPart::Text(t) = part {
                        s.push_str(t);
                    }
                }
                Value::String(s)
            }
            ExprKind::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| match item {
                        ArrayItem::Item(e) => self.constant_value(e),
                        ArrayItem::Spread { .. } => panic!("fixture constants do not spread"),
                    })
                    .collect(),
            ),
            _ => panic!("fixture constants are literals"),
        }
    }

    fn declare_local(&mut self, name: &tero_ast::Name, kind: LocalKind, ty: T) -> LocalId {
        let id = LocalId(self.resolved.locals.len() as u32);
        self.resolved.locals.push(LocalInfo {
            id,
            name: name.text.clone(),
            kind,
            owner: self.owner,
            span: name.span,
        });
        self.resolved.binders.insert(name.id, id);
        self.scopes
            .last_mut()
            .expect("a scope")
            .insert(name.text.clone(), id);
        self.local_types.insert(id, ty);
        id
    }

    fn declare_binder(&mut self, binder: &Binder, kind: LocalKind, ty: T) {
        if let Binder::Name(name) = binder {
            self.declare_local(name, kind, ty);
        }
    }

    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn block(&mut self, block: &tero_ast::Block, expected: Option<&T>) -> T {
        self.scopes.push(HashMap::new());
        let unit = self.named("Unit");
        let mut result = unit;
        for statement in &block.statements {
            match statement {
                Stmt::Let(binding) => {
                    let ty = match &binding.value {
                        Body::Expr(e) => self.expr(e, None),
                        Body::Block(b) => self.block(b, None),
                    };
                    if !matches!(
                        binding.pattern.kind,
                        PatternKind::Bind(_) | PatternKind::Wildcard
                    ) {
                        self.plan_sites.push(binding.pattern.id);
                    }
                    self.pattern(&binding.pattern, &ty, LocalKind::Let);
                }
                Stmt::With(clause) => {
                    self.with_clause(clause);
                }
                Stmt::Return { value, .. } => {
                    result = self.expr(value, expected);
                }
                Stmt::Fail { value, .. } => {
                    let ty = self.expr(value, None);
                    if let Some(collector) = self.collectors.last_mut() {
                        collector.push(ty);
                    }
                    result = self.named("Never");
                }
                Stmt::Expr(e) => {
                    self.expr(e, None);
                }
            }
        }
        self.scopes.pop();
        result
    }

    fn with_clause(&mut self, clause: &WithClause) {
        match &clause.call {
            HandlerCall::Handler { name, args } => {
                let def = self.top[&name.text];
                self.resolved.names.insert(name.id, Res::Def(def));
                let sig = self.sigs[&def].clone();
                for (arg, ty) in args.iter().zip(&sig.params) {
                    let actual = self.expr(arg, Some(ty));
                    self.unify(&actual, ty);
                }
                let item = &self.program.files
                    [self.resolved.defs[def.0 as usize].item.file_index as usize]
                    .items[self.resolved.defs[def.0 as usize].item.item_index as usize];
                let (source, provides) = match item {
                    Item::Handler(decl) => {
                        let effect = self.top[&decl.capability.text];
                        let tag = clause
                            .for_capability
                            .as_ref()
                            .and_then(|c| c.tag.as_ref())
                            .map(|t| self.top[&t.text]);
                        (
                            WithSource::Handler(def),
                            vec![CapRef {
                                capability: effect,
                                tag,
                            }],
                        )
                    }
                    Item::HandlerGroup(decl) => {
                        let mut provides = Vec::new();
                        for line in &decl.installs {
                            if let HandlerCall::Handler { name, .. } = &line.call {
                                let handler = self.top[&name.text];
                                let handler_item = &self.program.files[self.resolved.defs
                                    [handler.0 as usize]
                                    .item
                                    .file_index
                                    as usize]
                                    .items[self.resolved.defs
                                    [handler.0 as usize]
                                    .item
                                    .item_index
                                    as usize];
                                if let Item::Handler(h) = handler_item {
                                    provides.push(CapRef {
                                        capability: self.top[&h.capability.text],
                                        tag: None,
                                    });
                                }
                            }
                        }
                        (WithSource::HandlerGroup(def), provides)
                    }
                    _ => panic!("a with of something that is not a handler"),
                };
                if clause.marked_try
                    && let Some(collector) = self.collectors.last_mut()
                {
                    collector.extend(sig.fails.clone());
                }
                self.withs
                    .insert(clause.id, (source, provides, sig.fails.clone()));
            }
            HandlerCall::MachineRun { .. } => panic!("machines are not in the fixture"),
        }
    }

    fn pattern(&mut self, pattern: &Pattern, ty: &T, kind: LocalKind) {
        self.pattern_types.insert(pattern.id, ty.clone());
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Range { .. } => {}
            PatternKind::Bind(name) => {
                self.declare_local(name, kind, ty.clone());
            }
            PatternKind::Literal { .. } => {}
            PatternKind::Variant {
                type_name,
                variant,
                fields,
            } => {
                let parent = self.top[&type_name.text];
                self.resolved.names.insert(type_name.id, Res::Def(parent));
                let variant_def = self.resolved.members[&(parent, variant.text.clone())];
                self.resolved
                    .names
                    .insert(variant.id, Res::Def(variant_def));
                let (count, shape) = self.shapes[&parent].clone();
                let args: Vec<T> = (0..count).map(|_| self.new_var()).collect();
                let whole = T::Named(parent, args.clone());
                self.unify(ty, &whole);
                let TypeShape::Sum(variants) = shape else {
                    panic!("a variant of a non-sum")
                };
                let (_, _, declared) = variants
                    .iter()
                    .find(|(d, _, _)| *d == variant_def)
                    .expect("a variant")
                    .clone();
                if let (Some(patterns), Some(declared)) = (fields, declared) {
                    self.field_patterns(patterns, &declared, parent, parent, &args, kind);
                }
            }
            PatternKind::Record { type_name, fields } => {
                let def = self.top[&type_name.text];
                self.resolved.names.insert(type_name.id, Res::Def(def));
                let (count, shape) = self.shapes[&def].clone();
                let args: Vec<T> = (0..count).map(|_| self.new_var()).collect();
                self.unify(ty, &T::Named(def, args.clone()));
                let TypeShape::Record(declared) = shape else {
                    panic!("a record pattern of a non-record")
                };
                self.field_patterns(fields, &declared, def, def, &args, kind);
            }
            PatternKind::Array { items, rest } => {
                let item = self.new_var();
                let def = self.top["Array"];
                self.unify(ty, &T::Named(def, vec![item.clone()]));
                for p in items {
                    self.pattern(p, &item, kind);
                }
                if let Some(name) = rest {
                    self.declare_local(name, kind, ty.clone());
                }
            }
            PatternKind::Template(template) => {
                let string = self.named("String");
                for part in &template.parts {
                    if let tero_ast::TemplatePart::Placeholder(name) = part {
                        self.declare_local(name, kind, string.clone());
                    }
                }
            }
            PatternKind::Type(name) => {
                let def = self.top[&name.text];
                self.resolved.names.insert(name.id, Res::Def(def));
            }
            PatternKind::Or(alternatives) => {
                for p in alternatives {
                    self.pattern(p, ty, kind);
                }
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, ty, kind);
                self.declare_local(name, kind, ty.clone());
            }
        }
    }

    fn field_patterns(
        &mut self,
        patterns: &FieldPatterns,
        declared: &[(String, T)],
        owner: DefId,
        type_def: DefId,
        args: &[T],
        kind: LocalKind,
    ) {
        for field in &patterns.fields {
            let index = declared
                .iter()
                .position(|(n, _)| *n == field.name.text)
                .expect("a field");
            self.fields.insert(
                field.name.id,
                FieldRef {
                    owner,
                    index: index as u32,
                },
            );
            let field_type = self.subst(&declared[index].1, type_def, args);
            match &field.pattern {
                Some(p) => self.pattern(p, &field_type, kind),
                None => {
                    self.declare_local(&field.name, kind, field_type);
                }
            }
        }
    }

    fn instantiate(&mut self, owner: DefId, count: u32, explicit: &[T]) -> Vec<T> {
        let _ = owner;
        (0..count)
            .map(|i| {
                explicit
                    .get(i as usize)
                    .cloned()
                    .unwrap_or_else(|| self.new_var())
            })
            .collect()
    }

    fn note_uses(&mut self, caps: impl IntoIterator<Item = CapRef>) {
        if let Some(top) = self.uses.last_mut() {
            top.extend(caps);
        }
    }

    fn expr(&mut self, e: &Expr, expected: Option<&T>) -> T {
        let ty = self.expr_inner(e, expected);
        self.expr_types.insert(e.id, ty.clone());
        ty
    }

    fn literal(&mut self, literal: &AstLiteral) -> T {
        let name = match literal {
            AstLiteral::Int { .. } => "Int",
            AstLiteral::Float(_) => "Float",
            AstLiteral::Decimal(_) => "Decimal",
            AstLiteral::String(_) => "String",
            AstLiteral::Bool(_) => "Bool",
            AstLiteral::Unit => "Unit",
            AstLiteral::Time(value) => match value {
                tero_base::TimeValue::Instant { .. } => "Instant",
                tero_base::TimeValue::Date(_) => "Date",
                tero_base::TimeValue::Duration(_) => "Duration",
                _ => "Time",
            },
        };
        self.named(name)
    }

    fn expr_inner(&mut self, e: &Expr, expected: Option<&T>) -> T {
        match &e.kind {
            ExprKind::Literal(literal) => {
                if let AstLiteral::String(text) = literal {
                    for part in &text.parts {
                        if let tero_ast::TextPart::Interpolation { root, fields, .. } = part {
                            let local = self
                                .lookup_local(&root.text)
                                .unwrap_or_else(|| panic!("interpolated {}", root.text));
                            self.resolved.names.insert(root.id, Res::Local(local));
                            let mut ty = self.local_types[&local].clone();
                            for field in fields {
                                ty = self.field_type(&ty, field);
                            }
                        }
                    }
                }
                self.literal(literal)
            }
            ExprKind::Name(name) => {
                if let Some(local) = self.lookup_local(&name.text) {
                    self.resolved.names.insert(name.id, Res::Local(local));
                    return self.local_types[&local].clone();
                }
                let def = *self
                    .top
                    .get(&name.text)
                    .unwrap_or_else(|| panic!("unknown name {}", name.text));
                self.resolved.names.insert(name.id, Res::Def(def));
                self.check_def(def);
                self.constants[&def].0.clone()
            }
            ExprKind::Placeholder => self.pipe.last().cloned().expect("a pipe value"),
            ExprKind::Paren(inner) => self.expr(inner, expected),
            ExprKind::Unary { op, operand } => {
                let ty = self.expr(operand, None);
                match op {
                    tero_ast::UnaryOp::Not => self.named("Bool"),
                    tero_ast::UnaryOp::Negate => ty,
                }
            }
            ExprKind::Binary {
                op, left, right, ..
            } => {
                use tero_ast::BinaryOp::*;
                let l = self.expr(left, None);
                match op {
                    And | Or => {
                        self.expr(right, None);
                        self.named("Bool")
                    }
                    Divide => {
                        let nonzero = self.top["NonZero"];
                        let r = self.expr(right, None);
                        self.expr_types
                            .insert(right.id, T::Named(nonzero, vec![r.clone()]));
                        self.unify(&r, &l);
                        l
                    }
                    Add | Subtract | Multiply => {
                        let r = self.expr(right, None);
                        self.unify(&l, &r);
                        l
                    }
                    _ => {
                        let r = self.expr(right, None);
                        self.unify(&l, &r);
                        self.named("Bool")
                    }
                }
            }
            ExprKind::Pipe { head, steps } => {
                let mut current = self.expr(head, None);
                for step in steps {
                    self.pipe.push(current);
                    current = self.expr(step, None);
                    self.pipe.pop();
                }
                current
            }
            ExprKind::Call(call) => self.call(e, call, expected),
            ExprKind::Field { base, field } => {
                let base_type = self.expr(base, None);
                self.field_type(&base_type, field)
            }
            ExprKind::Record {
                type_name, fields, ..
            } => {
                let def = self.top[&type_name.text];
                self.resolved.names.insert(type_name.id, Res::Def(def));
                let (count, shape) = self.shapes[&def].clone();
                let args = self.instantiate(def, count, &[]);
                let declared = match shape {
                    TypeShape::Record(declared) => declared,
                    TypeShape::Brand(inner) => vec![("value".to_string(), inner)],
                    _ => panic!("record value of a type that is not a record or brand"),
                };
                let whole = T::Named(def, args.clone());
                self.field_inits(fields, &declared, def, def, &args, &whole);
                whole
            }
            ExprKind::Variant {
                type_name,
                variant,
                fields,
                ..
            } => {
                let parent = self.top[&type_name.text];
                self.resolved.names.insert(type_name.id, Res::Def(parent));
                let variant_def = self.resolved.members[&(parent, variant.text.clone())];
                self.resolved
                    .names
                    .insert(variant.id, Res::Def(variant_def));
                let (count, shape) = self.shapes[&parent].clone();
                let args = self.instantiate(parent, count, &[]);
                let whole = T::Named(parent, args.clone());
                if let Some(expected) = expected {
                    let hint = self.resolve_shallow(expected);
                    if matches!(hint, T::Named(d, _) if d == parent) {
                        self.unify(&whole, &hint);
                    }
                }
                let TypeShape::Sum(variants) = shape else {
                    panic!("variant value of a non-sum")
                };
                let (_, _, declared) = variants
                    .iter()
                    .find(|(d, _, _)| *d == variant_def)
                    .expect("variant")
                    .clone();
                if let (Some(inits), Some(declared)) = (fields, declared) {
                    self.field_inits(inits, &declared, parent, parent, &args, &whole);
                }
                whole
            }
            ExprKind::Array(items) => {
                let item = self.new_var();
                let array = self.top["Array"];
                let whole = T::Named(array, vec![item.clone()]);
                if let Some(expected) = expected {
                    self.unify(&whole, expected);
                }
                for entry in items {
                    match entry {
                        ArrayItem::Item(v) => {
                            let t = self.expr(v, Some(&item));
                            self.unify(&t, &item);
                        }
                        ArrayItem::Spread { value, .. } => {
                            let t = self.expr(value, Some(&whole));
                            self.unify(&t, &whole);
                        }
                    }
                }
                whole
            }
            ExprKind::Map(entries) => {
                let (k, v) = (self.new_var(), self.new_var());
                for entry in entries {
                    let kt = self.expr(&entry.key, None);
                    self.unify(&kt, &k);
                    let vt = self.expr(&entry.value, None);
                    self.unify(&vt, &v);
                }
                T::Named(self.top["Map"], vec![k, v])
            }
            ExprKind::Set(items) => {
                let item = self.new_var();
                for entry in items {
                    let t = self.expr(entry, None);
                    self.unify(&t, &item);
                }
                T::Named(self.top["Set"], vec![item])
            }
            ExprKind::Function { params, body } => {
                let hint = expected.map(|t| self.resolve_shallow(t));
                let (param_types, result): (Vec<T>, T) = match hint {
                    Some(T::Fn(p, r)) if p.len() == params.len() => (p, *r),
                    _ => (
                        (0..params.len()).map(|_| self.new_var()).collect(),
                        self.new_var(),
                    ),
                };
                self.scopes.push(HashMap::new());
                for (binder, ty) in params.iter().zip(&param_types) {
                    self.declare_binder(binder, LocalKind::FunctionValueParameter, ty.clone());
                }
                self.uses.push(BTreeSet::new());
                let saved = std::mem::take(&mut self.collectors);
                let body_type = match body {
                    Body::Expr(inner) => self.expr(inner, Some(&result)),
                    Body::Block(block) => self.block(block, Some(&result)),
                };
                self.collectors = saved;
                self.unify(&body_type, &result);
                let used = self.uses.pop().expect("uses");
                self.note_uses(used.iter().copied());
                self.function_values.insert(e.id, used);
                self.scopes.pop();
                T::Fn(param_types, Box::new(result))
            }
            ExprKind::Match(m) => {
                self.plan_sites.push(e.id);
                let mut scrutinee_types = Vec::new();
                for scrutinee in &m.scrutinees {
                    scrutinee_types.push(self.expr(scrutinee, None));
                }
                let result = expected.cloned().unwrap_or_else(|| self.new_var());
                for arm in &m.arms {
                    self.scopes.push(HashMap::new());
                    for (pattern, ty) in arm.patterns.iter().zip(&scrutinee_types) {
                        self.pattern(pattern, ty, LocalKind::PatternBinding);
                    }
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, None);
                    }
                    let arm_type = match &arm.body {
                        Body::Expr(v) => self.expr(v, Some(&result)),
                        Body::Block(b) => self.block(b, Some(&result)),
                    };
                    self.unify(&arm_type, &result);
                    self.scopes.pop();
                }
                result
            }
            ExprKind::With { clause, body } => {
                self.with_clause(clause);
                self.block(body, expected)
            }
            ExprKind::Fail(inner) => {
                let ty = self.expr(inner, None);
                if let Some(collector) = self.collectors.last_mut() {
                    collector.push(ty);
                }
                self.named("Never")
            }
            ExprKind::Try { call, otherwise } => {
                let ty = self.expr(call, expected);
                let fails = match &call.kind {
                    ExprKind::Call(_) => self.calls[&call.id].fails.clone(),
                    ExprKind::Catch { .. } => self.catches[&call.id].rest.clone(),
                    _ => Vec::new(),
                };
                if let Some(otherwise) = otherwise {
                    let error = fails.first().cloned().unwrap_or_else(|| self.new_var());
                    let hint = T::Fn(vec![error], Box::new(self.new_var()));
                    let mapper = self.expr(otherwise, Some(&hint));
                    if let T::Fn(_, result) = self.resolve_shallow(&mapper)
                        && let Some(collector) = self.collectors.last_mut()
                    {
                        collector.push(*result);
                    }
                } else if let Some(collector) = self.collectors.last_mut() {
                    collector.extend(fails);
                }
                ty
            }
            ExprKind::Catch { failures, call } => {
                let ok = self.expr(call, None);
                let all = self.calls[&call.id].fails.clone();
                let handled: Vec<T> = if failures.is_empty() {
                    all.clone()
                } else {
                    failures.iter().map(|f| self.type_expr(f)).collect()
                };
                let rest: Vec<T> = all
                    .iter()
                    .filter(|f| !handled.contains(f))
                    .cloned()
                    .collect();
                self.catches.insert(
                    e.id,
                    PendingCatch {
                        handled: handled.clone(),
                        rest,
                        ok: ok.clone(),
                    },
                );
                self.result_of(&ok, &handled)
            }
            ExprKind::CatchBlock(block) => {
                self.collectors.push(Vec::new());
                let ok = self.block(block, None);
                let handled = self.collectors.pop().expect("collector");
                let mut unique: Vec<T> = Vec::new();
                for failure in handled {
                    if !unique.contains(&failure) {
                        unique.push(failure);
                    }
                }
                self.catches.insert(
                    e.id,
                    PendingCatch {
                        handled: unique.clone(),
                        rest: Vec::new(),
                        ok: ok.clone(),
                    },
                );
                self.result_of(&ok, &unique)
            }
            ExprKind::Transition(_) | ExprKind::Reject(_) => {
                panic!("machines are not in the fixture")
            }
        }
    }

    fn result_of(&mut self, ok: &T, handled: &[T]) -> T {
        let error = if handled.len() == 1 {
            handled[0].clone()
        } else {
            T::Union(handled.to_vec())
        };
        T::Named(self.top["Result"], vec![ok.clone(), error])
    }

    fn field_inits(
        &mut self,
        inits: &[FieldInit],
        declared: &[(String, T)],
        owner: DefId,
        type_def: DefId,
        args: &[T],
        whole: &T,
    ) {
        for init in inits {
            match init {
                FieldInit::Spread { value, .. } => {
                    let t = self.expr(value, Some(whole));
                    self.unify(&t, whole);
                }
                FieldInit::Field { name, value } => {
                    let index = declared
                        .iter()
                        .position(|(n, _)| *n == name.text)
                        .expect("a field");
                    self.fields.insert(
                        name.id,
                        FieldRef {
                            owner,
                            index: index as u32,
                        },
                    );
                    let field_type = self.subst(&declared[index].1, type_def, args);
                    let actual = match value {
                        Some(v) => self.expr(v, Some(&field_type)),
                        None => {
                            let local = self.lookup_local(&name.text).expect("a shorthand local");
                            self.resolved.names.insert(name.id, Res::Local(local));
                            self.local_types[&local].clone()
                        }
                    };
                    self.unify(&actual, &field_type);
                }
            }
        }
    }

    fn field_type(&mut self, base: &T, field: &tero_ast::Name) -> T {
        let base = self.resolve_shallow(base);
        let T::Named(def, args) = base else {
            panic!("a field of a non-record type {base:?}")
        };
        let (_, shape) = self.shapes[&def].clone();
        match shape {
            TypeShape::Brand(inner) => {
                self.fields.insert(
                    field.id,
                    FieldRef {
                        owner: def,
                        index: 0,
                    },
                );
                inner
            }
            TypeShape::Record(declared) => {
                let index = declared
                    .iter()
                    .position(|(n, _)| *n == field.text)
                    .unwrap_or_else(|| panic!("no field {}", field.text));
                self.fields.insert(
                    field.id,
                    FieldRef {
                        owner: def,
                        index: index as u32,
                    },
                );
                self.subst(&declared[index].1, def, &args)
            }
            _ => panic!("a field of a type that is neither a record nor a brand"),
        }
    }

    fn call(&mut self, e: &Expr, call: &tero_ast::Call, expected: Option<&T>) -> T {
        let explicit: Vec<T> = call.type_args.iter().map(|t| self.type_expr(t)).collect();
        let (target, def, sig, capability) = match &call.namespace {
            Some(namespace) => {
                let ns_def = *self
                    .top
                    .get(&namespace.name.text)
                    .unwrap_or_else(|| panic!("unknown namespace {}", namespace.name.text));
                self.resolved
                    .names
                    .insert(namespace.name.id, Res::Def(ns_def));
                let member = self.resolved.members[&(ns_def, call.name.text.clone())];
                self.resolved.names.insert(call.name.id, Res::Def(member));
                self.check_def(member);
                match self.resolved.defs[member.0 as usize].kind {
                    DefKind::Operation { .. } => {
                        let tag = namespace.type_args.first().map(|t| match &t.kind {
                            TypeExprKind::Named { name, .. } => self.top[&name.text],
                            _ => panic!("a tag is a type name"),
                        });
                        let cap = CapRef {
                            capability: ns_def,
                            tag,
                        };
                        (
                            CallTarget::Operation {
                                operation: member,
                                capability: cap,
                            },
                            Some(member),
                            self.sigs[&member].clone(),
                            Some(cap),
                        )
                    }
                    _ => (
                        CallTarget::Function(member),
                        Some(member),
                        self.sigs[&member].clone(),
                        None,
                    ),
                }
            }
            None => {
                if let Some(local) = self.lookup_local(&call.name.text) {
                    self.resolved.names.insert(call.name.id, Res::Local(local));
                    let T::Fn(params, result) =
                        self.resolve_shallow(&self.local_types[&local].clone())
                    else {
                        panic!("calling a local that is not a function value")
                    };
                    for (arg, param) in call.args.iter().zip(&params) {
                        let actual = self.expr(arg, Some(param));
                        self.unify(&actual, param);
                    }
                    self.calls.insert(
                        e.id,
                        PendingCall {
                            target: CallTarget::Value(local),
                            type_args: Vec::new(),
                            fails: Vec::new(),
                        },
                    );
                    return *result;
                }
                let def = *self
                    .top
                    .get(&call.name.text)
                    .unwrap_or_else(|| panic!("unknown function {}", call.name.text));
                self.resolved.names.insert(call.name.id, Res::Def(def));
                self.check_def(def);
                (
                    CallTarget::Function(def),
                    Some(def),
                    self.sigs[&def].clone(),
                    None,
                )
            }
        };
        let def = def.expect("a callee");
        let vars = self.instantiate(def, sig.type_params, &explicit);
        let params: Vec<T> = sig
            .params
            .iter()
            .map(|p| self.subst(p, def, &vars))
            .collect();
        let result = self.subst(&sig.result, def, &vars);
        let fails: Vec<T> = sig
            .fails
            .iter()
            .map(|f| self.subst(f, def, &vars))
            .collect();
        if let Some(expected) = expected {
            let hint = self.resolve_shallow(expected);
            if !matches!(hint, T::Var(_)) {
                self.unify(&result, &hint);
            }
        }
        let mut order: Vec<usize> = (0..call.args.len())
            .filter(|i| !matches!(call.args[*i].kind, ExprKind::Function { .. }))
            .collect();
        order.extend(
            (0..call.args.len())
                .filter(|i| matches!(call.args[*i].kind, ExprKind::Function { .. })),
        );
        for position in order {
            let hint = params[position].clone();
            let actual = self.expr(&call.args[position], Some(&hint));
            self.unify(&actual, &hint);
        }
        match capability {
            Some(cap) => self.note_uses([cap]),
            None => self.note_uses(sig.needs.iter().copied()),
        }
        self.calls.insert(
            e.id,
            PendingCall {
                target,
                type_args: vars,
                fails,
            },
        );
        result
    }

    fn convert(&self, table: &mut tero_types::TypeTable, t: &T) -> TyId {
        match self.zonk(t) {
            T::Named(def, args) => {
                let args = args.iter().map(|a| self.convert(table, a)).collect();
                table.intern(Ty::Named { def, args })
            }
            T::Fn(params, result) => {
                let params = params.iter().map(|a| self.convert(table, a)).collect();
                let result = self.convert(table, &result);
                table.intern(Ty::Function { params, result })
            }
            T::Param(owner, index) => table.intern(Ty::Param { owner, index }),
            T::Var(_) => panic!("an unresolved type variable in the fixture"),
            T::Union(members) => {
                let members: Vec<TyId> = members.iter().map(|a| self.convert(table, a)).collect();
                table.union(&members).expect("a valid union")
            }
        }
    }

    fn finish(self) -> (Resolved, TypedProgram, Vec<tero_ast::NodeId>) {
        let mut typed = TypedProgram::default();
        let table = &mut typed.types;
        let mut expr_types = HashMap::new();
        for (id, t) in &self.expr_types {
            expr_types.insert(*id, self.convert(table, t));
        }
        let mut pattern_types = HashMap::new();
        for (id, t) in &self.pattern_types {
            pattern_types.insert(*id, self.convert(table, t));
        }
        let mut local_types = HashMap::new();
        for (id, t) in &self.local_types {
            local_types.insert(*id, self.convert(table, t));
        }
        let mut calls = HashMap::new();
        for (id, pending) in &self.calls {
            calls.insert(
                *id,
                CallInfo {
                    target: pending.target,
                    type_args: pending
                        .type_args
                        .iter()
                        .map(|t| self.convert(table, t))
                        .collect(),
                    fails: pending
                        .fails
                        .iter()
                        .map(|t| self.convert(table, t))
                        .collect(),
                    implicit_needs: Vec::new(),
                },
            );
        }
        let mut withs = HashMap::new();
        for (id, (source, provides, fails)) in &self.withs {
            withs.insert(
                *id,
                WithInfo {
                    source: *source,
                    provides: provides.clone(),
                    setup_fails: fails.iter().map(|t| self.convert(table, t)).collect(),
                },
            );
        }
        let mut catches = HashMap::new();
        for (id, pending) in &self.catches {
            let handled: Vec<TyId> = pending
                .handled
                .iter()
                .map(|t| self.convert(table, t))
                .collect();
            let rest: Vec<TyId> = pending
                .rest
                .iter()
                .map(|t| self.convert(table, t))
                .collect();
            let error = if handled.len() == 1 {
                handled[0]
            } else {
                table.union(&handled).expect("a union")
            };
            let ok = self.convert(table, &pending.ok);
            let result_def = self.top["Result"];
            let result = table.intern(Ty::Named {
                def: result_def,
                args: vec![ok, error],
            });
            catches.insert(
                *id,
                CatchInfo {
                    handled,
                    rest,
                    error,
                    result,
                },
            );
        }
        let mut signatures = HashMap::new();
        for (id, sig) in &self.sigs {
            signatures.insert(
                *id,
                FnSig {
                    type_params: sig.type_params,
                    params: sig.params.iter().map(|t| self.convert(table, t)).collect(),
                    result: self.convert(table, &sig.result),
                    needs: sig.needs.clone(),
                    fails: sig.fails.iter().map(|t| self.convert(table, t)).collect(),
                },
            );
        }
        let mut type_defs = HashMap::new();
        for (id, (params, shape)) in &self.shapes {
            let kind = match shape {
                TypeShape::Intrinsic => TypeDefKind::Intrinsic,
                TypeShape::Brand(inner) => TypeDefKind::Brand(self.convert(table, inner)),
                TypeShape::Record(fields) => TypeDefKind::Record(
                    fields
                        .iter()
                        .map(|(name, t)| FieldInfo {
                            name: name.clone(),
                            ty: self.convert(table, t),
                        })
                        .collect(),
                ),
                TypeShape::Sum(variants) => TypeDefKind::Sum(
                    variants
                        .iter()
                        .map(|(def, name, fields)| VariantInfo {
                            def: *def,
                            name: name.clone(),
                            fields: fields.as_ref().map(|fields| {
                                fields
                                    .iter()
                                    .map(|(n, t)| FieldInfo {
                                        name: n.clone(),
                                        ty: self.convert(table, t),
                                    })
                                    .collect()
                            }),
                        })
                        .collect(),
                ),
            };
            type_defs.insert(
                *id,
                TypeDefInfo {
                    params: *params,
                    opaque: false,
                    kind,
                },
            );
        }
        let mut constants = HashMap::new();
        let mut constant_types = HashMap::new();
        for (id, (t, value)) in &self.constants {
            constants.insert(*id, value.clone());
            constant_types.insert(*id, self.convert(table, t));
        }
        let mut function_values = HashMap::new();
        for (id, uses) in &self.function_values {
            function_values.insert(
                *id,
                tero_types::BodyFacts {
                    uses: uses.clone(),
                    fails: BTreeSet::new(),
                },
            );
        }
        typed.expr_types = expr_types;
        typed.pattern_types = pattern_types;
        typed.local_types = local_types;
        typed.fields = self.fields.clone();
        typed.calls = calls;
        typed.withs = withs;
        typed.catches = catches;
        typed.operation_impls = self.operation_impls.clone();
        typed.signatures = signatures;
        typed.type_defs = type_defs;
        typed.constants = constants;
        typed.constant_types = constant_types;
        typed.function_values = function_values;
        let sites = self.plan_sites.clone();
        (self.resolved, typed, sites)
    }
}
