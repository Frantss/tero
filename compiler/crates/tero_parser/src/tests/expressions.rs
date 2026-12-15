use tero_ast::{
    ArrayItem, BinaryOp, Binder, Body, ExprKind, FieldInit, Item, Literal, Stmt, TextPart, UnaryOp,
};

use super::support::{accepts, parse_source, rejects};

fn returned(source: &str) -> tero_ast::Expr {
    let ast = accepts(&format!("fn f ( ) -> Unit {{ return {source} ; }}"));
    let Some(Item::Function(function)) = ast.items.into_iter().next() else {
        panic!("a function");
    };
    let body = function.body.expect("a body");
    match body.statements.into_iter().next() {
        Some(Stmt::Return { value, .. }) => value,
        other => panic!("expected return, found {other:?}"),
    }
}

fn rejects_expression(source: &str, rule: &str) {
    rejects(&format!("fn f ( ) -> Unit {{ return {source} ; }}"), rule);
}

#[test]
fn literals_have_their_kinds() {
    assert!(matches!(
        returned("42i").kind,
        ExprKind::Literal(Literal::Int { magnitude: 42 })
    ));
    assert!(matches!(
        returned("1.5f").kind,
        ExprKind::Literal(Literal::Float(_))
    ));
    assert!(matches!(
        returned("1.50d").kind,
        ExprKind::Literal(Literal::Decimal(_))
    ));
    assert!(matches!(
        returned("true").kind,
        ExprKind::Literal(Literal::Bool(true))
    ));
    assert!(matches!(
        returned("( )").kind,
        ExprKind::Literal(Literal::Unit)
    ));
    assert!(matches!(
        returned("\"text\"").kind,
        ExprKind::Literal(Literal::String(_))
    ));
}

#[test]
fn an_int_literal_past_the_signed_range_breaks_the_range_rule() {
    rejects_expression("9_223_372_036_854_775_808i", "lexical.number.range");
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    let ExprKind::Binary { op, right, .. } = returned("a + b * c").kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Add);
    assert!(matches!(
        right.kind,
        ExprKind::Binary {
            op: BinaryOp::Multiply,
            ..
        }
    ));
}

#[test]
fn operators_of_one_level_group_from_the_left() {
    let ExprKind::Binary { op, left, .. } = returned("a - b - c").kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Subtract);
    assert!(matches!(
        left.kind,
        ExprKind::Binary {
            op: BinaryOp::Subtract,
            ..
        }
    ));
}

#[test]
fn comparison_binds_looser_than_arithmetic_and_tighter_than_logic() {
    let ExprKind::Binary {
        op, left, right, ..
    } = returned("not disputed and days * 2i + grace > 30i").kind
    else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::And);
    assert!(matches!(
        left.kind,
        ExprKind::Unary {
            op: UnaryOp::Not,
            ..
        }
    ));
    assert!(matches!(
        right.kind,
        ExprKind::Binary {
            op: BinaryOp::Greater,
            ..
        }
    ));
}

#[test]
fn not_binds_tighter_than_comparison() {
    let ExprKind::Binary { op, left, .. } = returned("not a == b").kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Equal);
    assert!(matches!(
        left.kind,
        ExprKind::Unary {
            op: UnaryOp::Not,
            ..
        }
    ));
}

#[test]
fn unary_minus_binds_tighter_than_multiplication() {
    let ExprKind::Binary { op, left, .. } = returned("- a * b").kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Multiply);
    assert!(matches!(
        left.kind,
        ExprKind::Unary {
            op: UnaryOp::Negate,
            ..
        }
    ));
}

#[test]
fn chained_comparison_breaks_the_precedence_rule() {
    rejects_expression(
        "1i < days < 30i",
        "expressions.precedence.chained_comparison",
    );
    rejects_expression("a == b == c", "expressions.precedence.chained_comparison");
}

#[test]
fn a_comparison_chain_with_parentheses_is_fine() {
    let expression = returned("( a < b ) == c");
    assert!(matches!(
        expression.kind,
        ExprKind::Binary {
            op: BinaryOp::Equal,
            ..
        }
    ));
}

#[test]
fn mixing_and_with_or_breaks_the_no_mixing_rule() {
    rejects_expression(
        "large and overdue or disputed",
        "expressions.logic.no_mixing",
    );
    rejects_expression("a or b and c", "expressions.logic.no_mixing");
}

