use tero_base::{BuildMode, Code, Pass, VirtualProject};
use tero_driver::{Compilation, Phase, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"forms\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const EXPECT_FAILURE: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const FILE: &str = "app/forms_test.tero";

fn compile_tests(test_file: &str, mode: BuildMode) -> Compilation {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, test_file);
    compile(&project, mode, Stop::AfterCheck)
}

fn compile_integration(test_file: &str) -> Compilation {
    compile_tests(test_file, BuildMode::Tests { integration: true })
}

fn unimplemented_count(compilation: &Compilation) -> usize {
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests))
        .count()
}

fn diagnosed(test_file: &str) -> Vec<String> {
    let compilation = compile_integration(test_file);
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| {
            let rendered = diagnostic.render(&compilation.sources);
            rendered[..=rendered.find(']').expect("a rule in brackets")].to_string()
        })
        .collect()
}

fn diagnosed_before_checking(test_file: &str) -> Vec<String> {
    let compilation = compile_tests(test_file, BuildMode::Tests { integration: true });
    assert!(
        !compilation
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests)),
        "{test_file}"
    );
    compilation
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let rendered = diagnostic.render(&compilation.sources);
            rendered[..=rendered.find(']').expect("a rule in brackets")].to_string()
        })
        .collect()
}

fn assert_clean(test_file: &str) {
    assert_eq!(diagnosed(test_file), Vec::<String>::new(), "{test_file}");
    let compilation = compile_integration(test_file);
    assert_eq!(compilation.completed, Phase::Checked, "{test_file}");
    assert_eq!(unimplemented_count(&compilation), 0, "{test_file}");
}

fn assert_clean_but_unimplemented(test_file: &str) {
    assert_eq!(diagnosed(test_file), Vec::<String>::new(), "{test_file}");
    let compilation = compile_integration(test_file);
    assert!(compilation.completed < Phase::Checked, "{test_file}");
    assert_eq!(unimplemented_count(&compilation), 1, "{test_file}");
}

fn assert_diagnosed(test_file: &str, expected: &[&str]) {
    assert_eq!(diagnosed(test_file), expected, "{test_file}");
}

#[test]
fn a_test_with_no_statement_is_diagnosed_at_its_name() {
    assert_diagnosed(
        "test \"empty\" {\n}\n",
        &["app/forms_test.tero:1:6: [host.test.check_required]"],
    );
    assert_diagnosed(
        "integration test \"empty\" {\n}\n",
        &["app/forms_test.tero:1:18: [host.test.check_required]"],
    );
}

#[test]
fn a_test_whose_calls_cannot_fail_with_expect_failure_is_diagnosed() {
    assert_diagnosed(
        "fn double(value: Int) -> Int {\n  return value * 2i;\n}\n\ntest \"no check\" {\n  let _ = double(2i);\n}\n",
        &["app/forms_test.tero:5:6: [host.test.check_required]"],
    );
}

#[test]
fn a_standard_check_in_a_plain_or_integration_test_satisfies_the_rule() {
    assert_clean(&format!(
        "{EXPECT}test \"plain\" {{\n  try Expect.equal(1i, 1i);\n}}\n\nintegration test \"real\" {{\n  try Expect.equal(1i, 1i);\n}}\n"
    ));
}

#[test]
fn a_helper_that_can_fail_with_expect_failure_is_a_check_whatever_its_name() {
    assert_clean(&format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn same(left: Int, right: Int) -> Unit {{\n  try Expect.equal(left, right);\n}}\n\ntest \"helper\" {{\n  try same(1i, 1i);\n}}\n"
    ));
}

#[test]
fn a_helper_named_like_a_check_that_cannot_fail_with_expect_failure_is_not_a_check() {
    assert_diagnosed(
        "fn expect_equal(left: Int, right: Int) -> Bool {\n  return left == right;\n}\n\ntest \"misleading name\" {\n  let _ = expect_equal(1i, 1i);\n}\n",
        &["app/forms_test.tero:5:6: [host.test.check_required]"],
    );
}

#[test]
fn a_helper_that_fails_with_another_type_is_not_a_check() {
    assert_diagnosed(
        "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\ntest \"other failure\" {\n  try explode();\n}\n",
        &["app/forms_test.tero:9:6: [host.test.check_required]"],
    );
}

