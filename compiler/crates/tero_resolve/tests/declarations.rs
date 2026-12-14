mod support;

use support::World;
use tero_ast::StateKind;
use tero_library::StdModule;
use tero_resolve::DefKind;
use tero_rules::{functions, modules, names, prelude};

#[test]
fn two_types_with_one_name_in_one_module_are_rejected() {
    let mut world = World::new();
    let app = world.module("app");
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(app, "app/b.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("id", "Int")])]
    });
    assert_eq!(world.run().only_rule(), modules::module::UNIQUE);
}

#[test]
fn a_type_and_a_capability_cannot_share_a_name() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Store", &[("id", "Int")]),
            k.effect("Store", &[("put", &[("key", "Int")], "Unit")]),
        ]
    });
    assert_eq!(outcome.only_rule(), modules::module::UNIQUE);
}

#[test]
fn a_function_and_a_constant_cannot_share_a_name() {
    let outcome = World::new().app(|k| {
        vec![
            k.constant("rate", k.int(1)),
            k.function("rate", &[], "Int", k.block(vec![k.ret(k.int(1))])),
        ]
    });
    assert_eq!(outcome.only_rule(), modules::module::UNIQUE);
}

#[test]
fn the_same_name_in_two_modules_is_accepted() {
    let mut world = World::new();
    let first = world.module("first");
    let second = world.module("second");
    world.source(first, "first/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(second, "second/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.run().assert_clean();
}

#[test]
fn two_free_functions_with_one_name_are_overloading() {
    let outcome = World::new().app(|k| {
        vec![
            k.function("remind", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            k.function(
                "remind",
                &[("_", "Int")],
                "Int",
                k.block(vec![k.ret(k.int(1))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), functions::declaration::NO_OVERLOADING);
}

#[test]
fn two_functions_with_one_name_in_one_type_namespace_are_overloading() {
    let outcome = World::new().app(|k| {
        vec![
            k.sum_type("Stage", &[], &[("Gentle", &[]), ("Firm", &[])]),
            k.namespaced(
                "Stage",
                "for_days",
                &[("days", "Int")],
                "Stage",
                k.block(vec![k.ret(k.var("days"))]),
            ),
            k.namespaced(
                "Stage",
                "for_days",
                &[("days", "Int"), ("today", "Int")],
                "Stage",
                k.block(vec![k.ret(k.add(k.var("days"), k.var("today")))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), functions::declaration::NO_OVERLOADING);
}

#[test]
fn the_same_function_name_in_two_namespaces_is_accepted() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.record_type("Payment", &[("amount", "Int")]),
            k.namespaced(
                "Invoice",
                "total",
                &[],
                "Int",
                k.block(vec![k.ret(k.int(1))]),
            ),
            k.namespaced(
                "Payment",
                "total",
                &[],
                "Int",
                k.block(vec![k.ret(k.int(1))]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn two_operations_with_one_name_in_one_capability_are_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.effect(
            "InvoiceStore",
            &[
                ("find", &[("id", "Int")], "Int"),
                ("find", &[("number", "Int")], "Int"),
            ],
        )]
    });
    assert_eq!(outcome.only_rule(), names::space::MEMBER_UNIQUE);
}

#[test]
fn two_fields_and_two_variants_with_one_name_are_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int"), ("amount", "Int")]),
            k.sum_type("Stage", &[], &[("Gentle", &[]), ("Gentle", &[])]),
            k.sum_type(
                "Other",
                &[],
                &[("Final", &[("sent_on", "Int"), ("sent_on", "Int")])],
            ),
        ]
    });
    assert_eq!(outcome.rules(), vec![names::space::MEMBER_UNIQUE; 3]);
}

#[test]
fn distinct_members_are_accepted() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int"), ("id", "Int")]),
            k.effect(
                "Store",
                &[
                    ("find", &[("id", "Int")], "Int"),
                    ("put", &[("id", "Int")], "Unit"),
                ],
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn two_state_fields_with_one_name_are_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "Counter",
            &[],
            None,
            vec![k.state(
                StateKind::Start,
                "Idle",
                &[("count", "Int"), ("count", "Int")],
                vec![],
            )],
        )]
    });
    assert_eq!(outcome.only_rule(), names::space::MEMBER_UNIQUE);
}

