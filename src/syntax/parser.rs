use crate::diagnostic::Diagnostic;
use crate::source::FileId;
use crate::span::Span;
use crate::syntax::ast::{self, NodeId};
use crate::syntax::lexer::tokenize;
use crate::syntax::token::{Token, TokenKind};

mod declarations;
mod expressions;
mod patterns;
mod statements;
#[cfg(test)]
mod tests;
mod types;

pub fn parse(
    file: FileId,
    source: &str,
    next_node_id: &mut u32,
) -> Result<ast::File, Vec<Diagnostic>> {
    let tokens = tokenize(file, source).map_err(|diagnostic| vec![diagnostic])?;
    let mut parser = Parser {
        file,
        tokens,
        position: 0,
        next_node_id,
        braces_close_expression: false,
        fat_arrow_closes_expression: false,
        nesting: 0,
    };
    parser.parse_file().map_err(|diagnostic| vec![diagnostic])
}

type ParseResult<T> = Result<T, Diagnostic>;

const MAX_EXPRESSION_NESTING: usize = 64;

struct Parser<'tokens> {
    file: FileId,
    tokens: Vec<Token>,
    position: usize,
    next_node_id: &'tokens mut u32,
    braces_close_expression: bool,
    fat_arrow_closes_expression: bool,
    nesting: usize,
}

