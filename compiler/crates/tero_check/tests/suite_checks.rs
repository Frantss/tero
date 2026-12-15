use tero_ast::visit::{Visit, walk_program};
use tero_ast::{Expr, NodeIdGen, Program};
use tero_base::{BuildMode, Diagnostics, Origin, SourceMap, VirtualProject};
use tero_check::CheckInput;
use tero_types::Ty;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"forms\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const SUITE: &str = "from \"@tero/test\" import { Expect };\n\nsuite Stages(days: Int, label: String) {\n  \"same\" {\n    try Expect.equal(days, days);\n    try Expect.equal(label, label);\n  }\n}\n\n";

struct Outcome {
    sources: SourceMap,
    program: Program,
    typed: tero_types::TypedProgram,
    rules: Vec<String>,
}

fn check_tests(body: &str) -> Outcome {
    let mode = BuildMode::Tests { integration: true };
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file("app/forms_test.tero", &format!("{SUITE}{body}"));
    let sources = tero_driver::sources_for(&project, mode);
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
    let program = Program { files };
    let graph = tero_project::build_graph(&sources, &program, &mut diagnostics);
    let resolved = tero_resolve::resolve(&sources, &program, &graph, &mut diagnostics);
    assert!(diagnostics.is_empty(), "the fixture must resolve");
    let input = CheckInput {
        sources: &sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode,
        roots: tero_base::Roots::Entry,
    };
    let typed = tero_check::check(&input, &mut diagnostics);
    let rules = diagnostics
        .into_vec()
        .into_iter()
        .filter(|diagnostic| !matches!(diagnostic.code, tero_base::Code::NotImplemented(_)))
        .map(|diagnostic| {
            diagnostic
                .rule_id()
                .map_or("none".to_string(), |rule| rule.to_string())
        })
        .collect();
    Outcome {
        sources,
        program,
        typed,
        rules,
    }
}

fn fact_of(outcome: &Outcome, text: &str) -> Ty {
    struct Finder<'o> {
        outcome: &'o Outcome,
        text: &'o str,
        found: Option<tero_ast::NodeId>,
    }
    impl Visit for Finder<'_> {
        fn expr(&mut self, expr: &Expr) {
            let source = self.outcome.sources.get(expr.span.file);
            let snippet = &source.text[expr.span.start as usize..expr.span.end as usize];
            if self.found.is_none() && snippet == self.text && source.path.ends_with("_test.tero") {
                self.found = Some(expr.id);
            }
        }
    }
    let mut finder = Finder {
        outcome,
        text,
        found: None,
    };
    walk_program(&mut finder, &outcome.program);
    let id = finder
        .found
        .unwrap_or_else(|| panic!("no expression reads {text}"));
    let ty = outcome
        .typed
        .expr_types
        .get(&id)
        .unwrap_or_else(|| panic!("no fact for {text}"));
    outcome.typed.types.get(*ty).clone()
}

fn assert_fact(
    outcome: &Outcome,
    text: &str,
    builtin: fn(&tero_types::Builtins) -> tero_resolve::DefId,
) {
    let expected = builtin(&outcome.typed.builtins.expect("builtins"));
    let fact = fact_of(outcome, text);
    assert!(
        matches!(&fact, Ty::Named { def, .. } if *def == expected),
        "{text}: {fact:?}"
    );
}

#[test]
fn the_arguments_of_a_check_in_a_test_have_expression_facts() {
    let outcome = check_tests(
        "test \"table\" {\n  let base = 2i;\n  check Stages(base + 1i, \"three\");\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_fact(&outcome, "base + 1i", |builtins| builtins.int);
    assert_fact(&outcome, "base", |builtins| builtins.int);
    assert_fact(&outcome, "\"three\"", |builtins| builtins.string);
}

#[test]
fn the_arguments_of_a_check_in_a_suite_case_have_expression_facts() {
    let outcome = check_tests(
        "suite Outer(count: Int) {\n  \"nests\" {\n    check Stages(count - 1i, \"nested\");\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_fact(&outcome, "count - 1i", |builtins| builtins.int);
    assert_fact(&outcome, "\"nested\"", |builtins| builtins.string);
}

#[test]
fn a_generated_argument_leaves_the_plain_arguments_beside_it_with_facts() {
    let outcome = check_tests(
        "test \"table\" {\n  check Stages(any 1i..=5i, \"plain\");\n  check Stages(any Int, \"typed\");\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_fact(&outcome, "\"plain\"", |builtins| builtins.string);
    assert_fact(&outcome, "\"typed\"", |builtins| builtins.string);
}

#[test]
fn a_generated_type_that_holds_a_function_or_an_opaque_type_is_reported_and_the_rest_keeps_its_facts()
 {
    let outcome = check_tests(
        "opaque type Token = { secret: Int };\n\ntype Handler = { run: (Int) => Int };\n\ntest \"table\" {\n  check Stages(any Token, \"first\");\n  check Stages(any Handler, \"second\");\n  check Stages(any Int, \"third\");\n}\n",
    );
    assert_eq!(
        outcome.rules,
        [
            "[host.test.generation]",
            "[types.subtype.none]",
            "[host.test.generation]",
            "[types.subtype.none]",
        ]
    );
    assert_fact(&outcome, "\"third\"", |builtins| builtins.string);
}

#[test]
fn a_wrong_argument_is_reported_and_the_rest_of_the_test_keeps_its_facts() {
    let outcome = check_tests(
        "test \"table\" {\n  check Stages(\"one\", \"two\");\n  let later = 1i + 2i;\n  check Stages(later, \"three\");\n}\n",
    );
    assert_eq!(outcome.rules, ["[types.literal.type]"]);
    assert_fact(&outcome, "later", |builtins| builtins.int);
}
