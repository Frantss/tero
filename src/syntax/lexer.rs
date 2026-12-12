use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::token::{InterpolationName, TextSegment, Token, TokenKind};

pub fn tokenize(source: &str) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source).tokenize()
}

struct Lexer<'source> {
    source: &'source str,
    position: usize,
    line_has_token: bool,
    tokens: Vec<Token>,
}

impl<'source> Lexer<'source> {
    fn new(source: &'source str) -> Self {
        Self {
            source,
            position: 0,
            line_has_token: false,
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
                span: Span::new(start, self.position),
                starts_line: !self.line_has_token,
            });
            self.line_has_token = true;
            if is_end {
                return Ok(self.tokens);
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    fn accept(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += expected.len_utf8();
            true
        } else {
            false
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        while let Some(character) = self.peek() {
            if character == '\n' {
                self.line_has_token = false;
                self.advance();
            } else if character.is_whitespace() {
                self.advance();
            } else if self.source[self.position..].starts_with("//") {
                while self.peek().is_some_and(|comment| comment != '\n') {
                    self.advance();
                }
            } else {
                break;
            }
        }
    }

    fn lex_token(&mut self, character: char) -> Result<TokenKind, Diagnostic> {
        if character.is_ascii_alphabetic() || character == '_' {
            Ok(self.lex_word())
        } else if character.is_ascii_digit() {
            self.lex_integer()
        } else if character == '"' {
            self.lex_text()
        } else {
            self.lex_symbol(character)
        }
    }

    fn consume_word_characters(&mut self) -> &'source str {
        let start = self.position;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
        {
            self.advance();
        }
        &self.source[start..self.position]
    }

    fn lex_word(&mut self) -> TokenKind {
        match self.consume_word_characters() {
            "fn" => TokenKind::Fn,
            "let" => TokenKind::Let,
            "type" => TokenKind::Type,
            "effect" => TokenKind::Effect,
            "handler" => TokenKind::Handler,
            "provide" => TokenKind::Provide,
            "match" => TokenKind::Match,
            "when" => TokenKind::When,
            "needs" => TokenKind::Needs,
            "from" => TokenKind::From,
            "import" => TokenKind::Import,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "abort" => TokenKind::Abort,
            "_" => TokenKind::Underscore,
            name => TokenKind::Identifier(name.to_string()),
        }
    }

