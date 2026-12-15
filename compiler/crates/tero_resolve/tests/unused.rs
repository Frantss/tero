mod support;

use support::World;
use tero_ast::StateKind;
use tero_library::StdModule;
use tero_rules::names;

#[test]
fn an_unused_let_name_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![k.let_("days", k.int(3)), k.ret(k.var("invoice"))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::BINDING);
}

#[test]
fn a_let_name_used_only_in_a_function_value_is_used() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("items", "Array")],
            "Array",
            k.block(vec![
                k.let_("days", k.int(3)),
                k.ret(k.qcall(
                    "Array",
                    "map",
                    vec![
                        k.var("items"),
                        k.lambda(&["item"], k.add(k.var("item"), k.var("days"))),
                    ],
                )),
            ]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_let_name_used_only_in_an_interpolation_is_used() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[],
            "String",
            k.block(vec![k.let_("id", k.int(1)), k.ret(k.interpolated("id"))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn an_unused_pattern_name_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("id", "Int"), ("amount", "Int")]),
            k.function(
                "amount_of",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![
                    k.let_pattern(
                        k.p_record(
                            "Invoice",
                            vec![k.fp("id", None), k.fp("amount", None)],
                            false,
                        ),
                        k.var("invoice"),
                    ),
                    k.ret(k.var("amount")),
                ]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::unused::BINDING);
}

#[test]
fn a_record_pattern_ignores_the_other_fields_with_rest() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("id", "Int"), ("amount", "Int")]),
            k.function(
                "amount_of",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![
                    k.let_pattern(
                        k.p_record("Invoice", vec![k.fp("amount", None)], true),
                        k.var("invoice"),
                    ),
                    k.ret(k.var("amount")),
                ]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn an_unused_match_arm_name_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "unwrap",
            &[("found", "Option")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("found"),
                vec![
                    k.arm(
                        k.p_variant("Option", "Some", Some(vec![k.fp("value", None)])),
                        None,
                        k.int(1),
                    ),
                    k.arm(k.p_wild(), None, k.int(0)),
                ],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::BINDING);
}

#[test]
fn an_unused_as_name_and_array_rest_are_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "split",
            &[("items", "Array")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("items"),
                vec![
                    k.arm(
                        k.p_as(k.p_array(vec![k.p_bind("first")], Some("rest")), "whole"),
                        None,
                        k.var("first"),
                    ),
                    k.arm(k.p_wild(), None, k.int(0)),
                ],
            ))]),
        )]
    });
    assert_eq!(
        outcome.rules(),
        vec![names::unused::BINDING, names::unused::BINDING]
    );
}

#[test]
fn an_unused_template_placeholder_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "code",
            &[("text", "String")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("text"),
                vec![
                    k.arm(
                        k.p_template(vec![
                            tero_ast::TemplatePart::Text("inv_".into()),
                            k.placeholder("number"),
                        ]),
                        None,
                        k.int(1),
                    ),
                    k.arm(k.p_wild(), None, k.int(0)),
                ],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::BINDING);
}

#[test]
fn a_used_template_placeholder_is_a_binder() {
    let mut placeholder_id = None;
    let outcome = World::new().app(|k| {
        let placeholder = k.placeholder("number");
        if let tero_ast::TemplatePart::Placeholder(name) = &placeholder {
            placeholder_id = Some(name.id);
        }
        vec![k.function(
            "code",
            &[("text", "String")],
            "String",
            k.block(vec![k.ret(k.matched(
                k.var("text"),
                vec![
                    k.arm(
                        k.p_template(vec![
                            tero_ast::TemplatePart::Text("inv_".into()),
                            placeholder,
                        ]),
                        None,
                        k.interpolated("number"),
                    ),
                    k.arm(k.p_wild(), None, k.interpolated("text")),
                ],
            ))]),
        )]
    });
    outcome.assert_clean();
    assert!(
        outcome
            .resolved
            .binders
            .contains_key(&placeholder_id.unwrap())
    );
}

#[test]
fn an_unused_function_parameter_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("invoice", "Int"), ("today", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("invoice"))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::PARAMETER);
}

