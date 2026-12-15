use tero_ast::{
    ExprKind, Item, Literal, Pattern, PatternKind, RangeBound, Stmt, TemplatePart, TextPart,
};
use tero_base::Decimal;

use super::support::{accepts, rejects};

fn arm_patterns(arm: &str) -> Vec<Pattern> {
    let ast = accepts(&format!(
        "fn f ( ) -> Unit {{ return match x {{ {arm} => 1i }} ; }}"
    ));
    let Some(Item::Function(function)) = ast.items.into_iter().next() else {
        panic!("a function");
    };
    let body = function.body.expect("a body");
    let Some(Stmt::Return { value, .. }) = body.statements.into_iter().next() else {
        panic!("a return");
    };
    let ExprKind::Match(matched) = value.kind else {
        panic!("a match");
    };
    matched.arms.into_iter().next().expect("an arm").patterns
}

fn one_pattern(arm: &str) -> Pattern {
    let mut patterns = arm_patterns(arm);
    assert_eq!(patterns.len(), 1);
    patterns.remove(0)
}

fn rejects_pattern(arm: &str, rule: &str) {
    rejects(
        &format!("fn f ( ) -> Unit {{ return match x {{ {arm} => 1i }} ; }}"),
        rule,
    );
}

#[test]
fn name_and_wildcard_patterns() {
    assert!(matches!(one_pattern("value").kind, PatternKind::Bind(_)));
    assert!(matches!(one_pattern("_").kind, PatternKind::Wildcard));
}

#[test]
fn literal_patterns() {
    assert!(matches!(
        one_pattern("0i").kind,
        PatternKind::Literal {
            value: Literal::Int { magnitude: 0 },
            negative: false
        }
    ));
    assert!(matches!(
        one_pattern("true").kind,
        PatternKind::Literal {
            value: Literal::Bool(true),
            ..
        }
    ));
    assert!(matches!(
        one_pattern("\"EUR\"").kind,
        PatternKind::Literal {
            value: Literal::String(_),
            ..
        }
    ));
    assert!(matches!(
        one_pattern("( )").kind,
        PatternKind::Literal {
            value: Literal::Unit,
            ..
        }
    ));
}

#[test]
fn a_negative_literal_keeps_its_sign_apart() {
    assert!(matches!(
        one_pattern("- ~5i").kind,
        PatternKind::Literal {
            value: Literal::Int { magnitude: 5 },
            negative: true
        }
    ));
}

#[test]
fn a_minus_followed_by_whitespace_breaks_the_negative_rule() {
    rejects_pattern("- 5i", "lexical.number.negative");
}

#[test]
fn range_patterns_have_signed_bounds() {
    assert!(matches!(
        one_pattern("1i ..= 13i").kind,
        PatternKind::Range {
            low: Some(RangeBound::Int(1)),
            high: Some(RangeBound::Int(13))
        }
    ));
    assert!(matches!(
        one_pattern("..= 0i").kind,
        PatternKind::Range {
            low: None,
            high: Some(RangeBound::Int(0))
        }
    ));
    assert!(matches!(
        one_pattern("30i ..").kind,
        PatternKind::Range {
            low: Some(RangeBound::Int(30)),
            high: None
        }
    ));
    assert!(matches!(
        one_pattern("- ~5i ..= - ~1i").kind,
        PatternKind::Range {
            low: Some(RangeBound::Int(-5)),
            high: Some(RangeBound::Int(-1))
        }
    ));
}

#[test]
fn the_smallest_int_is_a_valid_negative_bound_but_not_a_positive_one() {
    assert!(matches!(
        one_pattern("- ~9_223_372_036_854_775_808i ..= 0i").kind,
        PatternKind::Range { low: Some(RangeBound::Int(low)), .. } if low == -(1i128 << 63)
    ));
    rejects_pattern("9_223_372_036_854_775_808i ..", "lexical.number.range");
}

fn decimal(negative: bool, coefficient: u128, scale: u8) -> RangeBound {
    RangeBound::Decimal(Decimal {
        negative,
        coefficient,
        scale,
    })
}

#[test]
fn range_patterns_take_decimal_bounds_with_their_scale_and_sign() {
    assert_eq!(
        one_pattern("1.50d ..= 2.5d").kind,
        PatternKind::Range {
            low: Some(decimal(false, 150, 2)),
            high: Some(decimal(false, 25, 1)),
        }
    );
    assert_eq!(
        one_pattern("..= - ~0.25d").kind,
        PatternKind::Range {
            low: None,
            high: Some(decimal(true, 25, 2)),
        }
    );
    assert_eq!(
        one_pattern("- ~1.0d ..").kind,
        PatternKind::Range {
            low: Some(decimal(true, 10, 1)),
            high: None,
        }
    );
    assert_eq!(
        one_pattern("- ~0.0d ..= 0.00d").kind,
        PatternKind::Range {
            low: Some(decimal(false, 0, 1)),
            high: Some(decimal(false, 0, 2)),
        }
    );
}

