use tero_resolve::MachineOp;
use tero_types::{CallInfo, CallTarget};

use super::oracle::{analyse_app_with, expect, expect_app, parse_rules};

const COMPLETE: &str = "[capabilities.handler.complete]";
const ARITY: &str = "[capabilities.handler.operation_arity]";
const OPERATION_BODY: &str = "[capabilities.handler.operation_body]";
const CLEANUP_UNIT: &str = "[capabilities.cleanup.unit]";
const TAG_DECLARE: &str = "[capabilities.tag.declare]";
const TAG_INSTALL: &str = "[capabilities.tag.install]";
const MACHINE_IN_SETUP: &str = "[capabilities.handler.machine_in_setup]";

#[test]
fn a_handler_implements_every_operation_of_its_capability_exactly_once() {
    expect_app(
        "handler empty_journal() -> Journal {\n}",
        &[(COMPLETE, "empty_journal")],
    );
    expect_app(
        "handler twice() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  write(text) {\n    let _ = text;\n  }\n}",
        &[(COMPLETE, "write")],
    );
    expect_app(
        "handler extra() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  flush() {\n    let _ = ();\n  }\n}",
        &[(COMPLETE, "flush")],
    );
}

#[test]
fn an_operation_names_as_many_parameters_as_its_declaration() {
    expect_app(
        "handler wide() -> Journal {\n  write(text, extra) {\n    let _ = text;\n    let _ = extra;\n  }\n}",
        &[(ARITY, "write")],
    );
}

#[test]
fn an_operation_body_ends_as_a_function_body_ends() {
    expect_app(
        "handler silent() -> Cache {\n  get(key) {\n    let _ = key;\n  }\n}",
        &[(OPERATION_BODY, "{\n    let _ = key;\n  }")],
    );
    expect_app(
        "handler returning() -> Journal {\n  write(text) {\n    let _ = text;\n    return ();\n  }\n}",
        &[(OPERATION_BODY, "return ();")],
    );
}

#[test]
fn a_cleanup_block_gives_unit() {
    expect_app(
        "handler tidy() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  cleanup {\n    return ();\n  }\n}",
        &[(CLEANUP_UNIT, "return ();")],
    );
    expect_app(
        "handler tidy() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n\n  cleanup {\n    let _ = ();\n  }\n}",
        &[],
    );
}

#[test]
fn a_tag_is_an_empty_record_type() {
    expect_app(
        "type Named = {\n  label: String,\n};\n\nneeds Cache<Named>\nfn read() -> Int {\n  return Cache<Named>.get(\"k\");\n}",
        &[(TAG_DECLARE, "Named")],
    );
    expect_app(
        "needs Cache<Primary>\nfn read() -> Int {\n  return Cache<Primary>.get(\"k\");\n}",
        &[],
    );
}

#[test]
fn a_for_clause_names_the_capability_the_handler_implements() {
    expect_app(
        "fn install() -> Unit {\n  with memory_cache() for Db<Primary>;\n}",
        &[
            (TAG_INSTALL, "Db<Primary>"),
            (
                "[capabilities.with.unused]",
                "with memory_cache() for Db<Primary>",
            ),
        ],
    );
    expect_app(
        "fn install() -> Unit {\n  with memory_cache() for Cache<Primary>;\n  let _ = Cache<Primary>.get(\"k\");\n}",
        &[],
    );
}

#[test]
fn starting_a_machine_in_handler_setup_breaks_the_rule() {
    let found = analyse_app_with(
        "type Counter = {\n  value: Int,\n};\n\nfn start_counter() -> Int {\n  return 1i;\n}\n\nhandler counting() -> Cache {\n  let started = start_counter();\n\n  get(key) {\n    let _ = key;\n    return started;\n  }\n}",
        |fixture| {
            let call = fixture.expr_id("start_counter()");
            let machine = fixture.def_id("Counter");
            fixture.typed.calls.insert(
                call,
                CallInfo {
                    target: CallTarget::Machine {
                        machine,
                        op: MachineOp::Start,
                    },
                    type_args: Vec::new(),
                    fails: Vec::new(),
                    implicit_needs: Vec::new(),
                },
            );
        },
    );
    expect(
        found,
        &[
            ("[capabilities.handler.needs]", "start_counter()"),
            (MACHINE_IN_SETUP, "start_counter()"),
        ],
    );
}

#[test]
fn the_parser_reports_the_declaration_forms_of_effects_and_handlers() {
    let cases: [(&str, &str); 3] = [
        (
            "effect Log {\n  write(text: String) -> Unit;\n}\nhandler h() -> Log {\n  write(text: String) -> Unit {\n    let _ = text;\n  }\n}",
            "[capabilities.handler.operation_types]",
        ),
        (
            "effect Log\n  write(text: String) -> Unit;",
            "[capabilities.effect.form]",
        ),
        (
            "handler h() -> Journal {\n  write(text) {\n    let _ = text;\n  };\n}",
            "[capabilities.handler.form]",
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
