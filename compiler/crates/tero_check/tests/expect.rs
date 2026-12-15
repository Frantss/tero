mod support;

use support::{accepts, rejects};

const IMPORT: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";

fn accepts_body(body: &str) {
    accepts(&format!("{IMPORT}{body}"));
}

fn rejects_body(body: &str, expected: &[&str]) {
    rejects(&format!("{IMPORT}{body}"), expected);
}

#[test]
fn every_check_takes_the_values_and_gives_the_type_the_reference_lists() {
    accepts_body(
        "fails ExpectFailure\nfn checks(result: Result<Int, String>, option: Option<Int>, items: Array<Int>) -> Int {\n  try Expect.equal(1i, 1i);\n  try Expect.not_equal(\"a\", \"b\");\n  try Expect.at_most(1i, 2i);\n  try Expect.at_least(2i, 1i);\n  try Expect.contains(items, 1i);\n  let value = try Expect.ok(result);\n  let error = try Expect.err(result);\n  try Expect.fails(result, \"x\");\n  let some = try Expect.some_value(option);\n  try Expect.none(option);\n  return value + some + String.length(error);\n}\n",
    );
}

#[test]
fn the_two_values_of_a_comparison_check_have_one_type() {
    for check in ["equal", "not_equal", "at_most", "at_least"] {
        rejects_body(
            &format!(
                "fails ExpectFailure\nfn f() -> Unit {{\n  try Expect.{check}(1i, \"a\");\n}}\n"
            ),
            &["types.literal.type"],
        );
    }
}

#[test]
fn contains_takes_the_items_first_and_an_item_of_their_type_second() {
    rejects_body(
        "fails ExpectFailure\nfn f(items: Array<Int>) -> Unit {\n  try Expect.contains(1i, items);\n}\n",
        &["types.subtype.none"],
    );
    rejects_body(
        "fails ExpectFailure\nfn f(items: Array<Int>) -> Unit {\n  try Expect.contains(items, \"a\");\n}\n",
        &["types.literal.type"],
    );
}

#[test]
fn ok_gives_the_value_type_and_err_gives_the_error_type() {
    accepts_body(
        "fails ExpectFailure\nfn value(result: Result<Int, String>) -> Int {\n  return try Expect.ok(result);\n}\n\nfails ExpectFailure\nfn error(result: Result<Int, String>) -> String {\n  return try Expect.err(result);\n}\n",
    );
    rejects_body(
        "fails ExpectFailure\nfn f(result: Result<Int, String>) -> String {\n  return try Expect.ok(result);\n}\n",
        &["types.subtype.none", "types.generic.infer"],
    );
    rejects_body(
        "fails ExpectFailure\nfn f(result: Result<Int, String>) -> Int {\n  return try Expect.err(result);\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn fails_takes_a_result_and_an_error_of_its_error_type() {
    accepts_body(
        "fails ExpectFailure\nfn f(result: Result<Int, String>) -> Unit {\n  try Expect.fails(result, \"x\");\n}\n",
    );
    rejects_body(
        "fails ExpectFailure\nfn f(result: Result<Int, String>) -> Unit {\n  try Expect.fails(result, 1i);\n}\n",
        &["types.literal.type"],
    );
}

#[test]
fn some_value_gives_the_option_type_and_none_gives_unit() {
    accepts_body(
        "fails ExpectFailure\nfn value(option: Option<Int>) -> Int {\n  return try Expect.some_value(option);\n}\n\nfails ExpectFailure\nfn nothing(option: Option<Int>) -> Unit {\n  try Expect.none(option);\n}\n",
    );
    rejects_body(
        "fails ExpectFailure\nfn f(option: Option<Int>) -> String {\n  return try Expect.some_value(option);\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn a_check_with_the_wrong_number_of_arguments_is_rejected() {
    rejects_body(
        "fails ExpectFailure\nfn f() -> Unit {\n  try Expect.equal(1i);\n}\n",
        &["expressions.call.positional"],
    );
    rejects_body(
        "fails ExpectFailure\nfn f(option: Option<Int>) -> Unit {\n  try Expect.none(option, option);\n}\n",
        &["expressions.call.positional"],
    );
}

#[test]
fn every_check_fails_with_the_expect_failure_and_is_marked_with_try() {
    for call in [
        "Expect.equal(1i, 1i)",
        "Expect.not_equal(1i, 2i)",
        "Expect.at_most(1i, 2i)",
        "Expect.at_least(2i, 1i)",
        "Expect.contains(items, 1i)",
        "Expect.ok(result)",
        "Expect.err(result)",
        "Expect.fails(result, \"x\")",
        "Expect.some_value(option)",
        "Expect.none(option)",
    ] {
        rejects_body(
            &format!(
                "fails ExpectFailure\nfn f(result: Result<Int, String>, option: Option<Int>, items: Array<Int>) -> Unit {{\n  let _ = {call};\n}}\n"
            ),
            &["failures.try.marked"],
        );
    }
}

#[test]
fn a_function_that_tries_a_check_lists_the_expect_failure() {
    rejects_body(
        "fn f() -> Unit {\n  try Expect.equal(1i, 1i);\n}\n",
        &["failures.fails.complete"],
    );
    rejects_body(
        "type Other =\n  | Broken;\n\nfails Other\nfn f() -> Unit {\n  try Expect.equal(1i, 1i);\n}\n",
        &["failures.fails.complete", "failures.fails.used"],
    );
}

#[test]
fn a_program_builds_and_reads_the_mismatch_variant() {
    accepts_body(
        "fails ExpectFailure\nfn never_equal() -> Unit {\n  fail ExpectFailure.Mismatch { path: \"lines[2].amount\", expected: \"12.50d\", actual: \"12.00d\" };\n}\n\nfn path_of(failure: ExpectFailure) -> String {\n  return match failure {\n    ExpectFailure.Mismatch { path, ... } => path,\n  };\n}\n",
    );
    rejects_body(
        "fn path_of(failure: ExpectFailure) -> String {\n  return match failure {\n    ExpectFailure.Mismatch { path, ... } => 1i,\n  };\n}\n",
        &["types.literal.type"],
    );
}

#[test]
fn a_program_cannot_build_a_value_of_expect() {
    rejects_body(
        "fn f() -> Expect {\n  return Expect {};\n}\n",
        &["types.opaque.build"],
    );
    rejects_body(
        "fn f(expect: Expect) -> Expect {\n  return Expect { ...expect };\n}\n",
        &["types.opaque.spread"],
    );
}

#[test]
fn a_program_can_name_expect_as_a_type() {
    accepts_body("fn f(expect: Expect) -> Unit {\n  let _ = expect;\n}\n");
}
