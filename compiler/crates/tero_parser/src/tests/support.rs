use tero_ast::{FileAst, Item, NodeIdGen};
use tero_base::{
    Code, Decimal, Diagnostic, Diagnostics, FileId, FileKind, Origin, PathSegment, SourceMap, Span,
    StringLiteral, StringPart,
};
use tero_lexer::{Keyword, LexMode, Punct, Token, TokenKind};

const ALL_KEYWORDS: [Keyword; 35] = [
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

const PUNCTS: [(&str, Punct); 31] = [
    ("+", Punct::Plus),
    ("-", Punct::Minus),
    ("*", Punct::Star),
    ("/", Punct::Slash),
    ("==", Punct::EqEq),
    ("!=", Punct::NotEq),
    ("<", Punct::Less),
    ("<=", Punct::LessEq),
    (">", Punct::Greater),
    (">=", Punct::GreaterEq),
    ("=", Punct::Eq),
    ("=>", Punct::FatArrow),
    ("->", Punct::Arrow),
    ("|>", Punct::PipeArrow),
    ("%", Punct::Percent),
    ("|", Punct::Bar),
    (".", Punct::Dot),
    ("..", Punct::DotDot),
    ("..=", Punct::DotDotEq),
    ("...", Punct::Ellipsis),
    (",", Punct::Comma),
    (";", Punct::Semicolon),
    (":", Punct::Colon),
    ("(", Punct::LParen),
    (")", Punct::RParen),
    ("{", Punct::LBrace),
    ("}", Punct::RBrace),
    ("[", Punct::LBracket),
    ("]", Punct::RBracket),
    ("#{", Punct::HashBrace),
    ("#[", Punct::HashBracket),
];

fn lex_mode(kind: FileKind) -> LexMode {
    LexMode::of(kind)
}

fn word_kind(word: &str, mode: LexMode) -> TokenKind {
    if let Some((_, punct)) = PUNCTS.iter().find(|(text, _)| *text == word) {
        return TokenKind::Punct(*punct);
    }
    if word == "_" {
        return TokenKind::Underscore;
    }
    if let Some(keyword) = ALL_KEYWORDS
        .iter()
        .find(|keyword| keyword.text() == word && keyword.reserved_in(mode))
    {
        return TokenKind::Keyword(*keyword);
    }
    if word.starts_with('"') && word.ends_with('"') && word.len() >= 2 {
        return TokenKind::String(string_literal(&word[1..word.len() - 1]));
    }
    if let Some(number) = number_kind(word) {
        return number;
    }
    let first = word.chars().next().expect("a word is not empty");
    if first.is_ascii_uppercase() {
        TokenKind::PascalName(word.to_string())
    } else {
        TokenKind::SnakeName(word.to_string())
    }
}

fn string_literal(inner: &str) -> StringLiteral {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut rest = inner;
    while let Some(open) = rest.find('{') {
        text.push_str(&rest[..open]);
        let close = rest[open..].find('}').expect("a closing brace") + open;
        if !text.is_empty() {
            parts.push(StringPart::Text(std::mem::take(&mut text)));
        }
        let mut offset = open as u32 + 1;
        let mut path = Vec::new();
        for segment in rest[open + 1..close].split('.') {
            path.push(PathSegment {
                text: segment.to_string(),
                start: offset,
                end: offset + segment.len() as u32,
            });
            offset += segment.len() as u32 + 1;
        }
        parts.push(StringPart::Interpolation {
            path,
            start: open as u32,
            end: close as u32 + 1,
        });
        rest = &rest[close + 1..];
    }
    text.push_str(rest);
    if !text.is_empty() {
        parts.push(StringPart::Text(text));
    }
    StringLiteral {
        parts,
        multi_line: false,
    }
}

fn number_kind(word: &str) -> Option<TokenKind> {
    let suffix = word.chars().last()?;
    let digits = &word[..word.len() - 1];
    if digits.is_empty() || !digits.chars().next()?.is_ascii_digit() {
        return None;
    }
    match suffix {
        'i' => digits
            .replace('_', "")
            .parse::<u64>()
            .ok()
            .map(|magnitude| TokenKind::Int { magnitude }),
        'f' => digits
            .replace('_', "")
            .parse::<f64>()
            .ok()
            .map(|value| TokenKind::Float { value }),
        'd' => {
            let clean = digits.replace('_', "");
            let (whole, fraction) = clean.split_once('.')?;
            let coefficient = format!("{whole}{fraction}").parse::<u128>().ok()?;
            Some(TokenKind::Decimal(Decimal {
                negative: false,
                coefficient,
                scale: fraction.len() as u8,
            }))
        }
        _ => None,
    }
}

fn split_angles(word: &str) -> Vec<(bool, String)> {
    let (glued, word) = match word.strip_prefix('~') {
        Some(rest) if !rest.is_empty() => (true, rest),
        _ => (false, word),
    };
    let is_plain = PUNCTS.iter().any(|(text, _)| *text == word) || word.starts_with('"');
    if is_plain || !word.contains(['<', '>']) {
        return vec![(glued, word.to_string())];
    }
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut next_glued = glued;
    for character in word.chars() {
        if character == '<' || character == '>' {
            if !current.is_empty() {
                pieces.push((next_glued, std::mem::take(&mut current)));
                next_glued = true;
            }
            pieces.push((next_glued, character.to_string()));
            next_glued = true;
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        pieces.push((next_glued, current));
    }
    pieces
}

pub fn tokens(source: &str, kind: FileKind) -> Vec<Token> {
    let mode = lex_mode(kind);
    let mut result = Vec::new();
    let mut offset = 0u32;
    for (line_index, line) in source.lines().enumerate() {
        for (glued, word) in line.split_whitespace().flat_map(split_angles) {
            let length = word.len() as u32;
            result.push(Token {
                kind: word_kind(&word, mode),
                span: Span::new(FileId(0), offset, offset + length),
                space_before: !glued,
                line: line_index as u32,
                end_line: line_index as u32,
            });
            offset += length + 1;
        }
    }
    result.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(FileId(0), offset, offset),
        space_before: true,
        line: source.lines().count() as u32,
        end_line: source.lines().count() as u32,
    });
    result
}

