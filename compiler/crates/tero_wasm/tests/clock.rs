#[path = "support/chapter14.rs"]
mod chapter14;
#[path = "support/clock.rs"]
mod sample;
mod support;
#[path = "support/tasks.rs"]
mod tasks;

use support::*;

fn clock(name: &str, body: &str) -> (String, Vec<String>) {
    let source = format!(
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console }};

fn main() -> ExitCode {{
    with native_console();
    with native_clock();
    {body}
    return ExitCode.Success;
}}
"#
    );
    let bytes = sample::fixture(&source);
    println!("{name}: {} bytes", bytes.len());
    printed(&run_everywhere(name, &bytes, &Host::Web))
}

#[test]
fn resumes_after_each_deadline() {
    let run = clock(
        "clock-wait",
        r#"Console.print("first");
    Clock.wait(Duration.milliseconds(4i));
    Console.print("second");
    Clock.wait(Duration.nanoseconds(1i));
    Console.print("third");"#,
    );
    assert_eq!(run.1, [exit_line(0)], "[host.clock.wait]");
    assert_eq!(run.0, "first\nsecond\nthird\n", "[host.clock.steady]");
}

#[test]
fn calendar_waits_stop_at_the_operation() {
    for (i, duration) in ["days(1i)", "weeks(1i)"].iter().enumerate() {
        let run = clock(
            &format!("clock-stop-{i}"),
            &format!(
                r#"Clock.wait(Duration.{duration});
    Console.print("unreachable");"#
            ),
        );
        assert!(
            run.1[0].contains("host.clock.exact_duration")
                && run.1[0].contains(r#""line":6,"column":5"#),
            "{}",
            run.1[0]
        );
        assert!(
            run.1[0].contains(r#""kind":"defect","defect":"#),
            "[host.clock.exact_duration] {:?}",
            run.1
        );
        assert!(run.0.is_empty(), "[host.clock.exact_duration]");
    }
}

#[test]
fn a_wait_of_zero_or_less_returns_and_reads_no_clock() {
    for (i, duration) in ["seconds(0i)", "minutes(-1i)", "nanoseconds(-1i)"]
        .iter()
        .enumerate()
    {
        let source = format!(
            r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console }};

fn main() -> ExitCode {{
    with native_console();
    with native_clock();
    Console.print("before");
    Clock.wait(Duration.{duration});
    Console.print("after");
    return ExitCode.Success;
}}
"#
        );
        let bytes = sample::fixture(&source);
        let (out, events) = printed(&run_everywhere(
            &format!("clock-not-positive-{i}"),
            &bytes,
            &Host::FakeClock,
        ));
        assert_eq!(out, "before\nafter\n", "[host.clock.not_positive]");
        assert_eq!(events, [exit_line(0)], "the fake clock does not advance");
    }
}

#[test]
fn a_wait_of_zero_or_less_goes_to_the_back_of_the_ready_queue() {
    let source = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

needs Clock, Console
fn worker(name: String) -> Int {
    Console.print("{name} 1");
    Clock.wait(Duration.seconds(0i));
    Console.print("{name} 2");
    Clock.wait(Duration.seconds(-5i));
    Console.print("{name} 3");
    return 0i;
}

fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    let _ = Tasks.all(["a", "b"], 2i, (name) => worker(name));
    return ExitCode.Success;
}
"#;
    let bytes = sample::fixture(source);
    let (out, events) = printed(&run_everywhere(
        "clock-yield-order",
        &bytes,
        &Host::FakeClock,
    ));
    assert_eq!(
        out, "a 1\nb 1\na 2\nb 2\na 3\nb 3\n",
        "[host.clock.not_positive]"
    );
    assert_eq!(events, [exit_line(0)]);
}

