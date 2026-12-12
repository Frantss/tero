use crate::diagnostic::Diagnostic;
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::token::{InterpolationName, StringSegment, Token, TokenKind};

pub fn tokenize(file: FileId, source: &str) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(file, source).tokenize()
}

struct Lexer<'source> {
    file: FileId,
    source: &'source str,
    position: usize,
    tokens: Vec<Token>,
}

impl<'source> Lexer<'source> {
    fn new(file: FileId, source: &'source str) -> Self {
        Self {
            file,
            source,
            position: 0,
            tokens: Vec::new(),
        }
    }

    fn tokenize(mut self) -> Result<Vec<Token>, Diagnostic> {
        loop {
            self.skip_whitespace_and_comments();
            let start = self.position;
            let kind = match self.peek() {
                None => TokenKind::EndOfFile,
                Some(character) => self.lex_token(character)?,
            };
            let is_end = kind == TokenKind::EndOfFile;
            self.tokens.push(Token {
                kind,
                span: self.span(start, self.position),
            });
            if is_end {
                return Ok(self.tokens);
            }
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.file, start, end)
    }

    fn peek(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    fn peek_after(&self, offset: usize) -> Option<char> {
        self.source[self.position..].chars().nth(offset)
    }

    fn advance(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    fn accept(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(character) if character.is_whitespace() => {
                    self.advance();
                }
                Some('/') if self.source[self.position..].starts_with("//") => {
                    while self.peek().is_some_and(|character| character != '\n') {
                        self.advance();
                    }
                }
                _ => return,
            }
        }
    }

    fn lex_token(&mut self, character: char) -> Result<TokenKind, Diagnostic> {
        if character.is_ascii_alphabetic() || character == '_' {
            Ok(self.lex_word())
        } else if character.is_ascii_digit() {
            self.lex_number()
        } else if character == '"' {
            self.lex_string()
        } else {
            self.lex_symbol(character)
        }
    }

    fn lex_word(&mut self) -> TokenKind {
        let start = self.position;
        while self.peek().is_some_and(is_identifier_character) {
            self.advance();
        }
        match &self.source[start..self.position] {
            "fn" => TokenKind::Fn,
            "let" => TokenKind::Let,
            "type" => TokenKind::Type,
            "effect" => TokenKind::Effect,
            "handler" => TokenKind::Handler,
            "handlers" => TokenKind::Handlers,
            "machine" => TokenKind::Machine,
            "with" => TokenKind::With,
            "match" => TokenKind::Match,
            "when" => TokenKind::When,
            "needs" => TokenKind::Needs,
            "from" if self.next_non_whitespace_is_quote() => TokenKind::From,
            "import" => TokenKind::Import,
            "export" => TokenKind::Export,
            "layer" => TokenKind::Layer,
            "layers" => TokenKind::Layers,
            "as" => TokenKind::As,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "abort" => TokenKind::Abort,
            "return" => TokenKind::Return,
            "then" => TokenKind::Then,
            "finally" => TokenKind::Finally,
            "_" => TokenKind::Underscore,
            name => TokenKind::Identifier(name.to_string()),
        }
    }

    fn next_non_whitespace_is_quote(&self) -> bool {
        self.source[self.position..]
            .chars()
            .find(|character| !character.is_whitespace())
            == Some('"')
    }

    fn consume_digits(&mut self, text: &mut String) {
        while let Some(character) = self.peek() {
            if character.is_ascii_digit() {
                text.push(character);
                self.advance();
            } else if character == '_'
                && self.peek_after(1).is_some_and(|next| next.is_ascii_digit())
            {
                self.advance();
            } else {
                return;
            }
        }
    }

