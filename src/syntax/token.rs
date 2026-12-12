use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Identifier(String),
    Integer(String),
    Float(String),
    Decimal(String),
    String(Vec<StringSegment>),
    Fn,
    Let,
    Type,
    Effect,
    Handler,
    Handlers,
    Machine,
    With,
    Match,
    When,
    Needs,
    From,
    Import,
    Export,
    Layer,
    Layers,
    As,
    True,
    False,
    Abort,
    Return,
    Then,
    Finally,
    Underscore,
    LeftParenthesis,
    RightParenthesis,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    HashBrace,
    HashBracket,
    Comma,
    Colon,
    Semicolon,
    Dot,
    Ellipsis,
    Bar,
    Pipe,
    Arrow,
    FatArrow,
    Equals,
    DoubleEquals,
    TripleEquals,
    NotEquals,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Plus,
    Minus,
    Star,
    Slash,
    Bang,
    AndAnd,
    OrOr,
    EndOfFile,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StringSegment {
    Literal(String),
    Interpolation(Vec<InterpolationName>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterpolationName {
    pub name: String,
    pub span: Span,
}
