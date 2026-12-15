use tero_base::FileKind;
use tero_rules::lexical;

use super::{kinds, lex_as, rejected_with, single_kind};
use crate::{Keyword, TokenKind};

fn snake(name: &str) -> TokenKind {
    TokenKind::SnakeName(name.to_string())
}

fn pascal(name: &str) -> TokenKind {
    TokenKind::PascalName(name.to_string())
}

#[test]
fn snake_case_names_are_accepted() {
    for name in ["days_overdue", "a", "utf8_text", "x1", "a_1", "a_1b", "id"] {
        assert_eq!(single_kind(name), snake(name));
    }
}

#[test]
fn pascal_case_names_are_accepted() {
    for name in ["InvoiceId", "Sha256", "A1", "Invoice", "PointX", "Utf8Text"] {
        assert_eq!(single_kind(name), pascal(name));
    }
}

#[test]
fn a_single_capital_letter_is_a_pascal_name() {
    assert_eq!(single_kind("T"), pascal("T"));
    assert_eq!(single_kind("E"), pascal("E"));
}

#[test]
fn an_underscore_alone_is_a_token_of_its_own() {
    assert_eq!(single_kind("_"), TokenKind::Underscore);
    assert_eq!(
        kinds("(_, _)"),
        vec![
            TokenKind::Punct(crate::Punct::LParen),
            TokenKind::Underscore,
            TokenKind::Punct(crate::Punct::Comma),
            TokenKind::Underscore,
            TokenKind::Punct(crate::Punct::RParen),
        ]
    );
}

#[test]
fn names_of_neither_form_break_name_forms() {
    for name in [
        "daysOverdue",
        "Invoice_id",
        "_unused",
        "a__b",
        "trailing_",
        "snake_Case",
        "_1",
    ] {
        let diagnostic = rejected_with(name, lexical::name::FORMS);
        assert_eq!(diagnostic.span.start, 0);
        assert_eq!(diagnostic.span.end as usize, name.len());
    }
}

#[test]
fn a_name_that_starts_with_a_digit_breaks_name_digits() {
    for text in ["9lives", "2x", "42abc"] {
        rejected_with(text, lexical::name::DIGITS);
    }
}

#[test]
fn a_pascal_name_has_no_notion_of_an_acronym() {
    for name in ["HTTPClient", "IOError", "PointXY", "AB", "HttpRequest"] {
        assert_eq!(single_kind(name), TokenKind::PascalName(name.to_string()));
    }
}

#[test]
fn a_letter_outside_ascii_in_a_name_breaks_name_letters_at_that_letter() {
    for (name, letter) in [
        ("café", "é"),
        ("naïve_name", "ï"),
        ("Ünder", "Ü"),
        ("año", "ñ"),
    ] {
        let diagnostic = rejected_with(name, lexical::name::LETTERS);
        assert_eq!(super::covered(name, &diagnostic), letter);
        assert!(
            diagnostic.message.contains(letter),
            "{}",
            diagnostic.message
        );
    }
}

#[test]
fn keywords_are_keyword_tokens() {
    assert_eq!(single_kind("fn"), TokenKind::Keyword(Keyword::Fn));
    assert_eq!(single_kind("true"), TokenKind::Keyword(Keyword::True));
    assert_eq!(single_kind("false"), TokenKind::Keyword(Keyword::False));
    assert_eq!(single_kind("and"), TokenKind::Keyword(Keyword::And));
    assert_eq!(single_kind("else"), TokenKind::Keyword(Keyword::Else));
    assert_eq!(single_kind("for"), TokenKind::Keyword(Keyword::For));
    assert_eq!(single_kind("catch"), TokenKind::Keyword(Keyword::Catch));
}

#[test]
fn a_keyword_is_a_keyword_token_after_a_dot() {
    assert_eq!(
        kinds("NonZero.from"),
        vec![
            pascal("NonZero"),
            TokenKind::Punct(crate::Punct::Dot),
            TokenKind::Keyword(Keyword::From),
        ]
    );
}

#[test]
fn a_word_that_only_starts_like_a_keyword_is_a_name() {
    assert_eq!(single_kind("format"), snake("format"));
    assert_eq!(single_kind("fn_name"), snake("fn_name"));
    assert_eq!(single_kind("Fn"), pascal("Fn"));
}

fn first_kind(text: &str, file_kind: FileKind) -> TokenKind {
    let (tokens, diagnostics) = lex_as(text, file_kind);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    tokens[0].kind.clone()
}

#[test]
fn build_words_are_keywords_only_in_build_files() {
    for word in ["project", "module"] {
        assert!(matches!(
            first_kind(word, FileKind::Project),
            TokenKind::Keyword(_)
        ));
        assert!(matches!(
            first_kind(word, FileKind::Module),
            TokenKind::Keyword(_)
        ));
        for other in [FileKind::Source, FileKind::Test, FileKind::Library] {
            assert_eq!(first_kind(word, other), snake(word));
        }
    }
}

#[test]
fn test_words_are_keywords_only_in_test_files() {
    for word in ["test", "integration", "suite", "check", "any"] {
        assert!(matches!(
            first_kind(word, FileKind::Test),
            TokenKind::Keyword(_)
        ));
        for other in [
            FileKind::Source,
            FileKind::Project,
            FileKind::Module,
            FileKind::Library,
        ] {
            assert_eq!(first_kind(word, other), snake(word));
        }
    }
}

#[test]
fn machine_words_are_always_names() {
    for word in [
        "state", "start", "final", "on", "after", "work", "initial", "context",
    ] {
        for kind in [FileKind::Source, FileKind::Test, FileKind::Library] {
            assert_eq!(first_kind(word, kind), snake(word));
        }
    }
}

#[test]
fn every_keyword_text_lexes_to_its_keyword_in_the_mode_that_reserves_it() {
    use crate::LexMode;
    let all = [
        Keyword::And,
        Keyword::As,
        Keyword::Brand,
        Keyword::Catch,
        Keyword::Cleanup,
        Keyword::Effect,
        Keyword::Fail,
        Keyword::Fails,
        Keyword::False,
        Keyword::Fn,
        Keyword::From,
        Keyword::Handler,
        Keyword::Import,
        Keyword::Let,
        Keyword::Machine,
        Keyword::Match,
        Keyword::Needs,
        Keyword::Not,
        Keyword::Opaque,
        Keyword::Or,
        Keyword::Return,
        Keyword::True,
        Keyword::Try,
        Keyword::Type,
        Keyword::When,
        Keyword::With,
        Keyword::Else,
        Keyword::For,
        Keyword::Project,
        Keyword::Module,
        Keyword::Test,
        Keyword::Integration,
        Keyword::Suite,
        Keyword::Check,
        Keyword::Any,
    ];
    for keyword in all {
        for (file_kind, mode) in [
            (FileKind::Source, LexMode::Source),
            (FileKind::Test, LexMode::Test),
            (FileKind::Project, LexMode::Build),
            (FileKind::Library, LexMode::Library),
        ] {
            let expected = if keyword.reserved_in(mode) {
                TokenKind::Keyword(keyword)
            } else {
                snake(keyword.text())
            };
            assert_eq!(first_kind(keyword.text(), file_kind), expected);
        }
    }
}
