mod support;

use support::*;

#[test]
fn timer_roots_the_clock_wait_even_without_an_explicit_call() {
    let mut project = program("hello");
    project.insert(
        "app/main.tero",
        r#"from "@tero/host" import { Clock, Console, native_console };

needs Console
handler immediate() -> Clock {
    instant() { return @1970-01-01T00:00Z; }
    zoned_date_time(zone) { return Instant.to_zoned_date_time(@1970-01-01T00:00Z,zone); }
    date_time(zone) { return ZonedDateTime.to_date_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z,zone)); }
    date(zone) { return ZonedDateTime.to_date(Instant.to_zoned_date_time(@1970-01-01T00:00Z,zone)); }
    time(zone) { return ZonedDateTime.to_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z,zone)); }
    wait(duration) { Console.print("wait {duration}"); }
}

type Message = | Keep;
needs Clock
machine Alarm() -> Machine<Unit,Message,Never> {
    start state Running {
        after Duration.hours(1i) => Fired;
        on Message.Keep => stay;
    }
    final state Fired;
}

fn main() -> ExitCode {
    with native_console();
    with immediate();
    with Alarm.run();
    let alarm=Alarm.start();
    let _ = Alarm.done(alarm);
    Console.print("done");
    return ExitCode.Success;
}"#,
    );
    let run = run_everywhere("machine-clock", &compile_valid(&project));
    assert_eq!(run.end, exit_line(0), "[machines.done]");
    assert_eq!(run.stdout, "wait PT1H\ndone\n", "[machines.after.clock]");
}

#[test]
fn counters_own_pending_events_and_copy_results_out_of_run() {
    let chapter = include_str!("../../../../spec/reference/15-memory-and-execution.md");
    let counter = chapter[chapter.find("type CounterContext =").unwrap()..]
        .split_once("```")
        .unwrap()
        .0;
    let source = format!(
        r#"from "@tero/host" import {{ Console, native_console }};
{counter}
needs Counter
fails MachineEnded
fn add(c:Address<Counter>,n:Int) -> Unit {{
    try Counter.send(c, CounterEvent.Add {{ amount:n }});
}}
fails MachineEnded
fn run() -> Snapshot<Counter> {{
    with Counter.run();
    let c=Counter.start();
    let other=Counter.start();
    try add(c,4i);
    try add(other,10i);
    try add(c,5i);
    return try Counter.snapshot(c);
}}
fn main() -> ExitCode {{
    with native_console();
    let result=catch run();
    let n=match result {{ Result.Ok {{ value }} => value.context.total, Result.Err {{ error:MachineEnded.Ended }} => -1i }};
    Console.print("{{n}}");
    return ExitCode.Success;
}}"#
    );
    let mut project = program("hello");
    project.insert("app/main.tero", &source);
    let run = run_everywhere("counter", &compile_valid(&project));
    assert_eq!(run.end, exit_line(0), "[machines.capability.run]");
    assert_eq!(
        run.stdout, "9\n",
        "[memory.machine.copy] [machines.snapshot.copy]"
    );
}
