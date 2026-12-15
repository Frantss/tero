#[path = "support/clock.rs"]
pub mod sample;
mod support;
#[path = "support/tasks.rs"]
mod tasks;
use support::*;

const REFERENCE: &str = include_str!("../../../../spec/reference/13-machines.md");
fn excerpt<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    text[text.find(from).unwrap()..].split_once(to).unwrap().0
}

fn native(name: &str, defs: &str, body: &str) -> (String, Vec<String>) {
    let handlers: String = [("Console", "native_console"), ("Clock", "native_clock")]
        .iter()
        .filter(|(capability, _)| defs.contains(capability) || body.contains(capability))
        .map(|(_, handler)| format!("    with {handler}();\n"))
        .collect();
    let source = format!(
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console }};
{defs}
fn main() -> ExitCode {{
{handlers}    {body}
    return ExitCode.Success;
}}"#
    );
    let bytes = sample::emit_source(&source, tero_base::Roots::Every, |_| {});
    printed(&run_everywhere(name, &bytes, &Host::FakeClock))
}

#[test]
fn timer_stay_keeps_deadline_and_snapshots_are_owned() {
    let (out, events) = native(
        "timer",
        excerpt(REFERENCE, "type TimerEvent =", "```"),
        r#"
    with Timer.run();
    let t=Timer.start(Duration.nanoseconds(9i));
    let _ = catch Timer.send(t,TimerEvent.Begin);
    let first=catch Timer.snapshot(t);
    Clock.wait(Duration.nanoseconds(2i));
    let _ = catch Timer.send(t,TimerEvent.Begin);
    Clock.wait(Duration.nanoseconds(8i));
    let second=catch Timer.snapshot(t);
    let before=match first { Result.Ok { value } => value.state == Timer.Running, Result.Err { error:MachineEnded.Ended } => false };
    let after=match second { Result.Ok { value } => value.state == Timer.Idle, Result.Err { error:MachineEnded.Ended } => false };
    Console.print("{before} {after}");"#,
    );
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"2"}"#.to_string(),
            r#"{"event":"wake","nanos":"9"}"#.to_string(),
            r#"{"event":"wake","nanos":"10"}"#.to_string(),
            exit_line(0)
        ],
        "[machines.stay.timers]"
    );
    assert_eq!(out, "true true\n", "[machines.snapshot.copy]");
}

#[test]
fn queue_orders_sends_before_snapshot_and_wait() {
    let (out, events) = native(
        "turnstile",
        excerpt(REFERENCE, "type TurnstileEvent", "type OrderContext"),
        r#"
    with Turnstile.run();
    let t=Turnstile.start();
    let _ = catch Turnstile.send(t,TurnstileEvent.Coin);
    let first=catch Turnstile.wait(t,TurnstileEvent.Push);
    let _ = catch Turnstile.send(t,TurnstileEvent.Coin);
    let _ = catch Turnstile.send(t,TurnstileEvent.Push);
    let second=catch Turnstile.snapshot(t);
    let a=match first { Result.Ok { value } => value.context.passes, Result.Err { error:MachineEnded.Ended } => 0i };
    let b=match second { Result.Ok { value } => value.context.passes, Result.Err { error:MachineEnded.Ended } => 0i };
    Console.print("{a} {b}");"#,
    );
    assert_eq!(events, [exit_line(0)], "[machines.wait_event]");
    assert_eq!(out, "1 2\n", "[machines.on.one_at_a_time]");
}

