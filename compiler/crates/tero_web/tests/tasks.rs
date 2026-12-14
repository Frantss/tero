mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

const ERRORS_IN_ITEM_ORDER: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

needs Clock, Console
fn check(n: Int) -> Result<Int, String> {
  Clock.wait(Duration.milliseconds((4i - n) * 30i));
  Console.print("ended {n}");
  return Result.Err { error: "bad {n}" };
}

needs Clock, Tasks, Console
fn report(items: Array<Int>, limit: Int) -> String {
  let result = Tasks.first(items, limit, (n) => check(n));
  return match result {
    Result.Ok { value } => "ok {value}",
    Result.Err { error } => String.join(error, ","),
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with native_tasks();
  Console.print(report([1i, 2i, 3i], 3i));
  Console.print(report([3i, 1i, 2i], 3i));
  Console.print(report([1i, 2i, 3i], 1i));
  Console.print(report([2i], 2i));
  return ExitCode.Success;
}
"#;

#[test]
fn first_gives_the_errors_in_item_order_whatever_order_the_runs_end_in() {
    let run = run_source("first-error-order", ERRORS_IN_ITEM_ORDER);
    assert_eq!(
        run.stdout,
        "ended 3\nended 2\nended 1\nbad 1,bad 2,bad 3\n\
         ended 3\nended 2\nended 1\nbad 3,bad 1,bad 2\n\
         ended 1\nended 2\nended 3\nbad 1,bad 2,bad 3\n\
         ended 2\nbad 2\n",
        "[tasks.first.error_order]"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const WIN_AFTER_FAILURES: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

type Reason = { code: Int, label: String };

needs Clock
fn attempt(n: Int) -> Result<Int, Reason> {
  Clock.wait(Duration.milliseconds(n * 20i));
  return match n == 3i {
    true => Result.Ok { value: n * 10i },
    false => Result.Err { error: Reason { code: n, label: "no {n}" } },
  };
}

needs Clock, Tasks
fn race(items: Array<Int>) -> Result<Int, Array<Reason>> {
  return Tasks.first(items, 4i, (n) => attempt(n));
}

needs Clock, Tasks, Console
fn show(items: Array<Int>) -> Unit {
  let text = match race(items) {
    Result.Ok { value } => "won {value}",
    Result.Err { error } => {
      let labels = Array.map(error, (reason) => reason.label);
      return String.join(labels, " ");
    },
  };
  Console.print(text);
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with native_tasks();
  show([1i, 2i, 3i, 4i]);
  show([5i, 2i, 1i, 4i]);
  return ExitCode.Success;
}
"#;

#[test]
fn first_still_returns_a_win_after_earlier_failures_and_the_errors_of_records_in_item_order() {
    let run = run_source("first-win-after-failures", WIN_AFTER_FAILURES);
    assert_eq!(run.stdout, "won 30\nno 5 no 2 no 1 no 4\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const NO_ITEMS: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

needs Clock, Console
fn check(n: Int) -> Result<Int, String> {
  Console.print("run {n}");
  Clock.wait(Duration.milliseconds(50i));
  return Result.Err { error: "bad {n}" };
}

needs Clock, Tasks, Console
fn report(items: Array<Int>) -> String {
  let result = Tasks.first(items, 3i, (n) => check(n));
  return match result {
    Result.Ok { value } => "won {value}",
    Result.Err { error } => {
      let count = Array.length(error);
      return "lost {count}";
    },
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with native_tasks();
  Console.print(report(Array.empty<Int>()));
  return ExitCode.Success;
}
"#;

#[test]
fn first_of_no_items_fails_at_once_with_no_errors_and_starts_no_run() {
    let mut project = program("hello");
    project.insert("app/main.tero", NO_ITEMS);
    let bytes = compile_valid(&project);
    let run = run_everywhere("first-empty", &bytes);
    assert_eq!(run.stdout, "lost 0\n", "[tasks.first.empty]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
    let counts = count_calls(
        "first-empty",
        &bytes,
        &["rt_task_group", "steady_now", "rt_wait"],
    );
    assert_eq!(counts, [1, 0, 0], "[tasks.first.empty] no timer, no wait");
}

fn zero_waits(count: &str) -> String {
    format!(
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console }};

needs Clock
fn spin(remaining: Int) -> Int {{
  return match remaining == 0i {{
    true => 0i,
    false => {{
      Clock.wait(Duration.seconds(0i));
      return spin(remaining - 1i);
    }},
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  with native_clock();
  let done = spin({count}i);
  Console.print("spun {{done}}");
  return ExitCode.Success;
}}
"#
    )
}

#[test]
fn zero_waits_in_a_tail_loop_allocate_no_timer_and_read_no_clock() {
    let mut waits = Vec::new();
    for (literal, count) in [("1_000", 1_000u64), ("100_000", 100_000)] {
        let mut project = program("hello");
        project.insert("app/main.tero", &zero_waits(literal));
        let bytes = compile_valid(&project);
        let name = format!("zero-waits-{count}");
        let run = run_everywhere(&name, &bytes);
        assert_eq!(run.stdout, "spun 0\n", "{count}");
        assert_eq!(run.end, exit_line(0));
        let counts = count_calls(&name, &bytes, &["rt_wait", "steady_now"]);
        assert_eq!(
            counts[1], 0,
            "[host.clock.not_positive] no clock read for {count}"
        );
        waits.push((count, counts[0]));
    }
    assert_eq!(
        waits,
        [(1_000, 1_000), (100_000, 100_000)],
        "[host.clock.not_positive]"
    );
}
