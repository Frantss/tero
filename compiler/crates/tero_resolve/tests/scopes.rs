mod support;

use support::World;
use tero_ast::StateKind;
use tero_resolve::{MachineOp, Res};
use tero_rules::{names, prelude};

#[test]
fn a_let_name_is_in_scope_from_the_next_statement() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![k.let_("copy", k.var("invoice")), k.ret(k.var("copy"))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_let_name_is_not_in_scope_in_its_own_value() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[],
            "Int",
            k.block(vec![k.let_("x", k.var("x")), k.ret(k.var("x"))]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::LET);
}

#[test]
fn a_let_name_is_not_in_scope_before_its_statement() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[],
            "Int",
            k.block(vec![
                k.let_("first", k.var("second")),
                k.let_("second", k.int(1)),
                k.ret(k.add(k.var("first"), k.var("second"))),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::LET);
}

#[test]
fn a_function_value_bound_by_let_cannot_call_itself() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[],
            "Int",
            k.block(vec![
                k.let_("again", k.lambda(&["n"], k.call("again", vec![k.var("n")]))),
                k.ret(k.call("again", vec![k.int(1)])),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::LET);
}

#[test]
fn a_block_name_is_gone_after_its_block() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("amount", "Int")],
            "Int",
            k.block(vec![
                k.let_block(
                    "with_tax",
                    k.block(vec![
                        k.let_("tax", k.var("amount")),
                        k.ret(k.add(k.var("amount"), k.var("tax"))),
                    ]),
                ),
                k.ret(k.add(k.var("with_tax"), k.var("tax"))),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::BLOCK);
}

#[test]
fn a_block_name_is_usable_inside_its_block() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "total",
            &[("amount", "Int")],
            "Int",
            k.block(vec![
                k.let_block(
                    "with_tax",
                    k.block(vec![
                        k.let_("tax", k.var("amount")),
                        k.ret(k.add(k.var("amount"), k.var("tax"))),
                    ]),
                ),
                k.ret(k.var("with_tax")),
            ]),
        )]
    });
    outcome.assert_clean();
}

fn pair_matcher(k: &support::Kit, second_uses_first_name: bool) -> Vec<tero_ast::Item> {
    let second = if second_uses_first_name {
        k.var("value")
    } else {
        k.int(0)
    };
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
                    k.var("value"),
                ),
                k.arm(k.p_variant("Option", "None", None), None, second),
            ],
        ))]),
    )]
}

#[test]
fn an_arm_name_is_not_in_scope_in_another_arm() {
    let outcome = World::new().app(|k| pair_matcher(k, true));
    assert_eq!(outcome.only_rule(), names::scope::ARM);
}

#[test]
fn an_arm_name_is_in_scope_in_its_own_arm() {
    let outcome = World::new().app(|k| pair_matcher(k, false));
    outcome.assert_clean();
}

#[test]
fn a_function_value_parameter_is_gone_after_the_function_value() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("items", "Array")],
            "Int",
            k.block(vec![
                k.let_(
                    "mapped",
                    k.qcall(
                        "Array",
                        "map",
                        vec![k.var("items"), k.lambda(&["n"], k.var("n"))],
                    ),
                ),
                k.ret(k.add(k.var("mapped"), k.var("n"))),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::FUNCTION_VALUE);
}

#[test]
fn two_function_values_use_the_same_parameter_name() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("items", "Array")],
            "Int",
            k.block(vec![
                k.let_(
                    "first",
                    k.qcall(
                        "Array",
                        "map",
                        vec![k.var("items"), k.lambda(&["n"], k.var("n"))],
                    ),
                ),
                k.let_(
                    "second",
                    k.qcall(
                        "Array",
                        "map",
                        vec![k.var("items"), k.lambda(&["n"], k.var("n"))],
                    ),
                ),
                k.ret(k.add(k.var("first"), k.var("second"))),
            ]),
        )]
    });
    outcome.assert_clean();
}

fn timer(k: &support::Kit, state_reads_parameter: bool) -> Vec<tero_ast::Item> {
    let items = if state_reads_parameter {
        vec![k.after(k.var("limit"), k.stay())]
    } else {
        vec![k.after(k.int(1), k.stay())]
    };
    vec![k.machine(
        "Timer",
        &[("limit", "Duration")],
        Some(k.block(vec![k.ret(k.var("limit"))])),
        vec![k.state(StateKind::Start, "Idle", &[], items)],
    )]
}

#[test]
fn a_machine_parameter_is_not_in_scope_in_a_state() {
    let outcome = World::new().app(|k| timer(k, true));
    assert_eq!(outcome.only_rule(), names::scope::MACHINE_PARAMETER);
}

#[test]
fn a_machine_parameter_is_in_scope_in_initial() {
    let outcome = World::new().app(|k| timer(k, false));
    outcome.assert_clean();
}

fn order_workflow(k: &support::Kit) -> Vec<tero_ast::Item> {
    vec![k.machine(
        "OrderWorkflow",
        &[],
        None,
        vec![
            k.state(
                StateKind::Start,
                "Pending",
                &[],
                vec![k.on(k.p_wild(), None, k.goto("Paid", None))],
            ),
            k.state(StateKind::Final, "Paid", &[], vec![]),
        ],
    )]
}