#[test]
fn a_decimal_bound_after_a_minus_and_a_space_breaks_the_negative_rule() {
    rejects_pattern("- 1.0d ..", "lexical.number.negative");
    rejects_pattern("0.0d ..= - 1.0d", "lexical.number.negative");
}

#[test]
fn a_range_with_a_float_or_string_bound_breaks_the_range_types_rule() {
    for pattern in [
        "1.0f ..= 2.0f",
        "1.0f ..",
        "..= 2.0f",
        "1i ..= 2.0f",
        "1.0d ..= 2.0f",
        "\"a\" ..= \"m\"",
        "\"a\" ..",
        "..= \"m\"",
        "1i ..= \"m\"",
    ] {
        rejects_pattern(pattern, "matching.range.types");
    }
}

#[test]
fn the_bounds_of_a_range_have_one_type() {
    rejects_pattern("1i ..= 2.0d", "matching.range.types");
    rejects_pattern("1.0d ..= 2i", "matching.range.types");
}

#[test]
fn variant_patterns_have_optional_field_patterns() {
    let PatternKind::Variant {
        type_name,
        variant,
        fields,
    } = one_pattern("Stage . NotDue").kind
    else {
        panic!("a variant");
    };
    assert_eq!(type_name.text, "Stage");
    assert_eq!(variant.text, "NotDue");
    assert!(fields.is_none());
    let PatternKind::Variant { fields, .. } = one_pattern("Stage . Final { sent_on }").kind else {
        panic!("a variant");
    };
    let fields = fields.expect("fields");
    assert_eq!(fields.fields.len(), 1);
    assert!(fields.fields[0].pattern.is_none());
    assert!(!fields.rest);
}

#[test]
fn field_patterns_take_nested_patterns_and_a_rest() {
    let PatternKind::Variant { fields, .. } =
        one_pattern("Result . Err { error : MailFailure . Rejected { reason } , ... }").kind
    else {
        panic!("a variant");
    };
    let fields = fields.expect("fields");
    assert!(fields.rest);
    assert!(matches!(
        fields.fields[0].pattern.as_ref().expect("nested").kind,
        PatternKind::Variant { .. }
    ));
}

#[test]
fn a_rest_alone_ignores_every_field() {
    let PatternKind::Variant { fields, .. } = one_pattern("Result . Ok { ... }").kind else {
        panic!("a variant");
    };
    let fields = fields.expect("fields");
    assert!(fields.fields.is_empty());
    assert!(fields.rest);
}

#[test]
fn a_record_pattern_is_a_type_name_with_field_patterns() {
    let PatternKind::Record { type_name, fields } =
        one_pattern("Invoice { id , amount , ... }").kind
    else {
        panic!("a record");
    };
    assert_eq!(type_name.text, "Invoice");
    assert_eq!(fields.fields.len(), 2);
    assert!(fields.rest);
}

#[test]
fn a_pascal_name_alone_is_a_type_pattern() {
    assert!(matches!(
        one_pattern("StoreFailure as failure").kind,
        PatternKind::As { .. }
    ));
    let PatternKind::As { pattern, name } = one_pattern("StoreFailure as failure").kind else {
        panic!("an as pattern");
    };
    assert_eq!(name.text, "failure");
    assert!(matches!(pattern.kind, PatternKind::Type(_)));
}

#[test]
fn array_patterns_have_items_and_a_named_rest() {
    let PatternKind::Array { items, rest } = one_pattern("[ first , ... rest ]").kind else {
        panic!("an array");
    };
    assert_eq!(items.len(), 1);
    let rest = rest.expect("rest");
    assert_eq!(rest.name.expect("a name").text, "rest");
    assert_eq!(rest.position, 1);
    let PatternKind::Array { items, rest } = one_pattern("[ ]").kind else {
        panic!("an array");
    };
    assert!(items.is_empty());
    assert!(rest.is_none());
}

fn rest_of(source: &str) -> (usize, Option<String>, usize) {
    let PatternKind::Array { items, rest } = one_pattern(source).kind else {
        panic!("an array");
    };
    let rest = rest.expect("a rest");
    (
        rest.position,
        rest.name.map(|name| name.text),
        items.len() - rest.position,
    )
}

#[test]
fn the_rest_of_an_array_pattern_stands_anywhere_and_its_name_is_optional() {
    assert_eq!(rest_of("[ first , ... rest ]"), (1, Some("rest".into()), 0));
    assert_eq!(rest_of("[ ... init , last ]"), (0, Some("init".into()), 1));
    assert_eq!(rest_of("[ first , ... , last ]"), (1, None, 1));
    assert_eq!(
        rest_of("[ a , b , ... middle , y , z ]"),
        (2, Some("middle".into()), 2)
    );
    assert_eq!(rest_of("[ ... ]"), (0, None, 0));
    assert_eq!(rest_of("[ first , ... ]"), (1, None, 0));
}

