use tero_ast::{Binder, Item};

use super::support::{accepts, rejects};

fn only_item(source: &str) -> Item {
    let mut ast = accepts(source);
    assert_eq!(ast.items.len(), 1);
    ast.items.remove(0)
}

#[test]
fn an_effect_lists_operations_with_optional_fails_lines() {
    let Item::Effect(effect) = only_item(
        "effect Mailer {\n fails MailFailure\n send ( email : Email ) -> Unit ;\n close ( ) -> Unit ;\n}",
    ) else {
        panic!("an effect");
    };
    assert_eq!(effect.name.text, "Mailer");
    assert_eq!(effect.operations.len(), 2);
    assert!(effect.operations[0].fails.is_some());
    assert!(effect.operations[1].fails.is_none());
}

#[test]
fn an_operation_takes_type_parameters() {
    let Item::Effect(effect) = only_item("effect Cache { get<T> ( key : String ) -> Option<T> ; }")
    else {
        panic!("an effect");
    };
    assert_eq!(effect.operations[0].type_params.len(), 1);
}

#[test]
fn an_effect_with_a_needs_line_breaks_the_only_failures_rule() {
    rejects(
        "needs Postgres\neffect InvoiceStore { find ( id : InvoiceId ) -> Invoice ; }",
        "capabilities.effect.only_failures",
    );
    rejects(
        "effect InvoiceStore {\n needs Postgres\n find ( id : InvoiceId ) -> Invoice ;\n}",
        "capabilities.effect.only_failures",
    );
}

#[test]
fn an_operation_without_a_parameter_type_breaks_the_signature_rule() {
    rejects(
        "effect InvoiceStore { find ( id ) -> Invoice ; }",
        "capabilities.effect.signature",
    );
}

#[test]
fn an_operation_without_a_semicolon_breaks_the_operation_rule() {
    rejects(
        "effect InvoiceStore { find ( id : InvoiceId ) -> Invoice }",
        "capabilities.effect.operation",
    );
}

#[test]
fn a_generic_effect_is_undecided() {
    rejects(
        "effect Store<T> { get ( ) -> T ; }",
        "capabilities.effect.generic undecided",
    );
}

#[test]
fn a_semicolon_after_an_effect_breaks_the_block_declaration_rule() {
    rejects("effect E { } ;", "lexical.end.block_declaration");
}

#[test]
fn a_handler_has_setup_operations_and_cleanup() {
    let Item::Handler(handler) = only_item(
        "needs Postgres\nfails DbFailure\nhandler postgres_store ( url : String ) -> InvoiceStore {\n let session = try Postgres . connect ( url ) ;\n find ( id ) { return try Postgres . find_invoice ( session , id ) ; }\n cleanup { Postgres . close ( session ) ; }\n}",
    ) else {
        panic!("a handler");
    };
    assert_eq!(handler.capability.text, "InvoiceStore");
    let body = handler.body.expect("a body");
    assert_eq!(body.setup.len(), 1);
    assert_eq!(body.operations.len(), 1);
    assert_eq!(body.operations[0].params.len(), 1);
    assert!(body.cleanup.is_some());
}

#[test]
fn an_operation_parameter_may_be_a_wildcard() {
    let Item::Handler(handler) = only_item("handler h ( ) -> E { op ( _ , x ) { return x ; } }")
    else {
        panic!("a handler");
    };
    let body = handler.body.expect("a body");
    assert!(matches!(body.operations[0].params[0], Binder::Wildcard(_)));
}

#[test]
fn a_typed_operation_breaks_the_operation_types_rule() {
    rejects(
        "handler h ( ) -> E { find ( id : InvoiceId ) { return 1i ; } }",
        "capabilities.handler.operation_types",
    );
    rejects(
        "handler h ( ) -> E { find ( id ) -> Invoice { return 1i ; } }",
        "capabilities.handler.operation_types",
    );
}

#[test]
fn a_handler_body_out_of_order_breaks_the_body_order_rule() {
    rejects(
        "handler h ( ) -> E { find ( id ) { return 1i ; } let a = 1i ; }",
        "capabilities.handler.body_order",
    );
    rejects(
        "handler h ( ) -> E { cleanup { return ( ) ; } find ( id ) { return 1i ; } }",
        "capabilities.handler.body_order",
    );
}

#[test]
fn a_non_let_setup_statement_is_undecided() {
    rejects(
        "handler h ( ) -> E { with other ( ) ; find ( id ) { return 1i ; } }",
        "capabilities.handler.setup_statements undecided",
    );
}

#[test]
fn an_empty_handler_body_parses() {
    let Item::Handler(handler) = only_item("handler empty_store ( ) -> InvoiceStore { }") else {
        panic!("a handler");
    };
    let body = handler.body.expect("a body");
    assert!(body.operations.is_empty());
}

#[test]
fn a_handler_group_holds_with_statements() {
    let Item::HandlerGroup(group) = only_item(
        "fails TemporalFailure\nhandler reminder_world ( now : Instant ) {\n with fake_clock ( now ) ;\n with try fixed_zone_named ( \"Europe/Madrid\" ) ;\n with fake_mailer ( ) ;\n}",
    ) else {
        panic!("a handler group");
    };
    assert_eq!(group.installs.len(), 3);
    assert!(group.installs[1].marked_try);
}

#[test]
fn an_empty_handler_group_breaks_the_not_empty_rule() {
    rejects(
        "handler empty_world ( ) {\n}",
        "capabilities.group.not_empty",
    );
}

#[test]
fn a_handler_group_with_another_statement_breaks_the_group_form_rule() {
    rejects(
        "handler world ( ) { with a ( ) ; let x = 1i ; }",
        "capabilities.group.form",
    );
    rejects(
        "handler world ( ) { with a ( ) { return ( ) ; } ; }",
        "capabilities.group.form",
    );
}

#[test]
fn a_handler_without_an_arrow_or_a_body_breaks_the_handler_form_rule() {
    rejects("handler h ( ) ;", "capabilities.handler.form");
}

#[test]
fn a_keyword_as_an_operation_name_breaks_the_keyword_rule() {
    rejects(
        "effect E { match ( ) -> Unit ; }",
        "names.keyword.after_dot",
    );
}
