use tero_base::{Diagnostic, Diagnostics, SourceFile, Span};
use tero_rules::lexical;

use crate::number::scan_number;
use crate::scan::{Reason, Rejection, Scanned};
use crate::string::{scan_multi_line, scan_string};
use crate::time::scan_time;
use crate::token::{LexMode, Punct, Token, TokenKind};

pub(crate) struct Lexer<'a> {
    file: &'a SourceFile,
    pub(crate) mode: LexMode,
    pub(crate) position: usize,
    diagnostics: &'a mut Diagnostics,
    tokens: Vec<Token>,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(
        file: &'a SourceFile,
        mode: LexMode,
        diagnostics: &'a mut Diagnostics,
    ) -> Lexer<'a> {
        Lexer {
            file,
            mode,
            position: 0,
            diagnostics,
            tokens: Vec::new(),
        }
    }

    pub(crate) fn run(mut self) -> Vec<Token> {
        let file = self.file;
        let text = file.text.as_str();
        if text.starts_with('\u{feff}') {
            let length = '\u{feff}'.len_utf8();
            self.push_rejection(Rejection::broken(
                lexical::source::ENCODING,
                0,
                length,
                "the file starts with a byte order mark",
            ));
            self.position = length;
        }
        let mut space_before;
        loop {
            space_before = self.skip_trivia();
            let Some(byte) = text.as_bytes().get(self.position).copied() else {
                break;
            };
            self.lex_token(text, byte, space_before);
        }
        self.push_token(TokenKind::Eof, text.len(), text.len(), space_before);
        self.tokens
    }

    pub(crate) fn push_rejection(&mut self, rejection: Rejection) {
        let span = rejection.span(self.file.id);
        let diagnostic = match rejection.reason {
            Reason::Broken => Diagnostic::rule(rejection.rule, span, rejection.message),
            Reason::Undecided => Diagnostic::undecided(rejection.rule, span, &rejection.message),
            Reason::Unsupported => {
                Diagnostic::unsupported(rejection.rule, span, &rejection.message)
            }
        };
        self.diagnostics.push(diagnostic);
    }

    pub(crate) fn push_token(
        &mut self,
        kind: TokenKind,
        start: usize,
        end: usize,
        space_before: bool,
    ) {
        let last_byte = if end > start { end - 1 } else { start };
        self.tokens.push(Token {
            kind,
            span: Span::new(self.file.id, start as u32, end as u32),
            space_before,
            line: self.file.line_of(start as u32),
            end_line: self.file.line_of(last_byte as u32),
        });
    }

    fn finish_literal(&mut self, start: usize, scanned: Scanned, space_before: bool) {
        self.position = scanned.end;
        match scanned.outcome {
            Ok(kind) => self.push_token(kind, start, scanned.end, space_before),
            Err(rejection) => self.push_rejection(rejection),
        }
    }

    fn skip_trivia(&mut self) -> bool {
        let file = self.file;
        let text = file.text.as_str();
        let bytes = text.as_bytes();
        let begin = self.position;
        loop {
            match bytes.get(self.position) {
                Some(b' ' | b'\n') => self.position += 1,
                Some(b'\t') => {
                    let start = self.position;
                    while bytes.get(self.position) == Some(&b'\t') {
                        self.position += 1;
                    }
                    self.push_rejection(Rejection::undecided(
                        lexical::space::TAB,
                        start,
                        self.position,
                        "a tab character outside strings and comments",
                    ));
                }
                Some(b'\r') => {
                    self.push_rejection(Rejection::undecided(
                        lexical::source::LINE_END,
                        self.position,
                        self.position + 1,
                        "a carriage return outside a string",
                    ));
                    self.position += 1;
                }
                Some(b'/') if bytes.get(self.position + 1) == Some(&b'/') => {
                    while let Some(byte) = bytes.get(self.position).filter(|byte| **byte != b'\n') {
                        if *byte == b'\r' {
                            self.push_rejection(Rejection::undecided(
                                lexical::source::LINE_END,
                                self.position,
                                self.position + 1,
                                "a carriage return outside a string",
                            ));
                        }
                        self.position += 1;
                    }
                }
                Some(b'/') if bytes.get(self.position + 1) == Some(&b'*') => {
                    let start = self.position;
                    self.push_rejection(Rejection::broken(
                        lexical::comment::NO_BLOCK,
                        start,
                        start + 2,
                        "`/*` doesn't start a comment: Tero has no block comments, so write each comment line with `//`",
                    ));
                    self.position = match text[start + 2..].find("*/") {
                        Some(offset) => start + 2 + offset + 2,
                        None => text.len(),
                    };
                }
                _ => break,
            }
        }
        self.position > begin
    }

    fn lex_token(&mut self, text: &str, byte: u8, space_before: bool) {
        let start = self.position;
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(text, space_before),
            b'0'..=b'9' => {
                let scanned = scan_number(text, start);
                self.finish_literal(start, scanned, space_before);
            }
            b'"' => {
                let scanned = scan_string(text, start);
                self.finish_literal(start, scanned, space_before);
            }
            b'`' => {
                let scanned = scan_multi_line(text, start);
                self.finish_literal(start, scanned, space_before);
            }
            b'@' => {
                let scanned = scan_time(text, start);
                self.finish_literal(start, scanned, space_before);
            }
            b'#' => self.hash(text, space_before),
            _ if byte >= 0x80 => {
                let character = text[start..].chars().next().unwrap_or('\u{fffd}');
                if character.is_alphabetic() {
                    self.word(text, space_before);
                } else {
                    self.unknown_character(character);
                }
            }
            _ => self.punctuation(text, byte, space_before),
        }
    }

    fn unknown_character(&mut self, character: char) {
        let start = self.position;
        let end = start + character.len_utf8();
        self.push_rejection(Rejection::broken(
            lexical::token::LIST,
            start,
            end,
            format!("`{character}` is not a token of the language"),
        ));
        self.position = end;
    }

    fn hash(&mut self, text: &str, space_before: bool) {
        let start = self.position;
        match text.as_bytes().get(start + 1) {
            Some(b'{') => {
                self.position += 2;
                self.push_token(
                    TokenKind::Punct(Punct::HashBrace),
                    start,
                    start + 2,
                    space_before,
                );
            }
            Some(b'[') => {
                self.position += 2;
                self.push_token(
                    TokenKind::Punct(Punct::HashBracket),
                    start,
                    start + 2,
                    space_before,
                );
            }
            None | Some(b' ' | b'\t' | b'\n' | b'\r') => {
                self.push_rejection(Rejection::undecided(
                    lexical::token::HASH,
                    start,
                    start + 1,
                    "a `#` followed by whitespace",
                ));
                self.position += 1;
            }
            Some(_) => self.unknown_character('#'),
        }
    }

    fn punctuation(&mut self, text: &str, byte: u8, space_before: bool) {
        let start = self.position;
        let bytes = text.as_bytes();
        let next = bytes.get(start + 1).copied();
        let after = bytes.get(start + 2).copied();
        let (punct, length) = match (byte, next, after) {
            (b'.', Some(b'.'), Some(b'.')) => (Punct::Ellipsis, 3),
            (b'.', Some(b'.'), Some(b'=')) => (Punct::DotDotEq, 3),
            (b'.', Some(b'.'), _) => (Punct::DotDot, 2),
            (b'.', _, _) => (Punct::Dot, 1),
            (b'=', Some(b'='), _) => (Punct::EqEq, 2),
            (b'=', Some(b'>'), _) => (Punct::FatArrow, 2),
            (b'=', _, _) => (Punct::Eq, 1),
            (b'!', Some(b'='), _) => (Punct::NotEq, 2),
            (b'<', Some(b'='), _) => (Punct::LessEq, 2),
            (b'<', _, _) => (Punct::Less, 1),
            (b'>', Some(b'='), _) => (Punct::GreaterEq, 2),
            (b'>', _, _) => (Punct::Greater, 1),
            (b'-', Some(b'>'), _) => (Punct::Arrow, 2),
            (b'-', _, _) => (Punct::Minus, 1),
            (b'|', Some(b'>'), _) => (Punct::PipeArrow, 2),
            (b'|', _, _) => (Punct::Bar, 1),
            (b'+', _, _) => (Punct::Plus, 1),
            (b'*', _, _) => (Punct::Star, 1),
            (b'/', _, _) => (Punct::Slash, 1),
            (b'%', _, _) => (Punct::Percent, 1),
            (b',', _, _) => (Punct::Comma, 1),
            (b';', _, _) => (Punct::Semicolon, 1),
            (b':', _, _) => (Punct::Colon, 1),
            (b'(', _, _) => (Punct::LParen, 1),
            (b')', _, _) => (Punct::RParen, 1),
            (b'{', _, _) => (Punct::LBrace, 1),
            (b'}', _, _) => (Punct::RBrace, 1),
            (b'[', _, _) => (Punct::LBracket, 1),
            (b']', _, _) => (Punct::RBracket, 1),
            _ => {
                let character = text[start..].chars().next().unwrap_or('\u{fffd}');
                self.unknown_character(character);
                return;
            }
        };
        let end = start + length;
        self.position = end;
        self.push_token(TokenKind::Punct(punct), start, end, space_before);
    }
}
