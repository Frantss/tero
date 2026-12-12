use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub starts_line: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Identifier(String),
    Integer(i64),
    Text(Vec<TextSegment>),
    Fn,
    Let,
    Type,
    Effect,
    Handler,
    Provide,
    Match,
    When,
    Needs,
    From,
    Import,
    True,
    False,
    Abort,
    Underscore,
    LeftParenthesis,
    RightParenthesis,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Colon,
    Dot,
    DotDot,
    Bar,
    Pipe,
    Arrow,
    Equals,
    DoubleEquals,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EndOfFile,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TextSegment {
    Literal(String),
    Interpolation(Vec<InterpolationName>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterpolationName {
    pub name: String,
    pub span: Span,
}