#[test]
fn a_parameter_that_is_not_needed_is_written_as_an_underscore() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("invoice", "Int"), ("_", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("invoice"))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn an_unused_function_value_parameter_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("items", "Array")],
            "Array",
            k.block(vec![k.ret(k.qcall(
                "Array",
                "map",
                vec![k.var("items"), k.lambda(&["item"], k.int(1))],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::PARAMETER);
}

#[test]
fn unused_handler_parameters_operation_parameters_and_setup_names_are_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Store", &[("put", &[("key", "Int")], "Unit")]),
            k.handler(
                "memory_store",
                &[("seed", "Int")],
                "Store",
                vec![k.let_stmt(k.p_bind("table"), k.int(1))],
                vec![k.operation_impl("put", &["key"], k.block(vec![k.stmt(k.var("one"))]))],
                None,
            ),
            k.constant("one", k.int(1)),
        ]
    });
    let mut rules = outcome.rules();
    rules.sort();
    let mut expected = vec![
        names::unused::BINDING,
        names::unused::PARAMETER,
        names::unused::PARAMETER,
    ];
    expected.sort();
    assert_eq!(rules, expected);
}

#[test]
fn handler_parameters_and_setup_names_reach_operations_and_cleanup() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Store", &[("put", &[("key", "Int")], "Unit")]),
            k.handler(
                "memory_store",
                &[("seed", "Int")],
                "Store",
                vec![k.let_stmt(k.p_bind("table"), k.var("seed"))],
                vec![k.operation_impl(
                    "put",
                    &["key"],
                    k.block(vec![k.stmt(k.add(k.var("key"), k.var("table")))]),
                )],
                Some(k.block(vec![k.stmt(k.var("table"))])),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn an_unused_machine_parameter_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "Timer",
            &[("limit", "Duration")],
            Some(k.block(vec![k.ret(k.int(1))])),
            vec![k.state(StateKind::Start, "Idle", &[], vec![])],
        )]
    });
    assert_eq!(outcome.only_rule(), names::unused::PARAMETER);
}

#[test]
fn a_machine_without_initial_reports_no_unused_parameter() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "Timer",
            &[("limit", "Duration")],
            None,
            vec![k.state(StateKind::Start, "Idle", &[], vec![])],
        )]
    });
    outcome.assert_clean();
}

#[test]
fn an_unused_suite_parameter_is_rejected() {
    let mut world = World::new();
    let app = world.module("app");
    world.test_file(app, "app/stage_test.tero", &[], |k| {
        vec![k.suite(
            "StageFor",
            &[("days", "Int")],
            vec![k.case("keeps", vec![support_check(k)])],
        )]
    });
    assert_eq!(world.run().only_rule(), names::unused::PARAMETER);
}

fn support_check(k: &support::Kit) -> tero_ast::TestStmt {
    tero_ast::TestStmt::Stmt(k.stmt(k.int(1)))
}

#[test]
fn an_unused_name_in_a_test_body_is_rejected() {
    let mut world = World::new();
    let app = world.module("app");
    world.test_file(app, "app/stage_test.tero", &[], |k| {
        vec![k.test(
            "counts",
            vec![tero_ast::TestStmt::Stmt(k.let_("days", k.int(1)))],
        )]
    });
    assert_eq!(world.run().only_rule(), names::unused::BINDING);
}

#[test]
fn library_files_are_exempt_from_the_unused_rules() {
    let mut world = World::new();
    let host = world.standard(StdModule::Host);
    world.library(host, "@tero/host/example.tero", |k| {
        vec![k.function(
            "example",
            &[("ignored", "Int")],
            "Int",
            k.block(vec![k.let_("also", k.int(1)), k.ret(k.int(1))]),
        )]
    });
    world.run().assert_clean();
}

#[test]
fn an_invalid_pattern_reports_no_unused_names() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "unwrap",
            &[("found", "Option")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("found"),
                vec![
                    k.arm(
                        k.p_variant("Nowhere", "Some", Some(vec![k.fp("value", None)])),
                        None,
                        k.int(1),
                    ),
                    k.arm(k.p_wild(), None, k.int(0)),
                ],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), tero_rules::names::scope::UNKNOWN);
}

#[test]
fn an_or_pattern_whose_alternatives_bind_different_names_reports_no_unused_names() {
    let outcome = World::new().app(|k| {
        vec![
            k.sum_type(
                "Stage",
                &[],
                &[
                    ("Final", &[("sent_on", "Int")]),
                    ("Late", &[("due_on", "Int")]),
                ],
            ),
            k.function(
                "sent",
                &[("stage", "Stage")],
                "Int",
                k.block(vec![k.ret(k.matched(
                    k.var("stage"),
                    vec![k.arm(
                        k.p_or(vec![
                            k.p_variant("Stage", "Final", Some(vec![k.fp("sent_on", None)])),
                            k.p_variant("Stage", "Late", Some(vec![k.fp("due_on", None)])),
                        ]),
                        None,
                        k.var("sent_on"),
                    )],
                ))]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn a_shadowing_binder_reports_no_unused_name() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("amount", "Int")],
            "Int",
            k.block(vec![k.let_("amount", k.int(1)), k.ret(k.int(2))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::shadow::NONE);
}
