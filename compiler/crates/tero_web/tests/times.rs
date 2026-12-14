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

const TEXT: &str = r#"from "@tero/host" import { Console, native_console };

fn show(day: Date, opens: Time, meeting: DateTime, sent: Instant) -> String {
  return "{day}|{opens}|{meeting}|{sent}";
}

fn main() -> ExitCode {
  with native_console();
  Console.print(show(@2026-12-14, @09:00:30.5, @2026-12-14T09:00, @2026-12-14T09:00:00+01:00));
  Console.print(show(@0001-01-01, @00:00, @1999-12-31T23:59:59.123456789, @1969-12-31T23:59:59.5Z));
  let today = @2026-12-14;
  let opening = @09:00;
  Console.print("{today} at {opening}");
  return ExitCode.Success;
}
"#;

#[test]
fn literals_of_the_four_literal_time_types_print_in_the_text_of_temporal() {
    assert_runs(
        "time-text",
        TEXT,
        &[
            "2026-12-14|09:00:30.5|2026-12-14T09:00:00|2026-12-14T08:00:00Z",
            "0001-01-01|00:00:00|1999-12-31T23:59:59.123456789|1969-12-31T23:59:59.5Z",
            "2026-12-14 at 09:00:00",
        ],
        &[],
        0,
    );
}

const FAILING: &str = r#"type Late = | Overdue { due: Date, since: Instant };

fails Late
fn main() -> ExitCode {
  fail Late.Overdue { due: @2026-12-14, since: @2026-12-15T08:00:00Z };
}
"#;

#[test]
fn a_failure_that_holds_time_values_is_reported_in_tero_literal_syntax() {
    assert_runs(
        "time-failure",
        FAILING,
        &[],
        &["Late.Overdue { due: @2026-12-14, since: @2026-12-15T08:00:00Z }"],
        1,
    );
}

const STATE: &str = r#"from "@tero/host" import { Console, native_console };

effect Calendar {
  today() -> Date;
}

needs Console
handler fixed_calendar(day: Date) -> Calendar {
  let opening = day;

  today() {
    return opening;
  }

  cleanup {
    Console.print("closing {opening}");
  }
}

needs Calendar
fn greeting() -> String {
  let day = Calendar.today();
  return "today is {day}";
}

fn main() -> ExitCode {
  with native_console();
  with fixed_calendar(@2026-12-14);
  Console.print(greeting());
  return ExitCode.Success;
}
"#;

#[test]
fn a_handler_keeps_a_time_value_in_its_state() {
    assert_runs(
        "time-handler",
        STATE,
        &["today is 2026-12-14", "closing 2026-12-14"],
        &[],
        0,
    );
}
