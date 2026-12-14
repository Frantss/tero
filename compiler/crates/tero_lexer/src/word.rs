use tero_rules::lexical;

use crate::lexer::Lexer;
use crate::scan::{Rejection, is_snake_name, skip_while, word_end};
use crate::token::{Keyword, TokenKind};

const KEYWORDS: [Keyword; 35] = [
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

fn keyword_of(word: &str) -> Option<Keyword> {
    KEYWORDS
        .iter()
        .copied()
        .find(|keyword| keyword.text() == word)
}

pub(crate) fn pascal_word_lengths(word: &str) -> Option<Vec<usize>> {
    let bytes = word.as_bytes();
    let mut lengths = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_uppercase() {
            return None;
        }
        let end = skip_while(bytes, index + 1, |byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit()
        });
        lengths.push(end - index);
        index = end;
    }
    if lengths.is_empty() {
        None
    } else {
        Some(lengths)
    }
}

pub(crate) enum NameShape {
    Underscore,
    NonAscii,
    Snake,
    Pascal,
    Acronym,
    Neither,
}

pub(crate) fn name_shape(word: &str) -> NameShape {
    if word == "_" {
        NameShape::Underscore
    } else if !word.is_ascii() {
        NameShape::NonAscii
    } else if is_snake_name(word) {
        NameShape::Snake
    } else if let Some(lengths) = pascal_word_lengths(word) {
        let one_letter_word_before_another = lengths[..lengths.len() - 1].contains(&1);
        if one_letter_word_before_another {
            NameShape::Acronym
        } else {
            NameShape::Pascal
        }
    } else {
        NameShape::Neither
    }
}

impl Lexer<'_> {
    pub(crate) fn word(&mut self, text: &str, space_before: bool) {
        let start = self.position;
        let end = word_end(text, start);
        let word = &text[start..end];
        self.position = end;
        match name_shape(word) {
            NameShape::Underscore => {
                self.push_token(TokenKind::Underscore, start, end, space_before)
            }
            NameShape::Snake => {
                let kind = match keyword_of(word) {
                    Some(keyword) if keyword.reserved_in(self.mode) => TokenKind::Keyword(keyword),
                    _ => TokenKind::SnakeName(word.to_string()),
                };
                self.push_token(kind, start, end, space_before);
            }
            NameShape::Pascal => self.push_token(
                TokenKind::PascalName(word.to_string()),
                start,
                end,
                space_before,
            ),
            NameShape::NonAscii => self.push_rejection(Rejection::undecided(
                lexical::name::LETTERS,
                start,
                end,
                format!("the name `{word}`, which has letters outside ASCII,"),
            )),
            NameShape::Acronym => self.push_rejection(Rejection::undecided(
                lexical::name::ACRONYM,
                start,
                end,
                format!("the name `{word}`, which has a one-letter word before another word,"),
            )),
            NameShape::Neither => self.push_rejection(Rejection::broken(
                lexical::name::FORMS,
                start,
                end,
                format!("`{word}` is neither a snake_case name nor a PascalCase name"),
            )),
        }
    }
}
