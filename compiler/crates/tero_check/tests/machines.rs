mod app;
mod machines_common;

use app::*;
use machines_common::*;

#[test]
fn an_event_that_no_line_covers_is_not_covered() {
    rejects_lamp("", &["[machines.on.cover]"]);
    rejects_lamp(
        "    on LampEvent.Toggle when true => Lit;\n",
        &["[machines.on.cover]"],
    );
}

#[test]
fn initial_is_required_where_the_context_or_parameters_need_it() {
    rejected(
        &program(
            "machine Counter(start: Int) -> Machine<Unit, LampEvent, Never> {\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.initial.unit]"],
    );
    rejected(
        &program(
            "machine Counter(start: Int) -> Machine<TurnstileContext, LampEvent, Never> {\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.initial.required]"],
    );
    accepted(&program(
        "machine Counter(start: Int) -> Machine<TurnstileContext, LampEvent, Never> {\n  initial {\n    return TurnstileContext { passes: start };\n  }\n\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
        "",
    ));
    accepted(&program(
        "machine Counter() -> Machine<Unit, LampEvent, Never> {\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
        "",
    ));
    rejected(
        &program(
            "machine Counter() -> Machine<TurnstileContext, LampEvent, Never> {\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.initial.context_required]"],
    );
    rejected(
        &program(
            "machine Counter() -> Machine<Unit, LampEvent, Never> {\n  initial {\n    let _ = 1i;\n  }\n\n  start state Idle {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.initial.unit]"],
    );
}

#[test]
fn a_machine_has_one_start_state() {
    rejected(
        &program(
            "machine Two() -> Machine<Unit, LampEvent, Never> {\n  start state A {\n    on LampEvent.Toggle => B;\n  }\n\n  start state B {\n    on LampEvent.Toggle => A;\n  }\n}\n\n",
            "",
        ),
        &["[machines.state.start_one]"],
    );
}

#[test]
fn the_context_event_and_rejection_types_have_their_forms() {
    rejected(
        &program(
            "machine Odd() -> Machine<Int, LampEvent, Never> {\n  start state A {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &[
            "[machines.decl.context_type]",
            "[machines.initial.context_required]",
        ],
    );
    rejected(
        &program(
            "machine Odd() -> Machine<Unit, TurnstileContext, Never> {\n  start state A {\n    on TurnstileContext { ... } => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.decl.event_type]"],
    );
    rejected(
        &program(
            "machine Odd() -> Machine<Unit, LampEvent, Int> {\n  start state A {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.decl.rejection_type]"],
    );
}

#[test]
fn a_machine_that_needs_a_capability_it_does_not_use_or_uses_one_it_does_not_need() {
    let timer = |needs: &str| {
        program(
            &format!(
                "{needs}machine Timer() -> Machine<Unit, LampEvent, Never> {{\n  start state Idle {{\n    on LampEvent.Toggle => Running;\n  }}\n\n  state Running {{\n    after Duration.seconds(1i) => Idle;\n    on LampEvent.Toggle => stay;\n  }}\n}}\n\n"
            ),
            "",
        )
    };
    accepted(&timer("needs Clock\n"));
    rejected(&timer(""), &["[machines.decl.needs_exact]"]);
    rejected(
        &program(
            "needs Clock\nmachine Lamp() -> Machine<Unit, LampEvent, Never> {\n  start state Dark {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.decl.needs_exact]"],
    );
}

#[test]
fn a_transition_uses_no_capabilities() {
    rejected(
        &program(
            "type VisitContext = {\n  last: Instant,\n};\n\nneeds Clock\nmachine Visits(first: Instant) -> Machine<VisitContext, LampEvent, Never> {\n  initial {\n    return VisitContext { last: first };\n  }\n\n  start state Open {\n    on LampEvent.Toggle => stay set { last: Clock.instant() };\n  }\n}\n\n",
            "",
        ),
        &["[machines.transition.pure]", "[machines.decl.needs_exact]"],
    );
}

