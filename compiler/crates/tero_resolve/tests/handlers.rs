mod support;

use support::World;
use tero_ast::{Item, TestStmt};
use tero_resolve::{DefKind, Res};
use tero_rules::names;

fn store_effect(k: &support::Kit) -> Item {
    k.effect("Store", &[("put", &[("key", "Int")], "Unit")])
}

#[test]
fn with_names_a_handler_and_its_arguments_resolve() {
    let mut handler_use = None;
    let outcome = World::new().app(|k| {
        let clause = k.with_clause("memory_store", vec![k.var("seed")]);
        if let tero_ast::HandlerCall::Handler { name, .. } = &clause.call {
            handler_use = Some(name.id);
        }
        vec![
            store_effect(k),
            k.handler(
                "memory_store",
                &[("seed", "Int")],
                "Store",
                vec![],
                vec![k.operation_impl(
                    "put",
                    &["key"],
                    k.block(vec![k.stmt(k.add(k.var("key"), k.var("seed")))]),
                )],
                None,
            ),
            k.function(
                "run",
                &[("seed", "Int")],
                "Int",
                k.block(vec![tero_ast::Stmt::With(clause), k.ret(k.int(1))]),
            ),
        ]
    });
    outcome.assert_clean();
    let handler = outcome.def("memory_store");
    assert_eq!(outcome.res(handler_use.unwrap()), Some(Res::Def(handler)));
    assert_eq!(outcome.kind(handler), DefKind::Handler);
}

#[test]
fn a_with_block_has_its_own_scope() {
    let outcome = World::new().app(|k| {
        vec![
            store_effect(k),
            k.native_handler("memory_store", "Store"),
            k.function(
                "run",
                &[],
                "Int",
                k.block(vec![
                    k.stmt(k.with_block(
                        "memory_store",
                        vec![],
                        k.block(vec![k.let_("inner", k.int(1)), k.ret(k.var("inner"))]),
                    )),
                    k.ret(k.var("inner")),
                ]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::scope::BLOCK);
}

#[test]
fn a_handler_group_resolves_its_installs_and_parameters() {
    let outcome = World::new().app(|k| {
        vec![
            store_effect(k),
            k.native_handler("memory_store", "Store"),
            k.group(
                "stores",
                &[("seed", "Int")],
                vec![k.with_clause("memory_store", vec![k.var("seed")])],
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn a_handler_group_parameter_must_be_used() {
    let outcome = World::new().app(|k| {
        vec![
            store_effect(k),
            k.native_handler("memory_store", "Store"),
            k.group(
                "stores",
                &[("seed", "Int")],
                vec![k.with_clause("memory_store", vec![])],
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), names::unused::PARAMETER);
}

#[test]
fn a_handler_names_the_capability_it_implements() {
    let mut capability_use = None;
    let outcome = World::new().app(|k| {
        let handler = k.native_handler("memory_store", "Store");
        if let Item::Handler(decl) = &handler {
            capability_use = Some(decl.capability.id);
        }
        vec![store_effect(k), handler]
    });
    outcome.assert_clean();
    assert_eq!(
        outcome.res(capability_use.unwrap()),
        Some(Res::Def(outcome.def("Store")))
    );
}

#[test]
fn a_test_body_resolves_its_names_and_checks_name_a_suite() {
    let mut world = World::new();
    let app = world.module("app");
    let mut suite_use = None;
    world.test_file(app, "app/stage_test.tero", &[], |k| {
        let check = k.check("StageFor", vec![k.int(14)]);
        if let TestStmt::Check(inner) = &check {
            suite_use = Some(inner.suite.id);
        }
        vec![
            k.suite(
                "StageFor",
                &[("days", "Int")],
                vec![k.case("keeps", vec![TestStmt::Stmt(k.stmt(k.var("days")))])],
            ),
            k.test(
                "checks",
                vec![
                    TestStmt::Stmt(k.let_("days", k.int(14))),
                    check,
                    TestStmt::Stmt(k.stmt(k.var("days"))),
                ],
            ),
        ]
    });
    let outcome = world.run();
    outcome.assert_clean();
    assert_eq!(
        outcome.res(suite_use.unwrap()),
        Some(Res::Def(outcome.def("StageFor")))
    );
    assert_eq!(outcome.kind(outcome.def("StageFor")), DefKind::Suite);
}

#[test]
fn a_test_file_sees_the_declarations_of_its_module() {
    let mut world = World::new();
    let app = world.module("app");
    world.source(app, "app/stage.tero", &[], |k| {
        vec![k.function("first", &[], "Int", k.block(vec![k.ret(k.int(1))]))]
    });
    world.test_file(app, "app/stage_test.tero", &[], |k| {
        vec![k.test(
            "first works",
            vec![TestStmt::Stmt(k.stmt(k.call("first", vec![])))],
        )]
    });
    world.run().assert_clean();
}

#[test]
fn a_file_outside_every_module_is_not_resolved() {
    let mut world = World::new();
    let app = world.module("app");
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function("first", &[], "Int", k.block(vec![k.ret(k.int(1))]))]
    });
    world.graph.file_modules.clear();
    let outcome = world.run();
    outcome.assert_clean();
    assert!(outcome.resolved.defs.is_empty());
}