#[test]
fn outbox_and_order_work_finish_in_queue_order() {
    let declarations = excerpt(REFERENCE, "type OrderId", "```");
    let operations = excerpt(REFERENCE, "needs OrderWorkflow\nfn place_order", "```");
    let retry = excerpt(
        REFERENCE,
        "needs OrderWorkflow\nfails MachineEnded, OrderRejection\nfn retry_delay_after_pay",
        "```",
    );
    let queue = excerpt(REFERENCE, "needs Outbox\nfn queue_or_skip", "```");
    let names = excerpt(
        include_str!("../../../../spec/reference/05-names-and-scopes.md"),
        "needs OrderWorkflow\nfn outcome",
        "```",
    )
    .replace("fn outcome(", "fn named_outcome(");
    let defs = format!(
        r#"{declarations}
{retry}
{queue}
{names}
{operations}
needs Clock, Console
handler decline() -> Payments {{
    charge(order_id) {{
        Console.print("charge {{order_id.value}}");
        Clock.wait(Duration.nanoseconds(1i));
        fail PaymentFailure.Declined;
    }}
}}
needs Console
handler print_mail() -> Mailer {{
    send(email) {{ Console.print("mail {{email.to}}"); }}
}}
"#
    );
    let (out, events) = native(
        "workflow",
        &defs,
        r#"
    with print_mail();
    with decline();
    with Outbox.run();
    with OrderWorkflow.run();
    let box=Outbox.start();
    let _ = catch confirm_later(box,Email { to:"one", body:"x" });
    let _ = queue_or_skip(box,Email { to:"two", body:"y" });
    let order=place_order(OrderId { value:"abc" });
    let _ = catch retry_delay_after_pay(order);
    let result=outcome(order);
    Console.print("{result}");
    let next=place_order(OrderId { value:"xyz" });
    let _ = catch OrderWorkflow.send(next,OrderEvent.Cancel);
    let named=named_outcome(next);
    Console.print("{named}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[machines.work.catch] {events:?}"
    );
    assert_eq!(
        out.lines()
            .filter(|s| s.starts_with("mail"))
            .collect::<Vec<_>>(),
        ["mail one", "mail two"],
        "[machines.work.ordering]"
    );
    assert_eq!(
        out.matches("charge abc").count(),
        4,
        "[machines.after.clock] {out}"
    );
    assert!(
        out.ends_with("cancelled\ncancelled\n"),
        "[machines.done] {out}"
    );
}

const SWITCH: &str = r#"
type Event = | Set { text:String } | Stop | Bad;
type Reason = | Denied { reason:String };
machine Switch() -> Machine<Unit, Event, Reason> {
    start state New {
        on Event.Set { text } => Named { text };
        on Event.Stop => End;
        on Event.Bad => reject Reason.Denied { reason:"bad" };
    }
    state Named { text:String } {
        on Event.Set { text:next } => Named { text:next };
        on Event.Stop => End;
        on Event.Bad => reject Reason.Denied { reason:text };
    }
    final state End;
}
"#;

#[test]
fn rejection_and_final_queue_reply_to_waiters() {
    let (out, events) = native(
        "reject",
        SWITCH,
        r#"
    with Switch.run();
    let s=Switch.start();
    let first=catch Switch.wait(s,Event.Set { text:"saved" });
    let rejected=catch Switch.wait(s,Event.Bad);
    let _ = catch Switch.send(s,Event.Stop);
    let queued=catch Switch.wait(s,Event.Bad);
    let ended=catch Switch.send(s,Event.Stop);
    let a=match first { Result.Ok { value } => value.state == Switch.Named { text:"saved" }, Result.Err { error:MachineEnded.Ended | Reason.Denied { ... } } => false };
    let b=match rejected { Result.Err { error:Reason.Denied { reason } } => reason=="saved", Result.Ok { ... } | Result.Err { error:MachineEnded.Ended } => false };
    let c=match queued { Result.Err { error:MachineEnded.Ended } => true, Result.Ok { ... } | Result.Err { error:Reason.Denied { ... } } => false };
    let d=ended == Result.Err { error:MachineEnded.Ended };
    Console.print("{a} {b} {c} {d}");"#,
    );
    assert_eq!(events, [exit_line(0)], "[machines.ops.final_queued]");
    assert_eq!(
        out, "true true true true\n",
        "[machines.wait_event.rejection] [machines.ops.ended]"
    );
}

const REGIONS: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}

