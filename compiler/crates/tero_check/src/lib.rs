mod capabilities;
mod collect;
mod constants;
mod entry;
mod failures;
mod infer;
mod machines;
mod matching;
mod tasks;
mod tests;
mod whole_program;
mod work;

#[cfg(any(test, feature = "test-support"))]
pub use work::counters as work_counters;

use tero_ast::visit::{Visit, walk_file};
use tero_ast::{Expr, ExprKind, Item, PatternKind, Program, Stmt};
use tero_base::{BuildMode, Diagnostic, Diagnostics, FileId, Origin, Pass, Roots, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub use failures::catch_result;

pub struct CheckInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
    pub mode: BuildMode,
    pub roots: Roots,
}

impl CheckInput<'_> {
    pub fn anchor(&self) -> Span {
        Span::start_of(self.sources.project_file().id)
    }

    pub fn is_user_file(&self, file: FileId) -> bool {
        self.sources.get(file).origin == Origin::User
    }

    fn not_implemented(&self, pass: Pass, diagnostics: &mut Diagnostics) {
        diagnostics.push(Diagnostic::not_implemented(pass, self.anchor()));
    }

    fn user_program_has(&self, mut wanted: impl FnMut(Construct) -> bool) -> bool {
        let mut finder = ConstructFinder {
            wanted: &mut wanted,
            found: false,
        };
        for file in self
            .program
            .files
            .iter()
            .filter(|file| self.is_user_file(file.file))
        {
            walk_file(&mut finder, file);
        }
        finder.found
    }
}

#[derive(Clone, Copy, Debug)]
enum Construct<'a> {
    Item(&'a Item),
    Expr(&'a Expr),
    RefutableLet,
}

struct ConstructFinder<'w, W: FnMut(Construct) -> bool> {
    wanted: &'w mut W,
    found: bool,
}

impl<W: FnMut(Construct) -> bool> Visit for ConstructFinder<'_, W> {
    fn item(&mut self, item: &Item) {
        self.found |= (self.wanted)(Construct::Item(item));
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Let(binding) = stmt
            && !matches!(
                binding.pattern.kind,
                PatternKind::Bind(_) | PatternKind::Wildcard
            )
        {
            self.found |= (self.wanted)(Construct::RefutableLet);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        self.found |= (self.wanted)(Construct::Expr(expr));
    }
}

fn is_match(construct: Construct) -> bool {
    matches!(construct, Construct::RefutableLet)
        || matches!(
            construct,
            Construct::Expr(Expr {
                kind: ExprKind::Match(_),
                ..
            })
        )
}

pub fn check(input: &CheckInput, diagnostics: &mut Diagnostics) -> TypedProgram {
    let mut typed = TypedProgram::default();
    collect::collect(input, &mut typed, diagnostics);
    let dependencies = constants::Dependencies::new(input);
    infer::infer(input, &mut typed, diagnostics, &dependencies.order);
    matching::check(input, &mut typed, diagnostics);
    capabilities::check(input, &mut typed, diagnostics);
    failures::check(input, &mut typed, diagnostics);
    constants::evaluate(input, &mut typed, diagnostics, dependencies);
    entry::check(input, &mut typed, diagnostics);
    tests::check(input, &mut typed, diagnostics);
    tasks::check(input, &mut typed, diagnostics);
    machines::check(input, &mut typed, diagnostics);
    whole_program::check(input, &mut typed, diagnostics);
    typed
}
