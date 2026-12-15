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

needs Console
fn print_then(n: Int) -> Int {
    Console.print("effect");
    return n;
}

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

#[test]
fn stop_point_precedes_a_nonwaiting_native_operation() {
    let (out, events) = within(
        "stop-native",
        r#"let result = catch Tasks.within(Duration.milliseconds(0i), () => print_then(1i));
    Console.print(outcome(result));"#,
        &Host::FakeClock,
    );
    assert_eq!(events, [exit_line(0)], "[tasks.within.form]");
    assert_eq!(out, "timed out after PT0S\n", "[tasks.within.stop_point]");
}

#[test]
fn stop_point_after_pure_work_observes_a_positive_deadline() {
    let (out, events) = within(
        "stop-positive",
        r#"let result = catch Tasks.within(
        Duration.milliseconds(1i),
        () => print_then(Array.length(Array.range(0i, 2_000_000i))),
    );
    Console.print(outcome(result));"#,
        &Host::Web,
    );
    assert_eq!(events, [exit_line(0)], "[tasks.within.clock]");
    assert_eq!(
        out, "timed out after PT0.001S\n",
        "[tasks.within.stop_point]"
    );
}

#[test]
fn stop_point_precedes_a_user_operation_through_a_callback() {
    let source = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

effect Audit {
    record(n:Int) -> Int;
}
handler audit() -> Audit {
    record(n) { return n + 1i; }
}
fn apply(change:(Int) => Int, n:Int) -> Int {
    return change(n);
}
needs Audit
fn record(n:Int) -> Int {
    return apply((value) => Audit.record(value), n);
}
fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    with audit();
    let limit = Duration.nanoseconds(0i);
    let result = catch Tasks.within(limit, () => record(9_223_372_036_854_775_807i));
    let stopped = result == Result.Err { error: TimedOut.After { limit } };
    let pure = catch Tasks.within(limit, () => apply((n) => n + 1i, 1i));
    let returned = pure == Result.Ok { value:2i };
    Console.print("{stopped} {returned}");
    return ExitCode.Success;
}"#;
    let (out, events) = printed(&run_everywhere(
        "stop-user",
        &sample::fixture(source),
        &Host::FakeClock,
    ));
    assert_eq!(events, [exit_line(0)], "[tasks.within.caller]");
    assert_eq!(
        out, "true true\n",
        "[tasks.within.stop_point] [tasks.within.late_value]"
    );
}

#[test]
fn stop_point_unwinds_only_the_expired_deadline_and_joins_cleanup() {
    let source = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

effect Guard {}
needs Clock, Console
handler guard() -> Guard {
    cleanup {
        Clock.wait(Duration.nanoseconds(1i));
        Console.print("closed");
    }
}
needs Console
fn forbidden() -> Int {
    Console.print("effect");
    return 1i;
}
needs Clock, Console
fn guarded() -> Int {
    with guard();
    return forbidden();
}
needs Clock, Console, Tasks
fn inner() -> Bool {
    let limit = Duration.nanoseconds(0i);
    let result = catch Tasks.within(limit, () => guarded());
    Console.print("joined");
    return result == Result.Err { error: TimedOut.After { limit } };
}
fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    let result = catch Tasks.within(Duration.seconds(1i), () => inner());
    let ok = result == Result.Ok { value:true };
    Console.print("{ok}");
    return ExitCode.Success;
}"#;
    let (out, events) = printed(&run_everywhere(
        "stop-inner",
        &sample::fixture(source),
        &Host::FakeClock,
    ));
    assert_eq!(
        events,
        [r#"{"event":"wake","nanos":"1"}"#.to_string(), exit_line(0)],
        "[tasks.cancel.cleanup]"
    );
    assert_eq!(
        out, "closed\njoined\ntrue\n",
        "[tasks.within.stop_point] [tasks.scope.own]"
    );
}

#[test]
fn stop_point_cancels_siblings_and_joins_before_the_outer_timeout_returns() {
    let source = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };
effect Guard {}
needs Clock, Console
handler guard(n:Int) -> Guard {
    cleanup {
        Clock.wait(Duration.nanoseconds(1i));
        Console.print("closed {n}");
    }
}
needs Console
fn effect_after(n:Int) -> Int {
    Console.print("effect {n}");
    return n;
}
needs Clock, Console
fn run(n:Int) -> Int {
    with guard(n);
    Clock.wait(Duration.seconds(n));
    return effect_after(n);
}
needs Clock, Console, Tasks
fn inner() -> Bool {
    let _ = catch Tasks.within(Duration.hours(1i), () => Tasks.all([1i, 2i, 3i], 2i, (n) => run(n)));
    Console.print("inner returned");
    return true;
}
fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    let limit = Duration.nanoseconds(2i);
    let result = catch Tasks.within(limit, () => inner());
    let stopped = result == Result.Err { error: TimedOut.After { limit } };
    Console.print("joined {stopped}");
    return ExitCode.Success;
}"#;
    let (out, events) = printed(&run_everywhere(
        "stop-siblings",
        &sample::fixture(source),
        &Host::FakeClock,
    ));
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"2"}"#.to_string(),
            r#"{"event":"wake","nanos":"3"}"#.to_string(),
            exit_line(0)
        ],
        "[tasks.cancel.cleanup]"
    );
    assert_eq!(
        out, "closed 1\nclosed 2\njoined true\n",
        "[tasks.cancel.scope] [tasks.cancel.stop] [tasks.scope.own]"
    );
}