#[test]
fn building_a_function_value_that_holds_a_check_does_not_run_it() {
    assert_diagnosed(
        &format!("{EXPECT}test \"lambda\" {{\n  let _ = () => catch Expect.equal(1i, 1i);\n}}\n"),
        &["app/forms_test.tero:3:6: [host.test.check_required]"],
    );
}

#[test]
fn a_suite_check_statement_counts_as_a_check() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}suite Stages(days: Int) {{\n  \"works\" {{\n    try Expect.equal(days, days);\n  }}\n}}\n\ntest \"stages\" {{\n  check Stages(1i);\n}}\n"
    ));
}

#[test]
fn a_match_in_a_test_body_is_diagnosed_where_it_is() {
    assert_diagnosed(
        &format!(
            "{EXPECT}test \"branches\" {{\n  try Expect.equal(1i, 1i);\n  let _ = match true {{\n    true => 1i,\n    false => 2i,\n  }};\n}}\n"
        ),
        &["app/forms_test.tero:5:11: [host.test.no_match]"],
    );
}

#[test]
fn a_match_nested_in_an_integration_test_expression_is_diagnosed() {
    assert_diagnosed(
        &format!(
            "{EXPECT}integration test \"branches\" {{\n  try Expect.equal(1i, 1i);\n  let _ = 1i + (match true {{\n    true => 1i,\n    false => 2i,\n  }});\n}}\n"
        ),
        &["app/forms_test.tero:5:17: [host.test.no_match]"],
    );
}

#[test]
fn a_match_in_a_suite_case_is_diagnosed() {
    assert_diagnosed(
        &format!(
            "{EXPECT}suite Stages {{\n  \"branches\" {{\n    try Expect.equal(1i, 1i);\n    let _ = match true {{\n      true => 1i,\n      false => 2i,\n    }};\n  }}\n}}\n"
        ),
        &["app/forms_test.tero:6:13: [host.test.no_match]"],
    );
}

#[test]
fn a_match_in_a_helper_function_is_allowed() {
    assert_clean(&format!(
        "{EXPECT}fn classify(flag: Bool) -> Int {{\n  return match flag {{\n    true => 1i,\n    false => 2i,\n  }};\n}}\n\ntest \"uses a helper\" {{\n  try Expect.equal(classify(true), 1i);\n}}\n"
    ));
}

#[test]
fn both_rules_and_an_unrelated_error_in_the_same_file_are_all_reported() {
    assert_diagnosed(
        "fn broken() -> Int {\n  return \"text\";\n}\n\ntest \"branches\" {\n  let _ = match true {\n    true => 1i,\n    false => 2i,\n  };\n}\n",
        &[
            "app/forms_test.tero:2:10: [types.literal.type]",
            "app/forms_test.tero:6:11: [host.test.no_match]",
            "app/forms_test.tero:5:6: [host.test.check_required]",
        ],
    );
}

const DOUBLE: &str = "fn double(value: Int) -> Int {\n  return value * 2i;\n}\n\n";

#[test]
fn a_suite_case_with_no_statement_is_diagnosed_at_its_name() {
    assert_diagnosed(
        "suite Stages {\n  \"empty\" {\n  }\n}\n",
        &["app/forms_test.tero:2:3: [host.test.check_required]"],
    );
}

#[test]
fn a_suite_case_whose_calls_use_the_parameters_and_cannot_fail_with_expect_failure_is_diagnosed() {
    assert_diagnosed(
        &format!(
            "{DOUBLE}suite Stages(days: Int) {{\n  \"no check\" {{\n    let _ = double(days);\n  }}\n}}\n"
        ),
        &["app/forms_test.tero:6:3: [host.test.check_required]"],
    );
}

#[test]
fn a_suite_case_that_calls_a_helper_failing_with_expect_failure_has_a_check() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn same(left: Int, right: Int) -> Unit {{\n  try Expect.equal(left, right);\n}}\n\nsuite Stages(days: Int) {{\n  \"helper\" {{\n    try same(days, days);\n  }}\n}}\n"
    ));
}