    fn lex_integer(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.position;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_digit())
        {
            self.advance();
        }
        let digits = &self.source[start..self.position];
        if self
            .peek()
            .is_some_and(|character| character.is_ascii_alphabetic() || character == '_')
        {
            return Err(Diagnostic::new(
                "a number cannot be followed by letters",
                Span::new(start, self.position + 1),
            ));
        }
        digits.parse::<i64>().map(TokenKind::Integer).map_err(|_| {
            Diagnostic::new(
                format!("the number {digits} does not fit in 64 bits"),
                Span::new(start, self.position),
            )
        })
    }

    fn lex_text(&mut self) -> Result<TokenKind, Diagnostic> {
        let opening = self.position;
        self.advance();
        let mut segments = Vec::new();
        let mut literal = String::new();
        loop {
            let character_start = self.position;
            let Some(character) = self.peek().filter(|character| *character != '\n') else {
                return Err(Diagnostic::new(
                    "this text is missing its closing `\"`; a text literal ends on the same line",
                    Span::new(opening, character_start),
                ));
            };
            self.advance();
            match character {
                '"' => break,
                '\\' => literal.push(self.lex_escape(character_start)?),
                '{' => {
                    if !literal.is_empty() {
                        segments.push(TextSegment::Literal(std::mem::take(&mut literal)));
                    }
                    segments.push(TextSegment::Interpolation(
                        self.lex_interpolation(character_start)?,
                    ));
                }
                other => literal.push(other),
            }
        }
        if !literal.is_empty() {
            segments.push(TextSegment::Literal(literal));
        }
        Ok(TokenKind::Text(segments))
    }

    fn lex_escape(&mut self, backslash: usize) -> Result<char, Diagnostic> {
        match self.advance() {
            Some('\\') => Ok('\\'),
            Some('"') => Ok('"'),
            Some('{') => Ok('{'),
            Some('n') => Ok('\n'),
            Some('t') => Ok('\t'),
            _ => Err(Diagnostic::new(
                "unknown escape; use `\\\\`, `\\\"`, `\\{`, `\\n` or `\\t`",
                Span::new(backslash, self.position),
            )),
        }
    }

    fn lex_interpolation(
        &mut self,
        open_brace: usize,
    ) -> Result<Vec<InterpolationName>, Diagnostic> {
        let mut names = Vec::new();
        loop {
            let start = self.position;
            if !self
                .peek()
                .is_some_and(|character| character.is_ascii_alphabetic() || character == '_')
            {
                return Err(self.invalid_interpolation(open_brace));
            }
            let name = self.consume_word_characters().to_string();
            names.push(InterpolationName {
                name,
                span: Span::new(start, self.position),
            });
            if self.accept('}') {
                return Ok(names);
            }
            if !self.accept('.') {
                return Err(self.invalid_interpolation(open_brace));
            }
        }
    }

    fn invalid_interpolation(&self, open_brace: usize) -> Diagnostic {
        let end = (self.position + 1).min(self.source.len());
        Diagnostic::new(
            "an interpolation holds a name or a dotted path such as `{user.name}`; write `\\{` for a literal brace",
            Span::new(open_brace, end),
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
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '.' => self.either('.', TokenKind::DotDot, TokenKind::Dot),
            '|' => self.either('>', TokenKind::Pipe, TokenKind::Bar),
            '-' => self.either('>', TokenKind::Arrow, TokenKind::Minus),
            '=' => self.either('=', TokenKind::DoubleEquals, TokenKind::Equals),
            '<' => self.either('=', TokenKind::LessEqual, TokenKind::Less),
            '>' => self.either('=', TokenKind::GreaterEqual, TokenKind::Greater),
            other => {
                return Err(Diagnostic::new(
                    format!("unexpected character `{other}`"),
                    Span::new(start, self.position),
                ));
            }
        };
        Ok(kind)
    }

    fn either(&mut self, second: char, joined: TokenKind, alone: TokenKind) -> TokenKind {
        if self.accept(second) { joined } else { alone }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source)
            .expect("source tokenizes")
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    fn error_message(source: &str) -> String {
        tokenize(source).expect_err("source fails").message
    }

    fn identifier(name: &str) -> TokenKind {
        TokenKind::Identifier(name.to_string())
    }

    #[test]
    fn lexes_keywords_identifiers_and_underscore() {
        assert_eq!(
            kinds(
                "fn let type effect handler provide match when needs from import true false abort"
            ),
            vec![
                TokenKind::Fn,
                TokenKind::Let,
                TokenKind::Type,
                TokenKind::Effect,
                TokenKind::Handler,
                TokenKind::Provide,
                TokenKind::Match,
                TokenKind::When,
                TokenKind::Needs,
                TokenKind::From,
                TokenKind::Import,
                TokenKind::True,
                TokenKind::False,
                TokenKind::Abort,
                TokenKind::EndOfFile,
            ]
        );
        assert_eq!(
            kinds("_ _unused Point snake_case_2"),
            vec![
                TokenKind::Underscore,
                identifier("_unused"),
                identifier("Point"),
                identifier("snake_case_2"),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_operators_by_longest_match() {
        assert_eq!(
            kinds("-> - |> | == = <= < >= > .. . + * / % : , ( ) { } [ ]"),
            vec![
                TokenKind::Arrow,
                TokenKind::Minus,
                TokenKind::Pipe,
                TokenKind::Bar,
                TokenKind::DoubleEquals,
                TokenKind::Equals,
                TokenKind::LessEqual,
                TokenKind::Less,
                TokenKind::GreaterEqual,
                TokenKind::Greater,
                TokenKind::DotDot,
                TokenKind::Dot,
                TokenKind::Plus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Percent,
                TokenKind::Colon,
                TokenKind::Comma,
                TokenKind::LeftParenthesis,
                TokenKind::RightParenthesis,
                TokenKind::LeftBrace,
                TokenKind::RightBrace,
                TokenKind::LeftBracket,
                TokenKind::RightBracket,
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn nested_type_arguments_close_with_two_greater_tokens() {
        assert_eq!(
            kinds("Fail<Result<Int, E>>"),
            vec![
                identifier("Fail"),
                TokenKind::Less,
                identifier("Result"),
                TokenKind::Less,
                identifier("Int"),
                TokenKind::Comma,
                identifier("E"),
                TokenKind::Greater,
                TokenKind::Greater,
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn records_which_tokens_start_a_line() {
        let tokens = tokenize("a b\n  c // note\n\n// only a comment\nd").expect("tokenizes");
        let starts: Vec<(&TokenKind, bool)> = tokens
            .iter()
            .map(|token| (&token.kind, token.starts_line))
            .collect();
        assert_eq!(starts[0], (&identifier("a"), true));
        assert_eq!(starts[1], (&identifier("b"), false));
        assert_eq!(starts[2], (&identifier("c"), true));
        assert_eq!(starts[3], (&identifier("d"), true));
    }

    #[test]
    fn records_byte_spans() {
        let tokens = tokenize("let  value").expect("tokenizes");
        assert_eq!(tokens[0].span, Span::new(0, 3));
        assert_eq!(tokens[1].span, Span::new(5, 10));
        assert_eq!(tokens[2].span, Span::new(10, 10));
    }

    #[test]
    fn lexes_integers() {
        assert_eq!(
            kinds("0 42 9223372036854775807"),
            vec![
                TokenKind::Integer(0),
                TokenKind::Integer(42),
                TokenKind::Integer(i64::MAX),
                TokenKind::EndOfFile,
            ]
        );
        assert!(error_message("9223372036854775808").contains("does not fit in 64 bits"));
        assert!(error_message("12abc").contains("cannot be followed by letters"));
    }

    #[test]
    fn lexes_plain_and_empty_text() {
        assert_eq!(
            kinds("\"hello\" \"\""),
            vec![
                TokenKind::Text(vec![TextSegment::Literal("hello".to_string())]),
                TokenKind::Text(vec![]),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn decodes_escapes_and_keeps_bare_closing_brace() {
        assert_eq!(
            kinds(r#""a\\b\"c\{d\ne\tf}""#),
            vec![
                TokenKind::Text(vec![TextSegment::Literal("a\\b\"c{d\ne\tf}".to_string())]),
                TokenKind::EndOfFile,
            ]
        );
    }

    #[test]
    fn lexes_interpolations_with_name_spans() {
        let tokens = tokenize("\"hi {user.name}!\"").expect("tokenizes");
        assert_eq!(
            tokens[0].kind,
            TokenKind::Text(vec![
                TextSegment::Literal("hi ".to_string()),
                TextSegment::Interpolation(vec![
                    InterpolationName {
                        name: "user".to_string(),
                        span: Span::new(5, 9),
                    },
                    InterpolationName {
                        name: "name".to_string(),
                        span: Span::new(10, 14),
                    },
                ]),
                TextSegment::Literal("!".to_string()),
            ])
        );
    }

    #[test]
    fn rejects_malformed_text() {
        assert!(error_message("\"open").contains("missing its closing"));
        assert!(error_message("\"open\nnext\"").contains("missing its closing"));
        assert!(error_message(r#""\q""#).contains("unknown escape"));
        assert!(error_message("\"{ name}\"").contains("interpolation holds a name"));
        assert!(error_message("\"{a + b}\"").contains("interpolation holds a name"));
        assert!(error_message("\"{name\"").contains("interpolation holds a name"));
        assert!(error_message("\"{}\"").contains("interpolation holds a name"));
    }

    #[test]
    fn rejects_unexpected_characters() {
        assert_eq!(error_message("a ! b"), "unexpected character `!`");
        assert_eq!(error_message("a & b"), "unexpected character `&`");
    }
}
