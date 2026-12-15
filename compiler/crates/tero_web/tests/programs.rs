mod support;

use support::*;

#[test]
fn hello_from_source_prints_its_expected_stdout_in_node_and_bun() {
    let bytes = compile_valid(&program("hello"));
    let run = run_everywhere("hello", &bytes);
    let (stdout, exit) = expected("hello");
    assert_eq!(run.stdout, stdout);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(exit));
}

#[test]
fn stages_maps_and_joins_the_expected_labels() {
    let run = run_everywhere("stages", &compile_valid(&program("stages")));
    let (stdout, exit) = expected("stages");
    assert_eq!(run.stdout, stdout, "[functions.tail.guaranteed]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(exit));
}

fn with_main(main: &str) -> tero_base::VirtualProject {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    project
}

const VARIANT: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 42i;
  let name = "Ada";
  Console.print("{count} items for {name}");
  return ExitCode.Success;
}
"#;

#[test]
fn an_int_then_a_string_interpolated_from_source_print_in_node_and_bun() {
    let run = run_everywhere("variant", &compile_valid(&with_main(VARIANT)));
    assert_eq!(run.stdout, "42 items for Ada\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const FOREVER: &str = r#"from "@tero/host" import { Console, native_console };

fn spin(name: String) -> ExitCode {
  return spin(name);
}

fn main() -> ExitCode {
  with native_console();
  Console.print("spinning");
  return spin("Tero");
}
"#;

#[test]
fn a_program_that_never_returns_compiles_from_source_to_a_valid_module() {
    compile_valid(&with_main(FOREVER));
}

const LEXICAL: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 1_0000i;
  Console.print("{count}");
  return ExitCode.Success;
}
"#;

const TYPE: &str = r#"from "@tero/host" import { Console, native_console };

fn greet(name: String) -> String {
  return "Hello, {name}";
}

fn main() -> ExitCode {
  with native_console();
  let count = 3i;
  Console.print(greet(count));
  return ExitCode.Success;
}
"#;

const EFFECTS: &str = r#"from "@tero/host" import { Console, native_console };

fn shout() -> Unit {
  Console.print("hey");
}

fn main() -> ExitCode {
  with native_console();
  shout();
  Console.print("done");
  return ExitCode.Success;
}
"#;

fn assert_one_diagnostic(source: &str, rule: &str, line: u32, column: u32) {
    let json = diagnostics(&with_main(source));
    assert!(json.starts_with(&format!(
        r#"[{{"kind":"rule","rule":"{rule}","path":"app/main.tero","start":{{"line":{line},"column":{column},"#
    )), "{json}");
    assert_eq!(json.matches(r#""kind":"#).count(), 1, "{json}");
    assert!(!json.contains(r#""message":"""#), "{json}");
}

#[test]
fn a_lexical_error_reaches_the_browser_output_with_its_rule_and_position() {
    assert_one_diagnostic(LEXICAL, "lexical.number.grouping", 5, 15);
}

#[test]
fn a_type_error_reaches_the_browser_output_with_its_rule_and_position() {
    assert_one_diagnostic(TYPE, "types.subtype.none", 10, 23);
}

#[test]
fn an_effects_error_reaches_the_browser_output_with_its_rule_and_position() {
    assert_one_diagnostic(EFFECTS, "capabilities.needs.complete", 4, 3);
}
