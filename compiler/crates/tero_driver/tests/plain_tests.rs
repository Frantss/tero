use tero_base::{BuildMode, Code, Pass, VirtualProject};
use tero_core::{BlockEnd, Call, Callee, Expr, FunctionKind, Operand, Program, Stmt};
use tero_driver::{Compilation, Phase, Stop, compile};
use tero_library::IntrinsicFunction as Check;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"plain\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const EXPECT_FAILURE: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const JOURNAL: &str = "effect Journal {\n  write(text: String) -> Unit;\n}\n\nhandler memory_journal() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n}\n\nneeds Journal\nfn log(text: String) -> Unit {\n  Journal.write(text);\n}\n\n";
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
            "fn f1 test \"equal numbers\"() -> Unit\n  kind Test; suspends false; tail_group -\n  instance app/plain_test.tero:3:1 test \"equal numbers\" <> []\n  evidence []; captures []; fails [ExpectFailure]\n  body source {\n    yield call intrinsic ExpectEqual<Int>(1i, 1i) -> Unit on_failure [ExpectFailure => function]\n  }"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "fn f2 test \"different numbers\"() -> Unit\n  kind Test; suspends false; tail_group -\n  instance app/plain_test.tero:7:1 test \"different numbers\" <> []\n  evidence []; captures []; fails [ExpectFailure]\n  body source {\n    yield call intrinsic ExpectEqual<Int>(1i, 2i) -> Unit on_failure [ExpectFailure => function]\n  }"
        ),
        "{text}"
    );
}

#[test]
fn an_equality_check_carries_the_type_it_compares_whatever_its_operands_are() {
    let source = format!(
        "{EXPECT_FAILURE}type Code = brand Int;\n\nfails ExpectFailure\nfn same<T>(actual: T, expected: T) -> Unit {{\n  try Expect.equal(actual, expected);\n}}\n\ntest \"brands\" {{\n  try Expect.equal(Code {{ value: 1i }}, Code {{ value: 2i }});\n  try same(Code {{ value: 3i }}, Code {{ value: 4i }});\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let text = tero_core::print_program(core(&compilation));
    assert_eq!(
        text.matches("call intrinsic ExpectEqual<Code>(").count(),
        2,
        "{text}"
    );
    assert!(!text.contains("ExpectEqual<Int>"), "{text}");
}

fn calls_of<'p>(program: &'p Program, name: &str) -> Vec<(Option<tero_core::LocalId>, &'p Call)> {
    let mut calls = Vec::new();
    let body = &function_named(program, name).body;
    for statement in &body.statements {
        match statement {
            Stmt::Let {
                local,
                value: Expr::Call(call),
                ..
            } => calls.push((Some(*local), call)),
            Stmt::Do {
                value: Expr::Call(call),
                ..
            } => calls.push((None, call)),
            _ => {}
        }
    }
    if let BlockEnd::Yield(last) = &body.end
        && let Expr::Call(call) = &**last
    {
        calls.push((None, call));
    }
    calls
}

