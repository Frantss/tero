use tero_types::Ty;

use crate::capabilities::oracle::{analyse_app_with, expect_app, parse_rules};

const COMPLETE: &str = "[failures.fails.complete]";
const USED: &str = "[failures.fails.used]";
const MARKED: &str = "[failures.try.marked]";
const ONE_CALL: &str = "[failures.try.one_call]";
const ONE_PER_STATEMENT: &str = "[failures.try.one_per_statement]";
const PIPE: &str = "[failures.try.pipe]";
const CATCH_REST: &str = "[failures.catch.rest]";
const ONLY_SUM: &str = "[failures.type.only_sum]";
const LAMBDA: &str = "[failures.lambda.no_fail]";
const CLEANUP: &str = "[capabilities.cleanup.no_fail]";
const OPERATION_FAILS: &str = "[capabilities.handler.operation_fails]";
const WITH_FAILS: &str = "[capabilities.with.fails]";
const FAIL_FORM: &str = "[failures.fail.form]";

const HELPERS: &str = "fn double(value: Int) -> Int {\n  return value;\n}\n\nfn apply(run: () => Unit) -> Unit {\n  run();\n}\n\ntype Pair = {\n  first: Unit,\n  second: Unit,\n};\n\nneeds Archive, Mailer\nfails MailFailure, StoreFailure\nfn deliver() -> Unit {\n  try Mailer.send(\"x\");\n  try Archive.save(\"y\");\n}\n\nneeds Archive\nfails StoreFailure\nhandler archived() -> Journal {\n  let saved = try Archive.save(\"init\");\n\n  write(text) {\n    let _ = text;\n  }\n}\n\nfails E\nfn unwrap<T, E>(result: Result<T, E>) -> T {\n  return match result {\n    Result.Ok { value } => value,\n    Result.Err { error } => fail error,\n  };\n}\n";

fn app(source: &str, expected: &[(&str, &str)]) {
    expect_app(&format!("{HELPERS}\n{source}"), expected);
}

#[test]
fn a_function_lists_every_failure_it_can_end_with() {
    app(
        "needs Mailer\nfails MailFailure\nfn notify() -> Unit {\n  try Mailer.send(\"x\");\n}",
        &[],
    );
    app(
        "needs Mailer\nfn notify() -> Unit {\n  try Mailer.send(\"x\");\n}",
        &[(COMPLETE, "Mailer.send(\"x\")")],
    );
}

#[test]
fn a_failure_is_reported_once_however_often_it_occurs() {
    app(
        "needs Mailer\nfn notify() -> Unit {\n  try Mailer.send(\"a\");\n  try Mailer.send(\"b\");\n}",
        &[(COMPLETE, "Mailer.send(\"a\")")],
    );
}

#[test]
fn a_fails_line_lists_only_what_the_function_can_end_with() {
    app(
        "needs Mailer\nfails MailFailure, StoreFailure\nfn notify() -> Unit {\n  try Mailer.send(\"x\");\n}",
        &[(USED, "StoreFailure")],
    );
    app(
        "fails MailFailure\nfn quiet() -> Unit {\n  let _ = ();\n}",
        &[(USED, "MailFailure")],
    );
}

#[test]
fn fail_adds_the_type_of_its_value() {
    app(
        "fails MailFailure\nfn refuse() -> Unit {\n  fail MailFailure.Unreachable;\n}",
        &[],
    );
    app(
        "fn refuse() -> Unit {\n  fail MailFailure.Unreachable;\n}",
        &[(COMPLETE, "fail MailFailure.Unreachable")],
    );
}

#[test]
fn only_a_sum_type_is_failed_with_or_listed() {
    app(
        "fails MailFailure\nfn refuse(reason: String) -> Unit {\n  fail reason;\n}",
        &[(ONLY_SUM, "reason")],
    );
    app(
        "fails String\nfn refuse(code: String) -> Unit {\n  fail code;\n}",
        &[(ONLY_SUM, "String"), (ONLY_SUM, "code")],
    );
}

