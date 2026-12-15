use tero_base::{BuildMode, VirtualProject};
use tero_core::{FunctionKind, Program};
use tero_driver::{Compilation, Phase, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"suites\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const JOURNAL: &str = "effect Journal {\n  write(text: String) -> Unit;\n}\n\nhandler memory_journal() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n}\n\nneeds Journal\nfn log(text: String) -> Unit {\n  Journal.write(text);\n}\n\n";
const SAME: &str =
    "suite Same(value: Int) {\n  \"is itself\" {\n    try Expect.equal(value, value);\n  }\n}\n\n";
const FILE: &str = "app/suites_test.tero";
const PLAIN: BuildMode = BuildMode::Tests { integration: false };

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

fn type_names(program: &Program, types: &[tero_core::TypeId]) -> Vec<String> {
    types
        .iter()
        .map(|ty| program.types[ty.0 as usize].name.clone())
        .collect()
}

fn local_names(function: &tero_core::Function, program: &Program) -> Vec<(String, String)> {
    function
        .params
        .iter()
        .map(|param| {
            let local = &function.locals[param.0 as usize];
            (
                local.name.clone(),
                program.types[local.ty.0 as usize].name.clone(),
            )
        })
        .collect()
}

const PAIR: &str = "suite Pair(left: Int, label: String) {\n  \"first\" {\n    try Expect.equal(left, left);\n  }\n  \"second\" {\n    try Expect.equal(label, label);\n  }\n}\n\n";

