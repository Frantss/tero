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

const SCALARS: &str = r#"from "@tero/host" import { Console, native_console };

fn shout(text: String) -> String {
  return "{text}!";
}

fn apply(change: (String) => String, text: String) -> String {
  return change(text);
}

fn main() -> ExitCode {
  with native_console();
  let count = 3i;
  let flag = true;
  let label = "n";
  Console.print(apply((name) => "{label} {count} {flag} {name}", "x"));
  Console.print(apply((name) => shout(name), "hey"));
  return ExitCode.Success;
}
"#;

#[test]
fn function_values_capture_scalars_and_hand_over_to_functions() {
    assert_prints("closures-scalars", SCALARS, &["n 3 true x", "hey!"]);
}

const PARAMETER_EVIDENCE: &str = r#"from "@tero/host" import { Console, native_console };

fn announce(act: (String) => Unit, text: String) -> Unit {
  act(text);
}

needs Console
fn report(topic: String) -> Unit {
  announce((line) => Console.print("{topic}: {line}"), "ready");
  announce((line) => Console.print("{topic}: {line} again"), "steady");
  Console.print("{topic} done");
}

fn main() -> ExitCode {
  with native_console();
  report("stage");
  return ExitCode.Success;
}
"#;

#[test]
fn a_function_value_uses_a_capability_its_function_needs() {
    assert_prints(
        "closures-parameter-evidence",
        PARAMETER_EVIDENCE,
        &["stage: ready", "stage: steady again", "stage done"],
    );
}

const LIBRARY: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let prefix = "item";
  let labels = Array.map(["a", "b", "c"], (name) => "{prefix} {name}");
  Console.print(String.join(labels, ", "));
  let kept = Array.filter(["a", "bb", "c"], (name) => name != "bb");
  Console.print(String.join(kept, ", "));
  let joined = Array.reduce(["x", "y"], "", (all, name) => "{all}{prefix}{name};");
  Console.print(joined);
  return ExitCode.Success;
}
"#;

#[test]
#[ignore = "needs the owned tail arguments of B9 for Array.reduce"]
fn the_library_maps_filters_and_reduces_with_a_capturing_function_value() {
    assert_prints(
        "closures-library",
        LIBRARY,
        &["item a, item b, item c", "a, c", "itemx;itemy;"],
    );
}

const PIPE: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let prefix = "@";
  let skip = "bob";
  let handles = ["ann", "bob", "cy"]
    |> Array.filter(%, (name) => name != skip)
    |> Array.map(%, (name) => "{prefix}{name}")
    |> Array.reverse(%);
  Console.print(String.join(handles, " "));
  return ExitCode.Success;
}
"#;

#[test]
#[ignore = "needs the owned tail arguments of B9 for Array.reduce"]
fn a_pipe_runs_several_library_calls_that_take_function_values() {
    assert_prints("closures-pipe", PIPE, &["@cy @ann"]);
}

const CAPTURING_MAPPER: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };
type Wrapped = | Around { note: String };

fails Low
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    _ => value,
  };
}

fails Wrapped
fn mapped(amount: Int, source: String) -> Int {
  let prefix = "from";
  let checked = try check(amount) else (_) => Wrapped.Around { note: "{prefix} {source}" };
  return checked;
}

fn describe(amount: Int) -> String {
  let outcome = catch mapped(amount, "billing");
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Wrapped.Around { note } } => "wrapped {note}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(4i));
  Console.print(describe(-1i));
  return ExitCode.Success;
}
"#;

#[test]
fn a_try_else_mapper_captures_values_of_its_function() {
    assert_prints(
        "closures-mapper",
        CAPTURING_MAPPER,
        &["ok 4", "wrapped from billing"],
    );
}

const WALKS: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let wanted = "bob";
  let names = ["ann", "bob", "cy"];
  let rest = Array.drop_while(names, (name) => name != wanted);
  Console.print(String.join(rest, ","));
  Array.each(names, (name) => Console.print("- {wanted} {name}"));
  return ExitCode.Success;
}
"#;

#[test]
fn library_walks_take_capturing_function_values() {
    assert_prints(
        "closures-walks",
        WALKS,
        &["bob,cy", "- bob ann", "- bob bob", "- bob cy"],
    );
}
