mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

fn assert_runs(name: &str, main: &str, stdout: &[&str], stderr: &[&str], exit: i32) {
    let run = run_source(name, main);
    let lines =
        |lines: &[&str]| -> String { lines.iter().map(|line| format!("{line}\n")).collect() };
    assert_eq!(run.stdout, lines(stdout), "{name} stdout");
    assert_eq!(run.stderr, lines(stderr), "{name} stderr");
    assert_eq!(run.end, exit_line(exit), "{name}");
}

#[test]
#[ignore = "needs the checked Int addition of track B7"]
fn refunds_from_source_prints_its_expected_stdout() {
    let run = run_everywhere("refunds", &compile_valid(&program("refunds")));
    let (stdout, exit) = expected("refunds");
    assert_eq!(run.stdout, stdout);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(exit));
}

const CATCH_FORMS: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };
type High = | TooBig { value: Int };

fails Low, High
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    1i..=9i => value,
    _ => fail High.TooBig { value },
  };
}

fn every(amount: Int) -> String {
  let outcome = catch check(amount);
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Low.TooSmall { value } } => "small {value}",
    Result.Err { error: High.TooBig { value } } => "big {value}",
  };
}

fails High
fn low_only(amount: Int) -> String {
  let outcome = try catch<Low> check(amount);
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Low.TooSmall { value } } => "low {value}",
  };
}

fn rest(amount: Int) -> String {
  let outcome = catch low_only(amount);
  return match outcome {
    Result.Ok { value } => value,
    Result.Err { error: High.TooBig { value } } => "high {value}",
  };
}

fn block(first: Int, second: Int) -> String {
  let outcome = catch {
    let a = try check(first);
    let b = try check(second);
    return "{a} and {b}";
  };
  return match outcome {
    Result.Ok { value } => "pair {value}",
    Result.Err { error: Low.TooSmall { value } } => "block small {value}",
    Result.Err { error: High.TooBig { value } } => "block big {value}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(every(5i));
  Console.print(every(-3i));
  Console.print(every(50i));
  Console.print(rest(4i));
  Console.print(rest(0i));
  Console.print(rest(20i));
  Console.print(block(1i, 2i));
  Console.print(block(1i, 0i));
  Console.print(block(30i, 0i));
  return ExitCode.Success;
}
"#;

#[test]
fn catch_in_its_three_forms_routes_each_failure_to_its_result() {
    assert_runs(
        "catch-forms",
        CATCH_FORMS,
        &[
            "ok 5",
            "small -3",
            "big 50",
            "ok 4",
            "low 0",
            "high 20",
            "pair 1 and 2",
            "block small 0",
            "block big 30",
        ],
        &[],
        0,
    );
}

const MAPPER: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };
type Wrapped = | Around { code: Int };

fails Low
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    _ => value,
  };
}

fails Wrapped
fn mapped(amount: Int) -> Int {
  let checked = try check(amount) else (_) => Wrapped.Around { code: 7i };
  return checked;
}

fn describe(amount: Int) -> String {
  let outcome = catch mapped(amount);
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Wrapped.Around { code } } => "wrapped {code}",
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
fn try_else_gives_the_mapped_failure_to_the_catch() {
    assert_runs("mapper", MAPPER, &["ok 4", "wrapped 7"], &[], 0);
}

const MAIN_FAILS: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };

fails Low
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    _ => value,
  };
}

fails Low
fn main() -> ExitCode {
  with native_console();
  Console.print("start");
  let first = try check(3i);
  Console.print("first {first}");
  let second = try check(0i);
  Console.print("second {second}");
  return ExitCode.Success;
}
"#;

#[test]
fn an_uncaught_failure_of_main_prints_its_literal_to_stderr_and_exits_with_1() {
    assert_runs(
        "main-fails",
        MAIN_FAILS,
        &["start", "first 3"],
        &["Low.TooSmall { value: 0i }"],
        1,
    );
}

const MAIN_FAILS_WITH_TAG: &str = r#"type Stop =
  | Halt
  | Hold { reason: String };

fails Stop
fn main() -> ExitCode {
  fail Stop.Halt;
}
"#;

#[test]
fn a_failure_that_is_a_tag_is_reported_in_literal_syntax() {
    assert_runs(
        "main-fails-tag",
        MAIN_FAILS_WITH_TAG,
        &[],
        &["Stop.Halt"],
        1,
    );
}

const TAIL_FAILURES: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };

fails Low
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    _ => value,
  };
}

fails Low
fn drain(items: Array<Int>) -> Int {
  return match items {
    [] => 0i,
    [head, ...rest] => match head {
      ..=0i => fail Low.TooSmall { value: head },
      _ => try drain(rest),
    },
  };
}

fails Low
fn relay(value: Int) -> Int {
  return try check(value);
}

fn describe(items: Array<Int>) -> String {
  let outcome = catch drain(items);
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Low.TooSmall { value } } => "small {value}",
  };
}

fn describe_relay(amount: Int) -> String {
  let outcome = catch relay(amount);
  return match outcome {
    Result.Ok { value } => "relayed {value}",
    Result.Err { error: Low.TooSmall { value } } => "refused {value}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe([]));
  Console.print(describe([1i, 1i, 7i]));
  Console.print(describe([1i, 1i, -2i]));
  Console.print(describe_relay(5i));
  Console.print(describe_relay(0i));
  return ExitCode.Success;
}
"#;

#[test]
fn a_tail_call_that_passes_the_same_failures_on_keeps_its_status() {
    assert_runs(
        "tail-failures",
        TAIL_FAILURES,
        &["ok 0", "ok 0", "small -2", "relayed 5", "refused 0"],
        &[],
        0,
    );
}