#[test]
fn reject_is_for_events_and_takes_the_rejection_type() {
    rejected(
        &program(
            "machine Door() -> Machine<Unit, LampEvent, Refusal> {\n  start state Shut {\n    on LampEvent.Toggle => reject 1i;\n  }\n}\n\n",
            "",
        ),
        &["[machines.reject.type]"],
    );
    rejected(
        &program(
            "machine Door() -> Machine<Unit, LampEvent, Refusal> {\n  start state Shut {\n    after Duration.seconds(1i) => reject Refusal.NotNow;\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &[
            "[machines.reject.events_only]",
            "[machines.decl.needs_exact]",
        ],
    );
}

#[test]
fn a_handler_for_a_machine_is_undecided() {
    rejected(
        &program(
            &format!("{TURNSTILE}handler fake() -> Turnstile {{\n}}\n\n"),
            "",
        ),
        &["[machines.capability.fake_form] undecided"],
    );
}

#[test]
fn the_operations_of_a_machine_name_their_rules() {
    let functions = |body: &str, lines: &str| {
        program(
            TURNSTILE,
            &format!(
                "needs Turnstile\n{lines}fn drive(turnstile: Address<Turnstile>) -> Unit {{\n  {body}\n}}\n"
            ),
        )
    };
    accepted(&functions(
        "try Turnstile.send(turnstile, TurnstileEvent.Coin);",
        "fails MachineEnded\n",
    ));
    rejected(
        &functions(
            "Turnstile.send(turnstile, TurnstileEvent.Coin);",
            "fails MachineEnded\n",
        ),
        &["[machines.ops.ended]"],
    );
    rejected(
        &functions("try Turnstile.send(turnstile, TurnstileEvent.Coin);", ""),
        &["[failures.fails.complete]"],
    );
    rejected(
        &program(
            TURNSTILE,
            "fn start_one() -> Address<Turnstile> {\n  return Turnstile.start();\n}\n",
        ),
        &["[machines.capability.needs]"],
    );
    rejected(
        &program(
            TURNSTILE,
            "needs Turnstile\nfn finish(turnstile: Address<Turnstile>) -> Snapshot<Turnstile> {\n  return Turnstile.done(turnstile);\n}\n",
        ),
        &["[machines.done.final_required]"],
    );
}

#[test]
fn a_wait_fails_with_the_rejection_unless_there_is_none() {
    let door = "machine Door() -> Machine<Unit, LampEvent, Refusal> {\n  start state Shut {\n    on LampEvent.Toggle => reject Refusal.NotNow;\n  }\n}\n\n";
    accepted(&program(
        door,
        "needs Door\nfails MachineEnded, Refusal\nfn open(door: Address<Door>) -> Snapshot<Door> {\n  return try Door.wait(door, LampEvent.Toggle);\n}\n",
    ));
    rejected(
        &program(
            door,
            "needs Door\nfails MachineEnded\nfn open(door: Address<Door>) -> Snapshot<Door> {\n  return try Door.wait(door, LampEvent.Toggle);\n}\n",
        ),
        &["[machines.wait_event.rejection]"],
    );
    accepted(&program(
        TURNSTILE,
        "needs Turnstile\nfails MachineEnded\nfn pay(turnstile: Address<Turnstile>) -> Snapshot<Turnstile> {\n  return try Turnstile.wait(turnstile, TurnstileEvent.Coin);\n}\n",
    ));
}

#[test]
fn a_region_runs_a_machine_and_names_what_the_machine_needs() {
    let timer = "type TimerContext = {\n  limit: Duration,\n};\n\nneeds Clock\nmachine Timer(limit: Duration) -> Machine<TimerContext, LampEvent, Never> {\n  initial {\n    return TimerContext { limit };\n  }\n\n  start state Idle {\n    on LampEvent.Toggle => Running;\n  }\n\n  state Running {\n    after context.limit => Idle;\n    on LampEvent.Toggle => stay;\n  }\n}\n\n";
    accepted(&program(
        timer,
        "needs Clock\nfn run() -> Unit {\n  with Timer.run();\n  let _ = Timer.start(Duration.seconds(1i));\n}\n",
    ));
    rejected(
        &program(
            timer,
            "fn run() -> Unit {\n  with Timer.run();\n  let _ = Timer.start(Duration.seconds(1i));\n}\n",
        ),
        &["[machines.capability.run_needs]"],
    );
}