#[test]
fn every_non_callback_check_carries_its_own_type_arguments_result_and_failure_route() {
    let source = format!(
        "{EXPECT}fn found() -> Result<Int, String> {{\n  return Result.Ok {{ value: 7i }};\n}}\n\nfn lost() -> Result<Int, String> {{\n  return Result.Err {{ error: \"no\" }};\n}}\n\nfn price() -> Option<Decimal> {{\n  return Option.Some {{ value: 2.5d }};\n}}\n\nfn nothing() -> Option<Bool> {{\n  return Option.None;\n}}\n\ntest \"checks\" {{\n  try Expect.not_equal(true, false);\n  try Expect.at_most(1i, 2i);\n  try Expect.at_least(1.5d, 1.0d);\n  try Expect.contains([\"a\", \"b\"], \"b\");\n  let value = try Expect.ok(found());\n  try Expect.equal(value, 7i);\n  let error = try Expect.err(lost());\n  try Expect.equal(error, \"no\");\n  try Expect.fails(lost(), \"no\");\n  let amount = try Expect.some_value(price());\n  try Expect.equal(amount, 2.5d);\n  try Expect.none(nothing());\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let named = |types: &[tero_core::TypeId]| -> Vec<&str> {
        types
            .iter()
            .map(|ty| program.types[ty.0 as usize].name.as_str())
            .collect()
    };
    let calls = calls_of(program, "test \"checks\"");
    let checks: Vec<_> = calls
        .iter()
        .filter_map(|(local, call)| match call.callee {
            Callee::Intrinsic(check) => Some((*local, check, *call)),
            _ => None,
        })
        .collect();
    let shape: Vec<_> = checks
        .iter()
        .map(|(_, check, call)| (*check, named(&call.type_args), named(&[call.result])))
        .collect();
    assert_eq!(
        shape,
        [
            (Check::ExpectNotEqual, vec!["Bool"], vec!["Unit"]),
            (Check::ExpectAtMost, vec!["Int"], vec!["Unit"]),
            (Check::ExpectAtLeast, vec!["Decimal"], vec!["Unit"]),
            (Check::ExpectContains, vec!["String"], vec!["Unit"]),
            (Check::ExpectOk, vec!["Int", "String"], vec!["Int"]),
            (Check::ExpectEqual, vec!["Int"], vec!["Unit"]),
            (Check::ExpectErr, vec!["Int", "String"], vec!["String"]),
            (Check::ExpectEqual, vec!["String"], vec!["Unit"]),
            (Check::ExpectFails, vec!["Int", "String"], vec!["Unit"]),
            (Check::ExpectSomeValue, vec!["Decimal"], vec!["Decimal"]),
            (Check::ExpectEqual, vec!["Decimal"], vec!["Unit"]),
            (Check::ExpectNone, vec!["Bool"], vec!["Unit"]),
        ]
    );
    for (_, _, call) in &checks {
        let routes: Vec<_> = call
            .on_failure
            .iter()
            .map(|route| (named(&[route.failure]), &route.action))
            .collect();
        assert_eq!(
            routes,
            [(
                vec!["ExpectFailure"],
                &tero_core::FailAction::Exit(tero_core::FailExit::Function)
            )]
        );
    }
    for (unwrapped, comparison) in [(4, 5), (6, 7), (9, 10)] {
        let bound = checks[unwrapped].0.expect("an unwrapped value is bound");
        assert!(matches!(
            checks[comparison].2.args[0],
            Operand::Local { local, .. } if local == bound
        ));
    }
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

fn lowers_to_valid_core(test_file: &str) {
    let compilation = lowered(test_file, PLAIN);
    assert_eq!(
        tero_core::validate(core(&compilation)),
        Ok(()),
        "{test_file}"
    );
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

const SAME: &str =
    "suite Same(value: Int) {\n  \"is itself\" {\n    try Expect.equal(value, value);\n  }\n}\n\n";

fn unimplemented_at(test_file: &str) -> (u32, u32) {
    let compilation = lowered(test_file, PLAIN);
    let diagnostics: Vec<_> = compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests))
        .collect();
    assert_eq!(diagnostics.len(), 1, "{test_file}");
    assert!(
        compilation
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests)),
        "{test_file}"
    );
    let file = compilation.sources.get(diagnostics[0].span.file);
    assert_eq!(file.path, FILE);
    file.line_col(diagnostics[0].span.start)
}

