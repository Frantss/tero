#![allow(dead_code)]

use std::collections::HashSet;
use std::path::Path;

use tero_ast::visit::{Visit, walk_file};
use tero_ast::{Expr, ExprKind, NodeIdGen, PatternKind, Stmt};
use tero_base::{BuildMode, Code, Diagnostics, Origin, SourceMap, VirtualProject};
use tero_lower::{LowerError, LowerInput};
use tero_project::ProjectGraph;
use tero_resolve::{DefId, LocalId, Resolved};
#[allow(unused_imports)]
pub use tero_types::{Binding, Constructor, Decision, DecisionPlan, Place, Projection, Test};
use tero_types::{Ty, TyId, TypedProgram};

pub const HOST: &str = "from \"@tero/host\" import { Console, native_console };\n";

pub struct Fixture {
    pub sources: SourceMap,
    pub program: tero_ast::Program,
    pub graph: ProjectGraph,
    pub resolved: Resolved,
    pub typed: TypedProgram,
    pub diagnostics: Vec<tero_base::Diagnostic>,
    pub plan_sites: Vec<tero_ast::NodeId>,
}

struct Sites<'a> {
    sources: &'a SourceMap,
    found: Vec<tero_ast::NodeId>,
}

impl Visit for Sites<'_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Let(binding) = stmt
            && !matches!(
                binding.pattern.kind,
                PatternKind::Bind(_) | PatternKind::Wildcard
            )
        {
            self.found.push(binding.pattern.id);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if matches!(expr.kind, ExprKind::Match(_)) {
            self.found.push(expr.id);
        }
    }
}

pub fn programs_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs")
}

pub fn read_program(name: &str) -> VirtualProject {
    let root = programs_root().join(name);
    let mut project = VirtualProject::new();
    fn read_tree(root: &Path, folder: &Path, project: &mut VirtualProject) {
        for entry in std::fs::read_dir(folder).expect("folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                read_tree(root, &path, project);
            } else if path.extension().is_some_and(|e| e == "tero") {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                project.insert(&relative, &std::fs::read_to_string(&path).expect("source"));
            }
        }
    }
    read_tree(&root, &root, &mut project);
    project
}

pub fn fixture(source: &str) -> Fixture {
    let mut project = read_program("hello");
    project.insert("app/main.tero", source);
    from_project(&project)
}

pub fn from_project(project: &VirtualProject) -> Fixture {
    let sources = tero_driver::sources_for(project, BuildMode::Program);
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
    let program = tero_ast::Program { files };
    let graph = tero_project::build_graph(&sources, &program, &mut diagnostics);
    let resolved = tero_resolve::resolve(&sources, &program, &graph, &mut diagnostics);
    let input = tero_check::CheckInput {
        sources: &sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode: BuildMode::Program,
    };
    let typed = tero_check::check(&input, &mut diagnostics);
    let diagnostics: Vec<_> = diagnostics.into_vec();
    let real: Vec<String> = diagnostics
        .iter()
        .filter(|d| match d.code {
            Code::NotImplemented(pass) => {
                !matches!(pass, tero_base::Pass::Matching | tero_base::Pass::Constants)
            }
            Code::Rule(rule) => !rule.as_str().starts_with("names.unused."),
            _ => true,
        })
        .map(|d| d.render(&sources))
        .collect();
    assert!(
        real.is_empty(),
        "the real front end reports:\n{}",
        real.join("\n")
    );
    let mut sites = Sites {
        sources: &sources,
        found: Vec::new(),
    };
    for file in &program.files {
        if sources.get(file.file).origin == Origin::User {
            walk_file(&mut sites, file);
        }
    }
    let plan_sites = sites.found;
    let _ = sites.sources;
    Fixture {
        sources,
        program,
        graph,
        resolved,
        typed,
        diagnostics,
        plan_sites,
    }
}

