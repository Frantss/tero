use tero_library::StdModule;

use crate::capabilities::oracle::{WORLD, analyse, analyse_with_library, expect, expect_app};

const COUNT: &str = "[host.entry.count]";
const MAIN: &str = "[host.entry.main]";
const SIGNATURE: &str = "[host.entry.signature]";
const REAL_HANDLERS: &str = "[host.entry.real_handlers]";
const WASM: &str = "[host.wasm]";
const SERVER_MAIN: &str = "[host.entry.server_main]";

#[test]
fn a_program_with_one_main_is_accepted() {
    expect_app("", &[]);
    expect_app(
        "fails MailFailure\nfn main() -> ExitCode {\n  fail MailFailure.Unreachable;\n}",
        &[],
    );
}

#[test]
fn a_program_without_main_is_rejected_at_the_start_of_the_project() {
    let source = format!("{WORLD}\nfn start() -> ExitCode {{\n  return ExitCode.Success;\n}}");
    expect(analyse(&[("app/main.tero", &source)]), &[(COUNT, "")]);
}

#[test]
fn a_second_main_in_another_module_is_rejected() {
    let first = format!("{WORLD}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}");
    let second = "fn main() -> ExitCode {\n  return ExitCode.Failure { code: 2i };\n}";
    expect(
        analyse(&[("app/main.tero", &first), ("tools/main.tero", second)]),
        &[(COUNT, "main")],
    );
}

#[test]
fn main_takes_no_parameters() {
    expect_app(
        "fn main(code: Int) -> ExitCode {\n  return ExitCode.Success;\n}",
        &[(MAIN, "main")],
    );
}

#[test]
fn main_gives_exit_code() {
    expect_app("fn main() -> Int {\n  return 0i;\n}", &[(MAIN, "Int")]);
}

#[test]
fn main_has_no_needs_line() {
    expect_app(
        "needs Journal\nfn main() -> ExitCode {\n  Journal.write(\"started\");\n  return ExitCode.Success;\n}",
        &[(SIGNATURE, "Journal")],
    );
    expect_app(
        "fn main() -> ExitCode {\n  Journal.write(\"started\");\n  return ExitCode.Success;\n}",
        &[(
            "[capabilities.needs.complete]",
            "Journal.write(\"started\")",
        )],
    );
}

#[test]
fn only_an_entry_point_puts_a_host_handler_in_place() {
    let imports = "from \"@tero/host\" import { Console, native_console };\n";
    let outside = format!(
        "{imports}{WORLD}\nfn greet() -> Unit {{\n  with native_console();\n  Console.print(\"hello\");\n}}\nfn main() -> ExitCode {{\n  greet();\n  return ExitCode.Success;\n}}"
    );
    expect(
        analyse(&[("app/main.tero", &outside)]),
        &[(REAL_HANDLERS, "with native_console()")],
    );
    let inside = format!(
        "{imports}{WORLD}\nfn main() -> ExitCode {{\n  with native_console() {{\n    Console.print(\"hello\");\n  }};\n  return ExitCode.Success;\n}}"
    );
    expect(analyse(&[("app/main.tero", &inside)]), &[]);
}

#[test]
fn a_handler_declaration_can_not_put_a_host_handler_in_place() {
    let source = format!(
        "from \"@tero/host\" import {{ native_console }};\n{WORLD}\nhandler world() {{\n  with native_console();\n}}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}"
    );
    expect(
        analyse(&[("app/main.tero", &source)]),
        &[(REAL_HANDLERS, "with native_console()")],
    );
}

#[test]
fn an_integration_test_may_put_a_host_handler_in_place_and_a_plain_test_may_not() {
    let source = format!("{WORLD}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}");
    let tests = "from \"@tero/host\" import { Console, native_console };\n\nintegration test \"prints\" {\n  with native_console();\n  Console.print(\"hello\");\n}\n\ntest \"fakes only\" {\n  with native_console();\n  Console.print(\"fake\");\n}\n";
    expect(
        analyse(&[("app/main.tero", &source), ("app/main_test.tero", tests)]),
        &[(REAL_HANDLERS, "with native_console()")],
    );
}

#[test]
fn a_host_handler_that_a_wasm_host_does_not_provide_is_rejected() {
    let source = format!(
        "from \"@tero/host\" import {{ native_fs }};\n{WORLD}\nfn main() -> ExitCode {{\n  with native_fs();\n  return ExitCode.Success;\n}}"
    );
    expect(
        analyse(&[("app/main.tero", &source)]),
        &[
            ("[capabilities.with.unused]", "with native_fs()"),
            (WASM, "with native_fs()"),
        ],
    );
}

#[test]
fn the_wasm_host_provides_console_clock_and_tasks() {
    assert_eq!(
        super::WASM_HOST,
        &[
            tero_library::HostCapability::Console,
            tero_library::HostCapability::Clock,
            tero_library::HostCapability::Tasks,
        ],
        "[host.wasm]"
    );
}

const SERVE: &str =
    "Http.serve(80i, (_) => Response { status: 200i, headers: [], body: \"hello\" })";

#[test]
fn library_code_is_held_to_the_entry_point_rules_like_user_code() {
    let library = format!(
        "from \"@tero/host\" import {{ Http, Response, ServeFailure, native_console }};\n\nfn greet_library() -> Unit {{\n  with native_console();\n}}\n\nneeds Http\nfails ServeFailure\nfn serve_library() -> Unit {{\n  try {SERVE};\n}}\n"
    );
    let source = format!("{WORLD}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}");
    expect(
        analyse_with_library(
            &[("app/main.tero", &source)],
            &[(StdModule::Host, "@tero/host/extra.tero", &library)],
        ),
        &[
            ("[capabilities.with.unused]", "with native_console()"),
            (REAL_HANDLERS, "with native_console()"),
            (SERVER_MAIN, SERVE),
        ],
    );
}

#[test]
fn http_serve_is_only_called_in_the_body_of_main() {
    let outside = format!(
        "{WORLD}\nneeds Http\nfails ServeFailure\nfn serve_hello() -> Unit {{\n  try {SERVE};\n}}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}"
    );
    expect(
        analyse(&[("app/main.tero", &outside)]),
        &[(SERVER_MAIN, SERVE)],
    );
    let inside = format!(
        "{WORLD}\nfails ServeFailure\nfn main() -> ExitCode {{\n  with native_http();\n  try {SERVE};\n  return ExitCode.Success;\n}}"
    );
    expect(
        analyse(&[("app/main.tero", &inside)]),
        &[(WASM, "with native_http()")],
    );
}
