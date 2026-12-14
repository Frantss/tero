mod support;

use support::World;
use tero_library::StdModule;
use tero_resolve::{DefKind, Res};
use tero_rules::{expressions, functions, modules};

fn billing_world() -> (World, tero_project::ModuleId, tero_project::ModuleId) {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/invoice.tero", &[], |k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.namespaced(
                "Invoice",
                "is_large",
                &[("invoice", "Invoice")],
                "Bool",
                k.block(vec![k.ret(k.field(k.var("invoice"), "amount"))]),
            ),
            k.function(
                "remind",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![k.ret(k.var("invoice"))]),
            ),
        ]
    });
    (world, billing, app)
}

#[test]
fn an_import_resolves_each_item_to_its_declaration() {
    let (mut world, billing, app) = billing_world();
    let mut item_id = None;
    world.source(app, "app/a.tero", &[(billing, &[("Invoice", None)])], |k| {
        let _ = k;
        vec![]
    });
    let outcome = world.run();
    outcome.assert_clean();
    for file in &world.files {
        for import in &file.imports {
            for item in &import.items {
                item_id = Some(item.name.id);
            }
        }
    }
    assert_eq!(
        outcome.res(item_id.unwrap()),
        Some(Res::Def(outcome.def("Invoice")))
    );
}

#[test]
fn an_import_of_a_name_the_module_does_not_declare_is_rejected() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("Receipt", None)])],
        |_| vec![],
    );
    assert_eq!(world.run().only_rule(), modules::visible::DECLARATIONS);
}

#[test]
fn an_import_of_a_declared_name_is_accepted() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("Invoice", None), ("remind", None)])],
        |_| vec![],
    );
    world.run().assert_clean();
}

#[test]
fn a_name_imported_from_a_module_that_does_not_declare_it_is_not_in_scope() {
    let (mut world, billing, app) = billing_world();
    world.source(app, "app/a.tero", &[(billing, &[("Receipt", None)])], |k| {
        vec![k.function(
            "keep",
            &[("receipt", "Receipt")],
            "Int",
            k.block(vec![k.ret(k.var("receipt"))]),
        )]
    });
    assert_eq!(
        world.run().rules(),
        vec![
            modules::visible::DECLARATIONS,
            tero_rules::prelude::NO_IMPORT
        ]
    );
}
#[test]
fn a_rename_is_checked_even_when_the_module_does_not_declare_the_name() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("Receipt", Some("Slip"))])],
        |_| vec![],
    );
    assert_eq!(
        world.run().rules(),
        vec![modules::visible::DECLARATIONS, modules::import::RENAME]
    );
}

#[test]
fn a_rename_is_justified_by_a_declaration_the_module_makes_in_another_file() {
    let (mut world, billing, app) = billing_world();
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("id", "Int")])]
    });
    world.source(
        app,
        "app/b.tero",
        &[(billing, &[("Invoice", Some("BillingInvoice"))])],
        |_| vec![],
    );
    world.run().assert_clean();
}

#[test]
fn a_namespace_function_is_reached_by_importing_its_type() {
    let (mut world, billing, app) = billing_world();
    let mut call_name = None;
    world.source(app, "app/a.tero", &[(billing, &[("Invoice", None)])], |k| {
        let call = k.qcall("Invoice", "is_large", vec![k.var("invoice")]);
        if let tero_ast::ExprKind::Call(inner) = &call.kind {
            call_name = Some(inner.name.id);
        }
        vec![k.function(
            "needs_review",
            &[("invoice", "Invoice")],
            "Bool",
            k.block(vec![k.ret(call)]),
        )]
    });
    let outcome = world.run();
    outcome.assert_clean();
    let target = outcome.member("Invoice", "is_large");
    assert_eq!(outcome.res(call_name.unwrap()), Some(Res::Def(target)));
}

#[test]
fn a_namespace_function_needs_its_type_imported() {
    let (mut world, _, app) = billing_world();
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function(
            "needs_review",
            &[("flag", "Int")],
            "Bool",
            k.block(vec![k.ret(k.qcall(
                "Invoice",
                "is_large",
                vec![k.var("flag")],
            ))]),
        )]
    });
    assert_eq!(world.run().only_rule(), modules::import::TYPE_NAMESPACE);
}

#[test]
fn a_free_function_is_imported_by_name() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("remind", None), ("Invoice", None)])],
        |k| {
            vec![k.function(
                "send",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![k.ret(k.call("remind", vec![k.var("invoice")]))]),
            )]
        },
    );
    world.run().assert_clean();
}

#[test]
fn a_bare_call_to_a_name_declared_nowhere_asks_for_a_qualified_call() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "review",
            &[("flag", "Int")],
            "Bool",
            k.block(vec![k.ret(k.call("is_large", vec![k.var("flag")]))]),
        )]
    });
    assert_eq!(outcome.only_rule(), expressions::call::QUALIFIED);
}

