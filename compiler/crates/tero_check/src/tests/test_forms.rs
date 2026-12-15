use crate::capabilities::oracle::Fixture;

const NO_MATCH: &str = "[host.test.no_match]";
const CHECK_REQUIRED: &str = "[host.test.check_required]";
const IMPORT: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const CHECK: &str = "  try Expect.equal(1i, 1i);\n";

fn rules(source: &str) -> Vec<String> {
    Fixture::new(&[("app/example_test.tero", &format!("{IMPORT}{source}"))])
        .run(&[super::check])
        .into_iter()
        .map(|found| found.rule)
        .collect()
}

fn assert_rules(source: &str, expected: &[&str]) {
    assert_eq!(rules(source), expected, "{source}");
}

fn assert_rejected(source: &str) {
    assert_rules(source, &[NO_MATCH]);
}

fn assert_check_required(source: &str) {
    assert_rules(source, &[CHECK_REQUIRED]);
}

fn assert_accepted(source: &str) {
    assert_rules(source, &[]);
}

#[test]
fn a_match_in_a_test_body_is_rejected() {
    assert_rejected(&format!(
        "test \"branches\" {{\n{CHECK}  let value = match true {{\n    true => 1i,\n    false => 2i,\n  }};\n}}\n"
    ));
}

#[test]
fn a_match_nested_in_a_test_body_is_rejected() {
    assert_rejected(&format!(
        "test \"branches\" {{\n{CHECK}  let value = 1i + (match true {{\n    true => 1i,\n    false => 2i,\n  }});\n}}\n"
    ));
    assert_rejected(&format!(
        "test \"branches\" {{\n{CHECK}  let pick = (flag) => match flag {{\n    true => 1i,\n    false => 2i,\n  }};\n}}\n"
    ));
}

#[test]
fn a_match_in_an_integration_test_is_rejected() {
    assert_rejected(&format!(
        "integration test \"branches\" {{\n{CHECK}  let value = match true {{\n    true => 1i,\n    false => 2i,\n  }};\n}}\n"
    ));
}

#[test]
fn a_match_in_a_suite_case_is_rejected() {
    assert_rejected(
        "suite Stages {\n  \"branches\" {\n    try Expect.equal(1i, 1i);\n    let value = match true {\n      true => 1i,\n      false => 2i,\n    };\n  }\n}\n",
    );
}

#[test]
fn a_match_in_a_helper_function_is_not_rejected() {
    assert_accepted(
        "fn classify(flag: Bool) -> Int {\n  return match flag {\n    true => 1i,\n    false => 2i,\n  };\n}\n\ntest \"uses a helper\" {\n  try Expect.equal(classify(true), 1i);\n}\n",
    );
}

#[test]
fn a_test_without_a_match_is_not_rejected() {
    assert_accepted(&format!("test \"plain\" {{\n{CHECK}}}\n"));
}

#[test]
fn a_test_that_calls_a_standard_check_is_accepted() {
    assert_accepted(&format!("test \"plain\" {{\n{CHECK}}}\n"));
    assert_accepted(&format!("integration test \"real\" {{\n{CHECK}}}\n"));
}

#[test]
fn a_test_with_no_statement_has_no_check() {
    assert_check_required("test \"empty\" {\n}\n");
    assert_check_required("integration test \"empty\" {\n}\n");
}

#[test]
fn a_test_whose_calls_cannot_fail_with_expect_failure_has_no_check() {
    assert_check_required(
        "fn double(value: Int) -> Int {\n  return value * 2i;\n}\n\ntest \"no check\" {\n  let value = double(2i);\n}\n",
    );
    assert_check_required(
        "integration test \"no check\" {\n  let value = Array.length([1i]);\n}\n",
    );
}