const UNREACHABLE: &str = "[machines.state.unreachable]";

fn flow(states: &str) -> String {
    program(
        &format!(
            "machine Flow() -> Machine<Unit, LampEvent, Refusal> {{\n  start state Start {{\n    on LampEvent.Toggle => stay;\n  }}\n\n{states}}}\n\n"
        ),
        "",
    )
}

#[test]
fn a_state_that_no_transition_reaches_is_a_compile_error_at_the_state() {
    rejected(
        &flow("  state Lost {\n    on LampEvent.Toggle => Start;\n  }\n"),
        &[UNREACHABLE],
    );
}

#[test]
fn a_final_state_and_a_state_reached_only_from_unreachable_states_are_unreachable() {
    rejected(
        &flow(
            "  state Lost {\n    on LampEvent.Toggle => Found;\n  }\n\n  state Found {\n    on LampEvent.Toggle => Lost;\n  }\n\n  final state Over;\n",
        ),
        &[UNREACHABLE, UNREACHABLE, UNREACHABLE],
    );
}

#[test]
fn stay_and_reject_reach_no_new_state() {
    rejected(
        &flow("  state Lost {\n    on LampEvent.Toggle => reject Refusal.NotNow;\n  }\n"),
        &[UNREACHABLE],
    );
}

#[test]
fn on_lines_after_lines_and_work_arms_reach_states() {
    accepted(&program(
        "needs Clock\nmachine Flow() -> Machine<Unit, LampEvent, Refusal> {\n  start state Start {\n    after Duration.seconds(1i) => Timed;\n    on LampEvent.Toggle => Moved;\n  }\n\n  state Timed {\n    on LampEvent.Toggle => Start;\n  }\n\n  state Moved {\n    on LampEvent.Toggle => Over;\n  }\n\n  final state Over;\n}\n\n",
        "",
    ));
}

#[test]
fn a_target_inside_a_match_outcome_reaches_its_state() {
    accepted(&flow(
        "  state Lost {\n    on LampEvent.Toggle => Start;\n  }\n",
    ).replace("    on LampEvent.Toggle => stay;\n  }\n\n  state Lost", "    on LampEvent.Toggle => match true {\n      true => Lost,\n      false => stay,\n    };\n  }\n\n  state Lost"));
}

#[test]
fn a_second_work_item_in_a_state_is_a_compile_error_at_it() {
    let machine = |works: usize| {
        let items: String = (0..works)
            .map(|index| {
                format!(
                    "    work catch Mail.send(\"{index}\") {{\n      Result.Ok {{ ... }} => Done,\n      Result.Err {{ error: MailFailure.Refused }} => Done,\n    }}\n"
                )
            })
            .collect();
        program(
            &format!(
                "type MailFailure =\n  | Refused;\n\neffect Mail {{\n  fails MailFailure\n  send(to: String) -> Unit;\n}}\n\nneeds Mail\nmachine Mailer() -> Machine<Unit, LampEvent, Never> {{\n  start state Sending {{\n{items}    on LampEvent.Toggle => stay;\n  }}\n\n  final state Done;\n}}\n\n"
            ),
            "",
        )
    };
    accepted(&machine(1));
    rejected(&machine(2), &["[machines.work.count]"]);
    rejected(
        &machine(3),
        &["[machines.work.count]", "[machines.work.count]"],
    );
}

const OWN: &str = "[machines.work.machines]";

