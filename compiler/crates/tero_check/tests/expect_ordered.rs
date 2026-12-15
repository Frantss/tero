mod support;

use support::{accepts, rejects};

const ORDERED: &str = "host.test.expect_ordered";

const IMPORT: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\ntype Stage =\n  | Gentle\n  | Firm;\n\ntype Code = brand Int;\n\ntype Label = brand String;\n\ntype Due = brand Date;\n\ntype Length = brand Duration;\n\ntype Flag = brand Bool;\n\ntype Wrapped = brand Code;\n\ntype Invoice = { amount: Decimal };\n\n";

fn accepts_body(body: &str) {
    accepts(&format!("{IMPORT}{body}"));
}

fn rejects_body(body: &str, expected: &[&str]) {
    rejects(&format!("{IMPORT}{body}"), expected);
}

fn call(check: &str, actual: &str, limit: &str) -> String {
    format!(
        "fails ExpectFailure\nfn f() -> Unit {{\n  try Expect.{check}({actual}, {limit});\n}}\n"
    )
}

#[test]
fn every_type_with_built_in_ordering_is_accepted_by_both_checks() {
    let cases = [
        ("1i", "2i"),
        ("1.5f", "2.5f"),
        ("1.50d", "2.50d"),
        ("\"a\"", "\"b\""),
        ("@2026-12-14", "@2026-12-15"),
        ("@09:00:00", "@10:00:00"),
        ("@2026-12-14T09:00:00", "@2026-12-14T10:00:00"),
        ("@2026-12-14T09:00:00Z", "@2026-12-14T10:00:00Z"),
        ("Duration.seconds(1i)", "Duration.seconds(2i)"),
        ("Code { value: 1i }", "Code { value: 2i }"),
        ("Label { value: \"a\" }", "Label { value: \"b\" }"),
        ("Due { value: @2026-12-14 }", "Due { value: @2026-12-15 }"),
        (
            "Length { value: Duration.seconds(1i) }",
            "Length { value: Duration.seconds(2i) }",
        ),
    ];
    for check in ["at_most", "at_least"] {
        for (actual, limit) in cases {
            accepts_body(&call(check, actual, limit));
        }
    }
}

#[test]
fn year_month_and_zoned_date_time_values_are_accepted() {
    for check in ["at_most", "at_least"] {
        accepts_body(&format!(
            "fails ExpectFailure\nfn f(first: YearMonth, second: YearMonth, early: ZonedDateTime, late: ZonedDateTime) -> Unit {{\n  try Expect.{check}(first, second);\n  try Expect.{check}(early, late);\n}}\n"
        ));
    }
}

#[test]
fn a_type_without_built_in_ordering_is_a_compile_error_for_both_checks() {
    let cases = [
        ("Stage.Gentle", "Stage.Firm"),
        ("true", "false"),
        ("Invoice { amount: 1.0d }", "Invoice { amount: 2.0d }"),
        ("[1i]", "[2i]"),
        ("Flag { value: true }", "Flag { value: false }"),
        (
            "Wrapped { value: Code { value: 1i } }",
            "Wrapped { value: Code { value: 2i } }",
        ),
    ];
    for check in ["at_most", "at_least"] {
        for (actual, limit) in cases {
            rejects_body(&call(check, actual, limit), &[ORDERED]);
        }
    }
}

#[test]
fn month_day_time_zone_unit_and_function_types_have_no_built_in_ordering() {
    for check in ["at_most", "at_least"] {
        for ty in [
            "MonthDay",
            "TimeZone",
            "Unit",
            "Ordering",
            "(Int) => Int",
            "Result<Int, String>",
            "Option<Int>",
            "Array<Int>",
            "Map<Int, Int>",
            "Set<Int>",
        ] {
            rejects_body(
                &format!(
                    "fails ExpectFailure\nfn f(first: {ty}, second: {ty}) -> Unit {{\n  try Expect.{check}(first, second);\n}}\n"
                ),
                &[ORDERED],
            );
        }
    }
}

#[test]
fn the_error_is_reported_once_at_the_call() {
    let source = format!(
        "{IMPORT}fails ExpectFailure\nfn f() -> Unit {{\n  try Expect.at_most(Stage.Gentle, Stage.Firm);\n}}\n"
    );
    let outcome = support::check_source(&source);
    assert_eq!(
        outcome.rules(),
        ["[host.test.expect_ordered]"],
        "{}",
        outcome.render()
    );
    let span = outcome.diagnostics[0].span;
    let start = source.find("Expect.at_most").expect("call");
    assert_eq!(span.start as usize, start);
}