#[test]
fn a_free_function_cannot_be_used_before_it_is_imported() {
    let (mut world, _, app) = billing_world();
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function(
            "send",
            &[("flag", "Int")],
            "Int",
            k.block(vec![k.ret(k.call("remind", vec![k.var("flag")]))]),
        )]
    });
    assert_eq!(world.run().only_rule(), modules::import::TYPE_NAMESPACE);
}

#[test]
fn a_rename_without_a_collision_is_rejected() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("Invoice", Some("BillingInvoice"))])],
        |_| vec![],
    );
    assert_eq!(world.run().only_rule(), modules::import::RENAME);
}

#[test]
fn a_rename_that_resolves_a_collision_with_another_import_is_accepted() {
    let (mut world, billing, app) = billing_world();
    let stripe = world.module("stripe");
    world.source(stripe, "stripe/a.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("id", "Int")])]
    });
    world.source(
        app,
        "app/a.tero",
        &[
            (billing, &[("Invoice", None)]),
            (stripe, &[("Invoice", Some("StripeInvoice"))]),
        ],
        |k| {
            vec![k.function(
                "both",
                &[("first", "Invoice"), ("second", "StripeInvoice")],
                "Int",
                k.block(vec![k.ret(k.add(k.var("first"), k.var("second")))]),
            )]
        },
    );
    world.run().assert_clean();
}

#[test]
fn a_rename_that_resolves_a_collision_with_a_declaration_is_accepted() {
    let (mut world, billing, app) = billing_world();
    world.source(
        app,
        "app/a.tero",
        &[(billing, &[("Invoice", Some("BillingInvoice"))])],
        |k| {
            vec![
                k.record_type("Invoice", &[("id", "Int")]),
                k.function(
                    "convert",
                    &[("source", "BillingInvoice")],
                    "Invoice",
                    k.block(vec![k.ret(k.var("source"))]),
                ),
            ]
        },
    );
    world.run().assert_clean();
}

#[test]
fn a_function_in_another_modules_type_namespace_is_rejected() {
    let (mut world, billing, app) = billing_world();
    world.source(app, "app/a.tero", &[(billing, &[("Invoice", None)])], |k| {
        vec![k.namespaced(
            "Invoice",
            "days",
            &[],
            "Int",
            k.block(vec![k.ret(k.int(1))]),
        )]
    });
    assert_eq!(world.run().only_rule(), functions::namespace::OWNER_MODULE);
}

#[test]
fn a_function_in_a_prelude_types_namespace_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.namespaced(
            "Array",
            "sum",
            &[("items", "Array")],
            "Int",
            k.block(vec![k.ret(k.int(1))]),
        )]
    });
    assert_eq!(outcome.rules().len(), 2);
    assert!(
        outcome
            .rules()
            .contains(&functions::namespace::OWNER_MODULE)
    );
}

#[test]
fn a_function_in_the_namespace_of_a_capability_or_a_machine_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Store", &[("put", &[("key", "Int")], "Unit")]),
            k.machine(
                "Counter",
                &[],
                None,
                vec![k.state(tero_ast::StateKind::Start, "Idle", &[], vec![])],
            ),
            k.namespaced("Store", "log", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            k.namespaced("Counter", "log", &[], "Int", k.block(vec![k.ret(k.int(1))])),
        ]
    });
    assert_eq!(outcome.rules(), vec![functions::namespace::OTHER_KINDS; 2]);
}

#[test]
fn a_function_in_its_own_types_namespace_is_a_member() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.namespaced(
                "Invoice",
                "total",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![k.ret(k.field(k.var("invoice"), "amount"))]),
            ),
        ]
    });
    outcome.assert_clean();
    let total = outcome.member("Invoice", "total");
    assert_eq!(
        outcome.resolved.def(total).namespace,
        Some(outcome.def("Invoice"))
    );
}

#[test]
fn a_bare_call_to_a_namespace_function_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.namespaced(
                "Invoice",
                "is_large",
                &[("invoice", "Invoice")],
                "Bool",
                k.block(vec![k.ret(k.field(k.var("invoice"), "amount"))]),
            ),
            k.function(
                "needs_review",
                &[("invoice", "Invoice")],
                "Bool",
                k.block(vec![k.ret(k.call("is_large", vec![k.var("invoice")]))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), expressions::call::QUALIFIED);
}

