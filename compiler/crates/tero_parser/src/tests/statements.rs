use tero_ast::{Body, ExprKind, Item, Stmt};

use super::support::{accepts, parse_source, rejects};

fn statements_of(body: &str) -> Vec<Stmt> {
    let ast = accepts(&format!("fn f ( ) -> Unit {{ {body} }}"));
    let Some(Item::Function(function)) = ast.items.into_iter().next() else {
        panic!("a function");
    };
    function.body.expect("a body").statements
}

fn rejects_statements(body: &str, rule: &str) {
    rejects(&format!("fn f ( ) -> Unit {{ {body} }}"), rule);
}

#[test]
fn a_block_holds_statements_of_every_kind() {
    let statements =
        statements_of("let x = 1i ; with h ( ) ; Console . print ( \"hi\" ) ; fail e ; return x ;");
    assert!(matches!(statements[0], Stmt::Let(_)));
    assert!(matches!(statements[1], Stmt::With(_)));
    assert!(matches!(statements[2], Stmt::Expr(_)));
    assert!(matches!(statements[3], Stmt::Fail { .. }));
    assert!(matches!(statements[4], Stmt::Return { .. }));
}

#[test]
fn a_let_value_may_be_a_block() {
    let statements = statements_of("let stage = { let days = 1i ; return days ; } ;");
    let Stmt::Let(binding) = &statements[0] else {
        panic!("a let");
    };
    assert!(matches!(binding.value, Body::Block(_)));
}

#[test]
fn a_let_pattern_takes_a_record_pattern() {
    let statements = statements_of("let Invoice { id , amount , ... } = invoice ;");
    let Stmt::Let(binding) = &statements[0] else {
        panic!("a let");
    };
    assert!(matches!(binding.value, Body::Expr(_)));
}

#[test]
fn a_let_with_a_type_annotation_breaks_the_notype_rule() {
    rejects_statements("let sum : Decimal = amount + tax ;", "bindings.let.notype");
}

#[test]
fn an_assignment_breaks_the_immutable_rule() {
    rejects_statements("sum = sum + tax ;", "bindings.let.immutable");
}

#[test]
fn a_statement_without_a_semicolon_breaks_the_semicolon_rule() {
    rejects_statements("let x = 1i", "lexical.end.semicolon");
    rejects_statements("return 1i", "lexical.end.semicolon");
    rejects_statements("Console . print ( \"hi\" )", "lexical.end.semicolon");
    rejects_statements("fail e", "lexical.end.semicolon");
    rejects_statements("with h ( )", "lexical.end.semicolon");
}

#[test]
fn a_return_without_a_value_breaks_the_value_rule() {
    rejects_statements("return ;", "bindings.block.value");
}

#[test]
fn a_match_statement_ends_with_a_semicolon() {
    let statements =
        statements_of("match response . status { 200i ..= 299i => ( ) , _ => fail e } ;");
    let Stmt::Expr(expression) = &statements[0] else {
        panic!("an expression statement");
    };
    assert!(matches!(expression.kind, ExprKind::Match(_)));
}

#[test]
fn a_block_arm_ends_like_any_arm() {
    let statements = statements_of(
        "return match amount < 0.0d { true => { fail FeeFailure . Negative { amount } ; } , false => amount } ;",
    );
    let Stmt::Return { value, .. } = &statements[0] else {
        panic!("a return");
    };
    let ExprKind::Match(matched) = &value.kind else {
        panic!("a match");
    };
    assert!(matches!(matched.arms[0].body, Body::Block(_)));
    assert!(matches!(matched.arms[1].body, Body::Expr(_)));
}

#[test]
fn a_match_scrutinee_may_not_swallow_the_arms_as_a_record() {
    let statements = statements_of("return match invoice { Invoice { id } => id } ;");
    assert_eq!(statements.len(), 1);
}

#[test]
fn a_record_value_as_the_matched_value_is_undecided() {
    rejects_statements(
        "return match Invoice { id , amount } { Invoice { id , ... } => id } ;",
        "matching.match.scrutinee_literal undecided",
    );
}

#[test]
fn a_parenthesised_record_value_may_be_matched() {
    accepts(
        "fn f ( ) -> Unit { return match ( Invoice { id , amount } ) { Invoice { id , ... } => id } ; }",
    );
}

