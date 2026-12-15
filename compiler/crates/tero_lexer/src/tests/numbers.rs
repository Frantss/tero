use tero_base::Decimal;
use tero_rules::{lexical, types};

use super::{covered, kinds, rejected_with, single_kind};
use crate::{Punct, TokenKind};

fn int(magnitude: u64) -> TokenKind {
    TokenKind::Int { magnitude }
}

fn decimal(coefficient: u128, scale: u8) -> TokenKind {
    TokenKind::Decimal(Decimal {
        negative: false,
        coefficient,
        scale,
    })
}

#[test]
fn int_literals_with_suffix_are_accepted() {
    assert_eq!(single_kind("42i"), int(42));
    assert_eq!(single_kind("0i"), int(0));
    assert_eq!(single_kind("999i"), int(999));
    assert_eq!(single_kind("1_000i"), int(1_000));
    assert_eq!(single_kind("1_000_000i"), int(1_000_000));
    assert_eq!(single_kind("123_456_789i"), int(123_456_789));
}

#[test]
fn float_and_decimal_literals_are_accepted() {
    assert_eq!(single_kind("1.5f"), TokenKind::Float { value: 1.5 });
    assert_eq!(single_kind("0.1f"), TokenKind::Float { value: 0.1 });
    assert_eq!(single_kind("12_500.75d"), decimal(1_250_075, 2));
    assert_eq!(single_kind("2.50d"), decimal(250, 2));
    assert_eq!(single_kind("0.0d"), decimal(0, 1));
    assert_eq!(single_kind("120.0d"), decimal(1200, 1));
}

#[test]
fn a_number_without_suffix_breaks_number_suffix() {
    for text in ["42", "1_000", "1.5", "0"] {
        let diagnostic = rejected_with(text, lexical::number::SUFFIX);
        assert_eq!(covered(text, &diagnostic), text);
    }
}

#[test]
fn a_number_with_an_unknown_suffix_breaks_number_suffix_or_name_digits() {
    rejected_with("1.5x", lexical::number::SUFFIX);
    rejected_with("42x", lexical::name::DIGITS);
}

#[test]
fn a_suffix_after_whitespace_breaks_number_no_space() {
    for text in ["42 i", "1.5 f", "2.5  d", "42\ni"] {
        let diagnostic = rejected_with(text, lexical::number::NO_SPACE);
        assert_eq!(covered(text, &diagnostic), text);
    }
}

#[test]
fn a_word_after_whitespace_is_not_a_detached_suffix() {
    let diagnostic = rejected_with("42 if", lexical::number::SUFFIX);
    assert_eq!(covered("42 if", &diagnostic), "42");
}

#[test]
fn integer_part_grouping_is_checked() {
    for text in [
        "1000000i",
        "10_00_000i",
        "1_00i",
        "1000i",
        "1000.5f",
        "1__000i",
        "1_000_i",
        "12_3i",
    ] {
        rejected_with(text, lexical::number::GROUPING);
    }
}

#[test]
fn the_grouping_diagnostic_covers_the_integer_part() {
    let diagnostic = rejected_with("1000000i", lexical::number::GROUPING);
    assert_eq!(covered("1000000i", &diagnostic), "1000000");
}

#[test]
fn a_float_or_decimal_without_fraction_breaks_fraction_form() {
    for text in ["5f", "5d", "5.f", "5.d", "1_000f"] {
        rejected_with(text, lexical::number::FRACTION_FORM);
    }
}

#[test]
fn an_int_with_a_fraction_breaks_the_int_fraction_rule() {
    rejected_with("1.5i", types::literal::int::FRACTION);
}

#[test]
fn int_range_follows_the_signed_64_bit_range() {
    assert_eq!(
        single_kind("9_223_372_036_854_775_807i"),
        int(9_223_372_036_854_775_807)
    );
    assert_eq!(
        single_kind("9_223_372_036_854_775_808i"),
        int(9_223_372_036_854_775_808)
    );
    rejected_with("9_223_372_036_854_775_809i", lexical::number::RANGE);
    rejected_with(
        "340_282_366_920_938_463_463_374_607_431_768_211_456i",
        lexical::number::RANGE,
    );
}

#[test]
fn decimal_range_is_28_significant_digits() {
    assert_eq!(
        single_kind("123_456_789_012_345_678_901_234_567.8d"),
        decimal(1_234_567_890_123_456_789_012_345_678, 1)
    );
    rejected_with(
        "1_234_567_890_123_456_789_012_345_678.9d",
        lexical::number::RANGE,
    );
    assert_eq!(
        single_kind("0.0000000000000000000000000001d"),
        decimal(1, 28)
    );
}

