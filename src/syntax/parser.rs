mod declarations;
mod expressions;
mod leaves;
mod patterns;
mod types;

#[cfg(test)]
mod tests;

use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast::{Expression, ExpressionKind, Identifier, NodeId, Program};
use crate::syntax::lexer::tokenize;
use crate::syntax::token::{TextSegment, Token, TokenKind};

type ParseResult<T> = Result<T, Diagnostic>;

pub fn parse(source: &str, file: &str) -> Result<Program, Vec<Diagnostic>> {
    let tokens = tokenize(source).map_err(|diagnostic| vec![diagnostic])?;
    Parser::new(tokens)
        .parse_program(file)
        .map_err(|diagnostic| vec![diagnostic])
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    next_node_id: u32,
    construct_allowed: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            position: 0,
            next_node_id: 0,
            construct_allowed: true,
        }
    }

    fn current(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn kind(&self) -> &TokenKind {
        &self.current().kind
    }

    fn check(&self, kind: &TokenKind) -> bool {
        self.kind() == kind
    }

    fn is_adjacent(&self, kind: &TokenKind) -> bool {
        self.check(kind) && !self.current().starts_line
    }

    fn previous_end(&self) -> usize {
        self.tokens[self.position.saturating_sub(1)].span.end
    }

    fn span_from(&self, start: Span) -> Span {
        Span::new(start.start, self.previous_end())
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position].clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn accept(&mut self, kind: &TokenKind) -> bool {
        let matches = self.check(kind);
        if matches {
            self.advance();
        }
        matches
    }

    fn expect(&mut self, kind: TokenKind) -> ParseResult<Token> {
        let description = describe(&kind);
        self.expect_described(kind, &description)
    }

    fn expect_described(&mut self, kind: TokenKind, description: &str) -> ParseResult<Token> {
        if self.check(&kind) {
            Ok(self.advance())
        } else {
            Err(self.unexpected(description))
        }
    }

    fn expect_identifier(&mut self, description: &str) -> ParseResult<Identifier> {
        match self.kind().clone() {
            TokenKind::Identifier(name) => {
                let span = self.advance().span;
                Ok(Identifier { name, span })
            }
            _ => Err(self.unexpected(description)),
        }
    }

    fn expect_line_end(&self) -> ParseResult<()> {
        if self.current().starts_line || self.check(&TokenKind::RightBrace) {
            Ok(())
        } else {
            Err(self.unexpected("a new line or `}` before the next item"))
        }
    }

    fn unexpected(&self, expected: &str) -> Diagnostic {
        Diagnostic::new(
            format!("expected {expected}, found {}", describe(self.kind())),
            self.current().span,
        )
    }

    fn fresh_id(&mut self) -> NodeId {
        let id = NodeId(self.next_node_id);
        self.next_node_id += 1;
        id
    }

    fn expression(&mut self, kind: ExpressionKind, span: Span) -> Expression {
        Expression {
            id: self.fresh_id(),
            kind,
            span,
        }
    }

    fn parse_separated<Item>(
        &mut self,
        close: TokenKind,
        mut parse_item: impl FnMut(&mut Self) -> ParseResult<Item>,
    ) -> ParseResult<Vec<Item>> {
        let mut items = Vec::new();
        while !self.check(&close) {
            items.push(parse_item(self)?);
            if !self.accept(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(close)?;
        Ok(items)
    }

    fn with_construct_allowed<Parsed>(
        &mut self,
        allowed: bool,
        parse: impl FnOnce(&mut Self) -> ParseResult<Parsed>,
    ) -> ParseResult<Parsed> {
        let outer = std::mem::replace(&mut self.construct_allowed, allowed);
        let parsed = parse(self);
        self.construct_allowed = outer;
        parsed
    }
}

fn is_constructor_name(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

fn plain_text(segments: &[TextSegment]) -> Option<String> {
    segments
        .iter()
        .map(|segment| match segment {
            TextSegment::Literal(text) => Some(text.as_str()),
            TextSegment::Interpolation(_) => None,
        })
        .collect()
}

fn describe(kind: &TokenKind) -> String {
    if let Some(lexeme) = lexeme(kind) {
        return format!("`{lexeme}`");
    }
    match kind {
        TokenKind::Identifier(name) => format!("the name `{name}`"),
        TokenKind::Integer(value) => format!("the number `{value}`"),
        TokenKind::Text(_) => "a text literal".to_string(),
        _ => "the end of the file".to_string(),
    }
}

fn lexeme(kind: &TokenKind) -> Option<&'static str> {
    let lexeme = match kind {
        TokenKind::Fn => "fn",
        TokenKind::Let => "let",
        TokenKind::Type => "type",
        TokenKind::Effect => "effect",
        TokenKind::Handler => "handler",
        TokenKind::Provide => "provide",
        TokenKind::Match => "match",
        TokenKind::When => "when",
        TokenKind::Needs => "needs",
        TokenKind::From => "from",
        TokenKind::Import => "import",
        TokenKind::True => "true",
        TokenKind::False => "false",
        TokenKind::Abort => "abort",
        TokenKind::Underscore => "_",
        TokenKind::LeftParenthesis => "(",
        TokenKind::RightParenthesis => ")",
        TokenKind::LeftBrace => "{",
        TokenKind::RightBrace => "}",
        TokenKind::LeftBracket => "[",
        TokenKind::RightBracket => "]",
        TokenKind::Comma => ",",
        TokenKind::Colon => ":",
        TokenKind::Dot => ".",
        TokenKind::DotDot => "..",
        TokenKind::Bar => "|",
        TokenKind::Pipe => "|>",
        TokenKind::Arrow => "->",
        TokenKind::Equals => "=",
        TokenKind::DoubleEquals => "==",
        TokenKind::Less => "<",
        TokenKind::LessEqual => "<=",
        TokenKind::Greater => ">",
        TokenKind::GreaterEqual => ">=",
        TokenKind::Plus => "+",
        TokenKind::Minus => "-",
        TokenKind::Star => "*",
        TokenKind::Slash => "/",
        TokenKind::Percent => "%",
        TokenKind::Identifier(_)
        | TokenKind::Integer(_)
        | TokenKind::Text(_)
        | TokenKind::EndOfFile => return None,
    };
    Some(lexeme)
}
