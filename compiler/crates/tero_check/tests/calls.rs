mod support;

use support::{accepts, check_source, rejects};
use tero_base::{BuildMode, VirtualProject};
use tero_types::{CallTarget, WithSource};

#[test]
fn within_needs_the_clock_of_its_caller() {
    let outcome = check_source(
        "needs Clock, Tasks\nfails TimedOut\nfn bounded() -> Int {\n  return try Tasks.within(Duration.seconds(1i), () => 1i);\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let within = outcome
        .typed
        .calls
        .values()
        .find(|call| !call.implicit_needs.is_empty())
        .expect("a call with an implicit need");
    assert_eq!(within.implicit_needs.len(), 1);
    assert!(matches!(within.target, CallTarget::Operation { .. }));
    assert_eq!(within.fails.len(), 1);
}

#[test]
fn a_tagged_capability_call_names_its_tag() {
    let outcome = check_source(
        "type Primary = {};\n\neffect Db {\n  find(id: Int) -> Int;\n}\n\nneeds Db<Primary>\nfn read() -> Int {\n  return Db<Primary>.find(1i);\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let call = outcome
        .typed
        .calls
        .values()
        .find(|call| matches!(call.target, CallTarget::Operation { .. }))
        .expect("operation call");
    let CallTarget::Operation { capability, .. } = call.target else {
        unreachable!()
    };
    assert!(capability.tag.is_some());
}

#[test]
fn a_handler_group_provides_every_capability_of_its_installs() {
    let source = "effect Log {\n  size() -> Int;\n}\n\neffect Mail {\n  count() -> Int;\n}\n\nhandler log_one() -> Log {\n  size() {\n    return 1i;\n  }\n}\n\nhandler mail_one() -> Mail {\n  count() {\n    return 1i;\n  }\n}\n\nhandler both() {\n  with log_one();\n  with mail_one();\n}\n\nfn run_all() -> Int {\n  with both();\n  return Log.size() + Mail.count();\n}\n";
    let outcome = check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let group = outcome
        .typed
        .withs
        .values()
        .find(|info| matches!(info.source, WithSource::HandlerGroup(_)))
        .expect("group with");
    assert_eq!(group.provides.len(), 2);
}

#[test]
fn a_with_block_gives_its_value() {
    accepts(
        "effect Log {\n  size() -> Int;\n}\n\nhandler log_one() -> Log {\n  size() {\n    return 1i;\n  }\n}\n\nneeds Log\nfn read() -> Int {\n  return Log.size();\n}\n\nfn run_all() -> Int {\n  let value = with log_one() {\n    return read();\n  };\n  return value;\n}\n",
    );
}

#[test]
fn a_failing_handler_setup_is_recorded() {
    let source = "type Down =\n  | Offline;\n\neffect Log {\n  size() -> Int;\n}\n\nfails Down\nfn probe() -> Int {\n  fail Down.Offline;\n}\n\nfails Down\nhandler remote_log() -> Log {\n  let seed = try probe();\n\n  size() {\n    return seed;\n  }\n}\n\nfails Down\nfn run_all() -> Int {\n  with try remote_log();\n  return Log.size();\n}\n";
    let outcome = check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let with = outcome.typed.withs.values().next().expect("with");
    assert_eq!(with.setup_fails.len(), 1);
}

#[test]
fn test_bodies_are_typed_in_a_test_build() {
    let project = VirtualProject::new()
        .with_file(
            "app/a.tero",
            "fn double(value: Int) -> Int {\n  return value + value;\n}\n",
        )
        .with_file(
            "app/a_test.tero",
            "from \"@tero/test\" import { Expect };\n\ntest \"doubles\" {\n  let result = double(2i);\n  try Expect.equal(result, 4i);\n  let bad = result + \"x\";\n}\n",
        );
    let outcome = support::run(&project, BuildMode::Tests { integration: true });
    assert_eq!(
        outcome.rules(),
        ["[expressions.arithmetic.same_type]"],
        "{}",
        outcome.render()
    );
}

#[test]
fn one_fault_gives_one_diagnostic() {
    rejects(
        "fn bad(flag: Bool) -> Int {\n  let doubled = flag + 1i;\n  return doubled * 2i;\n}\n",
        &["expressions.arithmetic.same_type"],
    );
    rejects(
        "type P = { x: Int };\n\nfn bad() -> Int {\n  let point = P { x: \"a\", y: 2i };\n  return point.x + point.y;\n}\n",
        &[
            "types.literal.type",
            "types.record.build",
            "expressions.field.record",
        ],
    );
}

#[test]
fn unknown_names_do_not_cascade() {
    accepts(
        "fn fine(items: Array<Int>) -> Array<Int> {\n  return Array.map(items, (item) => item + 1i);\n}\n",
    );
}

#[test]
fn constants_are_not_values_of_other_constants_in_a_cycle() {
    let outcome = check_source(
        "let first = second;\nlet second = first;\n\nfn read() -> Int {\n  return 1i;\n}\n",
    );
    assert_eq!(
        outcome.rules(),
        ["[bindings.constant.compile_time]"],
        "{}",
        outcome.render()
    );
}