#[test]
fn a_suite_case_that_calls_a_helper_failing_with_another_type_has_no_check() {
    assert_diagnosed(
        "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\nsuite Stages {\n  \"other failure\" {\n    try explode();\n  }\n}\n",
        &["app/forms_test.tero:10:3: [host.test.check_required]"],
    );
}

#[test]
fn a_suite_case_that_only_checks_another_suite_has_a_check() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}suite Inner {{\n  \"works\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\nsuite Outer {{\n  \"nests\" {{\n    check Inner;\n  }}\n}}\n"
    ));
}

#[test]
fn only_the_suite_cases_without_a_check_are_diagnosed() {
    assert_diagnosed(
        &format!(
            "{EXPECT}{DOUBLE}suite Stages(days: Int) {{\n  \"first\" {{\n    let _ = double(days);\n  }}\n  \"second\" {{\n    try Expect.equal(double(days), 2i);\n  }}\n  \"third\" {{\n    let _ = double(days);\n  }}\n}}\n"
        ),
        &[
            "app/forms_test.tero:8:3: [host.test.check_required]",
            "app/forms_test.tero:14:3: [host.test.check_required]",
        ],
    );
}

#[test]
fn every_suite_case_sees_the_parameters_and_keeps_its_locals() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}suite Stages(days: Int, label: String) {{\n  \"number\" {{\n    let value = days + 1i;\n    try Expect.equal(value, 2i);\n  }}\n  \"text\" {{\n    let value = label;\n    try Expect.equal(value, \"text\");\n  }}\n}}\n"
    ));
}

#[test]
fn a_type_error_in_an_earlier_or_later_suite_case_is_reported_and_the_other_cases_stay_typed() {
    assert_diagnosed(
        &format!(
            "{EXPECT}suite Stages(days: Int) {{\n  \"early\" {{\n    let _ = days + \"text\";\n    try Expect.equal(days, days);\n  }}\n  \"middle\" {{\n    try Expect.equal(days, days);\n  }}\n  \"late\" {{\n    let _ = days + true;\n    try Expect.equal(days, days);\n  }}\n}}\n"
        ),
        &[
            "app/forms_test.tero:5:20: [expressions.arithmetic.same_type]",
            "app/forms_test.tero:12:20: [expressions.arithmetic.same_type]",
        ],
    );
}

#[test]
fn a_suite_parameter_used_in_one_case_only_is_used() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}suite Stages(days: Int, label: String) {{\n  \"first\" {{\n    try Expect.equal(days, days);\n  }}\n  \"second\" {{\n    try Expect.equal(label, label);\n  }}\n}}\n"
    ));
}

#[test]
fn a_suite_parameter_used_in_no_case_is_diagnosed_once() {
    assert_eq!(
        diagnosed_before_checking(&format!(
            "{EXPECT}suite Stages(days: Int, label: String) {{\n  \"first\" {{\n    try Expect.equal(days, days);\n  }}\n  \"second\" {{\n    try Expect.equal(days, days);\n  }}\n}}\n"
        )),
        ["app/forms_test.tero:3:25: [names.unused.parameter]"],
    );
}

#[test]
fn a_suite_without_cases_with_a_parameter_is_diagnosed_only_as_unused() {
    assert_eq!(
        diagnosed_before_checking("suite Stages(days: Int) {\n}\n"),
        ["app/forms_test.tero:1:14: [names.unused.parameter]"],
    );
}

const STAGE_FOR: &str = "suite StageFor(days: Int, label: String) {\n  \"same\" {\n    try Expect.equal(days, days);\n    try Expect.equal(label, label);\n  }\n}\n\n";
const DECIMAL_FOR: &str = "suite DecimalFor(amount: Decimal) {\n  \"same\" {\n    try Expect.equal(amount, amount);\n  }\n}\n\n";
const ALWAYS: &str = "suite Always {\n  \"same\" {\n    try Expect.equal(1i, 1i);\n  }\n}\n\n";

fn checked_decimal_in_test(statements: &str) -> String {
    format!("{EXPECT}{DECIMAL_FOR}test \"uses suites\" {{\n{statements}}}\n")
}