fn state_name(snapshot: Snapshot<Timer>) -> String {
  return match snapshot.state {
    Timer.Idle => "idle",
    Timer.Running => "running",
  };
}

fn describe(result: Result<Snapshot<Timer>, MachineEnded>) -> String {
  return match result {
    Result.Ok { value } => state_name(value),
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Timer.run();
  let old = with Timer.run() {
    return Timer.start(Duration.seconds(5i));
  };
  let live = Timer.start(Duration.seconds(5i));
  let first = describe(catch Timer.snapshot(old));
  let second = describe(catch Timer.snapshot(live));
  Console.print("{first} {second}");
  return ExitCode.Success;
}
"#;

#[test]
fn an_address_whose_region_has_ended_gives_machine_ended_and_a_live_one_works() {
    let (out, events) = printed(&run_everywhere(
        "regions-ended",
        &sample::fixture(REGIONS),
        &Host::FakeClock,
    ));
    assert_eq!(out, "ended idle\n", "[machines.capability.other_region]");
    assert_eq!(events, [exit_line(0)]);
}

#[test]
fn an_address_works_through_a_nested_region_of_its_machine_type_while_the_machine_runs() {
    let source = REGIONS.replace(
        "  let first = describe(catch Timer.snapshot(old));\n  let second = describe(catch Timer.snapshot(live));\n  Console.print(\"{first} {second}\");\n",
        "  let inside = with Timer.run() {\n    let seen = describe(catch Timer.snapshot(live));\n    let began = catch Timer.wait(live, TimerEvent.Begin);\n    let started = describe(began);\n    return \"{seen} {started}\";\n  };\n  let first = describe(catch Timer.snapshot(old));\n  let outside = describe(catch Timer.snapshot(live));\n  Console.print(\"{inside} {first} {outside}\");\n",
    );
    let (out, events) = printed(&run_everywhere(
        "regions-nested",
        &sample::fixture(&source),
        &Host::FakeClock,
    ));
    assert_eq!(
        out, "idle running ended running\n",
        "[machines.capability.other_region]"
    );
    assert_eq!(events.last(), Some(&exit_line(0)), "{events:?}");
}

#[test]
fn done_on_a_machine_whose_region_ended_is_a_defect_citing_the_rule() {
    let (out, events) = native(
        "region-done",
        SWITCH,
        r#"
    with Switch.run();
    let old = with Switch.run() { return Switch.start(); };
    Console.print("before");
    let _ = Switch.done(old);
    Console.print("after");"#,
    );
    assert_eq!(out, "before\n");
    let stop = events.last().unwrap();
    assert!(
        stop.contains("machines.capability.other_region")
            && stop.contains("\"kind\":\"defect\"")
            && stop.contains("app/main.tero"),
        "{stop}"
    );
}

#[test]
fn task_children_send_to_one_region() {
    let tally = excerpt(
        include_str!("../../../../spec/reference/14-concurrency.md"),
        "type TallyEvent",
        "```",
    );
    let source = format!(
        r#"{tally}
needs Clock, Console, Tasks
fn exercise() -> ExitCode {{
    with Tally.run();
    let t=Tally.start();
    let _ = add_all(t,[1i,2i,3i,4i,5i]);
    Clock.wait(Duration.nanoseconds(1i));
    let snap=catch Tally.snapshot(t);
    let total=match snap {{ Result.Ok {{ value }} => value.context.total, Result.Err {{ error:MachineEnded.Ended }} => -1i }};
    Console.print("{{total}}");
    return ExitCode.Success;
}}"#
    );
    let (out, events) = printed(&run_everywhere(
        "machine-tasks",
        &tasks::native(&source),
        &Host::FakeClock,
    ));
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[machines.address.value] {events:?}"
    );
    assert_eq!(out, "15\n", "[machines.send] [tasks.all.form]");
}

const NOT_POSITIVE: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}

fn state_name(snapshot: Snapshot<Timer>) -> String {
  return match snapshot.state {
    Timer.Idle => "idle",
    Timer.Running => "running",
  };
}

