use tero_base::Code;
use tero_rules::lexical;

use super::{covered, kinds, lex_text, rejected_with, undecided_with};
use crate::{Punct, TokenKind};

#[test]
fn a_comment_is_dropped_like_whitespace() {
    assert_eq!(
        kinds("a // note\nb"),
        vec![
            TokenKind::SnakeName("a".to_string()),
            TokenKind::SnakeName("b".to_string())
        ]
    );
    assert_eq!(kinds("// only a comment").len(), 0);
    assert_eq!(kinds("/// still a comment").len(), 0);
}

#[test]
fn the_last_token_is_always_eof() {
    for text in ["", "a", "a ", "// c", "\n\n"] {
        let (tokens, diagnostics) = lex_text(text);
        assert!(diagnostics.is_empty());
        assert_eq!(
            tokens.last().map(|token| &token.kind),
            Some(&TokenKind::Eof)
        );
        let eof = tokens.last().unwrap();
        assert_eq!(eof.span.start as usize, text.len());
        assert_eq!(eof.span.end as usize, text.len());
    }
}

#[test]
fn space_before_tells_whether_whitespace_or_a_comment_comes_first() {
    let (tokens, _) = lex_text("a<b c <d e");
    let facts: Vec<(&TokenKind, bool)> = tokens
        .iter()
        .map(|token| (&token.kind, token.space_before))
        .collect();
    assert_eq!(facts[0], (&TokenKind::SnakeName("a".to_string()), false));
    assert_eq!(facts[1], (&TokenKind::Punct(Punct::Less), false));
    assert_eq!(facts[2], (&TokenKind::SnakeName("b".to_string()), false));
    assert_eq!(facts[3], (&TokenKind::SnakeName("c".to_string()), true));
    assert_eq!(facts[4], (&TokenKind::Punct(Punct::Less), true));
    assert_eq!(facts[5], (&TokenKind::SnakeName("d".to_string()), false));
}

#[test]
fn a_comment_before_a_token_counts_as_space() {
    let (tokens, _) = lex_text("a// c\n<b");
    assert!(tokens[1].space_before);
    let (tokens, _) = lex_text("-5i");
    assert!(!tokens[1].space_before);
    let (tokens, _) = lex_text("- 5i");
    assert!(tokens[1].space_before);
}

#[test]
fn the_end_of_the_file_after_whitespace_has_space_before() {
    let (tokens, _) = lex_text("a ");
    assert!(tokens[1].space_before);
    let (tokens, _) = lex_text("a");
    assert!(!tokens[1].space_before);
}

#[test]
fn lines_are_zero_based_and_track_the_first_and_last_byte() {
    let (tokens, _) = lex_text("a\n  b\n\n`\n  x\n` c");
    assert_eq!((tokens[0].line, tokens[0].end_line), (0, 0));
    assert_eq!((tokens[1].line, tokens[1].end_line), (1, 1));
    assert_eq!((tokens[2].line, tokens[2].end_line), (3, 5));
    assert_eq!((tokens[3].line, tokens[3].end_line), (5, 5));
    let eof = tokens.last().unwrap();
    assert_eq!((eof.line, eof.end_line), (5, 5));
}

#[test]
fn spans_are_byte_offsets_into_the_file() {
    let (tokens, diagnostics) = lex_text("let x = \"\u{e9}\" + 12i;");
    assert!(diagnostics.is_empty());
    let text = "let x = \"\u{e9}\" + 12i;";
    let covered_text: Vec<&str> = tokens
        .iter()
        .map(|token| &text[token.span.start as usize..token.span.end as usize])
        .collect();
    assert_eq!(
        covered_text,
        vec!["let", "x", "=", "\"\u{e9}\"", "+", "12i", ";", ""]
    );
}

#[test]
fn a_block_comment_breaks_no_block_once_and_is_skipped() {
    let text = "/* Invoices more than 30 days late. */\nlet limit = 30i;";
    let diagnostic = rejected_with(text, lexical::comment::NO_BLOCK);
    assert_eq!(covered(text, &diagnostic), "/*");
    let text = "let a = 1i; /* open";
    rejected_with(text, lexical::comment::NO_BLOCK);
}

#[test]
fn a_slash_star_inside_a_line_comment_or_string_is_not_a_block_comment() {
    assert_eq!(kinds("// /* x").len(), 0);
    assert_eq!(kinds("\"/* x */\"").len(), 1);
}

#[test]
fn a_byte_order_mark_breaks_source_encoding() {
    let text = "\u{feff}let x = 1i;";
    let diagnostic = rejected_with(text, lexical::source::ENCODING);
    assert_eq!((diagnostic.span.start, diagnostic.span.end), (0, 3));
    let (tokens, _) = lex_text(text);
    assert_eq!(tokens[0].kind, TokenKind::Keyword(crate::Keyword::Let));
    assert!(!tokens[0].space_before);
}

#[test]
fn a_byte_order_mark_inside_the_file_is_not_a_token() {
    rejected_with("a \u{feff} b", lexical::token::LIST);
}

#[test]
fn a_tab_outside_strings_and_comments_is_undecided_once_per_run() {
    let diagnostic = undecided_with("a\t\t\tb", lexical::space::TAB);
    assert_eq!((diagnostic.span.start, diagnostic.span.end), (1, 4));
    let (_, diagnostics) = lex_text("a\tb\tc");
    assert_eq!(diagnostics.len(), 2);
}

#[test]
fn a_tab_inside_a_string_or_a_comment_is_accepted() {
    assert_eq!(kinds("\"a\tb\"").len(), 1);
    assert_eq!(kinds("// a\tb").len(), 0);
}

#[test]
fn a_carriage_return_outside_a_string_is_undecided() {
    let (_, diagnostics) = lex_text("a\r\nb\r\n");
    assert_eq!(diagnostics.len(), 2);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == Code::Undecided(lexical::source::LINE_END))
    );
}

#[test]
fn a_carriage_return_inside_a_comment_is_undecided() {
    let (_, diagnostics) = lex_text("// note\r\nlet limit = 30i;\n");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Code::Undecided(lexical::source::LINE_END)
    );
    assert_eq!((diagnostics[0].span.start, diagnostics[0].span.end), (7, 8));
}

#[test]
fn a_carriage_return_inside_a_string_is_text() {
    assert_eq!(kinds("\"a\rb\"").len(), 1);
}

#[test]
fn indentation_has_no_meaning() {
    assert_eq!(kinds("a\n      b\n  c"), kinds("a b c"));
}
