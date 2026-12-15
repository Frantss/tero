use std::io::{self, Read};
use tero_ast::{
    visit::{Visit, walk_file},
    *,
};
use tero_base::{Code, Diagnostics, FileKind, Origin, SourceMap, Span};

struct Tree;

fn emit(tag: &str, span: Span) {
    println!("{tag} {} {}", span.start, span.end);
}

impl Visit for Tree {
    fn item(&mut self, item: &Item) {
        match item {
            Item::Constant(c) => emit("Constant", c.span),
            Item::Function(f) => emit("FunctionDecl", f.span),
            Item::Handler(h) => emit("Handler", h.span),
            Item::HandlerGroup(h) => emit("HandlerGroup", h.span),
            Item::Machine(m) => emit("Machine", m.span),
            Item::Effect(e) => emit("Effect", e.span),
            Item::Type(t) => emit("Type", t.span),
            Item::Test(t) => emit("Test", t.span),
            Item::Suite(s) => emit("Suite", s.span),
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(l) => emit("Let", l.span),
            Stmt::Return { span, .. } => emit("Return", *span),
            Stmt::Fail { span, .. } => emit("FailStmt", *span),
            Stmt::With(_) | Stmt::Expr(_) => {}
        }
    }

    fn pattern(&mut self, p: &Pattern) {
        let tag = match &p.kind {
            PatternKind::Bind(_) => "Bind",
            PatternKind::Wildcard => "Wildcard",
            PatternKind::Literal { .. } => "LiteralPattern",
            PatternKind::Range { .. } => "Range",
            PatternKind::Array { .. } => "ArrayPattern",
            PatternKind::Record { .. } => "RecordPattern",
            PatternKind::Variant { .. } => "VariantPattern",
            PatternKind::Type(_) => "TypePattern",
            PatternKind::Template(_) => "Template",
            PatternKind::Or(_) => "Or",
            PatternKind::As { .. } => "As",
        };
        emit(tag, p.span);
    }

    fn expr(&mut self, expr: &Expr) {
        let tag = match &expr.kind {
            ExprKind::Literal(_) => "Literal",
            ExprKind::Name(_) => "Name",
            ExprKind::Placeholder => "Placeholder",
            ExprKind::Paren(_) => "Paren",
            ExprKind::Unary { .. } => "Unary",
            ExprKind::Binary { .. } => "Binary",
            ExprKind::Pipe { .. } => "Pipe",
            ExprKind::Call(_) => "Call",
            ExprKind::Field { .. } => "Field",
            ExprKind::Record { .. } => "Record",
            ExprKind::Variant { .. } => "Variant",
            ExprKind::Array(_) => "Array",
            ExprKind::Map(_) => "Map",
            ExprKind::Set(_) => "Set",
            ExprKind::Function { .. } => "Function",
            ExprKind::Match(_) => "Match",
            ExprKind::With { .. } => "With",
            ExprKind::Fail(_) => "Fail",
            ExprKind::Try { .. } => "Try",
            ExprKind::Catch { .. } => "Catch",
            ExprKind::CatchBlock(_) => "CatchBlock",
            ExprKind::Transition(_) => "Transition",
            ExprKind::Reject(_) => "Reject",
        };
        emit(tag, expr.span);
    }
}

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut map = SourceMap::default();
    let kind = match std::env::args().nth(1).as_deref() {
        Some("test") => FileKind::Test,
        Some("project") => FileKind::Project,
        Some("module") => FileKind::Module,
        _ => FileKind::Source,
    };
    let id = map.add("input.tero", &text, kind, Origin::User);
    let file = map.get(id);
    let mut diagnostics = Diagnostics::new();
    let tokens = tero_lexer::lex(file, &mut diagnostics);
    let ast = tero_parser::parse(file, &tokens, &mut NodeIdGen::default(), &mut diagnostics);
    for import in &ast.imports {
        emit("Import", import.span);
    }
    walk_file(&mut Tree, &ast);
    for issue in diagnostics.into_vec() {
        let (category, rule) = match issue.code {
            Code::Rule(id) => ("rule", id),
            Code::Undecided(id) => ("undecided", id),
            other => panic!("{other:?}"),
        };
        emit(&format!("{category} {}", rule.as_str()), issue.span);
    }
}
