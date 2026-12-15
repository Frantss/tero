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

fn pulses(count: &str) -> String {
    format!(
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console }};

type PulseEvent =
  | Go;

needs Clock
machine Pulse() -> Machine<Unit, PulseEvent, Never> {{
  start state Idle {{
    on PulseEvent.Go => Pulsing;
  }}

  state Pulsing {{
    after Duration.seconds(0i) => Idle;
    on PulseEvent.Go => Idle;
  }}
}}

needs Pulse
fn burst(pulse: Address<Pulse>, remaining: Int) -> Int {{
  return match remaining == 0i {{
    true => 0i,
    false => {{
      let _ = catch Pulse.send(pulse, PulseEvent.Go);
      return burst(pulse, remaining - 1i);
    }},
  }};
}}

needs Pulse
fn settle(pulse: Address<Pulse>) -> String {{
  let seen = catch Pulse.snapshot(pulse);
  return match seen {{
    Result.Ok {{ value }} => match value.state {{
      Pulse.Idle => "idle",
      Pulse.Pulsing => "pulsing",
    }},
    Result.Err {{ error: MachineEnded.Ended }} => "ended",
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  with native_clock();
  with Pulse.run();
  let pulse = Pulse.start();
  let _ = burst(pulse, {count}i);
  Console.print(settle(pulse));
  return ExitCode.Success;
}}
"#
    )
}

#[test]
fn a_machine_that_enters_a_zero_timer_state_again_and_again_sets_no_timer_and_reads_no_clock() {
    let mut work = Vec::new();
    for (literal, count) in [("1_000", 1_000u64), ("100_000", 100_000)] {
        let mut project = program("hello");
        project.insert("app/main.tero", &pulses(literal));
        let bytes = compile_valid(&project);
        let name = format!("zero-timer-reentry-{count}");
        let run = run_everywhere(&name, &bytes);
        assert_eq!(run.stdout, "idle\n", "{count}");
        assert_eq!(run.end, exit_line(0));
        let counts = count_calls(&name, &bytes, &["rt_machine_ask", "steady_now"]);
        assert_eq!(
            counts[1], 0,
            "[machines.after.not_positive] no clock read for {count}"
        );
        work.push((count, counts[0]));
    }
    assert_eq!(
        work,
        [(1_000, 1_001), (100_000, 100_001)],
        "[machines.after.not_positive] one ask for each event and one for the snapshot"
    );
}

