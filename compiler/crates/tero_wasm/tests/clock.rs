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
fn calendar_and_unresolved_waits_stop_at_the_operation() {
    for (i, (duration, rule)) in [
        ("days(1i)", "host.clock.exact_duration"),
        ("weeks(1i)", "host.clock.exact_duration"),
        ("seconds(0i)", "host.clock.not_positive"),
        ("minutes(-1i)", "host.clock.not_positive"),
    ]
    .iter()
    .enumerate()
    {
        let run = clock(
            &format!("clock-stop-{i}"),
            &format!(
                r#"Clock.wait(Duration.{duration});
    Console.print("unreachable");"#
            ),
        );
        assert!(
            run.1[0].contains(rule) && run.1[0].contains(r#""line":6,"column":5"#),
            "{}",
            run.1[0]
        );
        let kind = if *rule == "host.clock.not_positive" {
            "undecided"
        } else {
            "defect"
        };
        assert!(
            run.1[0].contains(&format!(r#""kind":"{kind}","{kind}":"#)),
            "[{rule}] {:?}",
            run.1
        );
        assert!(run.0.is_empty(), "[{rule}]");
    }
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
