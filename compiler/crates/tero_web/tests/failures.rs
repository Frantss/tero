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
    assert_eq!(
        run.stderr,
        lines(stderr),
        "{name} stderr, ended {}",
        run.end
    );
    assert_eq!(run.end, exit_line(exit), "{name} end");
}

#[test]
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

fails High, Low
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

#[test]
fn the_literal_of_an_int_groups_its_integer_part_in_threes() {
    for (index, (written, literal)) in [
        ("999i", "999i"),
        ("1_000i", "1_000i"),
        ("-12_345i", "-12_345i"),
        ("-123_456i", "-123_456i"),
        ("1_234_567i", "1_234_567i"),
        ("9_223_372_036_854_775_807i", "9_223_372_036_854_775_807i"),
        (
            "-9_223_372_036_854_775_807i - 1i",
            "-9_223_372_036_854_775_808i",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!(
            "type Low = | TooSmall {{ value: Int }};\n\nfails Low\nfn main() -> ExitCode {{\n  fail Low.TooSmall {{ value: {written} }};\n}}\n"
        );
        assert_runs(
            &format!("int-literal-{index}"),
            &main,
            &[],
            &[&format!("Low.TooSmall {{ value: {literal} }}")],
            1,
        );
    }
}

#[test]
fn the_literal_of_a_decimal_groups_its_integer_part_in_threes_and_leaves_its_fraction() {
    for (index, literal) in [
        "0.5d",
        "-0.5d",
        "0.0d",
        "999.50d",
        "-999.5d",
        "1_000.50d",
        "-12_345.678d",
        "-123_456.0d",
        "1_234_567.890000d",
        "12_500.750000000000000000d",
        "999_999_999_999_999_999_999_999_999.9d",
        "-999_999_999_999_999_999_999_999_999.9d",
        "1_000_000_000_000_000_000_000_000.000d",
        "-1_000.000000000000000000000000d",
        "0.0000000000000000000000000001d",
        "-0.9999999999999999999999999999d",
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!(
            "type Low = | TooSmall {{ value: Decimal }};\n\nfails Low\nfn main() -> ExitCode {{\n  fail Low.TooSmall {{ value: {literal} }};\n}}\n"
        );
        assert_runs(
            &format!("decimal-literal-{index}"),
            &main,
            &[],
            &[&format!("Low.TooSmall {{ value: {literal} }}")],
            1,
        );
    }
}

#[test]
fn the_literal_of_a_decimal_nested_in_a_failure_value_groups_every_integer_part() {
    let main = "type Line = { price: Decimal, refund: Decimal };\n\ntype Bad = | Over { lines: Array<Line>, total: Decimal };\n\nfails Bad\nfn main() -> ExitCode {\n  fail Bad.Over {\n    lines: [Line { price: 12_345.67d, refund: -1_000.0d }, Line { price: 999.9d, refund: -1_234_567_890.12d }],\n    total: 1_234_567_890_123.456d,\n  };\n}\n";
    assert_runs(
        "decimal-literal-nested",
        main,
        &[],
        &[
            "Bad.Over { lines: [Line { price: 12_345.67d, refund: -1_000.0d }, Line { price: 999.9d, refund: -1_234_567_890.12d }], total: 1_234_567_890_123.456d }",
        ],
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

const MAIN_FAILS_WITH_BRAND: &str = r#"type Code = brand Int;
type Name = brand String;
type Refused =
  | Declined { code: Code, name: Name };

fails Refused
fn main() -> ExitCode {
  fail Refused.Declined { code: Code { value: 7i }, name: Name { value: "ada" } };
}
"#;

#[test]
fn a_brand_in_a_failure_is_reported_as_its_constructor() {
    assert_runs(
        "main-fails-brand",
        MAIN_FAILS_WITH_BRAND,
        &[],
        &["Refused.Declined { code: Code { value: 7i }, name: Name { value: \"ada\" } }"],
        1,
    );
}

const MAIN_FAILS_WITH_TIMES: &str = r#"type Span = {
  length: Duration,
  month: YearMonth,
};

type Booked =
  | Within { spans: Array<Span>, zone: TimeZone, day: MonthDay }
  | Later { run: () => Int };

fails Booked, TemporalFailure
fn main() -> ExitCode {
  let zone = try TimeZone.from("UTC");
  let span = Span { length: Duration.hours(1i), month: Date.to_year_month(@2026-12-14) };
  fail Booked.Within {
    spans: [span],
    zone,
    day: Date.to_month_day(@2026-03-04),
  };
}
"#;

#[test]
fn values_with_no_literal_are_reported_as_a_call_of_from_wherever_they_sit() {
    assert_runs(
        "main-fails-times",
        MAIN_FAILS_WITH_TIMES,
        &[],
        &[
            "Booked.Within { spans: [Span { length: Duration.from(\"PT1H\"), month: YearMonth.from(\"2026-12\") }], zone: TimeZone.from(\"UTC\"), day: MonthDay.from(\"03-04\") }",
        ],
        1,
    );
}

const MAIN_FAILS_WITH_FUNCTION: &str = r#"type Booked =
  | Later { run: () => Int };

fails Booked
fn main() -> ExitCode {
  fail Booked.Later { run: () => 1i };
}
"#;

#[test]
fn a_function_value_in_a_failure_is_reported_as_function() {
    assert_runs(
        "main-fails-function",
        MAIN_FAILS_WITH_FUNCTION,
        &[],
        &["Booked.Later { run: <function> }"],
        1,
    );
}
