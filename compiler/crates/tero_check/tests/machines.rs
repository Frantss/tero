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
        &["[machines.initial.required]"],
    );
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
        &["[machines.initial.unit] undecided"],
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
        "needs Door\nfails Refusal, MachineEnded\nfn open(door: Address<Door>) -> Snapshot<Door> {\n  return try Door.wait(door, LampEvent.Toggle);\n}\n",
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
        "needs Clock\nfn run() -> Unit {\n  with Timer.run();\n}\n",
    ));
    rejected(
        &program(timer, "fn run() -> Unit {\n  with Timer.run();\n}\n"),
        &["[machines.capability.run_needs]"],
    );
}