#[test]
fn the_other_checks_still_take_any_type() {
    accepts_body(
        "fails ExpectFailure\nfn f(items: Array<Stage>) -> Unit {\n  try Expect.equal(Stage.Gentle, Stage.Firm);\n  try Expect.not_equal(Stage.Gentle, Stage.Firm);\n  try Expect.contains(items, Stage.Firm);\n}\n",
    );
}

const WRAPPERS: &str = "fails ExpectFailure\nfn within<T>(actual: T, limit: T) -> Unit {\n  try Expect.at_most(actual, limit);\n}\n\nfails ExpectFailure\nfn beyond<T>(actual: T, limit: T) -> Unit {\n  try Expect.at_least(actual, limit);\n}\n\nfails ExpectFailure\nfn middle<U>(actual: U, limit: U) -> Unit {\n  try within(actual, limit);\n}\n\nfails ExpectFailure\nfn outer<V>(actual: V, limit: V) -> Unit {\n  try middle(actual, limit);\n  try beyond(actual, limit);\n}\n\n";

fn wrapped(statement: &str) -> String {
    format!("{WRAPPERS}fails ExpectFailure\nfn use_it() -> Unit {{\n  {statement}\n}}\n")
}

#[test]
fn a_generic_wrapper_is_checked_at_each_use_through_every_level() {
    accepts_body(&wrapped("try within(1i, 2i);"));
    accepts_body(&wrapped(
        "try beyond(Code { value: 1i }, Code { value: 2i });",
    ));
    accepts_body(&wrapped("try middle(\"a\", \"b\");"));
    accepts_body(&wrapped("try outer(@2026-12-14, @2026-12-15);"));
    rejects_body(
        &wrapped("try within(Stage.Gentle, Stage.Firm);"),
        &[ORDERED],
    );
    rejects_body(&wrapped("try beyond(true, false);"), &[ORDERED]);
    rejects_body(
        &wrapped("try middle(Stage.Gentle, Stage.Firm);"),
        &[ORDERED],
    );
    rejects_body(&wrapped("try outer(Stage.Gentle, Stage.Firm);"), &[ORDERED]);
    rejects_body(
        &wrapped("try outer(Flag { value: true }, Flag { value: false });"),
        &[ORDERED],
    );
}

#[test]
fn a_wrapper_nobody_calls_with_an_unordered_type_is_accepted() {
    accepts_body(WRAPPERS);
}

#[test]
fn a_wrapper_use_that_nothing_reaches_is_still_rejected() {
    rejects_body(
        &format!(
            "{WRAPPERS}fails ExpectFailure\nfn never_called() -> Unit {{\n  try outer(Stage.Gentle, Stage.Firm);\n}}\n"
        ),
        &[ORDERED],
    );
}

#[test]
fn a_wrapper_of_a_collection_of_its_type_parameter_is_rejected_at_the_wrapper() {
    rejects_body(
        "fails ExpectFailure\nfn many<T>(actual: Array<T>, limit: Array<T>) -> Unit {\n  try Expect.at_most(actual, limit);\n}\n",
        &[ORDERED],
    );
}

#[test]
fn a_wrapper_that_passes_a_concrete_type_is_checked_inside_the_wrapper() {
    rejects_body(
        "fails ExpectFailure\nfn within<T>(actual: T, limit: T) -> Unit {\n  let _ = actual;\n  let _ = limit;\n  try Expect.at_most(Stage.Gentle, Stage.Firm);\n}\n",
        &[ORDERED],
    );
}

#[test]
fn functions_with_the_same_spelling_that_are_not_the_checks_are_unaffected() {
    accepts_body(
        "type Bound = {};\n\nfn Bound.at_most<T>(actual: T, limit: T) -> Unit {\n  let _ = actual;\n  let _ = limit;\n}\n\nfn Bound.at_least<T>(actual: T, limit: T) -> Unit {\n  let _ = actual;\n  let _ = limit;\n}\n\nfn at_most<T>(actual: T, limit: T) -> Unit {\n  let _ = actual;\n  let _ = limit;\n}\n\nfn at_least<T>(actual: T, limit: T) -> Unit {\n  let _ = actual;\n  let _ = limit;\n}\n\nfn f() -> Unit {\n  Bound.at_most(Stage.Gentle, Stage.Firm);\n  Bound.at_least(Stage.Gentle, Stage.Firm);\n  at_most(Stage.Gentle, Stage.Firm);\n  at_least(Stage.Gentle, Stage.Firm);\n}\n",
    );
}
