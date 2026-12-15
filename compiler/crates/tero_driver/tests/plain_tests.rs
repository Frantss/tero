use tero_base::{BuildMode, Code, Pass, VirtualProject};
use tero_core::{FunctionKind, Program};
use tero_driver::{Compilation, Phase, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"plain\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const EXPECT_FAILURE: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const FILE: &str = "app/plain_test.tero";
const TWO_TESTS: &str = "test \"equal numbers\" {\n  try Expect.equal(1i, 1i);\n}\n\ntest \"different numbers\" {\n  try Expect.equal(1i, 2i);\n}\n";

const PLAIN: BuildMode = BuildMode::Tests { integration: false };
const WITH_INTEGRATION: BuildMode = BuildMode::Tests { integration: true };

fn lowered(test_file: &str, mode: BuildMode) -> Compilation {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, test_file);
    compile(&project, mode, Stop::AfterLower)
}

fn core(compilation: &Compilation) -> &Program {
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert_eq!(compilation.completed, Phase::Lowered, "{rendered:?}");
    compilation.core.as_ref().expect("a Core program")
}

fn function_named<'p>(program: &'p Program, name: &str) -> &'p tero_core::Function {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

fn listed(program: &Program) -> Vec<(String, bool)> {
    program
        .tests
        .iter()
        .map(|test| (test.name.clone(), test.integration))
        .collect()
}

#[test]
fn two_plain_tests_become_two_test_entries_over_valid_core() {
    let compilation = lowered(&format!("{EXPECT}{TWO_TESTS}"), PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert_eq!(
        listed(program),
        [
            ("equal numbers".to_string(), false),
            ("different numbers".to_string(), false)
        ]
    );
    assert_ne!(program.tests[0].function, program.tests[1].function);
    for test in &program.tests {
        let function = program.function(test.function);
        assert_eq!(function.kind, FunctionKind::Test);
        assert!(function.params.is_empty());
        assert!(function.evidence.is_empty());
        assert_eq!(function.fails.len(), 1);
        assert_eq!(
            program.types[function.fails[0].0 as usize].name,
            "ExpectFailure"
        );
    }
    assert_eq!(program.function(program.entry).kind, FunctionKind::Entry);
    assert!(program.suites.is_empty());
}

#[test]
fn each_test_keeps_its_own_call_operands_and_propagates_the_failure() {
    let compilation = lowered(&format!("{EXPECT}{TWO_TESTS}"), PLAIN);
    let text = tero_core::print_program(core(&compilation));
    assert!(
        text.contains(
            "fn f1 test \"equal numbers\"() -> Unit\n  kind Test; suspends false; tail_group -\n  instance app/plain_test.tero:3:1 test \"equal numbers\" <> []\n  evidence []; captures []; fails [ExpectFailure]\n  body source {\n    yield call intrinsic ExpectEqual(1i, 1i) -> Unit on_failure [ExpectFailure => function]\n  }"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "fn f2 test \"different numbers\"() -> Unit\n  kind Test; suspends false; tail_group -\n  instance app/plain_test.tero:7:1 test \"different numbers\" <> []\n  evidence []; captures []; fails [ExpectFailure]\n  body source {\n    yield call intrinsic ExpectEqual(1i, 2i) -> Unit on_failure [ExpectFailure => function]\n  }"
        ),
        "{text}"
    );
}

#[test]
fn a_test_entry_and_its_function_point_at_the_declaration() {
    let source = format!("{EXPECT}{TWO_TESTS}");
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    let file = compilation.sources.find(FILE).expect("the test file");
    for (test, line) in program.tests.iter().zip([3, 7]) {
        assert_eq!(test.span.file, file.id);
        assert_eq!(file.line_col(test.span.start), (line, 1));
        assert_eq!(program.function(test.function).span, test.span);
        assert!(source[test.span.start as usize..test.span.end as usize].contains(&test.name));
    }
}

#[test]
fn a_test_lists_the_failures_of_its_helpers_and_lets_a_caught_one_go() {
    let compilation = lowered(
        &format!(
            "{EXPECT_FAILURE}type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {{\n  fail Broken.Broken;\n}}\n\nfails ExpectFailure\nfn same(left: Int, right: Int) -> Unit {{\n  try Expect.equal(left, right);\n}}\n\ntest \"both\" {{\n  try same(1i, 1i);\n  try explode();\n}}\n\ntest \"caught\" {{\n  let _ = catch explode();\n  try same(2i, 2i);\n}}\n"
        ),
        PLAIN,
    );
    let program = core(&compilation);
    let names = |function: &tero_core::Function| -> Vec<String> {
        function
            .fails
            .iter()
            .map(|ty| program.types[ty.0 as usize].name.clone())
            .collect()
    };
    assert_eq!(
        names(function_named(program, "test \"both\"")),
        ["Broken", "ExpectFailure"]
    );
    assert_eq!(
        names(function_named(program, "test \"caught\"")),
        ["ExpectFailure"]
    );
}

#[test]
fn a_test_that_cannot_fail_is_rejected_before_lowering() {
    let compilation = lowered("test \"nothing\" {\n  let _ = 1i;\n}\n", PLAIN);
    assert!(compilation.core.is_none());
    assert!(compilation.completed < Phase::Checked);
    assert_eq!(
        compilation
            .diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.rule_id())
            .map(|rule| rule.to_string())
            .collect::<Vec<_>>(),
        ["[host.test.check_required]"]
    );
}