fn checked_in_test(statements: &str) -> String {
    format!("{EXPECT}{STAGE_FOR}{ALWAYS}test \"uses suites\" {{\n{statements}}}\n")
}

#[test]
fn a_check_of_a_suite_with_matching_arguments_is_clean() {
    assert_clean_but_unimplemented(&checked_in_test(
        "  check StageFor(1i, \"one\");\n  check StageFor(2i + 3i, \"ab\");\n  check Always;\n",
    ));
}

#[test]
fn a_check_argument_may_use_a_local_of_the_test() {
    assert_clean_but_unimplemented(&checked_in_test(
        "  let days = 4i;\n  check StageFor(days + 1i, \"day\");\n",
    ));
}

#[test]
fn a_check_with_too_few_arguments_is_diagnosed_at_the_check() {
    assert_diagnosed(
        &checked_in_test("  check StageFor(1i);\n  check StageFor;\n"),
        &[
            "app/forms_test.tero:17:3: [expressions.call.positional]",
            "app/forms_test.tero:18:3: [expressions.call.positional]",
        ],
    );
}

#[test]
fn a_check_with_too_many_arguments_is_diagnosed_at_the_check() {
    assert_diagnosed(
        &checked_in_test("  check StageFor(1i, \"one\", 2i);\n  check Always(1i);\n"),
        &[
            "app/forms_test.tero:17:3: [expressions.call.positional]",
            "app/forms_test.tero:18:3: [expressions.call.positional]",
        ],
    );
}

#[test]
fn a_check_argument_of_the_wrong_type_is_diagnosed_at_the_argument() {
    assert_diagnosed(
        &checked_in_test("  check StageFor(\"one\", \"one\");\n  check StageFor(1i, 2i);\n"),
        &[
            "app/forms_test.tero:17:18: [types.literal.type]",
            "app/forms_test.tero:18:22: [types.literal.type]",
        ],
    );
}

#[test]
fn a_type_error_inside_a_check_argument_is_diagnosed() {
    assert_diagnosed(
        &checked_in_test("  check StageFor(1i + \"one\", \"one\");\n"),
        &["app/forms_test.tero:17:23: [expressions.arithmetic.same_type]"],
    );
}

#[test]
fn a_check_inside_a_suite_case_is_checked_against_the_suite_parameters() {
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}{STAGE_FOR}suite Outer(days: Int, label: String) {{\n  \"nests\" {{\n    check StageFor(days, label);\n    check StageFor(days + 1i, \"nested\");\n  }}\n}}\n"
    ));
}

#[test]
fn a_check_inside_a_suite_case_reports_wrong_arguments() {
    assert_diagnosed(
        &format!(
            "{EXPECT}{STAGE_FOR}suite Outer(days: Int, label: String) {{\n  \"swapped\" {{\n    check StageFor(label, days);\n  }}\n  \"short\" {{\n    check StageFor(days);\n  }}\n}}\n"
        ),
        &[
            "app/forms_test.tero:12:20: [types.subtype.none]",
            "app/forms_test.tero:12:27: [types.subtype.none]",
            "app/forms_test.tero:15:5: [expressions.call.positional]",
        ],
    );
}

#[test]
fn a_generated_argument_beside_plain_arguments_is_typed_against_its_parameter() {
    assert_clean_but_unimplemented(&checked_in_test(
        "  check StageFor(any 1i..=5i, \"one\");\n  check StageFor(1i, \"x\");\n  check StageFor(any Int, any String);\n",
    ));
    assert_diagnosed(
        &checked_in_test(
            "  check StageFor(any 1i..=5i, 2i);\n  check StageFor(any String, \"x\", 1i);\n",
        ),
        &[
            "app/forms_test.tero:17:31: [types.literal.type]",
            "app/forms_test.tero:18:3: [expressions.call.positional]",
        ],
    );
}

const BROKEN: &str = "type Broken =\n  | Broken;\n\n";

