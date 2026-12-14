use tero_base::{FileId, Span};
use tero_rules::RuleId;

use crate::token::TokenKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Broken,
    Undecided,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rejection {
    pub(crate) rule: RuleId,
    pub(crate) reason: Reason,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) message: String,
}

impl Rejection {
    pub(crate) fn broken(
        rule: RuleId,
        start: usize,
        end: usize,
        message: impl Into<String>,
    ) -> Rejection {
        Rejection {
            rule,
            reason: Reason::Broken,
            start,
            end,
            message: message.into(),
        }
    }

    pub(crate) fn undecided(
        rule: RuleId,
        start: usize,
        end: usize,
        construct: impl Into<String>,
    ) -> Rejection {
        Rejection {
            rule,
            reason: Reason::Undecided,
            start,
            end,
            message: construct.into(),
        }
    }

    pub(crate) fn unsupported(
        rule: RuleId,
        start: usize,
        end: usize,
        what: impl Into<String>,
    ) -> Rejection {
        Rejection {
            rule,
            reason: Reason::Unsupported,
            start,
            end,
            message: what.into(),
        }
    }

    pub(crate) fn span(&self, file: FileId) -> Span {
        Span::new(file, self.start as u32, self.end as u32)
    }
}

#[derive(Debug)]
pub(crate) struct Scanned {
    pub(crate) end: usize,
    pub(crate) outcome: Result<TokenKind, Rejection>,
}

pub(crate) fn note(slot: &mut Option<Rejection>, rejection: Rejection) {
    if slot.is_none() {
        *slot = Some(rejection);
    }
}

pub(crate) fn is_word_char(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || character == '_'
        || (!character.is_ascii() && character.is_alphanumeric())
}

pub(crate) fn word_end(text: &str, from: usize) -> usize {
    let mut end = from;
    for character in text[from..].chars() {
        if !is_word_char(character) {
            break;
        }
        end += character.len_utf8();
    }
    end
}

pub(crate) fn word_byte_at(text: &str, index: usize) -> bool {
    match text.as_bytes().get(index) {
        Some(byte) => byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 0x80,
        None => false,
    }
}

pub(crate) fn skip_while(bytes: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> usize {
    let mut end = from;
    while end < bytes.len() && keep(bytes[end]) {
        end += 1;
    }
    end
}

pub(crate) fn is_snake_name(word: &str) -> bool {
    let bytes = word.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_lowercase) {
        return false;
    }
    let is_lower_or_digit = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let mut index = skip_while(bytes, 1, is_lower_or_digit);
    while index < bytes.len() {
        if bytes[index] != b'_' {
            return false;
        }
        let next = skip_while(bytes, index + 1, is_lower_or_digit);
        if next == index + 1 {
            return false;
        }
        index = next;
    }
    true
}