needs Timer
fails MachineEnded
fn begin_and_look(timer: Address<Timer>) -> String {
  let first = try Timer.wait(timer, TimerEvent.Begin);
  let later = try Timer.snapshot(timer);
  let before = state_name(first);
  let after = state_name(later);
  return "{before} {after}";
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Timer.run();
  let timer = Timer.start(Duration.nanoseconds(DURATION));
  let text = catch begin_and_look(timer);
  let text_text = match text {
    Result.Ok { value } => value,
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
  Console.print(text_text);
  return ExitCode.Success;
}
"#;

#[test]
fn a_timer_of_zero_or_less_fires_at_once_after_the_event_that_entered_the_state() {
    for (name, duration) in [
        ("zero", "0i"),
        ("negative", "-5i"),
        ("minus_hour", "-3_600_000_000_000i"),
    ] {
        let source = NOT_POSITIVE.replace("DURATION", duration);
        let (out, events) = printed(&run_everywhere(
            &format!("timer-{name}"),
            &sample::fixture(&source),
            &Host::FakeClock,
        ));
        assert_eq!(
            out, "running idle\n",
            "[machines.after.not_positive] {name}"
        );
        assert_eq!(
            events,
            [exit_line(0)],
            "the fake clock does not advance for {name}"
        );
    }
}

const QUEUED: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

type StepEvent =
  | Go
  | Mark;

type StepContext = {
  gap: Duration,
};

needs Clock
machine Step(gap: Duration) -> Machine<StepContext, StepEvent, Never> {
  initial {
    return StepContext { gap };
  }

  start state Idle {
    on StepEvent.Go => Armed;
    on StepEvent.Mark => stay;
  }

  state Armed {
    after context.gap => Early;
    on StepEvent.Go => stay;
    on StepEvent.Mark => Seen;
  }

  state Seen {
    after context.gap => Late;
    on StepEvent.Go => stay;
    on StepEvent.Mark => stay;
  }

  final state Early;
  final state Late;
}

needs Step
fn finish(step: Address<Step>) -> String {
  let snapshot = Step.done(step);
  return match snapshot.state {
    Step.Early => "early",
    Step.Late => "late",
  };
}

needs Step
fn drive(step: Address<Step>) -> Unit {
  let _ = catch Step.send(step, StepEvent.Go);
  let _ = catch Step.send(step, StepEvent.Mark);
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Step.run();
  let step = Step.start(Duration.seconds(0i));
  drive(step);
  Console.print(finish(step));
  return ExitCode.Success;
}
"#;

#[test]
fn events_queued_before_the_state_was_entered_are_handled_before_a_timer_that_fires_at_once() {
    let (out, events) = printed(&run_everywhere(
        "timer-queued",
        &sample::fixture(QUEUED),
        &Host::FakeClock,
    ));
    assert_eq!(out, "late\n", "[machines.after.not_positive]");
    assert_eq!(events, [exit_line(0)]);
    let alone = QUEUED.replace("  let _ = catch Step.send(step, StepEvent.Mark);\n", "");
    let (out, _) = printed(&run_everywhere(
        "timer-alone",
        &sample::fixture(&alone),
        &Host::FakeClock,
    ));
    assert_eq!(out, "early\n", "[machines.after.not_positive]");
}

const RACE: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

type RaceEvent =
  | Go;

type RaceContext = {
  delay: Duration,
};

needs Clock
machine Race(delay: Duration) -> Machine<RaceContext, RaceEvent, Never> {
  initial {
    return RaceContext { delay };
  }

  start state Racing {
    after context.delay => Short;
    after context.delay => Long;
    on RaceEvent.Go => stay;
  }

  final state Short;
  final state Long;
}

needs Race
fn finish(race: Address<Race>) -> String {
  let snapshot = Race.done(race);
  return match snapshot.state {
    Race.Short => "short",
    Race.Long => "long",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Race.run();
  let race = Race.start(Duration.seconds(1i));
  Console.print(finish(race));
  return ExitCode.Success;
}
"#;

#[test]
fn timers_that_pass_at_the_same_moment_take_the_outcome_written_first() {
    let bytes = sample::fixture(RACE);
    let (out, events) = printed(&run_everywhere(
        "race-same-moment",
        &bytes,
        &Host::FakeClock,
    ));
    assert_eq!(out, "short\n", "[machines.after.same_moment]");
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"1000000000"}"#.to_string(),
            exit_line(0)
        ]
    );
    let swapped = RACE
        .replace(
            "after context.delay => Short;",
            "after context.delay => TEMP;",
        )
        .replace(
            "after context.delay => Long;",
            "after context.delay => Short;",
        )
        .replace(
            "after context.delay => TEMP;",
            "after context.delay => Long;",
        );
    let (out, _) = printed(&run_everywhere(
        "race-swapped",
        &sample::fixture(&swapped),
        &Host::FakeClock,
    ));
    assert_eq!(out, "long\n", "[machines.after.same_moment]");
}

