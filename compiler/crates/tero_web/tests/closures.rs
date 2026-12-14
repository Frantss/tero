mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

fn assert_prints(name: &str, main: &str, lines: &[&str]) {
    let run = run_source(name, main);
    let expected: String = lines.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(run.stdout, expected, "{name}");
    assert_eq!(run.stderr, "", "{name}");
    assert_eq!(run.end, exit_line(0), "{name}");
}

const CAPTURING: &str = r#"from "@tero/host" import { Console, native_console };

type Greeter = { prefix: String, punctuation: String };

fn apply(change: (String) => String, text: String) -> String {
  return change(text);
}

fn twice(change: (String) => String, text: String) -> String {
  return change(change(text));
}

fn main() -> ExitCode {
  with native_console();
  let greeting = "Hello";
  let greeter = Greeter { prefix: "Dear", punctuation: "!" };
  Console.print(apply((name) => "{greeting}, {name}", "Tero"));
  Console.print(twice((name) => "{greeter.prefix} {name}{greeter.punctuation}", "friend"));
  Console.print(apply((name) => name, "plain"));
  return ExitCode.Success;
}
"#;

#[test]
fn a_function_value_reads_the_values_it_captured() {
    assert_prints(
        "closures-capture",
        CAPTURING,
        &["Hello, Tero", "Dear Dear friend!!", "plain"],
    );
}

const CAPABILITY: &str = r#"from "@tero/host" import { Console, native_console };

fn announce(act: (String) => Unit, text: String) -> Unit {
  act(text);
  act(text);
}

fn main() -> ExitCode {
  with native_console();
  let tag = "note";
  announce((line) => Console.print("{tag}: {line}"), "first");
  return ExitCode.Success;
}
"#;

#[test]
fn a_function_value_uses_a_capability_of_the_body_that_wrote_it() {
    assert_prints(
        "closures-capability",
        CAPABILITY,
        &["note: first", "note: first"],
    );
}

const NESTED: &str = r#"from "@tero/host" import { Console, native_console };

type Pair = { left: String, right: String };

fn wrap(open: String, close: String) -> (String) => String {
  return (text) => "{open}{text}{close}";
}

fn main() -> ExitCode {
  with native_console();
  let parens = wrap("(", ")");
  let brackets = wrap("[", "]");
  let both = (text) => brackets(parens(text));
  Console.print(both("x"));
  let pair = Pair { left: "L", right: "R" };
  let left = (text) => "{pair.left}{text}";
  let mixed = (text) => left("{text}{pair.right}");
  Console.print(mixed("-"));
  return ExitCode.Success;
}
"#;

#[test]
fn function_values_are_returned_and_capture_function_values() {
    assert_prints("closures-nested", NESTED, &["[(x)]", "L-R"]);
}

const STORED: &str = r#"from "@tero/host" import { Console, native_console };

type Rule = { name: String, change: (String) => String };

fn run_rule(rule: Rule, text: String) -> String {
  let change = rule.change;
  let changed = change(text);
  return "{rule.name}: {changed}";
}

fn main() -> ExitCode {
  with native_console();
  let suffix = "?";
  let rules = [
    Rule { name: "ask", change: (text) => "{text}{suffix}" },
    Rule { name: "same", change: (text) => text },
  ];
  match rules {
    [first, second] => {
      Console.print(run_rule(first, "go"));
      Console.print(run_rule(second, "stay"));
    },
    _ => (),
  };
  return ExitCode.Success;
}
"#;

#[test]
fn function_values_live_in_records_and_arrays() {
    assert_prints("closures-stored", STORED, &["ask: go?", "same: stay"]);
}

const WALK: &str = r#"from "@tero/host" import { Console, native_console };

fn each_text(items: Array<String>, act: (String) => Unit) -> Unit {
  match items {
    [first, ...rest] => {
      act(first);
      each_text(rest, act);
    },
    [] => (),
  };
}

fn main() -> ExitCode {
  with native_console();
  let bullet = "-";
  each_text(["a", "b", "c"], (item) => Console.print("{bullet} {item}"));
  return ExitCode.Success;
}
"#;

#[test]
fn a_function_value_is_passed_down_a_recursion() {
    assert_prints("closures-walk", WALK, &["- a", "- b", "- c"]);
}