    fn lex_number(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.position;
        let mut text = String::new();
        self.consume_digits(&mut text);
        let mut has_decimal_point = false;
        let mut has_exponent = false;
        if self.peek() == Some('.') && self.peek_after(1).is_some_and(|next| next.is_ascii_digit())
        {
            has_decimal_point = true;
            self.advance();
            text.push('.');
            self.consume_digits(&mut text);
        }
        if self
            .peek()
            .is_some_and(|character| character == 'e' || character == 'E')
        {
            let signed = matches!(self.peek_after(1), Some('+') | Some('-'))
                && self.peek_after(2).is_some_and(|next| next.is_ascii_digit());
            let unsigned = self.peek_after(1).is_some_and(|next| next.is_ascii_digit());
            if signed || unsigned {
                has_exponent = true;
                text.push('e');
                self.advance();
                if let Some(sign) = self
                    .peek()
                    .filter(|character| *character == '+' || *character == '-')
                {
                    text.push(sign);
                    self.advance();
                }
                self.consume_digits(&mut text);
            }
        }
        let span = self.span(start, self.position);
        let Some(suffix) = self.peek() else {
            return Err(no_suffix(span));
        };
        if !suffix.is_ascii_alphabetic() {
            return Err(no_suffix(span));
        }
        self.advance();
        let suffix_span = self.span(start, self.position);
        match suffix {
            'i' if has_decimal_point || has_exponent => Err(Diagnostic::new(
                "an Int literal has no decimal point or exponent",
                suffix_span,
            )),
            'd' if has_exponent => Err(Diagnostic::new(
                "a Decimal literal has no exponent",
                suffix_span,
            )),
            'i' => Ok(TokenKind::Integer(text)),
            'f' => {
                if text.parse::<f64>().is_ok_and(f64::is_finite) {
                    Ok(TokenKind::Float(text))
                } else {
                    Err(Diagnostic::new(
                        "a Float literal is out of range",
                        suffix_span,
                    ))
                }
            }
            'd' => {
                if significant_digits(&text) > 34 {
                    Err(Diagnostic::new(
                        "a Decimal literal has at most 34 significant digits",
                        suffix_span,
                    ))
                } else {
                    Ok(TokenKind::Decimal(text))
                }
            }
            other => Err(Diagnostic::new(
                format!("unknown number suffix `{other}`; use `i`, `f` or `d`"),
                suffix_span,
            )),
        }
    }

    fn lex_string(&mut self) -> Result<TokenKind, Diagnostic> {
        let opening = self.position;
        self.advance();
        let mut segments = Vec::new();
        let mut literal = String::new();
        loop {
            let character_start = self.position;
            let Some(character) = self.peek() else {
                return Err(Diagnostic::new(
                    "a string is missing its closing `\"`",
                    self.span(opening, self.position),
                ));
            };
            if character == '\n' {
                return Err(Diagnostic::new(
                    "a string ends on the line it starts; write \\n for a line break",
                    self.span(opening, self.position),
                ));
            }
            self.advance();
            match character {
                '"' => break,
                '\\' => literal.push(self.lex_escape(character_start)?),
                '{' => {
                    if !literal.is_empty() {
                        segments.push(StringSegment::Literal(std::mem::take(&mut literal)));
                    }
                    segments.push(StringSegment::Interpolation(
                        self.lex_interpolation(character_start)?,
                    ));
                }
                other => literal.push(other),
            }
        }
        if !literal.is_empty() {
            segments.push(StringSegment::Literal(literal));
        }
        Ok(TokenKind::String(segments))
    }

    fn lex_escape(&mut self, backslash: usize) -> Result<char, Diagnostic> {
        match self.advance() {
            Some('\\') => Ok('\\'),
            Some('"') => Ok('"'),
            Some('{') => Ok('{'),
            Some('}') => Ok('}'),
            Some('n') => Ok('\n'),
            Some('t') => Ok('\t'),
            Some('r') => Ok('\r'),
            Some(other) => Err(Diagnostic::new(
                format!("unknown escape `\\{other}`"),
                self.span(backslash, self.position),
            )),
            None => Err(Diagnostic::new(
                "a string is missing its closing `\"`",
                self.span(backslash, self.position),
            )),
        }
    }

    fn lex_interpolation(
        &mut self,
        open_brace: usize,
    ) -> Result<Vec<InterpolationName>, Diagnostic> {
        let mut names = Vec::new();
        loop {
            let first = self.peek();
            if !first.is_some_and(|character| character.is_ascii_lowercase()) {
                return Err(self.interpolation_error(open_brace));
            }
            let start = self.position;
            while self.peek().is_some_and(is_identifier_character) {
                self.advance();
            }
            let name = self.source[start..self.position].to_string();
            names.push(InterpolationName {
                name,
                span: self.span(start, self.position),
            });
            if self.accept('}') {
                return Ok(names);
            }
            if !self.accept('.') {
                return Err(self.interpolation_error(open_brace));
            }
        }
    }