#[test]
fn three_timers_of_one_state_take_the_first_and_every_state_entered_again_does_the_same() {
    let source = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

type Unit2 =
  | Go;

type Pace = {
  step: Duration,
};

needs Clock
machine Relay(step: Duration) -> Machine<Pace, Unit2, Never> {
  initial {
    return Pace { step };
  }

  start state First {
    after context.step => Second;
    after context.step => Lost;
    after context.step => Lost;
    on Unit2.Go => stay;
  }

  state Second {
    after context.step => Third;
    after context.step => Lost;
    on Unit2.Go => stay;
  }

  state Third {
    after context.step => Home;
    after context.step => Lost;
    after context.step => Lost;
    on Unit2.Go => stay;
  }

  final state Home;
  final state Lost;
}

needs Relay
fn arrive(relay: Address<Relay>) -> String {
  let snapshot = Relay.done(relay);
  return match snapshot.state {
    Relay.Home => "home",
    Relay.Lost => "lost",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Relay.run();
  let relay = Relay.start(Duration.milliseconds(5i));
  Console.print(arrive(relay));
  return ExitCode.Success;
}
"#;
    let (out, events) = printed(&run_everywhere(
        "three-timers",
        &sample::fixture(source),
        &Host::FakeClock,
    ));
    assert_eq!(out, "home\n", "[machines.after.same_moment]");
    let wakes = events.iter().filter(|event| event.contains("wake")).count();
    assert_eq!(wakes, 3, "{events:?}");
}

#[test]
fn done_gives_the_final_snapshot_at_once_every_time_the_machine_is_in_a_final_state() {
    let (out, events) = native(
        "done-again",
        SWITCH,
        r#"
    with Switch.run();
    let s=Switch.start();
    let _ = catch Switch.wait(s,Event.Set { text:"saved" });
    let _ = catch Switch.send(s,Event.Stop);
    let first=Switch.done(s);
    let again=Switch.done(s);
    let after=catch Switch.snapshot(s);
    let same=first == again;
    let kept=first.state == Switch.End;
    let failed=after == Result.Err { error:MachineEnded.Ended };
    Console.print("{same} {kept} {failed}");"#,
    );
    assert_eq!(events, [exit_line(0)], "[machines.done.already_ended]");
    assert_eq!(out, "true true true\n", "[machines.done.already_ended]");
}

#[test]
fn two_callers_waiting_for_the_end_and_a_caller_after_it_get_the_same_snapshot() {
    let race = RACE.replace(
        "  let race = Race.start(Duration.seconds(1i));\n  Console.print(finish(race));\n",
        "  let race = Race.start(Duration.seconds(1i));\n  let both = Tasks.all([1i, 2i], 2i, (n) => ask(race, n));\n  Console.print(String.join(both, \" \"));\n  Console.print(finish(race));\n  Console.print(finish(race));\n",
    )
    .replace(
        "fn main()",
        "needs Race\nfn ask(race: Address<Race>, n: Int) -> String {\n  let _ = n;\n  return finish(race);\n}\n\nfn main()",
    )
    .replace("native_clock, native_console }", "native_clock, native_console, native_tasks }")
    .replace("  with Race.run();", "  with native_tasks();\n  with Race.run();");
    let (out, events) = printed(&run_everywhere(
        "done-callers",
        &sample::fixture(&race),
        &Host::FakeClock,
    ));
    assert_eq!(
        out, "short short\nshort\nshort\n",
        "[machines.done.already_ended]"
    );
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"1000000000"}"#.to_string(),
            exit_line(0)
        ]
    );
}