impl Fixture {
    pub fn lower(&self) -> Result<tero_core::Program, LowerError> {
        tero_lower::lower_to_core(&LowerInput {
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
        let user: HashSet<_> = self
            .sources
            .files()
            .iter()
            .filter(|f| f.origin == Origin::User)
            .map(|f| f.id)
            .collect();
        self.resolved
            .defs
            .iter()
            .filter(|d| d.namespace.is_none() && d.name == name)
            .find(|d| user.contains(&d.file))
            .or_else(|| {
                self.resolved
                    .defs
                    .iter()
                    .find(|d| d.namespace.is_none() && d.name == name)
            })
            .map(|d| d.id)
            .unwrap_or_else(|| panic!("no definition named {name}"))
    }

    pub fn ty_of(&mut self, name: &str, args: &[TyId]) -> TyId {
        let def = self.def_named(name);
        self.typed.types.intern(Ty::Named {
            def,
            args: args.to_vec(),
        })
    }

    pub fn param_ty(&mut self, owner: &str, index: u32) -> TyId {
        let owner = self.def_named(owner);
        self.typed.types.intern(Ty::Param { owner, index })
    }

    pub fn local_named(&self, name: &str) -> LocalId {
        self.resolved
            .locals
            .iter()
            .find(|l| l.name == name && self.sources.get(l.span.file).origin == Origin::User)
            .map(|l| l.id)
            .unwrap_or_else(|| panic!("no local named {name}"))
    }
}

pub fn lower_fixture(fixture: &Fixture) -> tero_core::Program {
    match fixture.lower() {
        Ok(program) => program,
        Err(error) => panic!("lowering failed: {}", error.message),
    }
}

pub fn lowered(source: &str) -> tero_core::Program {
    lower_fixture(&fixture(source))
}

pub fn snapshot(name: &str, program: &tero_core::Program) {
    snapshot_at(
        &format!("{}/snapshots/{name}.core", env!("CARGO_MANIFEST_DIR")),
        program,
    );
}

pub fn snapshot_at(path: &str, program: &tero_core::Program) {
    tero_core::validate(program).expect("a valid program");
    let actual = tero_core::print_program(program);
    if std::env::var("UPDATE_SNAPSHOTS").is_ok() {
        if let Some(parent) = Path::new(path).parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path)
        .unwrap_or_else(|_| panic!("missing snapshot {path}; run with UPDATE_SNAPSHOTS=1"));
    assert_eq!(
        actual, expected,
        "\nsnapshot {path} differs; actual:\n{actual}"
    );
}

pub fn place(scrutinee: u32, path: Vec<Projection>) -> Place {
    Place { scrutinee, path }
}

pub fn arm(index: u32) -> Decision {
    Decision::Arm {
        arm: index,
        bindings: vec![],
        guarded: false,
        otherwise: None,
    }
}

pub fn arm_with(index: u32, bindings: Vec<Binding>) -> Decision {
    Decision::Arm {
        arm: index,
        bindings,
        guarded: false,
        otherwise: None,
    }
}

pub fn bind(fixture: &Fixture, name: &str, place: Place) -> Binding {
    Binding {
        local: fixture.local_named(name),
        place,
    }
}

pub fn plan(
    fixture: &mut Fixture,
    site: usize,
    scrutinees: &[(&str, &[&str])],
    arms: u32,
    tree: Decision,
) {
    let mut types = Vec::new();
    for (name, args) in scrutinees {
        let mut lowered_args = Vec::new();
        for arg in *args {
            lowered_args.push(fixture.ty_of(arg, &[]));
        }
        types.push(fixture.ty_of(name, &lowered_args));
    }
    fixture.set_plan(
        site,
        DecisionPlan {
            scrutinees: types,
            arms,
            templates: vec![],
            tree,
        },
    );
}

pub fn single_plan(fixture: &mut Fixture, site: usize, scrutinee: &str, arms: u32, tree: Decision) {
    plan(fixture, site, &[(scrutinee, &[])], arms, tree);
}

pub fn switch(
    place: Place,
    cases: Vec<(Constructor, Decision)>,
    default: Option<Decision>,
) -> Decision {
    Decision::Switch {
        place,
        cases,
        default: default.map(Box::new),
    }
}

pub fn assert_core(program: &tero_core::Program, expected: &str) {
    let actual = tero_core::print_program(program);
    assert_eq!(actual, expected, "\nactual:\n{actual}");
    tero_core::validate(program).expect("a valid program");
}