#[test]
fn a_machine_lists_and_calls_other_machines_but_never_its_own() {
    let counter = "machine Counter() -> Machine<Unit, LampEvent, Never> {\n  start state Counting {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n";
    let pinger = |own: &str, target: &str| {
        format!(
            "{counter}type Held = {{\n  other: Address<{target}>,\n}};\n\nneeds {own}\nmachine Pinger(other: Address<{target}>) -> Machine<Held, LampEvent, Never> {{\n  initial {{\n    return Held {{ other }};\n  }}\n\n  start state Sending {{\n    work catch {own}.send(context.other, LampEvent.Toggle) {{\n      Result.Ok {{ ... }} => Done,\n      Result.Err {{ error: MachineEnded.Ended }} => Done,\n    }}\n    on LampEvent.Toggle => stay;\n  }}\n\n  final state Done;\n}}\n\n"
        )
    };
    accepted(&program(&pinger("Counter", "Counter"), ""));
    rejected(&program(&pinger("Pinger", "Pinger"), ""), &[OWN, OWN]);
    rejected(
        &program(
            "needs Solo\nmachine Solo() -> Machine<Unit, LampEvent, Never> {\n  start state Only {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &[OWN],
    );
}

#[test]
fn two_machines_that_list_each_other_end_in_ordinary_errors() {
    let source = "machine Left() -> Machine<Unit, LampEvent, Never> {\n  start state Only {\n    on LampEvent.Toggle => stay;\n  }\n}\n\nneeds Right\nmachine Left2() -> Machine<Unit, LampEvent, Never> {\n  start state Only {\n    on LampEvent.Toggle => stay;\n  }\n}\n\nneeds Left2\nmachine Right() -> Machine<Unit, LampEvent, Never> {\n  start state Only {\n    on LampEvent.Toggle => stay;\n  }\n}\n\n";
    rejected(
        &program(source, ""),
        &["[machines.decl.needs_exact]", "[machines.decl.needs_exact]"],
    );
}

#[test]
fn nonfailing_work_requires_a_single_ok_arm() {
    let source = program(
        r#"effect Fetch {
  load() -> Bool;
}

needs Fetch
machine Loader() -> Machine<Unit, LampEvent, Never> {
  start state Loading {
    work catch Fetch.load() {
      ARMS
    }
    on LampEvent.Toggle => stay;
  }
  final state Done;
}

"#,
        "",
    );
    let ok = source.replace("ARMS", "Result.Ok { ... } => Done,");
    accepted(&ok);
    let missing = compile_app(
        &ok.replace("work catch", "work"),
        tero_driver::Stop::AfterCheck,
    );
    assert_eq!(missing.findings, ["[machines.work.catch]"]);
    assert!(
        missing
            .rendered
            .contains("app/main.tero:24:10: [machines.work.catch]:"),
        "{}",
        missing.rendered
    );
    for arms in [
        "Result.Err { error: _ } => Done,",
        "Result.Ok { ... } => Done,\n      Result.Err { ... } => Done,",
        "Result.Err { ... } | Result.Ok { ... } => Done,",
        "Result.Ok { value: true } => Done,\n      Result.Ok { value: false } => Done,",
        "_ => Done,",
    ] {
        rejected(
            &source.replace("ARMS", arms),
            &["[machines.work.cant_fail]"],
        );
    }
}

#[test]
fn nonfailing_work_does_not_change_an_ordinary_catch() {
    for (mark, rule) in [
        ("catch", "[failures.catch.nothing]"),
        ("try", "[failures.try.extra]"),
    ] {
        let source = pure_program(
            &format!(
                "effect Fetch {{ load() -> Bool; }}\nneeds Fetch\nfn read() -> Unit {{\n  let _ = {mark} Fetch.load();\n}}\n"
            ),
            "",
        );
        let outcome = compile_app(&source, tero_driver::Stop::AfterLower);
        assert_eq!(outcome.findings, [rule], "{}", outcome.rendered);
        assert!(
            outcome
                .rendered
                .starts_with(&format!("app/main.tero:4:11: {rule}:")),
            "{}",
            outcome.rendered
        );
        assert!(!outcome.lowered);
    }
}
