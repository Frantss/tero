mod app;
mod machines_common;

use app::*;
use machines_common::*;

#[test]
fn a_machine_with_every_part_in_order_checks() {
    accepted(&program(TURNSTILE, ""));
    accepted(&program(&lamp("    on LampEvent.Toggle => Lit;\n"), ""));
}

#[test]
fn a_target_gives_exactly_the_fields_of_its_state() {
    let machine = |outcome: &str| {
        program(
            &format!(
                "machine Pump() -> Machine<Unit, LampEvent, Never> {{\n  start state Idle {{\n    on LampEvent.Toggle => {outcome};\n  }}\n\n  state Running {{ rate: Int }} {{\n    on LampEvent.Toggle => Idle;\n  }}\n}}\n\n"
            ),
            "",
        )
    };
    accepted(&machine("Running { rate: 1i }"));
    for wrong in [
        "Running",
        "Running { speed: 1i }",
        "Running { rate: true }",
        "Running { rate: 1i, rate: 2i }",
        "Idle { rate: 1i }",
    ] {
        let findings = rejected_findings(&machine(wrong));
        assert!(!findings.is_empty(), "{wrong}");
    }
    rejected(&machine("Running"), &["[machines.target.fields]"]);
    rejected(
        &machine("Running { speed: 1i }"),
        &["[machines.target.fields]", "[machines.target.fields]"],
    );
}

#[test]
fn set_changes_only_fields_of_the_context() {
    let turnstile = |set: &str| {
        program(
            &TURNSTILE.replace(
                "Locked set { passes: context.passes + 1i }",
                &format!("Locked set {{ {set} }}"),
            ),
            "",
        )
    };
    accepted(&turnstile("passes: 4i"));
    rejected(&turnstile("count: 1i"), &["[machines.set.fields]"]);
    rejected(
        &turnstile("passes: 1i, passes: 2i"),
        &["[machines.set.fields]"],
    );
}

#[test]
fn a_rejection_has_the_type_of_the_machine_and_only_refuses_events() {
    accepted(&program(
        &lamp("    on LampEvent.Toggle => reject Refusal.NotNow;\n"),
        "",
    ));
}

#[test]
fn context_is_not_read_in_initial() {
    rejected(
        &program(
            &TURNSTILE.replace(
                "return TurnstileContext { passes: 0i };",
                "return TurnstileContext { passes: context.passes };",
            ),
            "",
        ),
        &["[machines.context.not_in_initial]"],
    );
}

#[test]
fn the_duration_of_a_timer_is_a_duration() {
    rejected(
        &program(
            "needs Clock\nmachine Timer() -> Machine<Unit, LampEvent, Never> {\n  start state Idle {\n    after 5i => Idle;\n    on LampEvent.Toggle => stay;\n  }\n}\n\n",
            "",
        ),
        &["[machines.after.duration]"],
    );
}

#[test]
fn a_snapshot_reads_its_state_and_context() {
    accepted(&program(
        TURNSTILE,
        "needs Turnstile\nfails MachineEnded\nfn passes(turnstile: Address<Turnstile>) -> Int {\n  let current = try Turnstile.snapshot(turnstile);\n  return current.context.passes;\n}\n\nneeds Turnstile\nfails MachineEnded\nfn locked(turnstile: Address<Turnstile>) -> Bool {\n  let current = try Turnstile.snapshot(turnstile);\n  return current.state == Turnstile.Locked;\n}\n",
    ));
}

#[test]
fn equality_on_an_address_is_undecided() {
    rejected(
        &program(
            TURNSTILE,
            "fn same(first: Address<Turnstile>, second: Address<Turnstile>) -> Bool {\n  return first == second;\n}\n",
        ),
        &["[machines.address.equality] undecided"],
    );
}
