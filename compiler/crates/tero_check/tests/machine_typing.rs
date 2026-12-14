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

const EQ: &str = "[machines.address.equality]";

#[test]
fn equality_on_an_address_is_a_compile_error() {
    for operator in ["==", "!="] {
        rejected(
            &program(
                TURNSTILE,
                &format!(
                    "fn same(first: Address<Turnstile>, second: Address<Turnstile>) -> Bool {{\n  return first {operator} second;\n}}\n"
                ),
            ),
            &[EQ],
        );
    }
}

#[test]
fn equality_on_a_type_that_holds_an_address_is_a_compile_error() {
    let holders = [
        (
            "type Pair = { gate: Address<Turnstile>, name: String };\n",
            "Pair",
        ),
        (
            "type Pair = | Held { gate: Address<Turnstile> } | Empty;\n",
            "Pair",
        ),
        (
            "type Inner = { gate: Address<Turnstile> };\ntype Pair = { inner: Inner };\n",
            "Pair",
        ),
    ];
    for (declaration, name) in holders {
        rejected(
            &program(
                TURNSTILE,
                &format!(
                    "{declaration}\nfn same(first: {name}, second: {name}) -> Bool {{\n  return first == second;\n}}\n"
                ),
            ),
            &[EQ],
        );
    }
    rejected(
        &program(
            TURNSTILE,
            "fn same(first: Array<Address<Turnstile>>, second: Array<Address<Turnstile>>) -> Bool {\n  return first == second;\n}\n",
        ),
        &[EQ],
    );
    rejected(
        &program(
            TURNSTILE,
            "fn same(first: Option<Address<Turnstile>>, second: Option<Address<Turnstile>>) -> Bool {\n  return first != second;\n}\n",
        ),
        &[EQ],
    );
}

#[test]
fn an_address_or_a_type_that_holds_one_is_no_map_key_and_no_set_item() {
    for key in ["Address<Turnstile>", "Array<Address<Turnstile>>", "Pair"] {
        rejected(
            &program(
                TURNSTILE,
                &format!(
                    "type Pair = {{ gate: Address<Turnstile> }};\n\nfn table(rows: Map<{key}, Int>) -> Int {{\n  let _ = rows;\n  return 0i;\n}}\n"
                ),
            ),
            &[EQ],
        );
        rejected(
            &program(
                TURNSTILE,
                &format!(
                    "type Pair = {{ gate: Address<Turnstile> }};\n\nfn members(items: Set<{key}>) -> Int {{\n  let _ = items;\n  return 0i;\n}}\n"
                ),
            ),
            &[EQ],
        );
    }
    rejected(
        &program(
            TURNSTILE,
            "fn gather(gate: Address<Turnstile>) -> Int {\n  let rows = #{ gate: 1i };\n  let _ = rows;\n  return 0i;\n}\n",
        ),
        &[EQ],
    );
    rejected(
        &program(
            TURNSTILE,
            "fn gather(gate: Address<Turnstile>) -> Int {\n  let items = #[gate];\n  let _ = items;\n  return 0i;\n}\n",
        ),
        &[EQ],
    );
}

#[test]
fn an_address_reaches_equality_and_keys_through_a_generic_function_only_with_an_error() {
    let generic = "fn same<T>(first: T, second: T) -> Bool {\n  return first == second;\n}\n\nfn table<K>(rows: Map<K, Int>) -> Int {\n  let _ = rows;\n  return 0i;\n}\n\n";
    accepted(&program(
        TURNSTILE,
        &format!("{generic}fn ok() -> Bool {{\n  return same(1i, 2i);\n}}\n"),
    ));
    rejected(
        &program(
            TURNSTILE,
            &format!(
                "{generic}fn bad(first: Address<Turnstile>, second: Address<Turnstile>) -> Bool {{\n  return same(first, second);\n}}\n"
            ),
        ),
        &[EQ],
    );
    rejected(
        &program(
            TURNSTILE,
            &format!(
                "{generic}fn bad(gate: Address<Turnstile>) -> Int {{\n  return table(#{{ [gate]: 1i }});\n}}\n"
            ),
        ),
        &[EQ, EQ],
    );
}

#[test]
fn snapshots_of_machines_compare_by_value() {
    accepted(&program(
        TURNSTILE,
        "needs Turnstile\nfails MachineEnded\nfn same_state(first: Address<Turnstile>, second: Address<Turnstile>) -> Bool {\n  let before = try Turnstile.snapshot(first);\n  let after = try Turnstile.snapshot(second);\n  return before == after;\n}\n",
    ));
}

const DONE_TYPE: &str = "[machines.done.type]";

#[test]
fn a_final_snapshot_is_its_own_type_with_the_fields_of_a_snapshot() {
    let race = "type RaceEvent =\n  | Go;\n\nmachine Race() -> Machine<Unit, RaceEvent, Never> {\n  start state Racing {\n    on RaceEvent.Go => Over;\n  }\n\n  final state Over;\n}\n\n";
    accepted(&program(
        &format!(
            "{race}fn name(end: FinalSnapshot<Race>) -> String {{\n  return match end.state {{\n    Race.Over => \"over\",\n  }};\n}}\n"
        ),
        "needs Race\nfn finish(race: Address<Race>) -> String {\n  return name(Race.done(race));\n}\n",
    ));
    accepted(&program(
        &format!(
            "{race}fn same(first: FinalSnapshot<Race>, second: FinalSnapshot<Race>) -> Bool {{\n  return first == second;\n}}\n"
        ),
        "",
    ));
    rejected(
        &program(
            &format!(
                "{race}fn plain(snapshot: Snapshot<Race>) -> Bool {{\n  let _ = snapshot;\n  return true;\n}}\n"
            ),
            "needs Race\nfn finish(race: Address<Race>) -> Bool {\n  return plain(Race.done(race));\n}\n",
        ),
        &[DONE_TYPE],
    );
    rejected(
        &program(
            &format!(
                "{race}fn final_only(end: FinalSnapshot<Race>) -> Bool {{\n  let _ = end;\n  return true;\n}}\n"
            ),
            "needs Race\nfails MachineEnded\nfn look(race: Address<Race>) -> Bool {\n  let seen = try Race.snapshot(race);\n  return final_only(seen);\n}\n",
        ),
        &[DONE_TYPE],
    );
    rejected(
        &program(
            "fn bad(end: FinalSnapshot<Int>) -> Bool {\n  let _ = end;\n  return true;\n}\n",
            "",
        ),
        &[DONE_TYPE],
    );
}