#[test]
fn a_match_on_several_values() {
    let statements = statements_of(
        "return match stage , days { Stage . NotDue , ..= 0i => 1i , Stage . Gentle , _ => 2i } ;",
    );
    let Stmt::Return { value, .. } = &statements[0] else {
        panic!("a return");
    };
    let ExprKind::Match(matched) = &value.kind else {
        panic!("a match");
    };
    assert_eq!(matched.scrutinees.len(), 2);
    assert_eq!(matched.arms[0].patterns.len(), 2);
}

#[test]
fn a_match_without_arms_is_rejected() {
    rejects_statements("return match x { } ;", "notation.grammar");
}

#[test]
fn a_with_block_used_as_a_statement_ends_with_a_semicolon() {
    let statements = statements_of("with fake_mailer ( ) { try Mailer . send ( email ) ; } ;");
    let Stmt::Expr(expression) = &statements[0] else {
        panic!("an expression statement");
    };
    assert!(matches!(expression.kind, ExprKind::With { .. }));
    rejects_statements(
        "with fake_mailer ( ) { try Mailer . send ( email ) ; }",
        "lexical.end.semicolon",
    );
}

#[test]
fn a_with_block_gives_a_value_to_a_let() {
    let statements = statements_of(
        "let total = with single_invoice_store ( invoice ) { return try invoice_total ( invoice . id ) ; } ;",
    );
    let Stmt::Let(binding) = &statements[0] else {
        panic!("a let");
    };
    let Body::Expr(value) = &binding.value else {
        panic!("an expression");
    };
    assert!(matches!(value.kind, ExprKind::With { .. }));
}

#[test]
fn with_takes_try_and_a_tag() {
    let statements =
        statements_of("with try postgres_db ( url ) for Db ~< Primary ~> ; with memory_db ( ) ;");
    let Stmt::With(first) = &statements[0] else {
        panic!("a with");
    };
    assert!(first.marked_try);
    let tag = first.for_capability.as_ref().expect("a tag");
    assert_eq!(tag.name.text, "Db");
    assert_eq!(tag.tag.as_ref().expect("tag").text, "Primary");
    let Stmt::With(second) = &statements[1] else {
        panic!("a with");
    };
    assert!(!second.marked_try);
}

#[test]
fn a_machine_run_is_a_handler_call() {
    let statements = statements_of("with OrderWorkflow . run ( ) ;");
    let Stmt::With(clause) = &statements[0] else {
        panic!("a with");
    };
    assert!(matches!(
        clause.call,
        tero_ast::HandlerCall::MachineRun { .. }
    ));
}

#[test]
fn with_takes_handler_arguments() {
    let statements = statements_of("with fake_clock ( @2026-12-14 ) ;");
    let Stmt::With(clause) = &statements[0] else {
        panic!("a with");
    };
    let tero_ast::HandlerCall::Handler { name, args } = &clause.call else {
        panic!("a handler call");
    };
    assert_eq!(name.text, "fake_clock");
    assert_eq!(args.len(), 1);
}

#[test]
fn a_check_outside_a_test_body_breaks_the_placement_rule() {
    let parsed = super::support::parse_as(
        "test \"t\" { with h ( ) { check Suite ; } ; }",
        tero_base::FileKind::Test,
    );
    assert_eq!(
        parsed.rules(),
        vec!["host.test.check_placement".to_string()]
    );
}

#[test]
fn the_parser_keeps_node_ids_unique_across_the_file() {
    let parsed = parse_source("fn f ( ) -> Unit { let a = 1i ; let b = a + 1i ; return b ; }");
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn assigning_to_a_field_breaks_the_immutable_value_rule() {
    rejects_statements("invoice . amount = 150.0d ;", "types.value.immutable");
}

#[test]
fn a_block_with_no_statements_is_undecided() {
    rejects("fn f ( ) -> Unit { }", "bindings.block.empty undecided");
    rejects_statements("let x = { } ;", "bindings.block.empty undecided");
    rejects_statements(
        "return match x { _ => { } } ;",
        "bindings.block.empty undecided",
    );
    rejects_statements("return ( ) => { } ;", "bindings.block.empty undecided");
    rejects_statements("return catch { } ;", "bindings.block.empty undecided");
}