#[test]
fn a_bare_call_to_an_operation_or_a_machine_operation_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Console", &[("print", &[("text", "String")], "Unit")]),
            k.machine(
                "Counter",
                &[],
                None,
                vec![k.state(tero_ast::StateKind::Start, "Idle", &[], vec![])],
            ),
            k.function(
                "say",
                &[],
                "Unit",
                k.block(vec![k.stmt(k.call("print", vec![k.interpolated("text")]))]),
            ),
            k.function(
                "begin",
                &[],
                "Unit",
                k.block(vec![k.stmt(k.call("start", vec![]))]),
            ),
        ]
    });
    let rules = outcome.rules();
    assert_eq!(
        rules
            .iter()
            .filter(|rule| **rule == expressions::call::QUALIFIED)
            .count(),
        2
    );
}

#[test]
fn a_qualified_call_to_a_missing_function_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.function(
                "review",
                &[("invoice", "Invoice")],
                "Bool",
                k.block(vec![k.ret(k.qcall(
                    "Invoice",
                    "nope",
                    vec![k.var("invoice")],
                ))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), expressions::call::QUALIFIED);
}

#[test]
fn an_operation_call_resolves_to_the_operation() {
    let mut world = World::new();
    let host = world.standard(StdModule::Host);
    let app = world.module("app");
    world.library(host, "@tero/host/console.tero", |k| {
        vec![
            k.effect("Console", &[("print", &[("text", "String")], "Unit")]),
            k.native_handler("native_console", "Console"),
        ]
    });
    let mut call_name = None;
    world.source(
        app,
        "app/main.tero",
        &[(host, &[("Console", None), ("native_console", None)])],
        |k| {
            let call = k.qcall(
                "Console",
                "print",
                vec![k.text(vec![tero_ast::TextPart::Text("hi".into())])],
            );
            if let tero_ast::ExprKind::Call(inner) = &call.kind {
                call_name = Some(inner.name.id);
            }
            vec![k.function(
                "main",
                &[],
                "Int",
                k.block(vec![
                    k.with_stmt("native_console", vec![]),
                    k.stmt(call),
                    k.ret(k.int(0)),
                ]),
            )]
        },
    );
    let outcome = world.run();
    outcome.assert_clean();
    let print = outcome.member("Console", "print");
    assert_eq!(outcome.res(call_name.unwrap()), Some(Res::Def(print)));
    assert!(matches!(outcome.kind(print), DefKind::Operation { .. }));
    let handler = outcome.def("native_console");
    assert!(outcome.resolved.def(handler).intrinsic.is_some());
    assert_eq!(outcome.resolved.main, Some(outcome.def("main")));
}

#[test]
fn a_keyword_as_a_namespace_function_name_is_accepted() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Quantity", &[("amount", "Int")]),
            k.namespaced(
                "Quantity",
                "from",
                &[("amount", "Int")],
                "Quantity",
                k.block(vec![
                    k.ret(k.record("Quantity", vec![k.init("amount", None)])),
                ]),
            ),
            k.function(
                "make",
                &[],
                "Quantity",
                k.block(vec![k.ret(k.qcall("Quantity", "from", vec![k.int(1)]))]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn a_keyword_as_an_operation_name_is_undecided() {
    let outcome = World::new().app(|k| {
        vec![
            k.effect("Gate", &[("else", &[], "Unit")]),
            k.function(
                "open",
                &[],
                "Unit",
                k.block(vec![k.stmt(k.qcall("Gate", "else", vec![]))]),
            ),
        ]
    });
    assert_eq!(outcome.diagnostics.len(), 1);
    assert_eq!(
        outcome.diagnostics[0].code,
        tero_base::Code::Undecided(tero_rules::names::keyword::AFTER_DOT)
    );
}

#[test]
fn a_declared_functions_name_is_not_a_value() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.namespaced(
                "Invoice",
                "total",
                &[("invoice", "Invoice")],
                "Int",
                k.block(vec![k.ret(k.field(k.var("invoice"), "amount"))]),
            ),
            k.function("remind", &[], "Int", k.block(vec![k.ret(k.int(1))])),
            k.function(
                "use_them",
                &[("items", "Array")],
                "Array",
                k.block(vec![
                    k.let_(
                        "first",
                        k.qcall(
                            "Array",
                            "map",
                            vec![k.var("items"), k.field(k.var("Invoice"), "total")],
                        ),
                    ),
                    k.let_(
                        "second",
                        k.qcall("Array", "map", vec![k.var("items"), k.var("remind")]),
                    ),
                    k.ret(k.add(k.var("first"), k.var("second"))),
                ]),
            ),
        ]
    });
    assert_eq!(outcome.rules(), vec![expressions::call::FUNCTION_VALUE; 2]);
}

#[test]
fn a_function_value_held_in_a_name_is_called_with_parentheses() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "twice",
            &[("value", "Int")],
            "Int",
            k.block(vec![
                k.let_("again", k.lambda(&["n"], k.add(k.var("n"), k.var("n")))),
                k.ret(k.call("again", vec![k.var("value")])),
            ]),
        )]
    });
    outcome.assert_clean();
}