#[test]
fn stop_point_for_an_expired_limit_does_not_wait_for_a_clock_worker() {
    let source = r#"from "@tero/host" import { Clock, Console, native_console, native_tasks };
needs Console
handler immediate() -> Clock {
    instant() { return @1970-01-01T00:00Z; }
    zoned_date_time(zone) { return Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone); }
    date_time(zone) { return ZonedDateTime.to_date_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    date(zone) { return ZonedDateTime.to_date(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    time(zone) { return ZonedDateTime.to_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    wait(duration) { Console.print("clock {duration}"); }
}
needs Console
fn write() -> Int {
    Console.print("effect");
    return 1i;
}
fn main() -> ExitCode {
    with native_console();
    with immediate();
    with native_tasks();
    let limit = Duration.nanoseconds(-1i);
    let result = catch Tasks.within(limit, () => write());
    let stopped = result == Result.Err { error: TimedOut.After { limit } };
    let pure = catch Tasks.within(limit, () => 9i);
    let returned = pure == Result.Ok { value:9i };
    Clock.wait(Duration.seconds(1i));
    Console.print("{stopped} {returned}");
    return ExitCode.Success;
}"#;
    let (out, events) = printed(&run_everywhere(
        "stop-installed",
        &sample::fixture(source),
        &Host::FakeClock,
    ));
    assert_eq!(events, [exit_line(0)], "[tasks.within.clock]");
    assert_eq!(
        out, "clock PT1S\ntrue true\n",
        "[host.clock.not_positive] [tasks.within.late_value]"
    );
}

const CLEANUP_ONLY_GUARD: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console, native_tasks };

type Refusal =
    | Declined;

effect Guard {}

needs Console
handler guard(name: String) -> Guard {
    cleanup {
        Console.print("closed {name}");
    }
}
"#;

fn cleanup_only_output(name: &str, program: &str) -> (String, Vec<String>) {
    let source = format!("{CLEANUP_ONLY_GUARD}{program}");
    printed(&run_everywhere(
        name,
        &sample::fixture(&source),
        &Host::FakeClock,
    ))
}

#[test]
fn a_cleanup_only_handler_runs_its_cleanup_once_when_its_block_ends() {
    let (out, events) = cleanup_only_output(
        "cleanup-only-normal",
        r#"
needs Console
fn work() -> Unit {
    with guard("work");
    Console.print("body");
}
fn main() -> ExitCode {
    with native_console();
    work();
    Console.print("after");
    return ExitCode.Success;
}"#,
    );
    assert_eq!(events.last(), Some(&exit_line(0)), "{events:?}");
    assert_eq!(
        out, "body\nclosed work\nafter\n",
        "[capabilities.cleanup.runs] [capabilities.with.unused]"
    );
}

#[test]
fn a_cleanup_only_handler_runs_its_cleanup_once_when_a_failure_ends_its_region() {
    let (out, events) = cleanup_only_output(
        "cleanup-only-failure",
        r#"
needs Console
fails Refusal
fn work() -> Unit {
    with guard("work");
    Console.print("body");
    fail Refusal.Declined;
}
fn main() -> ExitCode {
    with native_console();
    let result = catch work();
    let text = match result {
        Result.Ok { ... } => "done",
        Result.Err { error: Refusal.Declined } => "refused",
    };
    Console.print(text);
    return ExitCode.Success;
}"#,
    );
    assert_eq!(events.last(), Some(&exit_line(0)), "{events:?}");
    assert_eq!(
        out, "body\nclosed work\nrefused\n",
        "[capabilities.cleanup.runs] [capabilities.with.unused]"
    );
}

#[test]
fn a_cleanup_only_handler_runs_its_cleanup_once_when_its_task_is_cancelled() {
    let (out, events) = cleanup_only_output(
        "cleanup-only-cancel",
        r#"
needs Clock, Console
fn slow() -> Int {
    with guard("slow");
    Console.print("waiting");
    Clock.wait(Duration.seconds(5i));
    Console.print("late");
    return 1i;
}
fn main() -> ExitCode {
    with native_console();
    with native_clock();
    with native_tasks();
    let result = catch Tasks.within(Duration.seconds(1i), () => slow());
    let text = match result {
        Result.Ok { ... } => "finished",
        Result.Err { error: TimedOut.After { ... } } => "timed out",
    };
    Console.print(text);
    return ExitCode.Success;
}"#,
    );
    assert_eq!(events.last(), Some(&exit_line(0)), "{events:?}");
    assert_eq!(
        out, "waiting\nclosed slow\ntimed out\n",
        "[capabilities.cleanup.runs] [tasks.cancel.cleanup]"
    );
}

#[test]
fn nested_cleanup_only_handlers_clean_up_once_each_in_reverse_order() {
    let (out, events) = cleanup_only_output(
        "cleanup-only-nested",
        r#"
needs Console
fn work() -> Unit {
    with guard("outer");
    with guard("inner");
    Console.print("body");
}
fn main() -> ExitCode {
    with native_console();
    work();
    return ExitCode.Success;
}"#,
    );
    assert_eq!(events.last(), Some(&exit_line(0)), "{events:?}");
    assert_eq!(
        out, "body\nclosed inner\nclosed outer\n",
        "[capabilities.cleanup.order] [capabilities.with.unused]"
    );
}
