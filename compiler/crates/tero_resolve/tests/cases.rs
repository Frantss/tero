mod support;

use support::World;
use tero_ast::StateKind;
use tero_rules::names;

#[test]
fn a_snake_case_function_and_parameter_are_accepted() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "first_stage",
            &[("sent_on", "Int")],
            "Int",
            k.block(vec![k.ret(k.var("sent_on"))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_function_named_in_pascal_case_is_rejected() {
    let outcome = World::new()
        .app(|k| vec![k.function("FirstStage", &[], "Int", k.block(vec![k.ret(k.int(1))]))]);
    assert_eq!(outcome.only_rule(), names::case::SNAKE);
}

#[test]
fn values_constants_handlers_operations_and_fields_are_snake_case() {
    let outcome = World::new().app(|k| {
        vec![
            k.constant("Rate", k.int(1)),
            k.record_type("Invoice", &[("Amount", "Int")]),
            k.effect("Store", &[("Put", &[("Key", "Int")], "Unit")]),
            k.native_handler("Memory", "Store"),
            k.function(
                "label",
                &[("Invoice", "Int")],
                "Int",
                k.block(vec![
                    k.let_("Total", k.var("Invoice")),
                    k.ret(k.var("Total")),
                ]),
            ),
        ]
    });
    assert_eq!(outcome.rules(), vec![names::case::SNAKE; 7]);
}

#[test]
fn a_type_named_in_snake_case_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.sum_type(
            "stage",
            &[],
            &[("NotDue", &[]), ("Final", &[("sent_on", "Int")])],
        )]
    });
    assert_eq!(outcome.only_rule(), names::case::PASCAL);
}

#[test]
fn capabilities_machines_variants_suites_and_namespaces_are_pascal_case() {
    let mut world = World::new();
    let app = world.module("app");
    world.test_file(app, "app/stage_test.tero", &[], |k| {
        vec![
            k.effect("store", &[]),
            k.machine(
                "counter",
                &[],
                None,
                vec![k.state(StateKind::Start, "Idle", &[], vec![])],
            ),
            k.sum_type("Stage", &[], &[("notDue", &[])]),
            k.namespaced("Stage", "first", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            k.namespaced(
                "stage_ns",
                "second",
                &[],
                "Int",
                k.block(vec![k.ret(k.int(1))]),
            ),
            k.suite("stage_for", &[], vec![]),
        ]
    });
    let outcome = world.run();
    assert!(
        outcome
            .rules()
            .iter()
            .all(|rule| *rule == names::case::PASCAL
                || *rule == tero_rules::prelude::NO_IMPORT
                || *rule == tero_rules::names::scope::UNKNOWN
                || *rule == tero_rules::functions::namespace::OWNER_MODULE),
        "{:#?}",
        outcome.diagnostics
    );
    let pascal = outcome
        .rules()
        .iter()
        .filter(|rule| **rule == names::case::PASCAL)
        .count();
    assert_eq!(pascal, 5);
}

#[test]
fn a_state_named_in_snake_case_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "Counter",
            &[],
            None,
            vec![k.state(StateKind::Start, "idle", &[], vec![])],
        )]
    });
    assert_eq!(outcome.only_rule(), names::case::STATE);
}

#[test]
fn a_type_parameter_named_in_snake_case_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.type_decl(
            "Page",
            &["t"],
            Some(tero_ast::TypeBody::Record(
                k.field_decls(&[("items", "Int")]),
            )),
        )]
    });
    assert_eq!(outcome.only_rule(), names::case::TYPE_PARAMETER);
}

#[test]
fn a_type_parameter_named_in_pascal_case_is_accepted() {
    let outcome = World::new().app(|k| {
        vec![k.type_decl(
            "Page",
            &["T"],
            Some(tero_ast::TypeBody::Record(k.field_decls(&[("items", "T")]))),
        )]
    });
    outcome.assert_clean();
}

fn two_invoices(alias: Option<&'static str>) -> World {
    let mut world = World::new();
    let billing = world.module("billing");
    let stripe = world.module("stripe");
    let app = world.module("app");
    world.source(billing, "billing/invoice.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(stripe, "stripe/invoice.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(
        app,
        "app/a.tero",
        &[
            (billing, &[("Invoice", None)]),
            (stripe, &[("Invoice", alias)]),
        ],
        |k| {
            let name = alias.unwrap_or("Invoice");
            vec![k.function(
                "first",
                &[("invoice", name)],
                "Int",
                k.block(vec![k.ret(k.var("invoice"))]),
            )]
        },
    );
    world
}

#[test]
fn an_import_alias_follows_the_case_of_its_kind() {
    two_invoices(Some("StripeInvoice")).run().assert_clean();
}

#[test]
fn an_import_alias_in_the_wrong_case_is_rejected() {
    let outcome = two_invoices(Some("stripe_invoice")).run();
    assert_eq!(outcome.only_rule(), names::case::ENFORCED);
}