fn colliding_imports(rename: Option<&'static str>) -> World {
    let mut world = World::new();
    let billing = world.module("billing");
    let stripe = world.module("stripe");
    let app = world.module("app");
    for (module, path) in [(billing, "billing/a.tero"), (stripe, "stripe/a.tero")] {
        world.source(module, path, &[], |k| {
            vec![
                k.record_type("Invoice", &[("amount", "Int")]),
                k.function("remind", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            ]
        });
    }
    world.source(
        app,
        "app/a.tero",
        &[
            (billing, &[("Invoice", None), ("remind", None)]),
            (stripe, &[("Invoice", rename), ("remind", None)]),
        ],
        |_| vec![],
    );
    world
}

#[test]
fn two_imported_types_with_one_name_are_rejected() {
    let outcome = colliding_imports(None).run();
    assert!(outcome.rules().contains(&names::space::PASCAL_TOP));
}

#[test]
fn two_imported_functions_with_one_name_are_rejected() {
    let outcome = colliding_imports(None).run();
    assert!(outcome.rules().contains(&names::space::SNAKE_TOP));
}

#[test]
fn a_renamed_import_resolves_the_collision_of_types() {
    let outcome = colliding_imports(Some("StripeInvoice")).run();
    assert!(!outcome.rules().contains(&names::space::PASCAL_TOP));
    assert!(outcome.rules().contains(&names::space::SNAKE_TOP));
}

#[test]
fn an_import_that_collides_with_a_declaration_of_the_module_is_rejected() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(app, "app/a.tero", &[(billing, &[("Invoice", None)])], |k| {
        vec![k.record_type("Invoice", &[("id", "Int")])]
    });
    assert_eq!(world.run().only_rule(), names::space::PASCAL_TOP);
}

#[test]
fn a_program_cannot_declare_a_name_of_the_prelude() {
    let outcome = World::new().app(|k| {
        vec![
            k.sum_type(
                "Option",
                &["T"],
                &[("Some", &[("value", "T")]), ("None", &[])],
            ),
            k.effect("Tasks", &[]),
        ]
    });
    assert_eq!(outcome.rules(), vec![prelude::NAME_CLASH; 2]);
}

#[test]
fn library_files_may_declare_prelude_names() {
    let mut world = World::new();
    let host = world.standard(StdModule::Host);
    world.library(host, "@tero/host/example.tero", |k| {
        vec![k.opaque_type("Console", &[])]
    });
    world.run().assert_clean();
}

#[test]
fn main_is_the_one_free_function_called_main_in_the_project() {
    let outcome =
        World::new().app(|k| vec![k.function("main", &[], "Int", k.block(vec![k.ret(k.int(1))]))]);
    outcome.assert_clean();
    assert_eq!(outcome.resolved.main, Some(outcome.def("main")));
}

#[test]
fn main_is_absent_when_there_are_none_or_two() {
    let none =
        World::new().app(|k| vec![k.function("start", &[], "Int", k.block(vec![k.ret(k.int(1))]))]);
    assert_eq!(none.resolved.main, None);

    let mut world = World::new();
    let first = world.module("first");
    let second = world.module("second");
    for (module, path) in [(first, "first/a.tero"), (second, "second/a.tero")] {
        world.source(module, path, &[], |k| {
            vec![k.function("main", &[], "Int", k.block(vec![k.ret(k.int(1))]))]
        });
    }
    let outcome = world.run();
    outcome.assert_clean();
    assert_eq!(outcome.resolved.main, None);
}

#[test]
fn definitions_record_kind_module_namespace_and_intrinsic() {
    let outcome = World::new().app(|k| {
        vec![
            k.sum_type("Stage", &[], &[("Gentle", &[]), ("Firm", &[])]),
            k.namespaced(
                "Stage",
                "first",
                &[],
                "Stage",
                k.block(vec![k.ret(k.variant("Stage", "Gentle", None))]),
            ),
        ]
    });
    outcome.assert_clean();
    let stage = outcome.def("Stage");
    let firm = outcome.member("Stage", "Firm");
    assert_eq!(
        outcome.kind(firm),
        DefKind::Variant {
            parent: stage,
            index: 1
        }
    );
    let first = outcome.member("Stage", "first");
    assert_eq!(outcome.resolved.def(first).namespace, Some(stage));
    assert_eq!(outcome.resolved.def(first).kind, DefKind::Function);
    let int = outcome.def("Int");
    assert!(outcome.resolved.def(int).intrinsic.is_some());
    assert!(outcome.resolved.def(stage).intrinsic.is_none());
    let abs = outcome.member("Int", "abs");
    assert!(outcome.resolved.def(abs).intrinsic.is_some());
    assert_eq!(
        outcome
            .resolved
            .find_in_module(outcome.resolved.def(stage).module, "Stage"),
        Some(stage)
    );
}