#[test]
fn a_test_body_that_ends_with_a_value_is_diagnosed_where_the_value_is() {
    assert_diagnosed(
        &format!("{EXPECT}test \"return\" {{\n  try Expect.equal(1i, 1i);\n  return 1i;\n}}\n"),
        &["app/forms_test.tero:5:10: [types.literal.type]"],
    );
    assert_diagnosed(
        &format!(
            "{EXPECT}integration test \"return\" {{\n  try Expect.equal(1i, 1i);\n  return 1i;\n}}\n"
        ),
        &["app/forms_test.tero:5:10: [types.literal.type]"],
    );
    assert_diagnosed(
        &format!(
            "{EXPECT}suite Stages {{\n  \"return\" {{\n    try Expect.equal(1i, 1i);\n    return 1i;\n  }}\n}}\n"
        ),
        &["app/forms_test.tero:6:12: [types.literal.type]"],
    );
}

#[test]
fn a_generated_type_must_fit_the_suite_parameter() {
    assert_diagnosed(
        &checked_in_test(
            "  check StageFor(any String, any Int);\n  check StageFor(any Array<Int>, any String);\n",
        ),
        &[
            "app/forms_test.tero:17:22: [types.subtype.none]",
            "app/forms_test.tero:17:34: [types.subtype.none]",
            "app/forms_test.tero:18:22: [types.subtype.none]",
        ],
    );
}

#[test]
fn a_return_that_is_not_the_last_statement_of_a_test_body_is_diagnosed() {
    assert_diagnosed(
        &format!("{EXPECT}test \"early\" {{\n  return 1i;\n  try Expect.equal(1i, 1i);\n}}\n"),
        &["app/forms_test.tero:4:3: [bindings.block.return.last]"],
    );
    assert_diagnosed(
        &format!("{EXPECT}{ALWAYS}test \"early\" {{\n  return 1i;\n  check Always;\n}}\n"),
        &["app/forms_test.tero:10:3: [bindings.block.return.last]"],
    );
    assert_diagnosed(
        &format!(
            "{EXPECT}suite Stages {{\n  \"early\" {{\n    return 1i;\n    try Expect.equal(1i, 1i);\n  }}\n}}\n"
        ),
        &["app/forms_test.tero:5:5: [bindings.block.return.last]"],
    );
}

#[test]
fn a_statement_after_a_fail_in_a_test_body_is_diagnosed() {
    assert_diagnosed(
        &format!(
            "{EXPECT}{BROKEN}test \"unreachable\" {{\n  fail Broken.Broken;\n  try Expect.equal(1i, 1i);\n}}\n"
        ),
        &["app/forms_test.tero:7:3: [failures.fail.unreachable]"],
    );
    assert_diagnosed(
        &format!(
            "{EXPECT}{BROKEN}{ALWAYS}test \"unreachable\" {{\n  fail Broken.Broken;\n  check Always;\n}}\n"
        ),
        &["app/forms_test.tero:13:3: [failures.fail.unreachable]"],
    );
    assert_diagnosed(
        &format!(
            "{EXPECT}{BROKEN}suite Stages {{\n  \"unreachable\" {{\n    fail Broken.Broken;\n    try Expect.equal(1i, 1i);\n  }}\n}}\n"
        ),
        &["app/forms_test.tero:8:5: [failures.fail.unreachable]"],
    );
}

#[test]
fn a_test_body_that_ends_with_a_fail_or_a_check_is_a_valid_block() {
    assert_clean(&format!(
        "{EXPECT}{BROKEN}test \"fails last\" {{\n  try Expect.equal(1i, 1i);\n  fail Broken.Broken;\n}}\n"
    ));
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}{ALWAYS}test \"check last\" {{\n  let _ = 1i;\n  check Always;\n}}\n"
    ));
}

#[test]
fn a_generated_range_must_fit_the_suite_parameter() {
    assert_diagnosed(
        &checked_in_test(
            "  check StageFor(any 1.5d..=2.5d, any 1i..=3i);\n  check StageFor(any 1i..=3i, any 1i..=3i);\n",
        ),
        &[
            "app/forms_test.tero:17:22: [types.conversion.none]",
            "app/forms_test.tero:17:39: [types.subtype.none]",
            "app/forms_test.tero:18:35: [types.subtype.none]",
        ],
    );
}

