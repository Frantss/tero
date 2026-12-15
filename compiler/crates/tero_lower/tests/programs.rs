mod support;

use support::*;
use tero_base::{BuildMode, Code};
use tero_core::{BlockEnd, Callee, Expr, FunctionKind, Program};
use tero_driver::{Stop, compile};
use tero_library::IntrinsicFunction;

fn compile_program(name: &str) -> (Vec<String>, Vec<Code>, Option<Program>) {
    let compilation = compile(&read_program(name), BuildMode::Program, Stop::AfterLower);
    let messages = compilation
        .diagnostics
        .iter()
        .map(|d| d.render(&compilation.sources))
        .collect();
    let codes = compilation.diagnostics.iter().map(|d| d.code).collect();
    (messages, codes, compilation.core)
}

fn lowers_and_validates(name: &str) {
    let (messages, _, core) = compile_program(name);
    assert!(messages.is_empty(), "{name}: {}", messages.join("\n"));
    let core = core.unwrap_or_else(|| panic!("{name} does not lower"));
    tero_core::validate(&core).expect("a valid program");
    snapshot(&format!("program_{name}"), &core);
}

#[test]
fn hello_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("hello");
}

#[test]
fn greeter_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("greeter");
}

#[test]
fn stages_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("stages");
}

#[test]
fn refunds_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("refunds");
}

const PLAIN_TESTS: BuildMode = BuildMode::Tests { integration: false };

#[test]
fn stage_tests_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("stage_tests");
}

#[test]
fn stage_tests_in_program_mode_lists_no_test_and_enters_at_main() {
    let (messages, _, core) = compile_program("stage_tests");
    assert!(messages.is_empty(), "{}", messages.join("\n"));
    let core = core.expect("a Core program");
    assert!(core.tests.is_empty());
    assert!(core.suites.is_empty());
    assert_eq!(core.function(core.entry).kind, FunctionKind::Entry);
    assert!(
        core.functions
            .iter()
            .all(|function| function.kind != FunctionKind::Test)
    );
}

#[test]
fn stage_tests_in_tests_mode_lowers_validates_and_matches_its_snapshot() {
    let compilation = compile(&read_program("stage_tests"), PLAIN_TESTS, Stop::AfterLower);
    let messages: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|d| d.render(&compilation.sources))
        .collect();
    assert!(messages.is_empty(), "{}", messages.join("\n"));
    let core = compilation.core.expect("a Core program");
    tero_core::validate(&core).expect("a valid program");
    snapshot("program_stage_tests_in_tests_mode", &core);
}

#[test]
fn stage_tests_in_tests_mode_lists_both_tests_in_declaration_order_at_their_lines() {
    let compilation = compile(&read_program("stage_tests"), PLAIN_TESTS, Stop::AfterLower);
    let core = compilation.core.as_ref().expect("a Core program");
    let file = compilation
        .sources
        .find("app/stage_test.tero")
        .expect("the test file");
    let listed: Vec<(&str, bool, u32, u32)> = core
        .tests
        .iter()
        .map(|test| {
            assert_eq!(test.span.file, file.id);
            let (line, column) = file.line_col(test.span.start);
            (test.name.as_str(), test.integration, line, column)
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("a new invoice is not due", false, 3, 1),
            ("an invoice 14 days late gets a firm reminder", false, 7, 1),
        ]
    );
    assert_eq!(core.function(core.entry).kind, FunctionKind::Entry);
    assert!(core.suites.is_empty());
    for test in &core.tests {
        assert_eq!(core.function(test.function).kind, FunctionKind::Test);
    }
    let check_sites: Vec<(u32, u32)> = core
        .tests
        .iter()
        .map(|test| {
            let BlockEnd::Yield(value) = &core.function(test.function).body.end else {
                panic!("a test body that yields its check");
            };
            let Expr::Call(call) = value.as_ref() else {
                panic!("a call to the check");
            };
            assert_eq!(
                call.callee,
                Callee::Intrinsic(IntrinsicFunction::ExpectEqual)
            );
            assert_eq!(call.span.file, file.id);
            file.line_col(call.span.start)
        })
        .collect();
    assert_eq!(check_sites, [(4, 7), (8, 7)]);
}