#[test]
fn a_union_typed_value_is_failed_with_when_the_fails_line_lists_every_member() {
    let found = analyse_app_with(
        &format!(
            "{HELPERS}\nfails MailFailure, StoreFailure\nfn refuse(reason: String) -> Unit {{\n  fail reason;\n}}"
        ),
        |fixture| {
            let mail = fixture.def_id("MailFailure");
            let store = fixture.def_id("StoreFailure");
            let mail_ty = fixture.typed.types.intern(Ty::Named {
                def: mail,
                args: Vec::new(),
            });
            let store_ty = fixture.typed.types.intern(Ty::Named {
                def: store,
                args: Vec::new(),
            });
            let union = fixture.typed.types.union(&[mail_ty, store_ty]).unwrap();
            let value = fixture.expr_id("reason");
            fixture.typed.expr_types.insert(value, union);
        },
    );
    crate::capabilities::oracle::expect(found, &[]);
}

#[test]
fn a_union_typed_value_needs_every_member_in_the_fails_line() {
    let found = analyse_app_with(
        &format!(
            "{HELPERS}\nfails MailFailure\nfn refuse(reason: String) -> Unit {{\n  fail reason;\n}}"
        ),
        |fixture| {
            let mail = fixture.def_id("MailFailure");
            let store = fixture.def_id("StoreFailure");
            let mail_ty = fixture.typed.types.intern(Ty::Named {
                def: mail,
                args: Vec::new(),
            });
            let store_ty = fixture.typed.types.intern(Ty::Named {
                def: store,
                args: Vec::new(),
            });
            let union = fixture.typed.types.union(&[mail_ty, store_ty]).unwrap();
            let value = fixture.expr_id("reason");
            fixture.typed.expr_types.insert(value, union);
        },
    );
    assert!(
        found.iter().any(|reported| reported.rule == COMPLETE),
        "a member missing from the fails line is reported"
    );
}

#[test]
fn a_call_that_can_fail_is_marked() {
    app(
        "needs Mailer\nfails MailFailure\nfn notify() -> Unit {\n  Mailer.send(\"x\");\n}",
        &[(MARKED, "Mailer.send(\"x\")")],
    );
}

#[test]
fn try_marks_the_one_call_it_stands_before() {
    app(
        "needs Db\nfails StoreFailure\nfn stored() -> Int {\n  return try double(Db.find(1i));\n}",
        &[(ONE_CALL, "Db.find(1i)")],
    );
    app(
        "needs Db\nfails StoreFailure\nfn stored() -> Int {\n  let found = try Db.find(1i);\n  return double(found);\n}",
        &[],
    );
}

#[test]
fn a_statement_holds_one_call_that_can_fail() {
    app(
        "needs Archive, Mailer\nfails MailFailure, StoreFailure\nfn both() -> Pair {\n  return Pair { first: try Mailer.send(\"a\"), second: try Archive.save(\"b\") };\n}",
        &[(ONE_PER_STATEMENT, "Archive.save(\"b\")")],
    );
    app(
        "needs Archive, Mailer\nfails MailFailure, StoreFailure\nfn both() -> Pair {\n  let first = try Mailer.send(\"a\");\n  let second = try Archive.save(\"b\");\n  return Pair { first, second };\n}",
        &[],
    );
}

#[test]
fn the_statements_of_a_block_inside_a_statement_are_counted_on_their_own() {
    app(
        "needs Archive, Mailer\nfails MailFailure, StoreFailure\nfn both(flag: Bool) -> Unit {\n  match flag {\n    true => {\n      try Mailer.send(\"a\");\n      try Archive.save(\"b\");\n    },\n    false => (),\n  };\n}",
        &[],
    );
}

#[test]
fn a_function_value_is_counted_apart_from_the_statement_that_holds_it() {
    app(
        "needs Mailer\nfn price() -> Unit {\n  let sent = catch Mailer.send(\"a\");\n  apply(() => {\n    let _ = catch Mailer.send(\"b\");\n  },);\n}",
        &[],
    );
    app(
        "needs Mailer\nfn price() -> Unit {\n  apply(() => {\n    let _ = catch Mailer.send(\"b\");\n    let _ = catch Mailer.send(\"c\");\n  },);\n}",
        &[],
    );
}