impl Parser<'_> {
    fn parse_file(&mut self) -> ParseResult<ast::File> {
        let mut items = Vec::new();
        while !self.at(TokenKind::EndOfFile) {
            items.push(self.parse_item()?);
        }
        let end = self.peek().span.end;
        Ok(ast::File {
            id: self.file,
            items,
            span: Span::new(self.file, 0, end),
        })
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn peek_nth(&self, offset: usize) -> &Token {
        let index = (self.position + offset).min(self.tokens.len() - 1);
        &self.tokens[index]
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position].clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn previous_span(&self) -> Span {
        if self.position == 0 {
            self.peek().span
        } else {
            self.tokens[self.position - 1].span
        }
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn brace_starts_record(&self) -> bool {
        self.brace_starts_record_at(0)
    }

    fn brace_starts_record_at(&self, offset: usize) -> bool {
        match &self.peek_nth(offset + 1).kind {
            TokenKind::RightBrace | TokenKind::Ellipsis => true,
            TokenKind::Identifier(_) => matches!(
                self.peek_nth(offset + 2).kind,
                TokenKind::Colon | TokenKind::Comma | TokenKind::RightBrace
            ),
            _ => false,
        }
    }

    fn brace_starts_block(&self) -> bool {
        self.at(TokenKind::LeftBrace)
            && matches!(
                self.peek_nth(1).kind,
                TokenKind::Let
                    | TokenKind::Return
                    | TokenKind::With
                    | TokenKind::Match
                    | TokenKind::Abort
            )
    }

    fn parenthesized_record_starts(&self) -> bool {
        if !self.at(TokenKind::LeftParenthesis) {
            return false;
        }
        let mut offset = 0;
        while self.peek_nth(offset).kind == TokenKind::LeftParenthesis {
            offset += 1;
        }
        self.peek_nth(offset).kind == TokenKind::LeftBrace && self.brace_starts_record_at(offset)
    }

    fn accept(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    fn expect(&mut self, kind: TokenKind, expected: &str) -> ParseResult<Token> {
        if self.at(kind) {
            Ok(self.advance())
        } else {
            Err(self.expected(expected))
        }
    }

    fn expect_identifier(&mut self, expected: &str) -> ParseResult<ast::Identifier> {
        match self.peek().kind.clone() {
            TokenKind::Identifier(name) => {
                let span = self.advance().span;
                Ok(ast::Identifier { name, span })
            }
            _ => Err(self.expected(expected)),
        }
    }

    fn expect_semicolon(&mut self, context: &str) -> ParseResult<Token> {
        self.expect(TokenKind::Semicolon, &format!("`;` after this {context}"))
    }

    fn expected(&self, expected: &str) -> Diagnostic {
        Diagnostic::new(
            format!("expected {expected}, found {}", describe(self.peek())),
            self.peek().span,
        )
    }

    fn next_id(&mut self) -> NodeId {
        let id = NodeId(*self.next_node_id);
        *self.next_node_id += 1;
        id
    }

    fn parse_comma_list<T>(
        &mut self,
        close: TokenKind,
        mut parse_item: impl FnMut(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<Vec<T>> {
        let mut items = Vec::new();
        while !self.at(close.clone()) {
            items.push(parse_item(self)?);
            if self.accept(TokenKind::Comma).is_none() {
                break;
            }
        }
        Ok(items)
    }

    fn with_braces_open<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<T> {
        let saved = (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        );
        self.braces_close_expression = false;
        self.fat_arrow_closes_expression = false;
        let result = parse(self);
        (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        ) = saved;
        result
    }

    fn with_braces_closed<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<T> {
        let saved = (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        );
        self.braces_close_expression = true;
        self.fat_arrow_closes_expression = false;
        let result = parse(self);
        (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        ) = saved;
        result
    }

    fn with_fat_arrow_closed<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<T> {
        let saved = (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        );
        self.braces_close_expression = false;
        self.fat_arrow_closes_expression = true;
        let result = parse(self);
        (
            self.braces_close_expression,
            self.fat_arrow_closes_expression,
        ) = saved;
        result
    }
}

fn is_upper_name(name: &str) -> bool {
    name.starts_with(|character: char| character.is_ascii_uppercase())
}

fn body_span(body: &ast::Body) -> Span {
    match body {
        ast::Body::Expression(expression) => expression.span,
        ast::Body::Block(block) => block.span,
    }
}

fn describe(token: &Token) -> String {
    match &token.kind {
        TokenKind::EndOfFile => "the end of the file".to_string(),
        TokenKind::Identifier(name) => format!("`{name}`"),
        TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::Decimal(_) => {
            "a number".to_string()
        }
        TokenKind::String(_) => "a string".to_string(),
        kind => format!("`{}`", symbol_text(kind)),
    }
}

fn symbol_text(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::Fn => "fn",
        TokenKind::Let => "let",
        TokenKind::Type => "type",
        TokenKind::Effect => "effect",
        TokenKind::Handler => "handler",
        TokenKind::Handlers => "handlers",
        TokenKind::Machine => "machine",
        TokenKind::With => "with",
        TokenKind::Match => "match",
        TokenKind::When => "when",
        TokenKind::Needs => "needs",
        TokenKind::From => "from",
        TokenKind::Import => "import",
        TokenKind::Export => "export",
        TokenKind::Layer => "layer",
        TokenKind::Layers => "layers",
        TokenKind::As => "as",
        TokenKind::True => "true",
        TokenKind::False => "false",
        TokenKind::Abort => "abort",
        TokenKind::Return => "return",
        TokenKind::Then => "then",
        TokenKind::Finally => "finally",
        TokenKind::Underscore => "_",
        TokenKind::LeftParenthesis => "(",
        TokenKind::RightParenthesis => ")",
        TokenKind::LeftBrace => "{",
        TokenKind::RightBrace => "}",
        TokenKind::LeftBracket => "[",
        TokenKind::RightBracket => "]",
        TokenKind::HashBrace => "#{",
        TokenKind::HashBracket => "#[",
        TokenKind::Comma => ",",
        TokenKind::Colon => ":",
        TokenKind::Semicolon => ";",
        TokenKind::Dot => ".",
        TokenKind::Ellipsis => "...",
        TokenKind::Bar => "|",
        TokenKind::Pipe => "|>",
        TokenKind::Arrow => "->",
        TokenKind::FatArrow => "=>",
        TokenKind::Equals => "=",
        TokenKind::DoubleEquals => "==",
        TokenKind::TripleEquals => "===",
        TokenKind::NotEquals => "!=",
        TokenKind::Less => "<",
        TokenKind::LessEqual => "<=",
        TokenKind::Greater => ">",
        TokenKind::GreaterEqual => ">=",
        TokenKind::Plus => "+",
        TokenKind::Minus => "-",
        TokenKind::Star => "*",
        TokenKind::Slash => "/",
        TokenKind::Bang => "!",
        TokenKind::AndAnd => "&&",
        TokenKind::OrOr => "||",
        TokenKind::Identifier(_)
        | TokenKind::Integer(_)
        | TokenKind::Float(_)
        | TokenKind::Decimal(_) => "",
        TokenKind::String(_) => "",
        TokenKind::EndOfFile => "",
    }
}
