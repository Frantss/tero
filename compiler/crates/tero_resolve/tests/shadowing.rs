mod support;

use support::{Kit, World};
use tero_ast::Item;
use tero_rules::names;

fn stage_type(k: &Kit) -> Item {
    k.sum_type(
        "Stage",
        &[],
        &[
            ("Gentle", &[]),
            ("Final", &[("sent_on", "Int")]),
            ("Late", &[("sent_on", "Int")]),
        ],
    )
}

#[test]
fn a_let_cannot_rebind_a_parameter() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("amount", "Int"), ("tax", "Int")],
            "Int",
            k.block(vec![
                k.let_("amount", k.add(k.var("amount"), k.var("tax"))),
                k.ret(k.var("amount")),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::shadow::NONE);
}

#[test]
fn a_block_cannot_rebind_a_name_of_an_enclosing_block() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![
                k.let_("amount", k.var("invoice")),
                k.let_block(
                    "raised",
                    k.block(vec![
                        k.let_("amount", k.add(k.var("invoice"), k.int(1))),
                        k.ret(k.var("amount")),
                    ]),
                ),
                k.ret(k.add(k.var("amount"), k.var("raised"))),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::shadow::NONE);
}

#[test]
fn a_block_may_reuse_a_name_after_the_other_block_ended() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![
                k.let_block(
                    "first",
                    k.block(vec![
                        k.let_("amount", k.var("invoice")),
                        k.ret(k.var("amount")),
                    ]),
                ),
                k.let_block(
                    "second",
                    k.block(vec![
                        k.let_("amount", k.var("invoice")),
                        k.ret(k.var("amount")),
                    ]),
                ),
                k.ret(k.add(k.var("first"), k.var("second"))),
            ]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_pattern_cannot_rebind_a_parameter() {
    let outcome = World::new().app(|k| {
        vec![
            stage_type(k),
            k.namespaced(
                "Stage",
                "sent",
                &[("stage", "Stage"), ("sent_on", "Int")],
                "Bool",
                k.block(vec![k.ret(k.matched(
                    k.var("stage"),
                    vec![
                        k.arm(
                            k.p_variant("Stage", "Final", Some(vec![k.fp("sent_on", None)])),
                            None,
                            k.equal(k.var("sent_on"), k.var("sent_on")),
                        ),
                        k.arm(k.p_wild(), None, k.var("sent_on")),
                    ],
                ))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::shadow::NONE);
}

#[test]
fn a_function_value_parameter_cannot_take_an_enclosing_name() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "same_customer",
            &[("invoice", "Int"), ("invoices", "Array")],
            "Array",
            k.block(vec![
                k.let_("customer", k.var("invoice")),
                k.ret(k.qcall(
                    "Array",
                    "map",
                    vec![
                        k.var("invoices"),
                        k.lambda(&["invoice"], k.equal(k.var("invoice"), k.var("customer"))),
                    ],
                )),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::shadow::FUNCTION_VALUE);
}

#[test]
fn a_function_value_parameter_cannot_take_the_name_of_an_outer_function_value() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "nest",
            &[("items", "Array")],
            "Array",
            k.block(vec![k.ret(k.qcall(
                "Array",
                "map",
                vec![
                    k.var("items"),
                    k.lambda(
                        &["n"],
                        k.qcall(
                            "Array",
                            "map",
                            vec![k.var("n"), k.lambda(&["n"], k.var("n"))],
                        ),
                    ),
                ],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::shadow::FUNCTION_VALUE);
}

#[test]
fn separate_function_values_may_share_a_parameter_name() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "same_customer",
            &[("invoice", "Int"), ("invoices", "Array")],
            "Array",
            k.block(vec![
                k.let_("customer", k.var("invoice")),
                k.ret(k.qcall(
                    "Array",
                    "map",
                    vec![
                        k.var("invoices"),
                        k.lambda(&["other"], k.equal(k.var("other"), k.var("customer"))),
                    ],
                )),
            ]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_local_cannot_take_the_name_of_a_top_level_function() {
    let outcome = World::new().app(|k| {
        vec![
            k.function("limit", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            k.function(
                "check",
                &[("value", "Int")],
                "Int",
                k.block(vec![k.let_("limit", k.var("value")), k.ret(k.var("limit"))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::shadow::TOP_LEVEL);
}

#[test]
fn a_parameter_cannot_take_the_name_of_a_constant() {
    let outcome = World::new().app(|k| {
        vec![
            k.constant("rate", k.int(2)),
            k.function(
                "scale",
                &[("rate", "Int")],
                "Int",
                k.block(vec![k.ret(k.var("rate"))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::shadow::TOP_LEVEL);
}

#[test]
fn a_local_cannot_take_the_name_of_an_imported_function() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/remind.tero", &[], |k| {
        vec![k.function("remind", &[], "Int", k.block(vec![k.ret(k.int(1))]))]
    });
    world.source(app, "app/a.tero", &[(billing, &[("remind", None)])], |k| {
        vec![k.function(
            "check",
            &[("remind", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("remind"))]),
        )]
    });
    assert_eq!(world.run().only_rule(), names::shadow::TOP_LEVEL);
}

#[test]
fn a_local_may_take_the_name_of_a_function_it_does_not_see() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/remind.tero", &[], |k| {
        vec![k.function("remind", &[], "Int", k.block(vec![k.ret(k.int(1))]))]
    });
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function(
            "check",
            &[("remind", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("remind"))]),
        )]
    });
    world.run().assert_clean();
}

#[test]
fn separate_arms_and_separate_matches_may_reuse_a_name() {
    let outcome = World::new().app(|k| {
        vec![
            stage_type(k),
            k.function(
                "sent",
                &[("stage", "Stage")],
                "Int",
                k.block(vec![
                    k.let_(
                        "first",
                        k.matched(
                            k.var("stage"),
                            vec![
                                k.arm(
                                    k.p_variant(
                                        "Stage",
                                        "Final",
                                        Some(vec![k.fp("sent_on", None)]),
                                    ),
                                    None,
                                    k.var("sent_on"),
                                ),
                                k.arm(
                                    k.p_variant("Stage", "Late", Some(vec![k.fp("sent_on", None)])),
                                    None,
                                    k.var("sent_on"),
                                ),
                                k.arm(k.p_variant("Stage", "Gentle", None), None, k.int(0)),
                            ],
                        ),
                    ),
                    k.let_(
                        "second",
                        k.matched(
                            k.var("stage"),
                            vec![
                                k.arm(
                                    k.p_variant(
                                        "Stage",
                                        "Final",
                                        Some(vec![k.fp("sent_on", None)]),
                                    ),
                                    None,
                                    k.var("sent_on"),
                                ),
                                k.arm(k.p_wild(), None, k.int(0)),
                            ],
                        ),
                    ),
                    k.ret(k.add(k.var("first"), k.var("second"))),
                ]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn the_alternatives_of_an_or_pattern_share_one_binder() {
    let mut first_id = None;
    let mut second_id = None;
    let outcome = World::new().app(|k| {
        let first = k.fp("sent_on", None);
        let second = k.fp("sent_on", None);
        first_id = Some(first.name.id);
        second_id = Some(second.name.id);
        vec![
            stage_type(k),
            k.function(
                "sent",
                &[("stage", "Stage")],
                "Int",
                k.block(vec![k.ret(k.matched(
                    k.var("stage"),
                    vec![
                        k.arm(
                            k.p_or(vec![
                                k.p_variant("Stage", "Final", Some(vec![first])),
                                k.p_variant("Stage", "Late", Some(vec![second])),
                            ]),
                            None,
                            k.var("sent_on"),
                        ),
                        k.arm(k.p_variant("Stage", "Gentle", None), None, k.int(0)),
                    ],
                ))]),
            ),
        ]
    });
    outcome.assert_clean();
    let binders = &outcome.resolved.binders;
    assert_eq!(binders[&first_id.unwrap()], binders[&second_id.unwrap()]);
    let locals = outcome
        .resolved
        .locals
        .iter()
        .filter(|local| local.name == "sent_on")
        .count();
    assert_eq!(locals, 1);
}

#[test]
fn a_name_bound_twice_in_one_alternative_is_a_shadow() {
    let outcome = World::new().app(|k| {
        vec![
            stage_type(k),
            k.function(
                "sent",
                &[("stage", "Stage")],
                "Int",
                k.block(vec![k.ret(k.matched(
                    k.var("stage"),
                    vec![
                        k.arm(
                            k.p_array(vec![k.p_bind("item"), k.p_bind("item")], None),
                            None,
                            k.var("item"),
                        ),
                        k.arm(k.p_wild(), None, k.int(0)),
                    ],
                ))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::shadow::NONE);
}