#[test]
fn a_pipe_step_that_can_fail_carries_its_own_mark() {
    app(
        "needs Db\nfails StoreFailure\nfn stored() -> Int {\n  return 1i\n    |> try Db.find(%)\n    |> double(%);\n}",
        &[],
    );
    app(
        "needs Db\nfails StoreFailure\nfn stored() -> Int {\n  return 1i\n    |> Db.find(%)\n    |> double(%);\n}",
        &[(PIPE, "Db.find(%)")],
    );
}

#[test]
fn catch_gives_a_result_and_needs_no_fails_line() {
    app(
        "needs Mailer\nfn once() -> Unit {\n  let sent = catch Mailer.send(\"x\");\n}",
        &[],
    );
    app(
        "needs Archive, Mailer\nfn once() -> Unit {\n  let outcome = catch {\n    try Mailer.send(\"a\");\n    try Archive.save(\"b\");\n    return 1i;\n  };\n}",
        &[],
    );
}

#[test]
fn a_partial_catch_passes_the_rest_on_and_is_marked() {
    app(
        "needs Archive, Mailer\nfails StoreFailure\nfn once() -> Unit {\n  let sent = try catch<MailFailure> deliver();\n}",
        &[],
    );
    app(
        "needs Archive, Mailer\nfails StoreFailure\nfn once() -> Unit {\n  let sent = catch<MailFailure> deliver();\n}",
        &[(CATCH_REST, "catch<MailFailure> deliver()")],
    );
    app(
        "needs Archive, Mailer\nfn once() -> Unit {\n  let sent = try catch<MailFailure> deliver();\n}",
        &[(COMPLETE, "catch<MailFailure> deliver()")],
    );
}

#[test]
fn try_else_fails_with_the_type_of_the_mapped_value() {
    app(
        "needs Mailer\nfails StoreFailure\nfn mapped() -> Unit {\n  try Mailer.send(\"x\") else (error) => StoreFailure.Locked;\n}",
        &[],
    );
    app(
        "needs Mailer\nfails MailFailure\nfn mapped() -> Unit {\n  try Mailer.send(\"x\") else (error) => StoreFailure.Locked;\n}",
        &[(COMPLETE, "Mailer.send(\"x\")"), (USED, "MailFailure")],
    );
}

#[test]
fn a_function_value_can_not_fail() {
    app(
        "needs Mailer\nfails MailFailure\nfn each() -> Unit {\n  apply(() => try Mailer.send(\"x\"));\n}",
        &[(LAMBDA, "try Mailer.send(\"x\")")],
    );
    app(
        "fn each() -> Unit {\n  apply(() => fail MailFailure.Unreachable);\n}",
        &[(LAMBDA, "fail MailFailure.Unreachable")],
    );
    app(
        "needs Mailer\nfn each() -> Unit {\n  apply(() => Mailer.send(\"x\"));\n}",
        &[(MARKED, "Mailer.send(\"x\")")],
    );
    app(
        "needs Mailer\nfn each() -> Unit {\n  apply(() => {\n    let _ = catch Mailer.send(\"x\");\n  },);\n}",
        &[],
    );
}

#[test]
fn a_cleanup_block_can_not_fail() {
    app(
        "needs Archive\nhandler tidy() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  cleanup {\n    try Archive.save(\"done\");\n  }\n}",
        &[(CLEANUP, "try Archive.save(\"done\")")],
    );
    app(
        "needs Archive\nhandler tidy() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  cleanup {\n    let _ = catch Archive.save(\"done\");\n  }\n}",
        &[],
    );
}