#[test]
fn region_and_state_exit_cancel_suspended_work_and_join_cleanup() {
    let defs = r#"
effect Watch {}
needs Clock, Console
handler watch() -> Watch {
    cleanup {
        Clock.wait(Duration.nanoseconds(1i));
        Console.print("closed");
    }
}
type ReadError = | Offline;
effect Fetch {
    fails ReadError
    read() -> String;
}
needs Clock, Console
handler slow() -> Fetch {
    read() {
        with watch();
        Console.print("reading");
        Clock.wait(Duration.hours(1i));
        Console.print("late");
        return "late";
    }
}
type Input = | Again;
needs Clock, Fetch
machine Loader() -> Machine<Unit, Input, Never> {
    start state Loading {
        work catch Fetch.read() {
            Result.Ok { ... } | Result.Err { error:ReadError.Offline } => Completed,
        }
        after Duration.minutes(5i) => Completed;
        on Input.Again => Loading;
    }
    final state Completed;
}
needs Clock, Console
fn load() -> Int {
    with slow();
    with Loader.run();
    let m=Loader.start();
    Clock.wait(Duration.nanoseconds(2i));
    let _ = catch Loader.wait(m,Input.Again);
    Clock.wait(Duration.nanoseconds(2i));
    return 42i;
}
"#;
    let (out, events) = native(
        "cancel-work",
        defs,
        r#"
    let value=load();
    Console.print("joined {value}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[machines.capability.region_end] {events:?}"
    );
    assert_eq!(
        events[events.len() - 2],
        r#"{"event":"wake","nanos":"5"}"#,
        "[machines.leave.cancel]"
    );
    assert_eq!(
        out, "reading\nreading\nclosed\nclosed\njoined 42\n",
        "[machines.leave.reenter] [tasks.cancel.cleanup]"
    );
}

#[test]
fn cancelling_done_detaches_before_the_waiting_task_resumes() {
    let source = format!(
        r#"{SWITCH}
needs Clock, Console, Tasks
fn exercise() -> ExitCode {{
    with Switch.run();
    let s=Switch.start();
    let timed=catch Tasks.within(Duration.nanoseconds(1i), () => Switch.done(s));
    let _ = catch Switch.wait(s,Event.Stop);
    let expired=match timed {{ Result.Err {{ error:TimedOut.After {{ ... }} }} => true, Result.Ok {{ ... }} => false }};
    Console.print("{{expired}}");
    return ExitCode.Success;
}}"#
    );
    let (out, events) = printed(&run_everywhere(
        "timer-done",
        &tasks::native(&source),
        &Host::FakeClock,
    ));
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[machines.done] {events:?}"
    );
    assert_eq!(out, "true\n", "[tasks.cancel.scope]");
}