#[test]
fn a_generated_range_with_its_lower_bound_above_its_upper_bound_is_diagnosed() {
    assert_diagnosed(
        &checked_in_test(
            "  check StageFor(any 5i..=1i, \"x\");\n  check StageFor(any -1i..=-5i, \"x\");\n",
        ),
        &[
            "app/forms_test.tero:17:22: [matching.range.empty]",
            "app/forms_test.tero:18:22: [matching.range.empty]",
        ],
    );
}

#[test]
fn a_generated_decimal_range_is_empty_by_numeric_value() {
    assert_diagnosed(
        &checked_decimal_in_test(
            "  check DecimalFor(any 2.0d..=1.50d);\n  check DecimalFor(any 1.5d..=-1.5d);\n",
        ),
        &[
            "app/forms_test.tero:10:24: [matching.range.empty]",
            "app/forms_test.tero:11:24: [matching.range.empty]",
        ],
    );
}

#[test]
fn a_generated_range_with_equal_or_ordered_bounds_is_clean() {
    assert_clean_but_unimplemented(&checked_in_test(
        "  check StageFor(any 1i..=1i, \"x\");\n  check StageFor(any -5i..=-1i, \"x\");\n  check StageFor(any 1i.., \"x\");\n  check StageFor(any ..=1i, \"x\");\n",
    ));
    assert_clean_but_unimplemented(&checked_decimal_in_test(
        "  check DecimalFor(any 1.0d..=1.00d);\n  check DecimalFor(any 1.50d..=2.0d);\n  check DecimalFor(any -2.0d..=-1.50d);\n  check DecimalFor(any 1.0d..);\n",
    ));
}

const SHAPES: &str = "opaque type Token = { secret: Int };

opaque type Serial = brand Int;

type Handler = { run: (Int) => Int };

type Tagged =
  | Plain
  | Active { apply: (Int) => Int };

type Wrapped = { inner: Token };

type Tree =
  | Leaf
  | Node { left: Tree, right: Tree, visit: (Int) => Int };

type Chain =
  | End
  | Link { next: Chain, token: Token };

type Fine =
  | Empty
  | Branch { left: Fine, right: Fine, size: Int };

type Level = brand Int;

type Row = { level: Level, label: String, tags: Array<String> };

type Deep<T> =
  | Stop
  | More { inner: Deep<Array<T>>, value: T };

type Pair<A, B> = { first: A, second: B };

type Phantom<T> = { size: Int };

";

fn generated_in_test(shapes: &str, parameter: &str, argument: &str) -> String {
    format!(
        "{EXPECT}{SHAPES}suite Subject(_: {parameter}) {{\n  \"runs\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\ntest \"generates\" {{\n  {shapes}check Subject({argument});\n}}\n"
    )
}

fn generation_diagnosed(parameter: &str, argument: &str) -> Vec<String> {
    diagnosed(&generated_in_test("", parameter, argument))
}

fn generation_rule(rendered: &[String]) -> bool {
    rendered
        .iter()
        .all(|line| line.ends_with("[host.test.generation]"))
        && !rendered.is_empty()
}

#[test]
fn a_function_type_after_any_is_diagnosed() {
    let found = generation_diagnosed("(Int) => Int", "any (Int) => Int");
    assert!(generation_rule(&found), "{found:?}");
}

#[test]
fn an_opaque_type_after_any_is_diagnosed() {
    for (parameter, argument) in [("Token", "any Token"), ("Serial", "any Serial")] {
        let found = generation_diagnosed(parameter, argument);
        assert!(generation_rule(&found), "{argument}: {found:?}");
    }
}

#[test]
fn a_type_that_holds_a_function_value_is_diagnosed_at_any_depth() {
    for (parameter, argument) in [
        ("Handler", "any Handler"),
        ("Tagged", "any Tagged"),
        ("Array<Handler>", "any Array<Handler>"),
        ("Map<String, Tagged>", "any Map<String, Tagged>"),
        ("Pair<Int, Handler>", "any Pair<Int, Handler>"),
        ("Tree", "any Tree"),
    ] {
        let found = generation_diagnosed(parameter, argument);
        assert!(generation_rule(&found), "{argument}: {found:?}");
    }
}