#[test]
fn parentheses_make_mixed_logic_valid() {
    let expression = returned("( large and overdue ) or disputed");
    let ExprKind::Binary { op, left, .. } = expression.kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Or);
    assert!(matches!(left.kind, ExprKind::Paren(_)));
}

#[test]
fn a_chain_of_one_logic_operator_is_fine() {
    returned("a and b and c");
    returned("a or b or c");
}

#[test]
fn a_comparison_without_whitespace_breaks_the_angle_rule() {
    rejects_expression("a ~< b", "lexical.token.angle");
    rejects_expression("a < ~b", "lexical.token.angle");
    rejects_expression("a ~>= b", "lexical.token.angle");
}

#[test]
fn a_percent_operator_breaks_the_no_remainder_rule() {
    rejects_expression("count % 2i == 0i", "expressions.arithmetic.no_remainder");
}

#[test]
fn an_index_expression_breaks_the_no_index_rule() {
    rejects_expression("invoices [ 0i ]", "expressions.form.no_index");
}

#[test]
fn field_access_chains_to_the_left() {
    let ExprKind::Field { base, field } = returned("invoice . id . value").kind else {
        panic!("a field");
    };
    assert_eq!(field.text, "value");
    assert!(matches!(base.kind, ExprKind::Field { .. }));
}

#[test]
fn a_dot_call_on_a_value_breaks_the_no_dot_call_rule() {
    rejects_expression(
        "invoice . days_overdue ( today )",
        "expressions.call.no_dot_call",
    );
}

#[test]
fn calls_are_bare_or_qualified() {
    let ExprKind::Call(call) = returned("remind ( invoice )").kind else {
        panic!("a call");
    };
    assert!(call.namespace.is_none());
    assert_eq!(call.args.len(), 1);
    let ExprKind::Call(call) = returned("Invoice . days_overdue ( invoice , today )").kind else {
        panic!("a call");
    };
    assert_eq!(
        call.namespace.as_ref().expect("namespace").name.text,
        "Invoice"
    );
    assert_eq!(call.name.text, "days_overdue");
    assert_eq!(call.args.len(), 2);
}

#[test]
fn a_call_takes_type_arguments_after_its_name() {
    let ExprKind::Call(call) = returned("Array . empty<Invoice> ( )").kind else {
        panic!("a call");
    };
    assert_eq!(call.type_args.len(), 1);
    let ExprKind::Call(call) = returned("Map . empty<String , Decimal> ( )").kind else {
        panic!("a call");
    };
    assert_eq!(call.type_args.len(), 2);
}

#[test]
fn a_capability_operation_call_takes_a_tag_on_its_namespace() {
    let ExprKind::Call(call) = returned("Db<Primary> . find ( id )").kind else {
        panic!("a call");
    };
    let namespace = call.namespace.expect("namespace");
    assert_eq!(namespace.name.text, "Db");
    assert_eq!(namespace.type_args.len(), 1);
}

#[test]
fn a_keyword_named_namespace_member_is_a_call() {
    let ExprKind::Call(call) = returned("NonZero . from ( count )").kind else {
        panic!("a call");
    };
    assert_eq!(call.name.text, "from");
    let ExprKind::Call(call) = returned("Option . or ( found , fallback )").kind else {
        panic!("a call");
    };
    assert_eq!(call.name.text, "or");
}

#[test]
fn a_comparison_without_spaces_after_a_name_is_not_a_call_with_type_arguments() {
    rejects_expression("count ~< limit", "lexical.token.angle");
}

#[test]
fn a_record_value_lists_fields_shorthand_and_spread() {
    let ExprKind::Record {
        type_name, fields, ..
    } = returned("Invoice { id , amount : 1.0d , ... invoice }").kind
    else {
        panic!("a record");
    };
    assert_eq!(type_name.text, "Invoice");
    assert!(matches!(&fields[0], FieldInit::Field { value: None, .. }));
    assert!(matches!(
        &fields[1],
        FieldInit::Field { value: Some(_), .. }
    ));
    assert!(matches!(fields[2], FieldInit::Spread { .. }));
}

#[test]
fn a_spread_that_is_not_last_or_is_repeated_breaks_the_spread_rule() {
    rejects_expression("Invoice { ... invoice , id }", "types.record.spread.form");
    rejects_expression("Invoice { ... one , ... two }", "types.record.spread.form");
    rejects_expression(
        "Invoice { id , ... one , ... two }",
        "types.record.spread.form",
    );
}