fn ended_machines(count: &str) -> String {
    format!(
        r#"from "@tero/host" import {{ Console, native_console }};

type QuickEvent =
  | Stop;

machine Quick() -> Machine<Unit, QuickEvent, Never> {{
  start state Live {{
    on QuickEvent.Stop => Over;
  }}

  final state Over;
}}

needs Quick
fn end_many(remaining: Int) -> Int {{
  return match remaining == 0i {{
    true => 0i,
    false => {{
      let quick = Quick.start();
      let _ = catch Quick.send(quick, QuickEvent.Stop);
      let ended = Quick.done(quick);
      let again = Quick.done(quick);
      let _ = ended == again;
      return end_many(remaining - 1i);
    }},
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  with Quick.run();
  let ended = end_many({count}i);
  Console.print("ended {{ended}}");
  return ExitCode.Success;
}}
"#
    )
}

#[test]
fn the_final_snapshots_of_ended_machines_cost_a_fixed_amount_for_each_machine_while_the_region_lasts()
 {
    let mut bytes = Vec::new();
    for (literal, count) in [("1_000", 1_000u64), ("10_000", 10_000)] {
        let mut project = program("hello");
        project.insert("app/main.tero", &ended_machines(literal));
        let compiled = compile_valid(&project);
        let name = format!("ended-machines-{count}");
        let run = run_everywhere(&name, &compiled);
        assert_eq!(run.stdout, "ended 0\n", "{count}");
        assert_eq!(run.end, exit_line(0));
        let counts = count_calls(&name, &compiled, &["rt_machine_ask", "memory_bytes"]);
        assert_eq!(
            counts[0],
            3 * count,
            "[machines.done.already_ended] {count}"
        );
        bytes.push(counts[1]);
    }
    let kept = (bytes[1] - bytes[0]) / 9_000;
    println!("bytes kept for each ended machine: {kept} ({bytes:?})");
    assert!(
        kept <= 700,
        "[memory.machine.free] {kept} bytes for each ended machine, {bytes:?}"
    );
}

const STALE: &str = r#"from "@tero/host" import { Console, native_console };

type PokeEvent =
  | Poke;

machine Pokeable() -> Machine<Unit, PokeEvent, Never> {
  start state Quiet {
    on PokeEvent.Poke => Poked;
  }

  state Poked {
    on PokeEvent.Poke => stay;
  }
}

needs Pokeable
fn start_many(remaining: Int, found: Array<Address<Pokeable>>) -> Array<Address<Pokeable>> {
  return match remaining == 0i {
    true => found,
    false => {
      let one = with Pokeable.run() {
        return Pokeable.start();
      };
      return start_many(remaining - 1i, Array.append(found, one));
    },
  };
}

needs Pokeable
fn poke(address: Address<Pokeable>) -> Bool {
  let sent = catch Pokeable.send(address, PokeEvent.Poke);
  return sent == Result.Err { error: MachineEnded.Ended };
}

needs Pokeable
fn name_of(address: Address<Pokeable>) -> String {
  let seen = catch Pokeable.snapshot(address);
  return match seen {
    Result.Ok { value } => match value.state {
      Pokeable.Quiet => "quiet",
      Pokeable.Poked => "poked",
    },
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
}

fn main() -> ExitCode {
  with native_console();
  with Pokeable.run();
  let olds = start_many(COUNT, []);
  let live = Pokeable.start();
  let ended = Array.length(Array.filter(olds, (old) => poke(old)));
  let first = name_of(Option.value_or(Array.first(olds), live));
  let last = name_of(Option.value_or(Array.last(olds), live));
  let now = name_of(live);
  Console.print("{ended} {first} {last} {now}");
  return ExitCode.Success;
}
"#;

#[test]
fn addresses_of_ended_regions_never_reach_a_machine_that_took_their_memory() {
    let mut project = program("hello");
    project.insert("app/main.tero", &STALE.replace("COUNT", "10_000i"));
    let bytes = compile_valid(&project);
    let run = run_everywhere("stale-addresses", &bytes);
    assert_eq!(
        run.stdout, "10000 ended ended quiet\n",
        "[machines.capability.other_region]"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const PINGER: &str = r#"from "@tero/host" import { Console, native_console };

type PingEvent =
  | Ping;

type CounterContext = {
  count: Int,
};

machine Counter() -> Machine<CounterContext, PingEvent, Never> {
  initial {
    return CounterContext { count: 0i };
  }

  start state Counting {
    on PingEvent.Ping => stay set { count: context.count + 1i };
  }
}

type PingerContext = {
  target: Address<Counter>,
};

needs Counter
machine Pinger(target: Address<Counter>) -> Machine<PingerContext, PingEvent, Never> {
  initial {
    return PingerContext { target };
  }

  start state Sending {
    work catch Counter.send(context.target, PingEvent.Ping) {
      Result.Ok { ... } => Done,
      Result.Err { error: MachineEnded.Ended } => Done,
    }
    on PingEvent.Ping => stay;
  }

  final state Done;
}

fn main() -> ExitCode {
  with native_console();
  with Counter.run();
  with Pinger.run();
  let counter = Counter.start();
  let pinger = Pinger.start(counter);
  let _ = Pinger.done(pinger);
  let seen = catch Counter.snapshot(counter);
  let seen_text = match seen {
    Result.Ok { value } => "{value.context.count}",
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
  Console.print(seen_text);
  return ExitCode.Success;
}
"#;

#[test]
fn work_calls_an_operation_of_another_machine() {
    let mut project = program("hello");
    project.insert("app/main.tero", PINGER);
    let run = run_everywhere("work-calls-machine", &compile_valid(&project));
    assert_eq!(run.stdout, "1\n", "[machines.work.machines]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const FINAL: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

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
    on RaceEvent.Go => Long;
  }

  final state Short;
  final state Long;
}

fn describe(end: FinalSnapshot<Race>) -> String {
  return match end.state {
    Race.Short => "short",
    Race.Long => "long",
  };
}

needs Race
fn finish(race: Address<Race>) -> String {
  return describe(Race.done(race));
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Race.run();
  let race = Race.start(Duration.milliseconds(20i));
  Console.print(finish(race));
  return ExitCode.Success;
}
"#;

#[test]
fn done_gives_a_final_snapshot_that_a_function_can_name() {
    let mut project = program("hello");
    project.insert("app/main.tero", FINAL);
    let run = run_everywhere("final-snapshot", &compile_valid(&project));
    assert_eq!(run.stdout, "short\n", "[machines.done.type]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const STALLED: &str = r#"from "@tero/host" import { Console, native_console };

type Event =
  | Go;

machine Waiting() -> Machine<Unit, Event, Never> {
  start state Idle {
    on Event.Go => Over;
  }

  final state Over;
}

needs Waiting
fn wait_for(waiting: Address<Waiting>) -> String {
  let ended = Waiting.done(waiting);
  let _ = ended;
  return "ended";
}

fn main() -> ExitCode {
  with native_console();
  with Waiting.run();
  let waiting = Waiting.start();
  Console.print("waiting");
  Console.print(wait_for(waiting));
  return ExitCode.Success;
}
"#;

#[test]
fn a_program_that_waits_for_ever_is_a_defect_citing_host_run_stalled() {
    let mut project = program("hello");
    project.insert("app/main.tero", STALLED);
    let run = run_everywhere("stalled", &compile_valid(&project));
    assert_eq!(run.stdout, "waiting\n", "[host.run.stalled]");
    assert_eq!(
        run.end,
        r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"host.run.stalled","site":null}}}"#
    );
}

#[test]
fn nonfailing_work_dispatches_a_user_operation_and_binds_its_value() {
    let mut project = program("hello");
    project.insert(
        "app/main.tero",
        r#"from "@tero/host" import { Console, native_console };

effect Fetch {
  load() -> String;
}

needs Console
handler local() -> Fetch {
  load() {
    Console.print("load");
    return "ready";
  }
}

type Event = | Tick;
type Data = { text: String };

needs Fetch
machine Loader() -> Machine<Data, Event, Never> {
  initial { return Data { text: "pending" }; }
  start state Loading {
    work catch Fetch.load() {
      Result.Ok { value } => Loaded set { text: value },
    }
    on Event.Tick => stay;
  }
  final state Loaded;
}

fn main() -> ExitCode {
  with native_console();
  with local();
  with Loader.run();
  let loader = Loader.start();
  let result = Loader.done(loader);
  Console.print(result.context.text);
  return ExitCode.Success;
}
"#,
    );
    let run = run_everywhere("work-load", &compile_valid(&project));
    assert_eq!(run.end, exit_line(0), "[machines.work.start]");
    assert_eq!(run.stdout, "load\nready\n", "[machines.work.cant_fail]");
}

#[test]
fn nonfailing_work_waits_for_another_machines_done() {
    let mut project = program("hello");
    project.insert(
        "app/main.tero",
        r#"from "@tero/host" import { Console, native_console };

type Event = | Finish;
machine Job() -> Machine<Unit, Event, Never> {
  start state Running {
    on Event.Finish => Complete;
  }
  final state Complete;
}

type WatchContext = { job: Address<Job>, complete: Bool };
needs Job
machine Watch(job: Address<Job>) -> Machine<WatchContext, Event, Never> {
  initial { return WatchContext { job, complete: false }; }
  start state Waiting {
    work catch Job.done(context.job) {
      Result.Ok { value } => Seen set { complete: value.state == Job.Complete },
    }
    on Event.Finish => stay;
  }
  final state Seen;
}

fn main() -> ExitCode {
  with native_console();
  with Job.run();
  with Watch.run();
  let job = Job.start();
  let watch = Watch.start(job);
  let _ = catch Watch.snapshot(watch);
  let _ = catch Job.send(job, Event.Finish);
  let result = Watch.done(watch);
  Console.print("complete {result.context.complete}");
  return ExitCode.Success;
}
"#,
    );
    let run = run_everywhere("work-done", &compile_valid(&project));
    assert_eq!(run.end, exit_line(0), "[machines.work.machines]");
    assert_eq!(run.stdout, "complete true\n", "[machines.work.cant_fail]");
}