#[test]
fn suites_keep_their_names_order_parameters_and_cases() {
    let source = format!(
        "{EXPECT}{PAIR}suite Single {{\n  \"only\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\ntest \"first\" {{\n  check Pair(1i, \"x\");\n}}\n\ntest \"second\" {{\n  check Single;\n  check Pair(2i, \"y\");\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let suites: Vec<(&str, Vec<String>, Vec<&str>)> = program
        .suites
        .iter()
        .map(|suite| {
            (
                suite.name.as_str(),
                type_names(program, &suite.params),
                suite.cases.iter().map(|case| case.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        suites,
        [
            (
                "Pair",
                vec!["Int".to_string(), "String".to_string()],
                vec!["first", "second"]
            ),
            ("Single", vec![], vec!["only"]),
        ]
    );
    for suite in &program.suites {
        for case in &suite.cases {
            let function = program.function(case.function);
            assert_eq!(function.kind, FunctionKind::SuiteCase);
            assert!(function.evidence.is_empty());
            assert!(function.captures.is_empty());
        }
    }
    let pair = program.function(program.suites[0].cases[1].function);
    assert_eq!(
        local_names(pair, program),
        [
            ("left".to_string(), "Int".to_string()),
            ("label".to_string(), "String".to_string())
        ]
    );
    assert_eq!(pair.name, "suite Pair case \"second\"");
    let file = compilation.sources.find(FILE).expect("the test file");
    assert_eq!(file.line_col(pair.span.start), (7, 3));
}

#[test]
fn a_check_prints_with_its_suite_and_the_operands_of_its_arguments() {
    let source = format!(
        "{EXPECT}{PAIR}test \"first\" {{\n  check Pair(1i, \"x\");\n}}\n\ntest \"second\" {{\n  let base = 2i;\n  check Pair(base + 1i, \"y\");\n  check Pair(base, \"z\");\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let text = tero_core::print_program(core(&compilation));
    assert!(
        text.contains("suite Pair needs [] [\"first\" f3, \"second\" f4]"),
        "{text}"
    );
    assert!(
        text.contains(
            "fn f1 test \"first\"() -> Unit\n  kind Test; suspends false; tail_group -\n  instance app/suites_test.tero:12:1 test \"first\" <> []\n  evidence []; captures []; fails []\n  body source {\n    do check suite 0 (1i, \"x\") evidence []\n    yield ()\n  }"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "fn f3 suite Pair case \"first\"(l0: Int, l1: String) -> Unit\n  kind SuiteCase; suspends false; tail_group -\n  instance app/suites_test.tero:4:3 suite Pair case \"first\" <> []\n  evidence []; captures []; fails [ExpectFailure]\n  local l0 left: Int scalar\n  local l1 label: String borrowed\n  body source {\n    yield call intrinsic ExpectEqual<Int>(l0, l0!) -> Unit on_failure [ExpectFailure => function]\n  }"
        ),
        "{text}"
    );
    assert_eq!(text.matches("do check suite 0 (").count(), 3, "{text}");
}

#[test]
fn a_suite_that_checks_another_suite_runs_it_from_its_own_case_with_its_own_operands() {
    let source = format!(
        "{EXPECT}{PAIR}suite Outer(days: Int) {{\n  \"nests\" {{\n    check Pair(days + 1i, \"inner\");\n  }}\n  \"twice\" {{\n    check Pair(days, \"a\");\n    check Pair(days, \"b\");\n  }}\n}}\n\ntest \"outer\" {{\n  check Outer(3i);\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert_eq!(program.suites.len(), 2);
    let nests = tero_core::print_program(program);
    let case = function_named(program, "suite Outer case \"nests\"");
    assert_eq!(case.kind, FunctionKind::SuiteCase);
    assert!(nests.contains("check suite 0 (l"), "{nests}");
    assert!(nests.contains("check suite 1 (3i)"), "{nests}");
    assert_eq!(nests.matches("do check suite 0 (").count(), 3, "{nests}");
    let twice = function_named(program, "suite Outer case \"twice\"");
    assert_eq!(twice.params.len(), 1);
}

#[test]
fn cases_keep_distinct_locals_and_a_wildcard_parameter_keeps_its_place() {
    let source = format!(
        "{EXPECT}suite Stages(days: Int, _: Bool, label: String) {{\n  \"number\" {{\n    let value = days + 1i;\n    try Expect.equal(value, 2i);\n  }}\n  \"text\" {{\n    let value = \"{{label}}!\";\n    try Expect.equal(value, \"text\");\n    try Expect.equal(label, label);\n  }}\n}}\n\ntest \"stages\" {{\n  check Stages(1i, true, \"one\");\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let number = function_named(program, "suite Stages case \"number\"");
    let text = function_named(program, "suite Stages case \"text\"");
    let shape = |function: &tero_core::Function| -> Vec<(String, String)> {
        function
            .locals
            .iter()
            .map(|local| {
                (
                    local.name.clone(),
                    program.types[local.ty.0 as usize].name.clone(),
                )
            })
            .collect()
    };
    let params = |function: &tero_core::Function| -> Vec<String> {
        local_names(function, program)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(params(number), ["days", "_", "label"]);
    assert_eq!(params(text), ["days", "_", "label"]);
    assert!(shape(number).contains(&("value".to_string(), "Int".to_string())));
    assert!(shape(text).contains(&("value".to_string(), "String".to_string())));
    assert!(!shape(number).contains(&("value".to_string(), "String".to_string())));
    assert!(!shape(text).contains(&("value".to_string(), "Int".to_string())));
}

const BROKEN: &str = "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\nfails Broken\nfn risky() -> Int {\n  fail Broken.Broken;\n}\n\n";

#[test]
fn each_case_lists_its_own_failures_and_the_check_hands_none_to_the_test() {
    let source = format!(
        "{EXPECT}{BROKEN}suite Subject {{\n  \"plain\" {{\n    try Expect.equal(1i, 1i);\n  }}\n  \"breaks\" {{\n    try explode();\n    try Expect.equal(2i, 2i);\n  }}\n  \"caught\" {{\n    let _ = catch explode();\n    try Expect.equal(3i, 3i);\n  }}\n}}\n\ntest \"checks\" {{\n  check Subject;\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let failures = |name: &str| type_names(program, &function_named(program, name).fails);
    assert_eq!(failures("suite Subject case \"plain\""), ["ExpectFailure"]);
    assert_eq!(
        failures("suite Subject case \"breaks\""),
        ["Broken", "ExpectFailure"]
    );
    assert_eq!(failures("suite Subject case \"caught\""), ["ExpectFailure"]);
    assert_eq!(failures("test \"checks\""), Vec::<String>::new());
    let text = tero_core::print_program(program);
    let explode = program
        .functions
        .iter()
        .position(|function| function.name == "explode")
        .expect("explode");
    let breaks = &text[text.find("fn f3 suite Subject case").expect("the case")..];
    let breaks = &breaks[..breaks.find("\nfn f").unwrap_or(breaks.len())];
    assert!(
        breaks.contains(&format!(
            "call f{explode}() -> Unit on_failure [Broken => function]"
        )),
        "{breaks}"
    );
}

#[test]
fn a_check_argument_that_fails_gives_its_failure_to_the_test_and_runs_before_the_check() {
    let source = format!(
        "{EXPECT}{BROKEN}suite Table(left: Int, right: Int) {{\n  \"equal\" {{\n    try Expect.equal(left, right);\n  }}\n}}\n\ntest \"table\" {{\n  check Table(try risky(), 1i);\n  check Table(try risky(), 2i);\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let test = function_named(program, "test \"table\"");
    assert_eq!(type_names(program, &test.fails), ["Broken"]);
    let text = tero_core::print_program(program);
    let body = &text[text.find("fn f1 test \"table\"").expect("the test")..];
    let body = &body[..body.find("\nfn f").unwrap_or(body.len())];
    assert_eq!(
        body.matches("on_failure [Broken => function]").count(),
        2,
        "{body}"
    );
    let first_call = body.find("call f").expect("a call");
    let first_check = body.find("do check suite 0").expect("a check");
    assert!(first_call < first_check, "{body}");
    assert_eq!(body.matches("do check suite 0").count(), 2, "{body}");
}

#[test]
fn an_argument_is_evaluated_once_for_every_case_of_the_suite() {
    let source = format!(
        "{EXPECT}fn seed() -> Int {{\n  return 7i;\n}}\n\n{PAIR}test \"once\" {{\n  check Pair(seed(), \"x\");\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let text = tero_core::print_program(program);
    let body = &text[text.find("fn f1 test \"once\"").expect("the test")..];
    let body = &body[..body.find("\nfn f").unwrap_or(body.len())];
    assert_eq!(body.matches("call f").count(), 1, "{body}");
    assert_eq!(program.suites[0].cases.len(), 2);
}

#[test]
fn helpers_reached_only_from_cases_and_check_arguments_are_lowered_and_unused_ones_are_not() {
    let source = format!(
        "{EXPECT}fn from_case() -> Int {{\n  return 1i;\n}}\n\nfn from_argument() -> Int {{\n  return 2i;\n}}\n\nfn from_unchecked_suite() -> Int {{\n  return 3i;\n}}\n\nfn from_nowhere() -> Int {{\n  return 4i;\n}}\n\nsuite Calls(value: Int) {{\n  \"calls\" {{\n    try Expect.equal(from_case(), value);\n  }}\n}}\n\nsuite Unchecked {{\n  \"calls\" {{\n    try Expect.equal(from_unchecked_suite(), 3i);\n  }}\n}}\n\ntest \"checks\" {{\n  check Calls(from_argument());\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let names: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
    for lowered in ["from_case", "from_argument", "from_unchecked_suite"] {
        assert!(names.contains(&lowered), "{lowered}: {names:?}");
    }
    assert!(!names.contains(&"from_nowhere"), "{names:?}");
}

#[test]
fn a_check_after_a_with_statement_sits_inside_the_region() {
    let source = format!(
        "{EXPECT}{JOURNAL}{SAME}test \"provided\" {{\n  with memory_journal();\n  log(\"x\");\n  check Same(1i);\n}}\n\nsuite Wrapped {{\n  \"nests\" {{\n    with memory_journal();\n    log(\"y\");\n    check Same(2i);\n  }}\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let text = tero_core::print_program(program);
    let test = &text[text.find("fn f1 test \"provided\"").expect("the test")..];
    let test = &test[..test.find("\nfn f").unwrap_or(test.len())];
    assert!(test.contains("with "), "{test}");
    assert!(
        test.find("with ").unwrap() < test.find("check suite 0").unwrap(),
        "{test}"
    );
}

#[test]
fn a_function_value_can_be_the_argument_of_a_check() {
    let source = format!(
        "{EXPECT}suite Steps(step: (Int) => Int) {{\n  \"adds\" {{\n    try Expect.equal(step(1i), 2i);\n  }}\n}}\n\ntest \"steps\" {{\n  check Steps((n) => n + 1i);\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let case = function_named(program, "suite Steps case \"adds\"");
    assert_eq!(case.instance.callback_suspends, [true]);
}

#[test]
fn a_test_build_with_no_suite_still_lowers_its_tests_and_lists_no_suite() {
    let compilation = lowered(
        &format!("{EXPECT}test \"plain\" {{\n  try Expect.equal(1i, 1i);\n}}\n"),
        PLAIN,
    );
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert!(program.suites.is_empty());
    assert_eq!(program.tests.len(), 1);
}

#[test]
fn a_program_build_lists_no_suite() {
    let compilation = lowered(
        &format!("{EXPECT}{SAME}test \"plain\" {{\n  check Same(1i);\n}}\n"),
        BuildMode::Program,
    );
    let program = core(&compilation);
    assert!(program.suites.is_empty());
    assert!(program.tests.is_empty());
}

#[test]
fn an_integration_test_may_check_a_suite() {
    let source = format!("{EXPECT}{SAME}integration test \"real\" {{\n  check Same(1i);\n}}\n");
    let without = lowered(&source, PLAIN);
    let without = core(&without);
    assert!(without.tests.is_empty());
    assert_eq!(without.suites.len(), 1);
    let with = lowered(&source, BuildMode::Tests { integration: true });
    let with = core(&with);
    assert_eq!(with.tests.len(), 1);
    assert_eq!(tero_core::validate(with), Ok(()));
}

#[test]
fn a_case_that_starts_a_machine_makes_every_check_above_it_and_the_test_suspend() {
    let machine = "type Event =\n  | Tick;\n\nmachine Counter() -> Machine<Unit, Event, Never> {\n  start state Idle {\n    on Event.Tick => stay;\n  }\n}\n\n";
    let source = format!(
        "{EXPECT}{machine}test \"runs\" {{\n  check Outer;\n}}\n\ntest \"plain\" {{\n  check Same(1i);\n}}\n\ntest \"nested plain\" {{\n  check Wraps;\n}}\n\nsuite Outer {{\n  \"nests\" {{\n    check Runs;\n  }}\n}}\n\nsuite Wraps {{\n  \"nests\" {{\n    check Same(2i);\n  }}\n}}\n\nsuite Runs {{\n  \"starts\" {{\n    with Counter.run();\n    let address = Counter.start();\n    let _ = catch Counter.snapshot(address);\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\n{SAME}"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let suspends = |name: &str| function_named(program, name).suspends;
    assert!(suspends("suite Runs case \"starts\""));
    assert!(suspends("suite Outer case \"nests\""));
    assert!(suspends("test \"runs\""));
    assert!(!suspends("suite Wraps case \"nests\""));
    assert!(!suspends("suite Same case \"is itself\""));
    assert!(!suspends("test \"plain\""));
    assert!(!suspends("test \"nested plain\""));
}