#[test]
fn a_handler_operation_fails_only_with_the_failures_of_its_declaration() {
    app(
        "handler refusing() -> Mailer {\n  send(text) {\n    let _ = text;\n    fail MailFailure.Unreachable;\n  }\n}",
        &[],
    );
    app(
        "handler refusing() -> Mailer {\n  send(text) {\n    let _ = text;\n    fail StoreFailure.Locked;\n  }\n}",
        &[(OPERATION_FAILS, "fail StoreFailure.Locked")],
    );
}

#[test]
fn putting_in_place_a_handler_whose_setup_can_fail_is_marked() {
    app(
        "needs Archive\nfails StoreFailure\nfn install() -> Unit {\n  with try archived();\n  Journal.write(\"x\");\n}",
        &[],
    );
    app(
        "needs Archive\nfails StoreFailure\nfn install() -> Unit {\n  with archived();\n  Journal.write(\"x\");\n}",
        &[(WITH_FAILS, "with archived()")],
    );
    app(
        "needs Archive\nfn install() -> Unit {\n  with try archived();\n  Journal.write(\"x\");\n}",
        &[(COMPLETE, "with try archived()")],
    );
}

#[test]
fn a_handler_group_lists_the_failures_of_its_with_try_lines() {
    app(
        "needs Archive\nfails StoreFailure\nhandler world() {\n  with try archived();\n}",
        &[],
    );
    app(
        "needs Archive\nhandler world() {\n  with try archived();\n}",
        &[(COMPLETE, "with try archived()")],
    );
    app(
        "needs Archive\nfails StoreFailure\nfn install() -> Unit {\n  with try world();\n  Journal.write(\"x\");\n}\nneeds Archive\nfails StoreFailure\nhandler world() {\n  with try archived();\n}",
        &[],
    );
}

#[test]
fn a_handler_setup_lists_its_failures_in_the_fails_line_of_the_handler() {
    app(
        "needs Archive\nhandler bare() -> Journal {\n  let saved = try Archive.save(\"init\");\n\n  write(text) {\n    let _ = text;\n  }\n}",
        &[(COMPLETE, "Archive.save(\"init\")")],
    );
}

#[test]
fn a_generic_failure_type_is_filled_by_the_use() {
    app(
        "fails MailFailure\nfn sent_or_fail(sent: Result<Unit, MailFailure>) -> Unit {\n  try unwrap(sent);\n}",
        &[],
    );
    app(
        "fn sent_or_fail(sent: Result<Unit, MailFailure>) -> Unit {\n  try unwrap(sent);\n}",
        &[(COMPLETE, "unwrap(sent)")],
    );
    app(
        "fails E\nfn relay<T, E>(first: Result<T, E>) -> T {\n  return try unwrap(first);\n}",
        &[],
    );
    app(
        "fails MailFailure\nfn relay<T, E>(first: Result<T, E>) -> T {\n  return try unwrap(first);\n}",
        &[(COMPLETE, "unwrap(first)"), (USED, "MailFailure")],
    );
}

#[test]
fn fail_is_a_statement_or_a_match_arms_value() {
    app(
        "fails MailFailure\nfn pick(flag: Bool) -> Int {\n  return match flag {\n    true => 1i,\n    false => fail MailFailure.Unreachable,\n  };\n}",
        &[],
    );
    app(
        "fails MailFailure\nfn pick() -> Unit {\n  let nothing = fail MailFailure.Unreachable;\n}",
        &[(FAIL_FORM, "fail MailFailure.Unreachable")],
    );
}

#[test]
fn the_failure_facts_of_each_body_are_recorded() {
    let found = analyse_app_with(
        &format!(
            "{HELPERS}\nneeds Archive, Mailer\nfails MailFailure, StoreFailure\nfn both() -> Unit {{\n  try deliver();\n}}"
        ),
        |_| {},
    );
    crate::capabilities::oracle::expect(found, &[]);
    let mut fixture = crate::capabilities::oracle::Fixture::new(&[(
        "app/main.tero",
        &format!(
            "{}\n{HELPERS}\nneeds Archive, Mailer\nfails MailFailure, StoreFailure\nfn both() -> Unit {{\n  try deliver();\n}}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}",
            crate::capabilities::oracle::WORLD
        ),
    )]);
    fixture.run(&[crate::failures::check]);
    let both = fixture.def_id("both");
    assert_eq!(fixture.typed.bodies[&both].fails.len(), 2);
}