#[test]
fn timers_wait_through_the_clock_installed_at_run() {
    let defs = format!(
        r#"{}
needs Console
handler immediate() -> Clock {{
    instant() {{ return @1970-01-01T00:00Z; }}
    zoned_date_time(zone) {{ return Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone); }}
    date_time(zone) {{ return ZonedDateTime.to_date_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }}
    date(zone) {{ return ZonedDateTime.to_date(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }}
    time(zone) {{ return ZonedDateTime.to_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }}
    wait(duration) {{ Console.print("clock {{duration}}"); }}
}}

needs Console
fn local() -> Bool {{
    with immediate();
    with Timer.run();
    let m=Timer.start(Duration.seconds(3i));
    let _ = catch Timer.wait(m,TimerEvent.Begin);
    let snap = catch Timer.snapshot(m);
    return match snap {{ Result.Ok {{ value }} => value.state==Timer.Idle, Result.Err {{ error:MachineEnded.Ended }} => false }};
}}
"#,
        excerpt(REFERENCE, "type TimerEvent =", "```")
    );
    let source = format!(
        r#"from "@tero/host" import {{ Clock, Console, native_console }};
{defs}
fn main() -> ExitCode {{
    with native_console();
    let ok=local();
    Console.print("{{ok}}");
    return ExitCode.Success;
}}"#
    );
    let bytes = sample::emit_source(&source, tero_base::Roots::Every, |_| {});
    let (out, events) = printed(&run_everywhere("installed", &bytes, &Host::FakeClock));
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[machines.after.clock] {events:?}"
    );
    assert_eq!(out, "clock PT3S\ntrue\n", "[machines.work.handlers]");
}

#[test]
fn a_completion_queued_behind_a_state_change_is_discarded() {
    let defs = r#"
effect Source {
    fails Reason
    read() -> Int;
}
type Reason = | Missing;
type Message = | Stop;
type Data = { total:Int };
handler direct() -> Source {
    read() { return 100i; }
}
needs Source
machine Store() -> Machine<Data,Message,Never> {
    initial { return Data { total:0i }; }
    start state Reading {
        work catch Source.read() {
            Result.Ok { value } => stay set { total:value },
            Result.Err { error:Reason.Missing } => stay,
        }
        on Message.Stop => Stopped set { total:1i };
    }
    state Stopped { on Message.Stop => stay; }
}
"#;
    let (out, events) = native(
        "generation",
        defs,
        r#"
    with direct();
    with Store.run();
    let s=Store.start();
    let _ = catch Store.send(s,Message.Stop);
    let _ = catch Store.snapshot(s);
    let result=catch Store.snapshot(s);
    let n=match result { Result.Ok { value } => value.context.total, Result.Err { error:MachineEnded.Ended } => -1i };
    Console.print("{n}");"#,
    );
    assert_eq!(events, [exit_line(0)], "[machines.work.ordering]");
    assert_eq!(out, "1\n", "[machines.leave.cancel]");
}

#[test]
fn stop_point_precedes_machine_start_and_send() {
    let source = format!(
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console, native_tasks }};
{SWITCH}
needs Switch
fn send(s:Address<Switch>) -> Bool {{
    let result = catch Switch.send(s, Event.Stop);
    return result == Result.Ok {{ value:() }};
}}
fn main() -> ExitCode {{
    with native_console();
    with native_clock();
    with native_tasks();
    with Switch.run();
    let limit = Duration.nanoseconds(0i);
    let start = catch Tasks.within(limit, () => Switch.start());
    let a = match start {{ Result.Err {{ error:TimedOut.After {{ ... }} }} => true, Result.Ok {{ ... }} => false }};
    let s = Switch.start();
    let result = catch Tasks.within(limit, () => send(s));
    let b = result == Result.Err {{ error:TimedOut.After {{ limit }} }};
    let snapshot = catch Switch.snapshot(s);
    let c = match snapshot {{ Result.Ok {{ value }} => value.state == Switch.New, Result.Err {{ error:MachineEnded.Ended }} => false }};
    Console.print("{{a}} {{b}} {{c}}");
    return ExitCode.Success;
}}"#
    );
    let (out, events) = printed(&run_everywhere(
        "stop-machine",
        &sample::fixture(&source),
        &Host::FakeClock,
    ));
    assert_eq!(events, [exit_line(0)], "[tasks.within.form]");
    assert_eq!(
        out, "true true true\n",
        "[tasks.within.stop_point] [machines.send]"
    );
}