#[test]
fn a_variant_value_is_qualified_with_optional_fields() {
    let ExprKind::Variant {
        type_name,
        variant,
        fields,
        ..
    } = returned("Stage . NotDue").kind
    else {
        panic!("a variant");
    };
    assert_eq!(type_name.text, "Stage");
    assert_eq!(variant.text, "NotDue");
    assert!(fields.is_none());
    let ExprKind::Variant { fields, .. } = returned("Stage . Final { sent_on : today }").kind
    else {
        panic!("a variant");
    };
    assert_eq!(fields.expect("fields").len(), 1);
}

#[test]
fn a_variant_takes_type_arguments_after_its_name() {
    let ExprKind::Variant { type_args, .. } = returned("Option . None<Invoice>").kind else {
        panic!("a variant");
    };
    assert_eq!(type_args.len(), 1);
}

#[test]
fn a_spread_in_a_variant_constructor_breaks_the_variant_rule() {
    rejects_expression("Option . Some { ... other }", "types.variant.spread");
    rejects_expression(
        "Ticket . Open { ... ticket , priority }",
        "types.variant.spread",
    );
}

#[test]
fn a_bare_pascal_name_is_a_name_expression() {
    assert!(matches!(returned("Paid").kind, ExprKind::Name(_)));
}

#[test]
fn collections_have_their_forms() {
    let ExprKind::Array(items) = returned("[ first , ... rest ]").kind else {
        panic!("an array");
    };
    assert!(matches!(items[1], ArrayItem::Spread { .. }));
    let ExprKind::Map(entries) = returned("#{ \"price\" : 10.0d , \"tax\" : 0.2d }").kind else {
        panic!("a map");
    };
    assert_eq!(entries.len(), 2);
    let ExprKind::Set(items) = returned("#[ \"EUR\" , \"USD\" ]").kind else {
        panic!("a set");
    };
    assert_eq!(items.len(), 2);
    assert!(matches!(returned("[ ]").kind, ExprKind::Array(items) if items.is_empty()));
    assert!(matches!(returned("#{ }").kind, ExprKind::Map(entries) if entries.is_empty()));
    assert!(matches!(returned("#[ ]").kind, ExprKind::Set(items) if items.is_empty()));
}

#[test]
fn any_number_of_array_spreads_is_accepted() {
    assert!(
        matches!(returned("[ ... a , ... b ]").kind, ExprKind::Array(items) if items.len() == 2)
    );
    assert!(
        matches!(returned("[ ... a , 1i , ... b , ... c ]").kind, ExprKind::Array(items) if items.len() == 4)
    );
}

#[test]
fn a_spread_in_a_map_or_set_breaks_the_spread_rule() {
    rejects_expression("#{ ... a }", "types.array.spread.count");
    rejects_expression("#[ ... a ]", "types.array.spread.count");
}

#[test]
fn a_function_value_has_parenthesised_parameters() {
    let ExprKind::Function { params, body } = returned("( a , _ ) => a + 1i").kind else {
        panic!("a function value");
    };
    assert_eq!(params.len(), 2);
    assert!(matches!(params[1], Binder::Wildcard(_)));
    assert!(matches!(body, Body::Expr(_)));
    let ExprKind::Function { params, .. } = returned("( ) => Clock . instant ( )").kind else {
        panic!("a function value");
    };
    assert!(params.is_empty());
}

#[test]
fn a_function_value_may_have_a_block_body() {
    let ExprKind::Function { body, .. } = returned("( x ) => { return x ; }").kind else {
        panic!("a function value");
    };
    assert!(matches!(body, Body::Block(_)));
}

#[test]
fn the_body_of_a_function_value_takes_the_whole_pipe() {
    let ExprKind::Function { body, .. } = returned("( x ) => x |> f ( % ) |> g ( % )").kind else {
        panic!("a function value");
    };
    let Body::Expr(inner) = body else {
        panic!("an expression body");
    };
    assert!(matches!(inner.kind, ExprKind::Pipe { .. }));
}

#[test]
fn a_function_value_without_parentheses_breaks_the_form_rule() {
    rejects_expression(
        "Array . map ( items , item => item . id )",
        "expressions.function.form",
    );
}

#[test]
fn an_annotated_function_value_parameter_breaks_the_inferred_rule() {
    rejects_expression(
        "Array . map ( items , ( item : Invoice ) => item . id )",
        "expressions.function.inferred",
    );
}

#[test]
fn a_parenthesised_name_is_not_a_function_value() {
    assert!(matches!(returned("( a )").kind, ExprKind::Paren(_)));
}