#[test]
fn a_type_that_holds_an_opaque_type_is_diagnosed_at_any_depth() {
    for (parameter, argument) in [
        ("Wrapped", "any Wrapped"),
        ("Array<Token>", "any Array<Token>"),
        ("Set<Serial>", "any Set<Serial>"),
        ("Map<String, Wrapped>", "any Map<String, Wrapped>"),
        ("Pair<Token, Int>", "any Pair<Token, Int>"),
        ("Chain", "any Chain"),
        ("Deep<Token>", "any Deep<Token>"),
    ] {
        let found = generation_diagnosed(parameter, argument);
        assert!(generation_rule(&found), "{argument}: {found:?}");
    }
}

#[test]
fn a_data_type_after_any_is_generatable_whatever_its_shape() {
    for (parameter, argument) in [
        ("Int", "any Int"),
        ("Decimal", "any Decimal"),
        ("String", "any String"),
        ("Level", "any Level"),
        ("Row", "any Row"),
        ("Fine", "any Fine"),
        ("Array<Row>", "any Array<Row>"),
        ("Map<String, Fine>", "any Map<String, Fine>"),
        ("Set<Level>", "any Set<Level>"),
        ("Pair<Fine, Array<Level>>", "any Pair<Fine, Array<Level>>"),
        ("Deep<Int>", "any Deep<Int>"),
        ("Phantom<Int>", "any Phantom<Int>"),
    ] {
        assert_eq!(
            generation_diagnosed(parameter, argument),
            Vec::<String>::new(),
            "{argument}"
        );
    }
}

#[test]
fn a_type_parameter_that_the_type_never_uses_does_not_hold_what_it_is_given() {
    assert_clean_but_unimplemented(&generated_in_test(
        "",
        "Phantom<(Int) => Int>",
        "any Phantom<(Int) => Int>",
    ));
    assert_clean_but_unimplemented(&generated_in_test(
        "",
        "Phantom<Token>",
        "any Phantom<Token>",
    ));
}

#[test]
fn every_generated_argument_of_one_check_is_diagnosed_on_its_own() {
    let source = format!(
        "{EXPECT}{SHAPES}suite Pairs(_: Token, _: Int, _: Handler) {{\n  \"runs\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\ntest \"generates\" {{\n  check Pairs(any Token, any Int, any Handler);\n}}\n"
    );
    let found = diagnosed(&source);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(generation_rule(&found), "{found:?}");
}

#[test]
fn a_generated_type_in_a_suite_case_is_checked_the_same_way() {
    let source = format!(
        "{EXPECT}{SHAPES}suite Inner(_: Handler) {{\n  \"runs\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\nsuite Outer {{\n  \"nests\" {{\n    check Inner(any Handler);\n  }}\n}}\n"
    );
    let found = diagnosed(&source);
    assert!(generation_rule(&found), "{found:?}");
    assert_clean_but_unimplemented(&format!(
        "{EXPECT}{SHAPES}suite Inner(_: Row) {{\n  \"runs\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\nsuite Outer {{\n  \"nests\" {{\n    check Inner(any Row);\n  }}\n}}\n"
    ));
}

#[test]
fn a_generated_type_is_diagnosed_even_when_the_check_has_the_wrong_arity() {
    let found = diagnosed(&generated_in_test("", "Int", "any Token, 1i"));
    assert_eq!(
        found,
        [
            "app/forms_test.tero:46:3: [expressions.call.positional]".to_string(),
            "app/forms_test.tero:46:21: [host.test.generation]".to_string()
        ]
    );
}

const MACHINES: &str = "opaque type Token = { secret: Int };

type Handler = { run: (Int) => Int };

fn double(n: Int) -> Int {
  return n + n;
}

fn make_token() -> Token {
  return Token { secret: 1i };
}

type Go =
  | Step;

machine Plain() -> Machine<Unit, Go, Never> {
  start state Idle {
    on Go.Step => Done;
  }

  final state Done;
}

machine Handling() -> Machine<Handler, Go, Never> {
  initial {
    return Handler { run: (n) => double(n) };
  }

  start state Idle {
    on Go.Step => Done;
  }

  final state Done;
}

type Vault = { token: Token };

machine Secret() -> Machine<Vault, Go, Never> {
  initial {
    return Vault { token: make_token() };
  }

  start state Idle {
    on Go.Step => Done;
  }

  final state Done;
}

