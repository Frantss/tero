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
    defs: Vec<(String, tero_resolve::DefId)>,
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
    let defs = resolved
        .defs
        .iter()
        .map(|def| (def.name.clone(), def.id))
        .collect();
    Outcome {
        sources,
        program,
        typed,
        rules,
        defs,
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

const FAILING: &str = "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\nfails Broken\nfn risky() -> Int {\n  fail Broken.Broken;\n}\n\n";

fn body_failures(outcome: &Outcome, name: &str) -> usize {
    let (_, def) = outcome
        .defs
        .iter()
        .find(|(found, _)| found == name)
        .unwrap_or_else(|| panic!("no definition is named {name}"));
    outcome.typed.bodies[def].fails.len()
}

fn failing(body: &str) -> Outcome {
    check_tests(&format!("{FAILING}{body}"))
}

#[test]
fn a_suite_records_the_failures_of_all_its_cases() {
    let outcome = failing(
        "suite Subject {\n  \"first\" {\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    try Expect.equal(2i, 2i);\n    try explode();\n  }\n  \"third\" {\n    try Expect.equal(3i, 3i);\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "Subject"), 2);
}

#[test]
fn a_suite_case_failure_that_is_caught_is_not_recorded() {
    let outcome = failing(
        "suite Subject {\n  \"first\" {\n    let _ = 1i;\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    let _ = catch explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "Subject"), 1);
}

#[test]
fn an_unmarked_call_is_reported_in_every_case_of_a_suite() {
    let outcome = failing(
        "suite Subject {\n  \"first\" {\n    explode();\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n",
    );
    assert_eq!(
        outcome.rules,
        ["[failures.try.marked]", "[failures.try.marked]"]
    );
    assert_eq!(body_failures(&outcome, "Subject"), 2);
}

#[test]
fn the_statements_of_two_suite_cases_are_not_counted_together() {
    let outcome = failing(
        "suite Subject {\n  \"first\" {\n    try explode();\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    try explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
}

#[test]
fn a_failure_in_a_check_argument_is_recorded_for_the_test() {
    let outcome = failing("test \"subject\" {\n  check Stages(try risky(), \"one\");\n}\n");
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "subject"), 1);
}

#[test]
fn a_check_with_no_failing_call_records_no_failure() {
    let outcome = failing("test \"subject\" {\n  check Stages(1i, \"one\");\n}\n");
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "subject"), 0);
}

#[test]
fn an_unmarked_call_in_a_check_argument_is_reported_once() {
    let outcome = failing("test \"subject\" {\n  check Stages(risky(), \"one\");\n}\n");
    assert_eq!(outcome.rules, ["[failures.try.marked]"]);
    assert_eq!(body_failures(&outcome, "subject"), 1);
}

#[test]
fn a_check_holds_one_call_that_can_fail_across_its_arguments() {
    let outcome = failing(
        "suite Pair(left: Int, right: Int) {\n  \"same\" {\n    try Expect.equal(left, right);\n  }\n}\n\ntest \"subject\" {\n  check Pair(try risky(), try risky());\n}\n",
    );
    assert_eq!(outcome.rules, ["[failures.try.one_per_statement]"]);
}

#[test]
fn a_check_does_not_count_its_failures_with_the_next_statement() {
    let outcome =
        failing("test \"subject\" {\n  check Stages(try risky(), \"one\");\n  try explode();\n}\n");
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "subject"), 1);
}

#[test]
fn a_check_in_a_suite_case_records_its_argument_failures_for_the_suite() {
    let outcome = failing(
        "suite Subject(label: String) {\n  \"first\" {\n    check Stages(try risky(), label);\n  }\n  \"second\" {\n    check Stages(1i, label);\n    try explode();\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(body_failures(&outcome, "Subject"), 1);
}

fn case_failures(outcome: &Outcome, name: &str) -> Vec<usize> {
    let (_, def) = outcome
        .defs
        .iter()
        .find(|(found, _)| found == name)
        .unwrap_or_else(|| panic!("no definition is named {name}"));
    outcome.typed.bodies[def]
        .cases
        .iter()
        .map(|failures| failures.len())
        .collect()
}

#[test]
fn a_suite_records_the_failures_of_each_case_apart_in_case_order() {
    let outcome = failing(
        "suite Subject {\n  \"first\" {\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    try Expect.equal(2i, 2i);\n    try explode();\n  }\n  \"third\" {\n    try Expect.equal(3i, 3i);\n    let _ = catch explode();\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert_eq!(case_failures(&outcome, "Subject"), [1, 2, 1]);
    assert_eq!(body_failures(&outcome, "Subject"), 2);
}

fn reaches(outcome: &Outcome, name: &str) -> bool {
    let (_, def) = outcome
        .defs
        .iter()
        .find(|(found, _)| found == name)
        .unwrap_or_else(|| panic!("no definition is named {name}"));
    outcome
        .typed
        .reachable
        .iter()
        .any(|instance| instance.def == *def)
}

#[test]
fn a_helper_called_only_from_a_suite_case_or_a_check_argument_is_reachable() {
    let outcome = check_tests(
        "fn from_case() -> Int {\n  return 1i;\n}\n\nfn from_argument() -> Int {\n  return 2i;\n}\n\nfn from_nowhere() -> Int {\n  return 3i;\n}\n\nsuite Outer {\n  \"calls\" {\n    try Expect.equal(from_case(), 1i);\n  }\n}\n\ntest \"checks\" {\n  check Stages(from_argument(), \"two\");\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert!(reaches(&outcome, "from_case"));
    assert!(reaches(&outcome, "from_argument"));
    assert!(!reaches(&outcome, "from_nowhere"));
}

#[test]
fn a_helper_called_from_a_suite_that_no_test_checks_is_still_reachable() {
    let outcome = check_tests(
        "fn from_unchecked() -> Int {\n  return 1i;\n}\n\nsuite Alone {\n  \"calls\" {\n    try Expect.equal(from_unchecked(), 1i);\n  }\n}\n",
    );
    assert_eq!(outcome.rules, Vec::<String>::new());
    assert!(reaches(&outcome, "from_unchecked"));
}
