use tero_base::{Decimal, Span, StringLiteral, TimeValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LexMode {
    Source,
    Test,
    Build,
    Library,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub space_before: bool,
    pub line: u32,
    pub end_line: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    SnakeName(String),
    PascalName(String),
    Underscore,
    Keyword(Keyword),
    Punct(Punct),
    Int { magnitude: u64 },
    Float { value: f64 },
    Decimal(Decimal),
    String(StringLiteral),
    Time(TimeValue),
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keyword {
    And,
    As,
    Brand,
    Catch,
    Cleanup,
    Effect,
    Fail,
    Fails,
    False,
    Fn,
    From,
    Handler,
    Import,
    Let,
    Machine,
    Match,
    Needs,
    Not,
    Opaque,
    Or,
    Return,
    True,
    Try,
    Type,
    When,
    With,
    Else,
    For,
    Project,
    Module,
    Test,
    Integration,
    Suite,
    Check,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Punct {
    Plus,
    Minus,
    Star,
    Slash,
    EqEq,
    NotEq,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Eq,
    FatArrow,
    Arrow,
    PipeArrow,
    Percent,
    Bar,
    Dot,
    DotDot,
    DotDotEq,
    Ellipsis,
    Comma,
    Semicolon,
    Colon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    HashBrace,
    HashBracket,
}

impl Keyword {
    pub fn text(self) -> &'static str {
        match self {
            Keyword::And => "and",
            Keyword::As => "as",
            Keyword::Brand => "brand",
            Keyword::Catch => "catch",
            Keyword::Cleanup => "cleanup",
            Keyword::Effect => "effect",
            Keyword::Fail => "fail",
            Keyword::Fails => "fails",
            Keyword::False => "false",
            Keyword::Fn => "fn",
            Keyword::From => "from",
            Keyword::Handler => "handler",
            Keyword::Import => "import",
            Keyword::Let => "let",
            Keyword::Machine => "machine",
            Keyword::Match => "match",
            Keyword::Needs => "needs",
            Keyword::Not => "not",
            Keyword::Opaque => "opaque",
            Keyword::Or => "or",
            Keyword::Return => "return",
            Keyword::True => "true",
            Keyword::Try => "try",
            Keyword::Type => "type",
            Keyword::When => "when",
            Keyword::With => "with",
            Keyword::Else => "else",
            Keyword::For => "for",
            Keyword::Project => "project",
            Keyword::Module => "module",
            Keyword::Test => "test",
            Keyword::Integration => "integration",
            Keyword::Suite => "suite",
            Keyword::Check => "check",
            Keyword::Any => "any",
        }
    }

    pub fn reserved_in(self, mode: LexMode) -> bool {
        match self {
            Keyword::Project | Keyword::Module => mode == LexMode::Build,
            Keyword::Test
            | Keyword::Integration
            | Keyword::Suite
            | Keyword::Check
            | Keyword::Any => mode == LexMode::Test,
            _ => true,
        }
    }
}
