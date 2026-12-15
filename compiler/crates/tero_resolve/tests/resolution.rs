mod support;

use support::World;
use tero_ast::{ExprKind, NodeId};
use tero_resolve::{DefKind, LocalKind, Res};
use tero_rules::types;

#[test]
fn parameters_and_lets_are_binders_with_their_kinds() {
    let mut param_id = None;
    let mut let_id = None;
    let outcome = World::new().app(|k| {
        let function = k.function(
            "label",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![k.let_("copy", k.var("invoice")), k.ret(k.var("copy"))]),
        );
        if let tero_ast::Item::Function(decl) = &function {
            if let tero_ast::Binder::Name(name) = &decl.params[0].binder {
                param_id = Some(name.id);
            }
            if let tero_ast::Stmt::Let(binding) = &decl.body.as_ref().unwrap().statements[0]
                && let tero_ast::PatternKind::Bind(name) = &binding.pattern.kind
            {
                let_id = Some(name.id);
            }
        }
        vec![function]
    });
    outcome.assert_clean();
    let parameter = outcome.resolved.binders[&param_id.unwrap()];
    let copy = outcome.resolved.binders[&let_id.unwrap()];
    assert_eq!(outcome.resolved.local(parameter).kind, LocalKind::Parameter);
    assert_eq!(outcome.resolved.local(copy).kind, LocalKind::Let);
    assert_eq!(outcome.resolved.local(copy).name, "copy");
    assert_eq!(outcome.resolved.local(copy).owner, outcome.def("label"));
}

#[test]
fn a_use_resolves_to_its_local() {
    let mut use_id: Option<NodeId> = None;
    let mut param_id = None;
    let outcome = World::new().app(|k| {
        let reference = k.var("invoice");
        if let ExprKind::Name(name) = &reference.kind {
            use_id = Some(name.id);
        }
        let function = k.function(
            "label",
            &[("invoice", "Int")],
            "Int",
            k.block(vec![k.ret(reference)]),
        );
        if let tero_ast::Item::Function(decl) = &function
            && let tero_ast::Binder::Name(name) = &decl.params[0].binder
        {
            param_id = Some(name.id);
        }
        vec![function]
    });
    outcome.assert_clean();
    let local = outcome.resolved.binders[&param_id.unwrap()];
    assert_eq!(outcome.res(use_id.unwrap()), Some(Res::Local(local)));
}

#[test]
fn an_interpolation_root_resolves_like_a_name() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[("invoice", "Int")],
            "String",
            k.block(vec![k.ret(k.text(vec![
                tero_ast::TextPart::Text("invoice ".into()),
                k.interpolation("invoice", &["id"]),
            ]))]),
        )]
    });
    outcome.assert_clean();
}

#[test]
fn an_interpolation_root_that_is_not_in_scope_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "label",
            &[],
            "String",
            k.block(vec![k.ret(k.interpolated("invoice"))]),
        )]
    });
    assert_eq!(outcome.only_rule(), tero_rules::names::scope::UNKNOWN);
}

#[test]
fn a_record_shorthand_reads_the_local_of_the_same_name() {
    let mut field_id = None;
    let outcome = World::new().app(|k| {
        let init = k.init("amount", None);
        if let tero_ast::FieldInit::Field { name, .. } = &init {
            field_id = Some(name.id);
        }
        vec![
            k.record_type("Invoice", &[("amount", "Int")]),
            k.function(
                "build",
                &[("amount", "Int")],
                "Invoice",
                k.block(vec![k.ret(k.record("Invoice", vec![init]))]),
            ),
        ]
    });
    outcome.assert_clean();
    assert!(matches!(
        outcome.res(field_id.unwrap()),
        Some(Res::Local(_))
    ));
}

#[test]
fn a_record_type_and_a_variant_resolve_to_their_declarations() {
    let mut names_seen = Vec::new();
    let outcome = World::new().app(|k| {
        let value = k.variant(
            "Option",
            "Some",
            Some(vec![k.init("value", Some(k.int(1)))]),
        );
        if let ExprKind::Variant {
            type_name, variant, ..
        } = &value.kind
        {
            names_seen = vec![type_name.id, variant.id];
        }
        vec![k.function("some", &[], "Option", k.block(vec![k.ret(value)]))]
    });
    outcome.assert_clean();
    assert_eq!(
        outcome.res(names_seen[0]),
        Some(Res::Def(outcome.def("Option")))
    );
    assert_eq!(
        outcome.res(names_seen[1]),
        Some(Res::Def(outcome.member("Option", "Some")))
    );
    assert!(matches!(
        outcome.kind(outcome.member("Option", "Some")),
        DefKind::Variant { .. }
    ));
}

#[test]
fn a_variant_must_be_qualified_by_its_type() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "some",
            &[],
            "Option",
            k.block(vec![
                k.ret(k.record("Some", vec![k.init("value", Some(k.int(1)))])),
            ]),
        )]
    });
    assert_eq!(outcome.only_rule(), types::variant::QUALIFIED);
}