#[test]
fn the_parser_reports_the_syntax_rules_of_failures_and_effects() {
    let cases: [(&str, &str); 9] = [
        (
            "fn describe(failure: MailFailure | StoreFailure) -> Unit {\n  let _ = ();\n}",
            "[failures.union.where]",
        ),
        (
            "fails MailFailure | StoreFailure\nfn deliver() -> Unit {\n  let _ = ();\n}",
            "[failures.fails.no_union]",
        ),
        (
            "fn f() -> Unit {\n  try { let _ = (); };\n}",
            "[failures.keyword.scope]",
        ),
        (
            "fn f() -> Unit {\n  try with memory_journal();\n}",
            "[capabilities.with.fails_form]",
        ),
        (
            "needs Journal\neffect Log {\n  write(text: String) -> Unit;\n}",
            "[capabilities.effect.only_failures]",
        ),
        (
            "effect Log {\n  write(text) -> Unit;\n}",
            "[capabilities.effect.signature]",
        ),
        (
            "effect Log {\n  write(text: String) -> Unit\n}",
            "[capabilities.effect.operation]",
        ),
        ("handler empty() {\n}", "[capabilities.group.not_empty]"),
        (
            "handler h() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n  let late = 1i;\n}",
            "[capabilities.handler.body_order]",
        ),
    ];
    for (source, rule) in cases {
        let found = parse_rules(source);
        assert!(
            found.iter().any(|code| code == rule),
            "{rule} not in {found:?} for {source}"
        );
    }
}

#[test]
fn nothing_is_reported_about_calls_the_type_checker_left_out() {
    let found = analyse_app_with(
        &format!(
            "{HELPERS}\nneeds Mailer\nfails MailFailure, StoreFailure\nfn notify() -> Unit {{\n  try Mailer.send(\"x\");\n}}"
        ),
        |fixture| {
            fixture.typed.calls.clear();
            fixture.typed.withs.clear();
        },
    );
    crate::capabilities::oracle::expect(found, &[]);
}

const TEST_IMPORT: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const BROKEN: &str = "type Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\n";

fn test_body_failures(source: &str) -> (Vec<String>, usize) {
    let mut fixture = crate::capabilities::oracle::Fixture::new(&[(
        "app/example_test.tero",
        &format!("{TEST_IMPORT}{BROKEN}{source}"),
    )]);
    let found = fixture.run(&[crate::failures::check]);
    let rules = found.into_iter().map(|found| found.rule).collect();
    let test = fixture.def_id("subject");
    (rules, fixture.typed.bodies[&test].fails.len())
}

#[test]
fn a_test_records_every_failure_its_body_can_end_with() {
    assert_eq!(
        test_body_failures("test \"subject\" {\n  try Expect.equal(1i, 1i);\n}\n"),
        (Vec::new(), 1)
    );
    assert_eq!(
        test_body_failures(
            "test \"subject\" {\n  try Expect.equal(1i, 1i);\n  try explode();\n  try Expect.equal(2i, 2i);\n}\n"
        ),
        (Vec::new(), 2)
    );
}

#[test]
fn a_test_that_cannot_fail_records_no_failure() {
    assert_eq!(
        test_body_failures("test \"subject\" {\n  let _ = 1i;\n}\n"),
        (Vec::new(), 0)
    );
}

#[test]
fn a_failure_a_test_catches_is_not_recorded() {
    assert_eq!(
        test_body_failures("test \"subject\" {\n  let _ = catch explode();\n}\n"),
        (Vec::new(), 0)
    );
}

#[test]
fn a_call_in_a_test_that_can_fail_must_be_marked() {
    assert_eq!(
        test_body_failures("test \"subject\" {\n  Expect.equal(1i, 1i);\n}\n"),
        (vec![MARKED.to_string()], 1)
    );
}