#[test]
fn float_literals_give_the_nearest_binary64_value() {
    assert_eq!(
        single_kind("0.1f"),
        TokenKind::Float {
            value: "0.1".parse().unwrap()
        }
    );
}

fn grouped_digits(digits: &str) -> String {
    let mut groups: Vec<&str> = Vec::new();
    let mut end = digits.len();
    while end > 3 {
        groups.push(&digits[end - 3..end]);
        end -= 3;
    }
    groups.push(&digits[..end]);
    groups.reverse();
    groups.join("_")
}

#[test]
fn the_largest_finite_float_is_accepted() {
    let digits = format!("{:.0}", f64::MAX);
    assert_eq!(
        single_kind(&format!("{}.0f", grouped_digits(&digits))),
        TokenKind::Float { value: f64::MAX }
    );
}

#[test]
fn a_float_literal_whose_nearest_value_is_infinity_breaks_number_range() {
    let digits = format!("2{}", "0".repeat(308));
    let text = format!("{}.0f", grouped_digits(&digits));
    let diagnostic = rejected_with(&text, lexical::number::RANGE);
    assert_eq!(covered(&text, &diagnostic), text);
    rejected_with("1.0e999f", lexical::number::RANGE);
}

#[test]
fn a_grouped_fraction_a_leading_zero_and_a_base_prefix_are_compile_errors() {
    rejected_with("1.000_5f", lexical::number::FRACTION_GROUPING);
    rejected_with("12.500_75d", lexical::number::FRACTION_GROUPING);
    rejected_with("007i", lexical::number::LEADING_ZERO);
    rejected_with("00.5f", lexical::number::LEADING_ZERO);
    assert_eq!(single_kind("0i"), TokenKind::Int { magnitude: 0 });
    rejected_with("0xFFi", lexical::number::BASES);
    rejected_with("0o17i", lexical::number::BASES);
    rejected_with("0b101i", lexical::number::BASES);
}

#[test]
fn a_float_literal_may_have_a_lower_case_exponent() {
    assert_eq!(single_kind("1.5e3f"), TokenKind::Float { value: 1500.0 });
    assert_eq!(single_kind("2.0e-3f"), TokenKind::Float { value: 0.002 });
    assert_eq!(single_kind("1.0e+21f"), TokenKind::Float { value: 1e21 });
    assert_eq!(
        single_kind("1_000.5e2f"),
        TokenKind::Float { value: 100050.0 }
    );
}

#[test]
fn an_exponent_needs_a_fraction_a_float_suffix_and_a_lower_case_e() {
    rejected_with("1e3f", lexical::number::FRACTION_FORM);
    rejected_with("2.0E-3f", lexical::number::EXPONENT);
    rejected_with("1.5e3d", lexical::number::EXPONENT);
    rejected_with("1.5e3i", lexical::number::EXPONENT);
}

#[test]
fn zero_with_a_suffix_is_not_a_base_prefix() {
    assert_eq!(single_kind("0i"), int(0));
    assert_eq!(single_kind("0.0f"), TokenKind::Float { value: 0.0 });
}

#[test]
fn a_range_between_ints_lexes_as_three_tokens() {
    assert_eq!(
        kinds("0i..=5i"),
        vec![int(0), TokenKind::Punct(Punct::DotDotEq), int(5)]
    );
    assert_eq!(
        kinds("1.5f..2.5f"),
        vec![
            TokenKind::Float { value: 1.5 },
            TokenKind::Punct(Punct::DotDot),
            TokenKind::Float { value: 2.5 },
        ]
    );
}

#[test]
fn a_minus_before_a_number_is_a_separate_token() {
    assert_eq!(kinds("-5i"), vec![TokenKind::Punct(Punct::Minus), int(5)]);
    assert_eq!(
        kinds("-9_223_372_036_854_775_808i"),
        vec![
            TokenKind::Punct(Punct::Minus),
            int(9_223_372_036_854_775_808)
        ]
    );
}

#[test]
fn a_method_call_on_an_int_name_keeps_the_dot() {
    assert_eq!(
        kinds("5i.x"),
        vec![
            int(5),
            TokenKind::Punct(Punct::Dot),
            TokenKind::SnakeName("x".to_string())
        ]
    );
}