#[test]
fn a_plain_suite_lowers_whether_or_not_a_test_checks_it() {
    let compilation = lowered(&format!("{EXPECT}{SAME}"), PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert_eq!(program.suites.len(), 1);
    assert!(program.tests.is_empty());
}

#[test]
fn a_generated_argument_still_stops_as_not_implemented_next_to_plain_tests() {
    let source = format!(
        "{EXPECT}{SAME}test \"plain\" {{\n  try Expect.equal(1i, 1i);\n}}\n\ntest \"generated\" {{\n  check Same(any Int);\n}}\n"
    );
    stops_as_not_implemented(&source);
    assert_eq!(unimplemented_at(&source), (14, 3));
    let ranged = source.replace("any Int", "any 1i..=5i");
    assert_eq!(unimplemented_at(&ranged), (14, 3));
}

#[test]
fn a_generated_check_in_a_suite_case_stops_where_the_check_is() {
    let source = format!(
        "{EXPECT}{SAME}suite Outer {{\n  \"nests\" {{\n    check Same(any Int);\n  }}\n}}\n"
    );
    assert_eq!(unimplemented_at(&source), (11, 5));
}

fn rejected(test_file: &str, mode: BuildMode) -> Vec<(String, u32, u32)> {
    rejected_beside_fallbacks(test_file, mode, 0)
}

fn rejected_beside_generated(test_file: &str, mode: BuildMode) -> Vec<(String, u32, u32)> {
    rejected_beside_fallbacks(test_file, mode, 1)
}

fn rejected_beside_fallbacks(
    test_file: &str,
    mode: BuildMode,
    fallbacks: usize,
) -> Vec<(String, u32, u32)> {
    let compilation = lowered(test_file, mode);
    assert!(compilation.core.is_none(), "{test_file}");
    assert!(compilation.completed < Phase::Checked, "{test_file}");
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    let (fallback, real): (Vec<_>, Vec<_>) = compilation
        .diagnostics
        .iter()
        .partition(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests));
    assert_eq!(fallback.len(), fallbacks, "{rendered:?}");
    assert!(
        real.iter().all(|diagnostic| diagnostic.rule_id().is_some()),
        "{rendered:?}"
    );
    real.into_iter()
        .map(|diagnostic| {
            let file = compilation.sources.get(diagnostic.span.file);
            let (line, column) = file.line_col(diagnostic.span.start);
            (
                diagnostic.rule_id().expect("a rule").to_string(),
                line,
                column,
            )
        })
        .collect()
}

const COMPLETE: &str = "[capabilities.needs.complete]";

#[test]
fn a_capability_that_nothing_provides_is_rejected_before_lowering_in_a_plain_test() {
    let source = format!(
        "{EXPECT}{JOURNAL}test \"direct\" {{\n  Journal.write(\"x\");\n  try Expect.equal(1i, 1i);\n}}\n"
    );
    assert_eq!(
        rejected(&source, PLAIN),
        [(COMPLETE.to_string(), 19, 3)],
        "{source}"
    );
}

#[test]
fn a_helper_that_needs_an_unprovided_capability_is_rejected_in_a_plain_test() {
    let source = format!(
        "{EXPECT}{JOURNAL}test \"indirect\" {{\n  log(\"x\");\n  try Expect.equal(1i, 1i);\n}}\n"
    );
    assert_eq!(
        rejected(&source, PLAIN),
        [(COMPLETE.to_string(), 19, 3)],
        "{source}"
    );
}

const LOGGING_CACHE: &str = "effect Cache {\n  get(key: String) -> Int;\n}\n\nneeds Journal\nhandler logging_cache() -> Cache {\n  get(key) {\n    Journal.write(key);\n    return 0i;\n  }\n}\n\n";

#[test]
fn a_handler_that_needs_an_unprovided_capability_is_rejected_where_it_is_put_in_place() {
    let source = format!(
        "{EXPECT}{JOURNAL}{LOGGING_CACHE}test \"wrapped\" {{\n  with logging_cache();\n  try Expect.equal(Cache.get(\"k\"), 0i);\n}}\n"
    );
    assert_eq!(
        rejected(&source, PLAIN),
        [("[capabilities.with.handler_needs]".to_string(), 31, 3)],
        "{source}"
    );
    let provided = format!(
        "{EXPECT}{JOURNAL}{LOGGING_CACHE}test \"wrapped\" {{\n  with memory_journal();\n  with logging_cache();\n  try Expect.equal(Cache.get(\"k\"), 0i);\n}}\n"
    );
    let compilation = lowered(&provided, PLAIN);
    assert_eq!(tero_core::validate(core(&compilation)), Ok(()));
}

#[test]
fn an_integration_test_must_provide_the_capabilities_it_uses() {
    let source = format!(
        "{EXPECT}{JOURNAL}integration test \"real\" {{\n  Journal.write(\"x\");\n  try Expect.equal(1i, 1i);\n}}\n"
    );
    assert_eq!(
        rejected(&source, WITH_INTEGRATION),
        [(COMPLETE.to_string(), 19, 3)],
        "{source}"
    );
}