#[test]
fn a_pipe_has_a_head_and_steps() {
    let ExprKind::Pipe { head, steps } =
        returned("invoices |> Array . filter ( % , ( i ) => i . disputed ) |> Array . map ( % , ( i ) => i . id )").kind
    else {
        panic!("a pipe");
    };
    assert!(matches!(head.kind, ExprKind::Name(_)));
    assert_eq!(steps.len(), 2);
}

#[test]
fn a_pipe_head_takes_arithmetic() {
    let ExprKind::Pipe { head, .. } = returned("a + b |> f ( % ) |> g ( % )").kind else {
        panic!("a pipe");
    };
    assert!(matches!(
        head.kind,
        ExprKind::Binary {
            op: BinaryOp::Add,
            ..
        }
    ));
}

#[test]
fn a_pipe_step_may_be_marked_with_try_or_catch() {
    let ExprKind::Pipe { steps, .. } =
        returned("id |> try InvoiceStore . find ( % ) |> catch amount_of ( % )").kind
    else {
        panic!("a pipe");
    };
    assert!(matches!(steps[0].kind, ExprKind::Try { .. }));
    assert!(matches!(steps[1].kind, ExprKind::Catch { .. }));
}

#[test]
fn a_pipe_with_one_step_breaks_the_two_steps_rule() {
    rejects_expression(
        "invoices |> Array . map ( % , f )",
        "expressions.pipe.two_steps",
    );
}

#[test]
fn a_pipe_step_without_the_placeholder_breaks_the_placeholder_rule() {
    rejects_expression(
        "invoices |> Array . filter ( invoices , f ) |> Array . map ( % , g )",
        "expressions.pipe.placeholder",
    );
}

#[test]
fn a_pipe_step_with_two_placeholders_breaks_the_placeholder_rule() {
    rejects_expression(
        "a |> f ( % , % ) |> g ( % )",
        "expressions.pipe.placeholder",
    );
}

#[test]
fn a_placeholder_outside_a_pipe_breaks_the_outside_rule() {
    rejects_expression(
        "Array . map ( % , f )",
        "expressions.pipe.placeholder_outside",
    );
}

#[test]
fn a_nested_placeholder_breaks_the_depth_rule() {
    rejects_expression(
        "a |> f ( g ( % ) ) |> h ( % )",
        "expressions.pipe.placeholder_depth",
    );
    rejects_expression(
        "a |> f ( % . id ) |> h ( % )",
        "expressions.pipe.placeholder_depth",
    );
    rejects_expression(
        "a |> f ( ( x ) => x + % ) |> h ( % )",
        "expressions.pipe.placeholder_depth",
    );
}

#[test]
fn a_pipe_step_that_is_not_a_call_breaks_the_steps_rule() {
    rejects_expression("a |> f ( % ) |> b", "expressions.pipe.steps");
}

#[test]
fn an_operator_after_a_pipe_step_breaks_the_pipe_step_rule() {
    rejects_expression(
        "a |> f ( % ) |> g ( % ) == b",
        "expressions.precedence.pipe_step",
    );
}

#[test]
fn a_pipe_inside_a_pipe_step_keeps_its_own_placeholders() {
    let ExprKind::Pipe { steps, .. } =
        returned("a |> f ( % , b |> g ( % ) |> h ( % ) ) |> k ( % )").kind
    else {
        panic!("a pipe");
    };
    assert_eq!(steps.len(), 2);
}

#[test]
fn try_marks_the_call_right_after_it() {
    let ExprKind::Binary { left, op, .. } = returned("try first ( ) + second ( )").kind else {
        panic!("a binary");
    };
    assert_eq!(op, BinaryOp::Add);
    assert!(matches!(left.kind, ExprKind::Try { .. }));
}

#[test]
fn try_with_else_takes_a_function_value() {
    let ExprKind::Try { otherwise, .. } =
        returned("try Sql . query ( query ) else ( error ) => StoreFailure . from_sql ( error )")
            .kind
    else {
        panic!("a try");
    };
    assert!(matches!(
        otherwise.expect("else").kind,
        ExprKind::Function { .. }
    ));
}

#[test]
fn try_else_without_a_function_value_breaks_the_else_rule() {
    rejects_expression("try Sql . query ( q ) else other", "failures.try.else");
}

#[test]
fn try_catch_nests_the_catch() {
    let ExprKind::Try { call, .. } = returned("try catch<MailFailure> deliver ( email )").kind
    else {
        panic!("a try");
    };
    let ExprKind::Catch { failures, .. } = call.kind else {
        panic!("a catch");
    };
    assert_eq!(failures.len(), 1);
}