#[test]
fn a_second_rest_in_an_array_pattern_breaks_the_rest_position_rule() {
    rejects_pattern("[ ... init , ... tail ]", "matching.array.rest_position");
    rejects_pattern("[ first , ... , ... ]", "matching.array.rest_position");
    rejects_pattern("[ ... , last , ... rest ]", "matching.array.rest_position");
}

#[test]
fn or_patterns_join_single_patterns() {
    let PatternKind::Or(alternatives) = one_pattern("Stage . Gentle | Stage . Firm").kind else {
        panic!("an or pattern");
    };
    assert_eq!(alternatives.len(), 2);
}

#[test]
fn a_bar_joins_the_patterns_of_one_position_and_binds_tighter_than_the_comma() {
    let row = arm_patterns("0i | 1i , 0i ..= 8i");
    assert_eq!(row.len(), 2);
    assert!(matches!(&row[0].kind, PatternKind::Or(alternatives) if alternatives.len() == 2));
    assert!(matches!(row[1].kind, PatternKind::Range { .. }));
    let joined = arm_patterns("0i , 0i | 1i , 1i");
    assert_eq!(joined.len(), 3);
    assert!(matches!(joined[0].kind, PatternKind::Literal { .. }));
    assert!(matches!(&joined[1].kind, PatternKind::Or(alternatives) if alternatives.len() == 2));
    assert!(matches!(joined[2].kind, PatternKind::Literal { .. }));
}

#[test]
fn as_binds_looser_than_or() {
    let PatternKind::As { pattern, .. } = one_pattern("Stage . Gentle | Stage . Firm as soft").kind
    else {
        panic!("an as pattern");
    };
    assert!(matches!(pattern.kind, PatternKind::Or(_)));
}

#[test]
fn a_string_pattern_with_placeholders_is_a_template() {
    assert!(matches!(
        one_pattern("\"inv_{number}\"").kind,
        PatternKind::Template(_)
    ));
}

#[test]
fn a_row_of_patterns_matches_several_values() {
    let patterns = arm_patterns("Stage . NotDue , ..= 0i");
    assert_eq!(patterns.len(), 2);
}

#[test]
fn a_guard_follows_the_patterns() {
    let ast = accepts(
        "fn f ( ) -> Unit { return match stage { Stage . Final { sent_on } when sent_on == today => true , _ => false } ; }",
    );
    let Some(Item::Function(function)) = ast.items.into_iter().next() else {
        panic!("a function");
    };
    let Some(Stmt::Return { value, .. }) =
        function.body.expect("a body").statements.into_iter().next()
    else {
        panic!("a return");
    };
    let ExprKind::Match(matched) = value.kind else {
        panic!("a match");
    };
    assert!(matched.arms[0].guard.is_some());
    assert!(matched.arms[1].guard.is_none());
}

#[test]
fn a_keyword_as_a_pattern_name_breaks_the_reserved_rule() {
    rejects(
        "fn f ( ) -> Unit { let match = 1i ; }",
        "names.keyword.reserved",
    );
}

#[test]
fn a_let_pattern_takes_a_record_pattern() {
    accepts("fn f ( ) -> Unit { let Invoice { id , amount , ... } = invoice ; return id ; }");
}

#[test]
fn template_placeholders_are_binders_with_spans() {
    let PatternKind::Template(template) = one_pattern("\"inv_{number}_end\"").kind else {
        panic!("a template");
    };
    assert_eq!(template.parts.len(), 3);
    let TemplatePart::Placeholder(name) = &template.parts[1] else {
        panic!("a placeholder");
    };
    assert_eq!(name.text, "number");
    assert!(name.span.start < name.span.end);
}

#[test]
fn a_string_pattern_without_placeholders_is_a_text_literal() {
    let PatternKind::Literal {
        value: Literal::String(text),
        ..
    } = one_pattern("\"EUR\"").kind
    else {
        panic!("a literal");
    };
    assert!(matches!(&text.parts[..], [TextPart::Text(text)] if text == "EUR"));
}

#[test]
fn adjacent_placeholders_break_the_separated_rule() {
    rejects_pattern("\"{prefix}{number}\"", "matching.template.separated");
}

#[test]
fn a_placeholder_with_a_field_path_breaks_the_binds_rule() {
    rejects_pattern("\"x_{a.b}\"", "matching.template.binds");
}

#[test]
fn a_keyword_as_a_field_pattern_name_breaks_the_keyword_rule() {
    rejects_pattern("Invoice { match }", "names.keyword.after_dot");
}
