mod support;

use support::{Kit, World};
use tero_ast::{Item, StateKind};
use tero_resolve::{DefKind, LocalKind, Res};
use tero_rules::machines;

fn counter(k: &Kit, pattern_name: &str, duplicate_state: bool) -> Vec<Item> {
    let mut states = vec![
        k.state(
            StateKind::Start,
            "Counting",
            &[("limit", "Int")],
            vec![
                k.on(
                    k.p_variant("Event", "Add", Some(vec![k.fp(pattern_name, None)])),
                    Some(k.equal(k.var("limit"), k.var(pattern_name))),
                    k.goto(
                        "Counting",
                        Some(vec![
                            k.init("limit", Some(k.field(k.var("context"), "total"))),
                        ]),
                    ),
                ),
                k.on(k.p_wild(), None, k.stay()),
            ],
        ),
        k.state(StateKind::Final, "Done", &[], vec![]),
    ];
    if duplicate_state {
        states.push(k.state(StateKind::Final, "Done", &[], vec![]));
    }
    vec![
        k.sum_type("Event", &[], &[("Add", &[("amount", "Int")])]),
        k.machine(
            "Counter",
            &[("seed", "Int")],
            Some(k.block(vec![k.ret(k.var("seed"))])),
            states,
        ),
    ]
}

#[test]
fn a_machine_resolves_states_fields_context_and_event_bindings() {
    let outcome = World::new().app(|k| counter(k, "amount", false));
    outcome.assert_clean();
    let counting = outcome.member("Counter", "Counting");
    assert_eq!(
        outcome.kind(counting),
        DefKind::State {
            machine: outcome.def("Counter"),
            index: 0
        }
    );
    let kinds: Vec<_> = outcome
        .resolved
        .locals
        .iter()
        .map(|local| (local.name.as_str(), local.kind))
        .collect();
    assert!(kinds.contains(&("limit", LocalKind::StateField)));
    assert!(kinds.contains(&("amount", LocalKind::PatternBinding)));
    assert!(kinds.contains(&("seed", LocalKind::Parameter)));
    assert!(
        outcome
            .resolved
            .names
            .values()
            .any(|res| *res == Res::Context)
    );
}

#[test]
fn an_event_binding_cannot_reuse_a_state_field_name() {
    let outcome = World::new().app(|k| counter(k, "limit", false));
    assert_eq!(outcome.only_rule(), machines::on::NO_SHADOW);
}

#[test]
fn a_machine_state_name_can_be_declared_once() {
    let outcome = World::new().app(|k| counter(k, "amount", true));
    assert!(outcome.rules().contains(&machines::state::UNIQUE));
}

#[test]
fn a_state_field_needs_no_use() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "Counter",
            &[],
            None,
            vec![k.state(
                StateKind::Start,
                "Counting",
                &[("limit", "Int")],
                vec![k.on(k.p_wild(), None, k.stay())],
            )],
        )]
    });
    outcome.assert_clean();
}

#[test]
fn work_arms_bind_names_in_their_own_scope() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Mailer", &[("send", &[("text", "String")], "Unit")]),
            k.machine(
                "Outbox",
                &[],
                None,
                vec![k.state(
                    StateKind::Start,
                    "Sending",
                    &[("text", "String")],
                    vec![k.work(
                        k.qcall("Mailer", "send", vec![k.var("text")]),
                        vec![
                            k.arm(
                                k.p_variant("Result", "Ok", Some(vec![k.fp("value", None)])),
                                None,
                                k.goto("Sending", Some(vec![k.init("text", Some(k.var("value")))])),
                            ),
                            k.arm(k.p_wild(), None, k.stay()),
                        ],
                    )],
                )],
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn a_work_arm_name_cannot_reuse_a_state_field_name() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Mailer", &[("send", &[("text", "String")], "Unit")]),
            k.machine(
                "Outbox",
                &[],
                None,
                vec![k.state(
                    StateKind::Start,
                    "Sending",
                    &[("value", "String")],
                    vec![k.work(
                        k.qcall("Mailer", "send", vec![k.var("value")]),
                        vec![
                            k.arm(
                                k.p_variant("Result", "Ok", Some(vec![k.fp("value", None)])),
                                None,
                                k.stay(),
                            ),
                            k.arm(k.p_wild(), None, k.stay()),
                        ],
                    )],
                )],
            ),
        ]
    });
    assert!(outcome.rules().contains(&machines::on::NO_SHADOW));
}

#[test]
fn with_run_names_the_machine() {
    let mut machine_name = None;
    let outcome = World::new().app(|k| {
        let clause = tero_ast::WithClause {
            id: tero_ast::NodeId(9_000),
            marked_try: false,
            call: tero_ast::HandlerCall::MachineRun {
                machine: k.name("Counter"),
            },
            for_capability: None,
            span: k.span(1),
        };
        if let tero_ast::HandlerCall::MachineRun { machine } = &clause.call {
            machine_name = Some(machine.id);
        }
        let mut items = vec![k.machine(
            "Counter",
            &[],
            None,
            vec![k.state(StateKind::Start, "Idle", &[], vec![])],
        )];
        items.push(k.function(
            "go",
            &[],
            "Int",
            k.block(vec![tero_ast::Stmt::With(clause), k.ret(k.int(1))]),
        ));
        items
    });
    outcome.assert_clean();
    assert_eq!(
        outcome.res(machine_name.unwrap()),
        Some(Res::Def(outcome.def("Counter")))
    );
}

#[test]
fn context_is_an_ordinary_name_outside_a_machine() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "read",
            &[("context", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("context"))]),
        )]
    });
    outcome.assert_clean();
}