    fn interpolation_error(&self, open_brace: usize) -> Diagnostic {
        let end = self.peek().map_or(self.position, |character| {
            self.position + character.len_utf8()
        });
        Diagnostic::new(
            "an interpolation holds a name or a field path, such as {invoice.id}",
            self.span(open_brace, end),
        )
    }

    fn lex_symbol(&mut self, character: char) -> Result<TokenKind, Diagnostic> {
        let start = self.position;
        self.advance();
        let kind = match character {
            '(' => TokenKind::LeftParenthesis,
            ')' => TokenKind::RightParenthesis,
            '{' => TokenKind::LeftBrace,
            '}' => TokenKind::RightBrace,
            '[' => TokenKind::LeftBracket,
            ']' => TokenKind::RightBracket,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            '.' => {
                if self.accept('.') {
                    if self.accept('.') {
                        TokenKind::Ellipsis
                    } else {
                        return Err(Diagnostic::new(
                            "unexpected `..`",
                            self.span(start, self.position),
                        ));
                    }
                } else {
                    TokenKind::Dot
                }
            }
            '#' => {
                if self.accept('{') {
                    TokenKind::HashBrace
                } else if self.accept('[') {
                    TokenKind::HashBracket
                } else {
                    return Err(Diagnostic::new(
                        "`#` starts a map `#{` or a set `#[`",
                        self.span(start, self.position),
                    ));
                }
            }
            '|' => {
                if self.accept('|') {
                    TokenKind::OrOr
                } else if self.accept('>') {
                    TokenKind::Pipe
                } else {
                    TokenKind::Bar
                }
            }
            '&' => {
                if self.accept('&') {
                    TokenKind::AndAnd
                } else {
                    return Err(Diagnostic::new(
                        "unexpected `&`",
                        self.span(start, self.position),
                    ));
                }
            }
            '-' => {
                if self.accept('>') {
                    TokenKind::Arrow
                } else {
                    TokenKind::Minus
                }
            }
            '=' => {
                if self.accept('>') {
                    TokenKind::FatArrow
                } else if self.accept('=') {
                    if self.accept('=') {
                        TokenKind::TripleEquals
                    } else {
                        TokenKind::DoubleEquals
                    }
                } else {
                    TokenKind::Equals
                }
            }
            '!' => {
                if self.source[self.position..].starts_with("==") {
                    self.advance();
                    self.advance();
                    return Err(Diagnostic::new(
                        "Tero has no `!==`; use `!=`",
                        self.span(start, self.position),
                    ));
                }
                if self.accept('=') {
                    TokenKind::NotEquals
                } else {
                    TokenKind::Bang
                }
            }
            '<' => {
                if self.accept('=') {
                    TokenKind::LessEqual
                } else {
                    TokenKind::Less
                }
            }
            '>' => {
                if self.accept('=') {
                    TokenKind::GreaterEqual
                } else {
                    TokenKind::Greater
                }
            }
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => {
                return Err(Diagnostic::new(
                    "Tero has no `%`; use `Int.modulo`",
                    self.span(start, self.position),
                ));
            }
            '?' => {
                return Err(Diagnostic::new(
                    "Tero has no `?`; use `match` on a Bool or an Option",
                    self.span(start, self.position),
                ));
            }
            other => {
                return Err(Diagnostic::new(
                    format!("unexpected character `{other}`"),
                    self.span(start, self.position),
                ));
            }
        };
        Ok(kind)
    }
}

fn is_identifier_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

fn significant_digits(text: &str) -> usize {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').len()
}

