use tero_rules::lexical;

use super::{kinds, rejected_with, single_kind, undecided_with};
use crate::{Punct, TokenKind};

fn punct(text: &str) -> TokenKind {
    single_kind(text)
}

#[test]
fn every_token_of_the_list_is_a_punctuation_token() {
    let all = [
        ("+", Punct::Plus),
        ("-", Punct::Minus),
        ("*", Punct::Star),
        ("/", Punct::Slash),
        ("==", Punct::EqEq),
        ("!=", Punct::NotEq),
        ("<", Punct::Less),
        ("<=", Punct::LessEq),
        (">", Punct::Greater),
        (">=", Punct::GreaterEq),
        ("=", Punct::Eq),
        ("=>", Punct::FatArrow),
        ("->", Punct::Arrow),
        ("|>", Punct::PipeArrow),
        ("%", Punct::Percent),
        ("|", Punct::Bar),
        (".", Punct::Dot),
        ("..", Punct::DotDot),
        ("..=", Punct::DotDotEq),
        ("...", Punct::Ellipsis),
        (",", Punct::Comma),
        (";", Punct::Semicolon),
        (":", Punct::Colon),
        ("(", Punct::LParen),
        (")", Punct::RParen),
        ("{", Punct::LBrace),
        ("}", Punct::RBrace),
        ("[", Punct::LBracket),
        ("]", Punct::RBracket),
        ("#{", Punct::HashBrace),
        ("#[", Punct::HashBracket),
    ];
    for (text, expected) in all {
        assert_eq!(punct(text), TokenKind::Punct(expected), "{text}");
    }
}

#[test]
fn tokens_are_formed_by_longest_match() {
    assert_eq!(kinds("..="), vec![TokenKind::Punct(Punct::DotDotEq)]);
    assert_eq!(
        kinds("....."),
        vec![
            TokenKind::Punct(Punct::Ellipsis),
            TokenKind::Punct(Punct::DotDot)
        ]
    );
    assert_eq!(
        kinds("a>=b"),
        vec![
            TokenKind::SnakeName("a".to_string()),
            TokenKind::Punct(Punct::GreaterEq),
            TokenKind::SnakeName("b".to_string()),
        ]
    );
    assert_eq!(
        kinds("x|>y"),
        vec![
            TokenKind::SnakeName("x".to_string()),
            TokenKind::Punct(Punct::PipeArrow),
            TokenKind::SnakeName("y".to_string()),
        ]
    );
    assert_eq!(
        kinds("()=>x"),
        vec![
            TokenKind::Punct(Punct::LParen),
            TokenKind::Punct(Punct::RParen),
            TokenKind::Punct(Punct::FatArrow),
            TokenKind::SnakeName("x".to_string()),
        ]
    );
}

#[test]
fn closing_type_arguments_are_separate_greater_tokens() {
    assert_eq!(
        kinds("Array<Array<Int>>"),
        vec![
            TokenKind::PascalName("Array".to_string()),
            TokenKind::Punct(Punct::Less),
            TokenKind::PascalName("Array".to_string()),
            TokenKind::Punct(Punct::Less),
            TokenKind::PascalName("Int".to_string()),
            TokenKind::Punct(Punct::Greater),
            TokenKind::Punct(Punct::Greater),
        ]
    );
}

#[test]
fn a_hash_before_a_bracket_is_one_token() {
    assert_eq!(
        kinds("#{ #["),
        vec![
            TokenKind::Punct(Punct::HashBrace),
            TokenKind::Punct(Punct::HashBracket)
        ]
    );
}

#[test]
fn a_hash_followed_by_whitespace_is_undecided() {
    for text in ["# {", "#", "#\n["] {
        undecided_with(text, lexical::token::HASH);
    }
}

#[test]
fn a_hash_followed_by_another_character_is_not_a_token() {
    rejected_with("#x", lexical::token::LIST);
}

#[test]
fn a_character_that_starts_no_token_breaks_token_list() {
    for text in [
        "!",
        "&",
        "$",
        "?",
        "~",
        "^",
        "\\",
        "'",
        "\u{20ac}",
        "\u{1f600}",
    ] {
        rejected_with(text, lexical::token::LIST);
    }
}

#[test]
fn a_lone_exclamation_mark_is_not_a_not_equal() {
    rejected_with("a ! b", lexical::token::LIST);
    assert_eq!(kinds("a != b").len(), 3);
}