#[test]
fn a_handler_put_in_place_inside_the_test_provides_the_capability_for_direct_and_indirect_uses() {
    let source = format!(
        "{EXPECT}{JOURNAL}test \"provided\" {{\n  with memory_journal();\n  Journal.write(\"x\");\n  log(\"y\");\n  try Expect.equal(1i, 1i);\n}}\n\ntest \"scoped\" {{\n  with memory_journal() {{\n    log(\"z\");\n  }};\n  try Expect.equal(2i, 2i);\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert_eq!(program.tests.len(), 2);
}

#[test]
fn a_use_after_the_region_of_a_local_handler_is_rejected() {
    let source = format!(
        "{EXPECT}{JOURNAL}test \"after\" {{\n  with memory_journal() {{\n    log(\"z\");\n  }};\n  Journal.write(\"x\");\n  try Expect.equal(2i, 2i);\n}}\n"
    );
    assert_eq!(
        rejected(&source, PLAIN),
        [(COMPLETE.to_string(), 22, 3)],
        "{source}"
    );
}

#[test]
fn a_test_that_returns_a_value_is_rejected_before_lowering() {
    let source =
        format!("{EXPECT}test \"return\" {{\n  try Expect.equal(1i, 1i);\n  return 1i;\n}}\n");
    assert_eq!(
        rejected(&source, PLAIN),
        [("[types.literal.type]".to_string(), 5, 10)],
        "{source}"
    );
}

#[test]
fn a_test_with_statements_around_its_return_or_fail_is_rejected_by_the_block_rules() {
    let early =
        format!("{EXPECT}test \"early\" {{\n  return 1i;\n  try Expect.equal(1i, 1i);\n}}\n");
    assert_eq!(
        rejected(&early, PLAIN),
        [("[bindings.block.return.last]".to_string(), 4, 3)],
        "{early}"
    );
    let unreachable = format!(
        "{EXPECT}type Broken =\n  | Broken;\n\ntest \"unreachable\" {{\n  fail Broken.Broken;\n  try Expect.equal(1i, 1i);\n}}\n"
    );
    assert_eq!(
        rejected(&unreachable, PLAIN),
        [("[failures.fail.unreachable]".to_string(), 7, 3)],
        "{unreachable}"
    );
}

#[test]
fn a_test_that_ends_with_fail_lowers_with_its_failure_listed() {
    let source = format!(
        "{EXPECT}type Broken =\n  | Broken;\n\ntest \"fails last\" {{\n  try Expect.equal(1i, 1i);\n  fail Broken.Broken;\n}}\n"
    );
    let compilation = lowered(&source, PLAIN);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let function = function_named(program, "test \"fails last\"");
    let failures: Vec<&str> = function
        .fails
        .iter()
        .map(|ty| program.types[ty.0 as usize].name.as_str())
        .collect();
    assert_eq!(failures, ["Broken", "ExpectFailure"]);
}

const CACHE: &str = "effect Cache {\n  get(key: String) -> Int;\n}\n\nhandler memory_cache() -> Cache {\n  get(key) {\n    let _ = key;\n    return 0i;\n  }\n}\n\n";
const USED: &str = "[capabilities.needs.used]";
const HANDLER_NEEDS: &str = "[capabilities.with.handler_needs]";

fn suite_source(prelude: &str, suite: &str, test_body: &str) -> String {
    format!(
        "{EXPECT}{JOURNAL}{prelude}{suite}\ntest \"checks\" {{\n{test_body}  check Subject;\n}}\n"
    )
}

#[test]
fn a_suite_whose_need_the_checking_test_does_not_provide_is_rejected_at_the_check() {
    let suite = "needs Journal\nsuite Subject {\n  \"writes\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n";
    assert_eq!(
        rejected(&suite_source("", suite, ""), PLAIN),
        [(COMPLETE.to_string(), 27, 3)]
    );
}

#[test]
fn a_suite_whose_needs_the_checking_test_provides_lowers_to_valid_core() {
    let suite = "needs Journal\nsuite Subject {\n  \"writes\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n";
    lowers_to_valid_core(&suite_source("", suite, "  with memory_journal();\n"));
}

#[test]
fn a_provider_in_the_test_covers_a_check_of_a_parameterised_suite_with_generated_input() {
    let source = format!(
        "{EXPECT}{JOURNAL}needs Journal\nsuite Subject(count: Int) {{\n  \"writes\" {{\n    Journal.write(\"x\");\n    try Expect.equal(count, count);\n  }}\n}}\n\ntest \"checks\" {{\n  with memory_journal();\n  check Subject(any 1i..=5i);\n}}\n"
    );
    stops_as_not_implemented(&source);
    let unprovided = source.replace("  with memory_journal();\n", "");
    assert_eq!(
        rejected_beside_generated(&unprovided, PLAIN),
        [(COMPLETE.to_string(), 27, 3)]
    );
}

#[test]
fn a_suite_that_uses_a_capability_its_needs_line_does_not_list_is_rejected_at_the_use() {
    let suite = "suite Subject {\n  \"writes\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n";
    assert_eq!(
        rejected(&suite_source("", suite, ""), PLAIN),
        [(COMPLETE.to_string(), 20, 5)]
    );
}

#[test]
fn a_handler_put_in_place_in_one_case_does_not_provide_the_capability_in_another() {
    let suite = "suite Subject {\n  \"provided\" {\n    with memory_journal();\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n  \"bare\" {\n    Journal.write(\"y\");\n    try Expect.equal(2i, 2i);\n  }\n}\n";
    assert_eq!(
        rejected(&suite_source("", suite, ""), PLAIN),
        [(COMPLETE.to_string(), 25, 5)]
    );
}

#[test]
fn needs_used_in_different_cases_are_aggregated_for_the_suite_and_the_check() {
    let suite = "needs Cache, Journal\nsuite Subject {\n  \"journal\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n  \"cache\" {\n    try Expect.equal(Cache.get(\"k\"), 0i);\n  }\n}\n";
    lowers_to_valid_core(&suite_source(
        CACHE,
        suite,
        "  with memory_journal();\n  with memory_cache();\n",
    ));
    assert_eq!(
        rejected(
            &suite_source(CACHE, suite, "  with memory_journal();\n"),
            PLAIN
        ),
        [(COMPLETE.to_string(), 42, 3)]
    );
}

#[test]
fn a_need_that_no_case_uses_is_rejected_as_unused() {
    let suite = "needs Cache, Journal\nsuite Subject {\n  \"journal\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n";
    assert_eq!(
        rejected(
            &suite_source(
                CACHE,
                suite,
                "  with memory_journal();\n  with memory_cache();\n"
            ),
            PLAIN
        ),
        [(USED.to_string(), 29, 7)]
    );
}

#[test]
fn a_handler_dependency_installed_in_a_case_is_a_need_of_the_suite() {
    let suite = "suite Subject {\n  \"cached\" {\n    with logging_cache();\n    try Expect.equal(Cache.get(\"k\"), 0i);\n  }\n}\n";
    assert_eq!(
        rejected(
            &format!(
                "{EXPECT}{JOURNAL}{LOGGING_CACHE}{suite}\ntest \"checks\" {{\n  check Subject;\n}}\n"
            ),
            PLAIN
        ),
        [(HANDLER_NEEDS.to_string(), 32, 5)]
    );
    let declared = suite.replace("suite Subject", "needs Journal\nsuite Subject");
    let source = format!(
        "{EXPECT}{JOURNAL}{LOGGING_CACHE}{declared}\ntest \"checks\" {{\n  check Subject;\n}}\n"
    );
    assert_eq!(rejected(&source, PLAIN), [(COMPLETE.to_string(), 39, 3)]);
    lowers_to_valid_core(&source.replace(
        "  check Subject;",
        "  with memory_journal();\n  check Subject;",
    ));
}

#[test]
fn a_suite_that_checks_another_suite_needs_what_the_inner_suite_needs() {
    let inner = "needs Journal\nsuite Inner {\n  \"writes\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n\n";
    let bare = format!(
        "{EXPECT}{JOURNAL}{inner}suite Subject {{\n  \"nested\" {{\n    check Inner;\n  }}\n}}\n"
    );
    assert_eq!(rejected(&bare, PLAIN), [(COMPLETE.to_string(), 28, 5)]);
    let listed = bare.replace("suite Subject", "needs Journal\nsuite Subject");
    lowers_to_valid_core(&listed);
}