#[test]
fn a_type_without_that_variant_is_rejected() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "other",
            &[],
            "Option",
            k.block(vec![k.ret(k.variant("Option", "Maybe", None))]),
        )]
    });
    assert_eq!(outcome.only_rule(), types::variant::QUALIFIED);
}

#[test]
fn type_parameters_resolve_to_their_owner() {
    let mut param_ids = Vec::new();
    let mut use_ids = Vec::new();
    let outcome = World::new().app(|k| {
        let declaration = k.function_decl(
            None,
            "first",
            &["T"],
            &[("items", "Array")],
            "T",
            Some(k.block(vec![k.ret(k.var("items"))])),
        );
        param_ids.push(declaration.type_params[0].id);
        if let tero_ast::TypeExprKind::Named { name, .. } = &declaration.result.kind {
            use_ids.push(name.id);
        }
        vec![tero_ast::Item::Function(declaration)]
    });
    outcome.assert_clean();
    let owner = outcome.def("first");
    let expected = Some(Res::TypeParam { owner, index: 0 });
    assert_eq!(outcome.res(param_ids[0]), expected);
    assert_eq!(outcome.res(use_ids[0]), expected);
}

#[test]
fn a_type_parameter_is_not_a_type_outside_its_declaration() {
    let outcome = World::new().app(|k| {
        vec![
            k.function_item_with_generic(),
            k.function(
                "second",
                &[("items", "Array")],
                "T",
                k.block(vec![k.ret(k.var("items"))]),
            ),
        ]
    });
    assert_eq!(outcome.only_rule(), tero_rules::names::scope::UNKNOWN);
}

#[test]
fn the_wildcard_binds_nothing() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "drop",
            &[("value", "Int")],
            "Int",
            k.block(vec![
                k.let_pattern(k.p_wild(), k.var("value")),
                k.ret(k.int(1)),
            ]),
        )]
    });
    outcome.assert_clean();
    assert_eq!(
        outcome
            .resolved
            .locals
            .iter()
            .filter(|local| local.name == "_")
            .count(),
        0
    );
}

#[test]
fn a_type_pattern_names_a_type() {
    let outcome = World::new().app(|k| {
        vec![
            k.record_type("StoreFailure", &[("code", "Int")]),
            k.function(
                "describe",
                &[("found", "Option")],
                "Int",
                k.block(vec![k.ret(k.matched(
                    k.var("found"),
                    vec![
                        k.arm(
                            k.p_variant(
                                "Option",
                                "Some",
                                Some(vec![k.fp(
                                    "value",
                                    Some(k.p_as(k.p_type("StoreFailure"), "failure")),
                                )]),
                            ),
                            None,
                            k.var("failure"),
                        ),
                        k.arm(k.p_wild(), None, k.int(0)),
                    ],
                ))]),
            ),
        ]
    });
    outcome.assert_clean();
}

#[test]
fn a_match_scrutinee_is_resolved_outside_the_arms() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "unwrap",
            &[("found", "Option")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("value"),
                vec![k.arm(k.p_bind("value"), None, k.var("value"))],
            ))]),
        )]
    });
    assert_eq!(outcome.rules().len(), 2);
}

#[test]
fn names_bound_in_a_pattern_are_pattern_bindings() {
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
                        k.var("value"),
                    ),
                    k.arm(k.p_wild(), None, k.int(0)),
                ],
            ))]),
        )]
    });
    outcome.assert_clean();
    let value = outcome
        .resolved
        .locals
        .iter()
        .find(|local| local.name == "value")
        .unwrap();
    assert_eq!(value.kind, LocalKind::PatternBinding);
}

#[test]
fn an_unqualified_variant_in_a_pattern_asks_for_its_type() {
    let outcome = World::new().app(|k| {
        vec![k.function(
            "unwrap",
            &[("found", "Option")],
            "Int",
            k.block(vec![k.ret(k.matched(
                k.var("found"),
                vec![
                    k.arm(k.p_type("None"), None, k.int(0)),
                    k.arm(k.p_wild(), None, k.int(1)),
                ],
            ))]),
        )]
    });
    assert_eq!(outcome.only_rule(), types::variant::QUALIFIED);
}

#[test]
fn a_type_parameter_used_as_a_namespace_resolves_as_a_type_parameter() {
    let mut namespace_id = None;
    let outcome = World::new().app(|k| {
        let call = k.qcall("T", "label", vec![k.var("item")]);
        if let ExprKind::Call(inner) = &call.kind {
            namespace_id = Some(inner.namespace.as_ref().unwrap().name.id);
        }
        vec![tero_ast::Item::Function(k.function_decl(
            None,
            "label",
            &["T"],
            &[("item", "T")],
            "String",
            Some(k.block(vec![k.ret(call)])),
        ))]
    });
    outcome.assert_clean();
    assert_eq!(
        outcome.res(namespace_id.unwrap()),
        Some(Res::TypeParam {
            owner: outcome.def("label"),
            index: 0
        })
    );
}