pub struct Parsed {
    pub ast: FileAst,
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    pub fn rules(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .map(|diagnostic| match diagnostic.code {
                Code::Rule(rule) => rule.as_str().to_string(),
                Code::Undecided(rule) => format!("{} undecided", rule.as_str()),
                Code::Unsupported(rule) => format!("{} unsupported", rule.as_str()),
                Code::NotImplemented(_) => "not implemented".to_string(),
            })
            .collect()
    }

    pub fn only_function(&self) -> &tero_ast::FunctionDecl {
        match &self.ast.items[..] {
            [Item::Function(function)] => function,
            other => panic!("expected one function, found {other:?}"),
        }
    }
}

pub fn parse_as(source: &str, kind: FileKind) -> Parsed {
    let mut sources = SourceMap::default();
    let origin = if kind == FileKind::Library {
        Origin::Library
    } else {
        Origin::User
    };
    let id = sources.add("test.tero", source, kind, origin);
    let file = sources.get(id).clone();
    let token_list = tokens(source, kind);
    let mut ids = NodeIdGen::default();
    let mut diagnostics = Diagnostics::new();
    let ast = crate::parse(&file, &token_list, &mut ids, &mut diagnostics);
    Parsed {
        ast,
        diagnostics: diagnostics.into_vec(),
    }
}

pub fn parse_source(source: &str) -> Parsed {
    parse_as(source, FileKind::Source)
}

pub fn accepts(source: &str) -> FileAst {
    let parsed = parse_source(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics {:?} for {source}",
        parsed.rules()
    );
    parsed.ast
}

pub fn accepts_as(source: &str, kind: FileKind) -> FileAst {
    let parsed = parse_as(source, kind);
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics {:?} for {source}",
        parsed.rules()
    );
    parsed.ast
}

pub fn rejects(source: &str, rule: &str) {
    rejects_as(source, FileKind::Source, rule);
}

pub fn rejects_as(source: &str, kind: FileKind, rule: &str) {
    let parsed = parse_as(source, kind);
    assert_eq!(
        parsed.rules(),
        vec![rule.to_string()],
        "wrong diagnostics for {source}"
    );
}