type Memory = { past: Array<Snapshot<Remembering>>, act: Handler };

machine Remembering() -> Machine<Memory, Go, Never> {
  initial {
    return Memory { past: [], act: Handler { run: (n) => double(n) } };
  }

  start state Idle {
    on Go.Step => Done;
  }

  final state Done;
}

type Echo = { past: Array<Snapshot<Echoing>>, count: Int };

machine Echoing() -> Machine<Echo, Go, Never> {
  initial {
    return Echo { past: [], count: 0i };
  }

  start state Idle {
    on Go.Step => Done;
  }

  final state Done;
}

machine Busy() -> Machine<Unit, Go, Never> {
  start state Idle {
    on Go.Step => Working { act: Handler { run: (n) => double(n) } };
  }

  state Working { act: Handler } {
    on Go.Step => Done;
  }

  final state Done;
}

type Report = { last: Snapshot<Handling>, name: String };

type Wrapped<M> = { snapshot: Snapshot<M> };

type Nested<M> = { inner: Wrapped<M>, count: Int };

type Chain<M> = { snapshot: Snapshot<M>, rest: Array<Chain<M>> };

type Phantom<M> = { count: Int };

";

fn generated_machine(parameter: &str, argument: &str) -> Vec<String> {
    diagnosed(&format!(
        "{EXPECT}{MACHINES}suite Subject(_: {parameter}) {{\n  \"runs\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\ntest \"generates\" {{\n  check Subject({argument});\n}}\n"
    ))
}

fn assert_generation_diagnosed(type_name: &str) {
    let found = generated_machine(type_name, &format!("any {type_name}"));
    assert!(generation_rule(&found), "{type_name}: {found:?}");
}

#[test]
fn a_snapshot_whose_context_holds_a_function_or_an_opaque_type_is_diagnosed() {
    for type_name in [
        "Snapshot<Handling>",
        "FinalSnapshot<Handling>",
        "Snapshot<Secret>",
        "FinalSnapshot<Secret>",
    ] {
        assert_generation_diagnosed(type_name);
    }
}

#[test]
fn a_snapshot_nested_in_a_generated_type_is_diagnosed_through_its_context() {
    for type_name in [
        "Array<Snapshot<Handling>>",
        "Array<FinalSnapshot<Secret>>",
        "Report",
        "Snapshot<Remembering>",
        "FinalSnapshot<Remembering>",
    ] {
        assert_generation_diagnosed(type_name);
    }
}

#[test]
fn a_snapshot_with_a_state_field_that_holds_a_function_is_diagnosed_unless_the_state_is_final() {
    assert_generation_diagnosed("Snapshot<Busy>");
    let found = generated_machine("FinalSnapshot<Busy>", "any FinalSnapshot<Busy>");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_snapshot_held_through_a_generic_parameter_is_diagnosed_through_its_context() {
    for type_name in [
        "Wrapped<Handling>",
        "Wrapped<Secret>",
        "Nested<Handling>",
        "Array<Nested<Secret>>",
        "Chain<Handling>",
        "Chain<Secret>",
        "Wrapped<Remembering>",
    ] {
        assert_generation_diagnosed(type_name);
    }
}

#[test]
fn a_generic_type_that_holds_a_snapshot_of_plain_data_or_none_is_generated() {
    for type_name in [
        "Wrapped<Plain>",
        "Wrapped<Echoing>",
        "Nested<Plain>",
        "Chain<Plain>",
        "Phantom<Handling>",
        "Phantom<Secret>",
    ] {
        let found = generated_machine(type_name, &format!("any {type_name}"));
        assert_eq!(found, Vec::<String>::new(), "{type_name}");
    }
}

#[test]
fn a_snapshot_of_plain_data_is_generated_even_when_its_context_names_its_own_snapshots() {
    for type_name in [
        "Snapshot<Plain>",
        "FinalSnapshot<Plain>",
        "Snapshot<Echoing>",
        "FinalSnapshot<Echoing>",
        "Array<Snapshot<Echoing>>",
    ] {
        let found = generated_machine(type_name, &format!("any {type_name}"));
        assert_eq!(found, Vec::<String>::new(), "{type_name}");
    }
}