#[test]
fn catch_lists_failures_with_bars() {
    let ExprKind::Catch { failures, .. } = returned("catch<A | B> deliver ( email )").kind else {
        panic!("a catch");
    };
    assert_eq!(failures.len(), 2);
}

#[test]
fn catch_takes_a_call_or_a_block() {
    assert!(matches!(
        returned("catch remind ( invoice )").kind,
        ExprKind::Catch { .. }
    ));
    assert!(matches!(
        returned("catch { return 1i ; }").kind,
        ExprKind::CatchBlock(_)
    ));
}

#[test]
fn try_before_a_block_or_a_non_call_breaks_the_scope_rule() {
    rejects_expression("try { return 1i ; }", "failures.keyword.scope");
    rejects_expression("try value", "failures.keyword.scope");
    rejects_expression("catch value", "failures.keyword.scope");
}

#[test]
fn try_before_with_breaks_the_fails_form_rule() {
    rejects(
        "fn f ( ) -> Unit { try with h ( ) ; }",
        "capabilities.with.fails_form",
    );
    rejects(
        "fn f ( ) -> Unit { catch with h ( ) ; }",
        "capabilities.with.fails_form",
    );
}

#[test]
fn fail_is_an_expression_with_a_value() {
    assert!(matches!(
        returned("fail MailFailure . Unreachable").kind,
        ExprKind::Fail(_)
    ));
}

#[test]
fn a_block_as_an_argument_breaks_the_block_only_rule() {
    rejects_expression(
        "Decimal . abs ( { return amount ; } )",
        "bindings.block.only",
    );
}

#[test]
fn a_block_as_an_operand_breaks_the_block_only_rule() {
    rejects_expression("1i + { return 2i ; }", "bindings.block.only");
}

#[test]
fn a_keyword_as_a_name_breaks_the_reserved_rule() {
    rejects_expression("type", "names.keyword.reserved");
}

#[test]
fn a_wildcard_in_an_expression_breaks_the_wildcard_rule() {
    rejects_expression("_", "lexical.name.wildcard");
}

#[test]
fn a_keyword_after_a_dot_on_a_value_breaks_the_keyword_rule() {
    rejects_expression("value . match", "names.keyword.after_dot");
}

#[test]
fn a_negative_literal_is_a_unary_minus() {
    let ExprKind::Unary { op, operand } = returned("- 1.0d").kind else {
        panic!("a unary");
    };
    assert_eq!(op, UnaryOp::Negate);
    assert!(matches!(
        operand.kind,
        ExprKind::Literal(Literal::Decimal(_))
    ));
}

#[test]
fn the_result_parses_in_parse_source_without_diagnostics() {
    let parsed = parse_source("fn f ( ) -> Unit { return ( ) ; }");
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn a_string_with_interpolations_keeps_named_paths() {
    let ExprKind::Literal(Literal::String(text)) = returned("\"{invoice.id}_is_{days}\"").kind
    else {
        panic!("a string");
    };
    assert_eq!(text.parts.len(), 3);
    let TextPart::Interpolation { root, fields, span } = &text.parts[0] else {
        panic!("an interpolation");
    };
    assert_eq!(root.text, "invoice");
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].text, "id");
    assert!(span.start < root.span.start);
    assert!(root.span.end < fields[0].span.start);
    assert!(matches!(&text.parts[1], TextPart::Text(text) if text == "_is_"));
    let TextPart::Interpolation { root, fields, .. } = &text.parts[2] else {
        panic!("an interpolation");
    };
    assert_eq!(root.text, "days");
    assert!(fields.is_empty());
}

#[test]
fn every_name_in_an_interpolation_has_its_own_node_id() {
    let ExprKind::Literal(Literal::String(text)) = returned("\"{a.b}\"").kind else {
        panic!("a string");
    };
    let TextPart::Interpolation { root, fields, .. } = &text.parts[0] else {
        panic!("an interpolation");
    };
    assert_ne!(root.id, fields[0].id);
}

#[test]
fn a_keyword_as_a_field_name_breaks_the_keyword_rule_in_a_record_value() {
    rejects_expression("Invoice { match : 1i }", "names.keyword.after_dot");
}

#[test]
fn a_dot_call_with_a_keyword_name_on_a_value_breaks_the_keyword_rule() {
    rejects_expression("value . from", "names.keyword.after_dot");
}