#[test]
fn a_state_name_is_bare_inside_its_machine() {
    let outcome = World::new().app(order_workflow);
    outcome.assert_clean();
    let paid = outcome.member("OrderWorkflow", "Paid");
    let target = outcome
        .resolved
        .names
        .values()
        .filter(|res| **res == Res::Def(paid))
        .count();
    assert_eq!(target, 1);
}

#[test]
fn a_state_name_is_bare_outside_its_machine_only_when_qualified() {
    let outcome = World::new().app(|k| {
        let mut items = order_workflow(k);
        items.push(k.function(
            "is_paid",
            &[("snapshot", "Int")],
            "Bool",
            k.block(vec![k.ret(
                k.equal(k.field(k.var("snapshot"), "state"), k.var("Paid")),
            )]),
        ));
        items
    });
    assert_eq!(outcome.only_rule(), names::scope::STATE_NAME);
}

#[test]
fn a_qualified_state_is_a_variant_value_of_its_machine() {
    let outcome = World::new().app(|k| {
        let mut items = order_workflow(k);
        items.push(k.function(
            "paid",
            &[],
            "Int",
            k.block(vec![k.ret(k.variant("OrderWorkflow", "Paid", None))]),
        ));
        items
    });
    outcome.assert_clean();
}

#[test]
fn a_transition_to_a_missing_state_names_no_state() {
    let outcome = World::new().app(|k| {
        vec![k.machine(
            "OrderWorkflow",
            &[],
            None,
            vec![k.state(
                StateKind::Start,
                "Pending",
                &[],
                vec![k.on(k.p_wild(), None, k.goto("Gone", None))],
            )],
        )]
    });
    assert_eq!(outcome.only_rule(), names::scope::STATE_NAME);
}

#[test]
fn a_name_imported_in_another_file_is_not_in_scope() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/invoice.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(app, "app/a.tero", &[(billing, &[("Invoice", None)])], |k| {
        vec![k.function(
            "first",
            &[("invoice", "Invoice")],
            "Int",
            k.block(vec![k.ret(k.var("invoice"))]),
        )]
    });
    world.source(app, "app/b.tero", &[], |k| {
        vec![k.function(
            "second",
            &[("invoice", "Invoice")],
            "Int",
            k.block(vec![k.ret(k.var("invoice"))]),
        )]
    });
    assert_eq!(world.run().only_rule(), names::scope::IMPORT_FILE);
}

#[test]
fn each_file_imports_the_names_it_uses() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/invoice.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    for path in ["app/a.tero", "app/b.tero"] {
        let name = if path == "app/a.tero" {
            "first"
        } else {
            "second"
        };
        world.source(app, path, &[(billing, &[("Invoice", None)])], |k| {
            vec![k.function(
                name,
                &[("invoice", "Invoice")],
                "Invoice",
                k.block(vec![k.ret(k.var("invoice"))]),
            )]
        });
    }
    world.run().assert_clean();
}

#[test]
fn declarations_of_a_module_are_in_scope_in_every_file_and_before_their_place() {
    let mut world = World::new();
    let app = world.module("app");
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function(
            "first",
            &[],
            "Int",
            k.block(vec![k.ret(k.call("second", vec![]))]),
        )]
    });
    world.source(app, "app/b.tero", &[], |k| {
        vec![k.function(
            "second",
            &[],
            "Int",
            k.block(vec![k.ret(k.call("first", vec![]))]),
        )]
    });
    world.run().assert_clean();
}

#[test]
fn prelude_names_need_no_import() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "first",
            &[("items", "Array")],
            "Option",
            k.block(vec![k.ret(k.var("items"))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn a_name_from_another_module_must_be_imported() {
    let mut world = World::new();
    let billing = world.module("billing");
    let app = world.module("app");
    world.source(billing, "billing/invoice.tero", &[], |k| {
        vec![k.record_type("Invoice", &[("amount", "Int")])]
    });
    world.source(app, "app/a.tero", &[], |k| {
        vec![k.function(
            "first",
            &[("invoice", "Invoice")],
            "Int",
            k.block(vec![k.ret(k.var("invoice"))]),
        )]
    });
    assert_eq!(world.run().only_rule(), prelude::NO_IMPORT);
}

#[test]
fn a_name_declared_nowhere_is_not_in_scope() {
    let outcome = World::new()
        .app(|k| vec![k.function("first", &[], "Int", k.block(vec![k.ret(k.var("nowhere"))]))]);
    assert_eq!(outcome.only_rule(), tero_rules::names::scope::UNKNOWN);
}

#[test]
fn machine_operations_resolve_to_machine_operations() {
    let outcome = World::new().app(|k| {
        let mut items = order_workflow(k);
        let start = k.qcall("OrderWorkflow", "start", vec![]);
        items.push(k.function("go", &[], "Int", k.block(vec![k.ret(start)])));
        items
    });
    outcome.assert_clean();
    let found = outcome
        .resolved
        .names
        .values()
        .any(|res| *res == Res::MachineOp(MachineOp::Start));
    assert!(found);
}