#[test]
fn an_integration_test_is_listed_only_when_the_run_asks_for_it() {
    let source = format!(
        "{EXPECT}test \"plain\" {{\n  try Expect.equal(1i, 1i);\n}}\n\nintegration test \"real\" {{\n  try Expect.equal(2i, 2i);\n}}\n"
    );
    let without = lowered(&source, PLAIN);
    let without = core(&without);
    assert_eq!(listed(without), [("plain".to_string(), false)]);
    assert!(
        without
            .functions
            .iter()
            .all(|function| function.name != "test \"real\"")
    );
    let with = lowered(&source, WITH_INTEGRATION);
    let with = core(&with);
    assert_eq!(
        listed(with),
        [("plain".to_string(), false), ("real".to_string(), true)]
    );
    assert_eq!(tero_core::validate(with), Ok(()));
}

#[test]
fn a_program_build_lists_no_test() {
    let compilation = lowered(&format!("{EXPECT}{TWO_TESTS}"), BuildMode::Program);
    let program = core(&compilation);
    assert!(program.tests.is_empty());
    assert!(
        program
            .functions
            .iter()
            .all(|function| function.kind != FunctionKind::Test)
    );
}

#[test]
fn a_test_build_with_no_test_lists_none() {
    let compilation = lowered("", PLAIN);
    assert!(core(&compilation).tests.is_empty());
}

fn stops_as_not_implemented(test_file: &str) {
    let compilation = lowered(test_file, WITH_INTEGRATION);
    assert!(compilation.core.is_none(), "{test_file}");
    assert!(compilation.completed < Phase::Checked, "{test_file}");
    assert_eq!(
        compilation
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests))
            .count(),
        1,
        "{test_file}: {:?}",
        compilation
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&compilation.sources))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_suite_still_stops_as_not_implemented() {
    stops_as_not_implemented(&format!(
        "{EXPECT}suite Same(value: Int) {{\n  \"is itself\" {{\n    try Expect.equal(value, value);\n  }}\n}}\n"
    ));
}

#[test]
fn a_check_statement_still_stops_as_not_implemented_next_to_plain_tests() {
    stops_as_not_implemented(&format!(
        "{EXPECT}suite Same(value: Int) {{\n  \"is itself\" {{\n    try Expect.equal(value, value);\n  }}\n}}\n\ntest \"plain\" {{\n  try Expect.equal(1i, 1i);\n}}\n\ntest \"suite\" {{\n  check Same(1i);\n}}\n"
    ));
}

#[test]
fn the_unsupported_construct_is_where_the_diagnostic_points() {
    let compilation = lowered(
        &format!(
            "{EXPECT}test \"suite\" {{\n  check Same(1i);\n}}\n\nsuite Same(value: Int) {{\n  \"is itself\" {{\n    try Expect.equal(value, value);\n  }}\n}}\n"
        ),
        PLAIN,
    );
    let diagnostic = compilation
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests))
        .expect("not implemented");
    let file = compilation.sources.get(diagnostic.span.file);
    assert_eq!(file.path, FILE);
    assert_eq!(file.line_col(diagnostic.span.start), (4, 3));
}