#[test]
fn a_helper_that_can_fail_with_expect_failure_is_a_check_whatever_its_name() {
    assert_accepted(
        "fails ExpectFailure\nfn same(left: Int, right: Int) -> Unit {\n  try Expect.equal(left, right);\n}\n\ntest \"helper\" {\n  try same(1i, 1i);\n}\n",
    );
    assert_accepted(
        "fails ExpectFailure\nfn verify_nothing() -> Unit {\n  try Expect.equal(1i, 1i);\n}\n\nintegration test \"helper\" {\n  try verify_nothing();\n}\n",
    );
}

#[test]
fn a_helper_named_like_a_check_that_cannot_fail_with_expect_failure_is_not_one() {
    assert_check_required(
        "fn expect_equal(left: Int, right: Int) -> Bool {\n  return left == right;\n}\n\ntest \"misleading name\" {\n  let same = expect_equal(1i, 1i);\n}\n",
    );
}

#[test]
fn a_helper_that_fails_with_another_type_is_not_a_check() {
    assert_check_required(
        "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\ntest \"other failure\" {\n  try explode();\n}\n",
    );
}

#[test]
fn a_helper_that_fails_with_expect_failure_among_others_is_a_check() {
    assert_accepted(
        "type Broken =\n  | Broken;\n\nfails Broken, ExpectFailure\nfn mixed() -> Unit {\n  try Expect.equal(1i, 1i);\n  fail Broken.Broken;\n}\n\ntest \"mixed\" {\n  try mixed();\n}\n",
    );
}

#[test]
fn a_check_after_other_statements_and_inside_a_let_counts() {
    assert_accepted(
        "fn first(items: Array<Int>) -> Option<Int> {\n  return Array.get(items, 0i);\n}\n\ntest \"let\" {\n  let items = [1i];\n  let value = try Expect.some_value(first(items));\n}\n",
    );
    assert_accepted(&format!(
        "test \"after statements\" {{\n  let value = 1i;\n  let other = value + 1i;\n{CHECK}}}\n"
    ));
}

#[test]
fn building_a_function_value_that_holds_a_check_is_not_running_a_check() {
    assert_check_required(
        "test \"lambda\" {\n  let later = () => catch Expect.equal(1i, 1i);\n}\n",
    );
}

#[test]
fn a_suite_check_statement_counts_as_a_check() {
    assert_accepted(
        "suite Stages(days: Int) {\n  \"works\" {\n    try Expect.equal(days, days);\n  }\n}\n\ntest \"stages\" {\n  check Stages(1i);\n}\n",
    );
    assert_accepted(
        "suite Stages {\n  \"works\" {\n    try Expect.equal(1i, 1i);\n  }\n}\n\nintegration test \"stages\" {\n  check Stages;\n}\n",
    );
}

#[test]
fn a_test_with_only_a_failing_value_is_not_a_check() {
    assert_check_required(
        "test \"fail\" {\n  fail ExpectFailure.Mismatch { path: \"\", expected: \"1i\", actual: \"2i\" };\n}\n",
    );
}

#[test]
fn a_suite_case_with_no_statement_has_no_check() {
    assert_check_required("suite Stages {\n  \"empty\" {\n  }\n}\n");
}

#[test]
fn a_suite_case_with_a_check_statement_has_a_check() {
    assert_accepted(
        "suite Inner {\n  \"works\" {\n    try Expect.equal(1i, 1i);\n  }\n}\n\nsuite Outer {\n  \"nests\" {\n    check Inner;\n  }\n}\n",
    );
}

#[test]
fn only_the_suite_cases_without_a_check_are_rejected() {
    assert_check_required(
        "suite Stages(days: Int) {\n  \"empty\" {\n  }\n  \"checks\" {\n    try Expect.equal(days, days);\n  }\n}\n",
    );
    assert_check_required(
        "suite Stages(days: Int) {\n  \"checks\" {\n    try Expect.equal(days, days);\n  }\n  \"empty\" {\n  }\n}\n",
    );
    assert_rules(
        "suite Stages {\n  \"first\" {\n  }\n  \"second\" {\n  }\n}\n",
        &[CHECK_REQUIRED, CHECK_REQUIRED],
    );
}