fn no_suffix(span: Span) -> Diagnostic {
    Diagnostic::new(
        "a number needs a suffix: `i` for Int, `f` for Float, `d` for Decimal",
        span,
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(FileId(7), source)
            .expect("tokens")
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    fn message(source: &str) -> String {
        tokenize(FileId(0), source)
            .expect_err("a lexer error")
            .message
    }

    #[test]
    fn lexes_keywords() {
        assert_eq!(
            kinds(
                "fn let type effect handler handlers machine with match when needs import export layer layers as true false abort return then finally"
            ),
            vec![
                TokenKind::Fn,
                TokenKind::Let,
                TokenKind::Type,
                TokenKind::Effect,
                TokenKind::Handler,
                TokenKind::Handlers,
                TokenKind::Machine,
                TokenKind::With,
                TokenKind::Match,
                TokenKind::When,
                TokenKind::Needs,
                TokenKind::Import,
                TokenKind::Export,
                TokenKind::Layer,
                TokenKind::Layers,
                TokenKind::As,
                TokenKind::True,
                TokenKind::False,
                TokenKind::Abort,
                TokenKind::Return,
                TokenKind::Then,
                TokenKind::Finally,
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_identifiers_and_underscore() {
        assert_eq!(
            kinds("foo _bar _ _1 alias initial transition yield value"),
            vec![
                TokenKind::Identifier("foo".to_string()),
                TokenKind::Identifier("_bar".to_string()),
                TokenKind::Underscore,
                TokenKind::Identifier("_1".to_string()),
                TokenKind::Identifier("alias".to_string()),
                TokenKind::Identifier("initial".to_string()),
                TokenKind::Identifier("transition".to_string()),
                TokenKind::Identifier("yield".to_string()),
                TokenKind::Identifier("value".to_string()),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_from_contextually() {
        assert_eq!(
            kinds("from \"std/core\""),
            vec![
                TokenKind::From,
                TokenKind::String(vec![StringSegment::Literal("std/core".to_string())]),
                TokenKind::EndOfFile,
            ]
        );
        assert_eq!(
            kinds("from"),
            vec![
                TokenKind::Identifier("from".to_string()),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_numbers_with_suffixes_and_underscores() {
        assert_eq!(
            kinds("42i 3.14f 12.50d 1_000_000i 0.00d 1_0.5d"),
            vec![
                TokenKind::Integer("42".to_string()),
                TokenKind::Float("3.14".to_string()),
                TokenKind::Decimal("12.50".to_string()),
                TokenKind::Integer("1000000".to_string()),
                TokenKind::Decimal("0.00".to_string()),
                TokenKind::Decimal("10.5".to_string()),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_exponent_floats() {
        assert_eq!(
            kinds("1e9f 1E+9f 1e-9f 1e1_0f"),
            vec![
                TokenKind::Float("1e9".to_string()),
                TokenKind::Float("1e+9".to_string()),
                TokenKind::Float("1e-9".to_string()),
                TokenKind::Float("1e10".to_string()),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn rejects_number_without_suffix() {
        assert_eq!(
            message("42"),
            "a number needs a suffix: `i` for Int, `f` for Float, `d` for Decimal"
        );
        assert_eq!(
            message("3.14"),
            "a number needs a suffix: `i` for Int, `f` for Float, `d` for Decimal"
        );
    }

    #[test]
    fn rejects_int_with_decimal_point_or_exponent() {
        assert_eq!(
            message("1.5i"),
            "an Int literal has no decimal point or exponent"
        );
        assert_eq!(
            message("1e9i"),
            "an Int literal has no decimal point or exponent"
        );
    }

    #[test]
    fn rejects_decimal_with_exponent() {
        assert_eq!(message("1e9d"), "a Decimal literal has no exponent");
    }

    #[test]
    fn rejects_unknown_number_suffix() {
        assert_eq!(
            message("42x"),
            "unknown number suffix `x`; use `i`, `f` or `d`"
        );
    }

    #[test]
    fn lexes_strings() {
        assert_eq!(
            kinds(r#""hello""#),
            vec![
                TokenKind::String(vec![StringSegment::Literal("hello".to_string())]),
                TokenKind::EndOfFile,
            ]
        );
        assert_eq!(
            kinds(r#""""#),
            vec![TokenKind::String(Vec::new()), TokenKind::EndOfFile]
        );
        assert_eq!(
            kinds(r#""a{b} and {c.d}""#),
            vec![
                TokenKind::String(vec![
                    StringSegment::Literal("a".to_string()),
                    StringSegment::Interpolation(vec![InterpolationName {
                        name: "b".to_string(),
                        span: Span::new(FileId(7), 3, 4),
                    }]),
                    StringSegment::Literal(" and ".to_string()),
                    StringSegment::Interpolation(vec![
                        InterpolationName {
                            name: "c".to_string(),
                            span: Span::new(FileId(7), 11, 12),
                        },
                        InterpolationName {
                            name: "d".to_string(),
                            span: Span::new(FileId(7), 13, 14),
                        },
                    ]),
                ]),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn decodes_escapes() {
        assert_eq!(
            kinds(r#""a\\b\"c\{d\}e\nf\tg\rh""#),
            vec![
                TokenKind::String(vec![StringSegment::Literal(
                    "a\\b\"c{d}e\nf\tg\rh".to_string()
                )]),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn keeps_bare_closing_brace_literal() {
        assert_eq!(
            kinds(r#""}""#),
            vec![
                TokenKind::String(vec![StringSegment::Literal("}".to_string())]),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn rejects_newline_in_string() {
        assert_eq!(
            message("\"a\nb\""),
            "a string ends on the line it starts; write \\n for a line break"
        );
    }

    #[test]
    fn rejects_unknown_escape() {
        assert_eq!(message(r#""a\qb""#), "unknown escape `\\q`");
    }

    #[test]
    fn rejects_unterminated_string() {
        assert_eq!(message(r#""a"#), "a string is missing its closing `\"`");
    }

    #[test]
    fn rejects_invalid_interpolation() {
        assert_eq!(
            message(r#""{A}""#),
            "an interpolation holds a name or a field path, such as {invoice.id}"
        );
        assert_eq!(
            message(r#""{a b}""#),
            "an interpolation holds a name or a field path, such as {invoice.id}"
        );
        assert_eq!(
            message(r#""{a.}""#),
            "an interpolation holds a name or a field path, such as {invoice.id}"
        );
    }

    #[test]
    fn rejects_lone_hash() {
        assert_eq!(message("#"), "`#` starts a map `#{` or a set `#[`");
    }

    #[test]
    fn rejects_triple_not_equals() {
        assert_eq!(message("a !== b"), "Tero has no `!==`; use `!=`");
    }

    #[test]
    fn lexes_punctuation() {
        assert_eq!(
            kinds("( ) { } [ ] #{ #[ , : ; . ... | |> -> => = == === != < <= > >= + - * / ! && ||"),
            vec![
                TokenKind::LeftParenthesis,
                TokenKind::RightParenthesis,
                TokenKind::LeftBrace,
                TokenKind::RightBrace,
                TokenKind::LeftBracket,
                TokenKind::RightBracket,
                TokenKind::HashBrace,
                TokenKind::HashBracket,
                TokenKind::Comma,
                TokenKind::Colon,
                TokenKind::Semicolon,
                TokenKind::Dot,
                TokenKind::Ellipsis,
                TokenKind::Bar,
                TokenKind::Pipe,
                TokenKind::Arrow,
                TokenKind::FatArrow,
                TokenKind::Equals,
                TokenKind::DoubleEquals,
                TokenKind::TripleEquals,
                TokenKind::NotEquals,
                TokenKind::Less,
                TokenKind::LessEqual,
                TokenKind::Greater,
                TokenKind::GreaterEqual,
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Bang,
                TokenKind::AndAnd,
                TokenKind::OrOr,
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn skips_comments_and_whitespace() {
        assert_eq!(
            kinds("a // a comment with tokens: fn 42i\n b"),
            vec![
                TokenKind::Identifier("a".to_string()),
                TokenKind::Identifier("b".to_string()),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn spans_carry_the_file() {
        let tokens = tokenize(FileId(3), "fn f").expect("tokens");
        assert_eq!(tokens[0].span, Span::new(FileId(3), 0, 2));
        assert_eq!(tokens[1].span, Span::new(FileId(3), 3, 4));
        assert_eq!(tokens[2].span, Span::new(FileId(3), 4, 4));
        assert!(tokens.iter().all(|token| token.span.file == FileId(3)));
    }

    #[test]
    fn rejects_decimal_literals_with_more_than_34_significant_digits() {
        assert_eq!(
            message("99999999999999999999999999999999999d"),
            "a Decimal literal has at most 34 significant digits"
        );
        assert_eq!(
            message("0.12345678901234567890123456789012345678d"),
            "a Decimal literal has at most 34 significant digits"
        );
        kinds("9999999999999999999999999999999999d");
        kinds("0.0000000000000000000000000000000000000001d");
    }

    #[test]
    fn rejects_float_literals_that_overflow() {
        assert_eq!(message("1e400f"), "a Float literal is out of range");
        kinds("1e308f");
    }

    #[test]
    fn rejects_left_out_operators_with_their_replacements() {
        assert_eq!(message("7i % 2i"), "Tero has no `%`; use `Int.modulo`");
        assert_eq!(
            message("true ? 1i : 2i"),
            "Tero has no `?`; use `match` on a Bool or an Option"
        );
        assert_eq!(
            message("a ?? b"),
            "Tero has no `?`; use `match` on a Bool or an Option"
        );
    }
}