#[test]
fn a_parse_failure_after_waiting_unwinds_the_resumed_function() {
    let bytes = sample::fixture(
        r#"from "@tero/host" import { Clock, native_clock };

fails TemporalFailure
fn main() -> ExitCode {
    with native_clock();
    Clock.wait(Duration.milliseconds(1i));
    let _ = try ZonedDateTime.from("2026-12-14T09:00+02:00[UTC]");
    return ExitCode.Success;
}
"#,
    );
    let events = run_everywhere("clock-fail", &bytes, &Host::Web);
    assert!(
        events.join("").contains("TemporalFailure.InvalidText"),
        "[prelude.zoned.from] {events:?}"
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(1)),
        "[failures.builtin.temporal]"
    );
}

const WITHIN: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

needs Clock
fn pause(nanoseconds: Int) -> Int {
    Clock.wait(Duration.nanoseconds(nanoseconds));
    return nanoseconds;
}

fn outcome(result: Result<Int, TimedOut>) -> String {
    return match result {
        Result.Ok { value } => "value {value}",
        Result.Err { error: TimedOut.After { limit } } => "timed out after {limit}",
    };
}

fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    BODY
    return ExitCode.Success;
}
"#;

fn within(name: &str, body: &str, host: &Host) -> (String, Vec<String>) {
    let bytes = sample::fixture(&WITHIN.replace("BODY", body));
    printed(&run_everywhere(name, &bytes, host))
}

#[test]
fn work_that_returns_after_the_limit_without_a_capability_call_gives_its_value() {
    let run = within(
        "within-late-value",
        r#"let late = catch Tasks.within(Duration.nanoseconds(1i), () => Array.length(Array.range(0i, 20_000i)));
    Console.print(outcome(late));
    Clock.wait(Duration.nanoseconds(1i));
    Console.print("a later wait still runs");"#,
        &Host::Web,
    );
    assert_eq!(
        run.0, "value 20000\na later wait still runs\n",
        "[tasks.within.late_value]"
    );
    assert_eq!(run.1, [exit_line(0)]);
}

#[test]
fn work_stopped_at_a_capability_call_after_the_limit_fails_with_timed_out() {
    let run = within(
        "within-stopped",
        r#"let stopped = catch Tasks.within(Duration.milliseconds(10i), () => pause(50_000_000i));
    Console.print(outcome(stopped));"#,
        &Host::FakeClock,
    );
    assert_eq!(
        run.0, "timed out after PT0.01S\n",
        "[tasks.within.stop_point]"
    );
    assert_eq!(run.1.last(), Some(&exit_line(0)));
}

#[test]
fn work_that_waits_exactly_the_limit_is_stopped_at_the_wait_and_one_nanosecond_less_is_not() {
    let run = within(
        "within-at-the-limit",
        r#"let exact = catch Tasks.within(Duration.milliseconds(10i), () => pause(10_000_000i));
    Console.print(outcome(exact));
    let inside = catch Tasks.within(Duration.milliseconds(10i), () => pause(9_999_999i));
    Console.print(outcome(inside));"#,
        &Host::FakeClock,
    );
    assert_eq!(
        run.0, "timed out after PT0.01S\nvalue 9999999\n",
        "[tasks.within.stop_point]"
    );
    assert_eq!(run.1.last(), Some(&exit_line(0)));
}

#[test]
fn a_zero_or_negative_limit_has_passed_already() {
    for limit in ["Duration.seconds(0i)", "Duration.milliseconds(-5i)"] {
        let run = within(
            "within-passed",
            &format!(
                r#"let stopped = catch Tasks.within({limit}, () => pause(1_000_000i));
    Console.print(outcome(stopped));
    let plain = catch Tasks.within({limit}, () => Array.length([1i, 2i]));
    Console.print(outcome(plain));"#
            ),
            &Host::FakeClock,
        );
        assert_eq!(
            run.0,
            "timed out after PT0S\nvalue 2\n".replace(
                "PT0S",
                if limit.contains("-5") {
                    "-PT0.005S"
                } else {
                    "PT0S"
                }
            ),
            "[host.clock.not_positive] {limit}"
        );
        assert_eq!(run.1.last(), Some(&exit_line(0)), "{limit}");
    }
}
