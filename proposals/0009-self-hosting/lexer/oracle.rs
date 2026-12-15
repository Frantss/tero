use std::io::{self, Read};
use tero_base::{Code, Diagnostics, FileKind, Origin, SourceMap};
use tero_lexer::{TokenKind, lex};

fn main() {
    let kind = match std::env::args().nth(1).as_deref() {
        Some("build") => FileKind::Module,
        Some("test") => FileKind::Test,
        _ => FileKind::Source,
    };
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut map = SourceMap::default();
    let file = map.add("input.tero", &text, kind, Origin::User);
    let mut diagnostics = Diagnostics::new();
    for token in lex(map.get(file), &mut diagnostics) {
        let name = match token.kind {
            TokenKind::SnakeName(_) => "SnakeName",
            TokenKind::PascalName(_) => "PascalName",
            TokenKind::Keyword(_) => "Keyword",
            TokenKind::Underscore => "Underscore",
            TokenKind::Punct(_) => "Punct",
            TokenKind::Int { .. } => "Int",
            TokenKind::Float { .. } => "Float",
            TokenKind::Decimal(_) => "Decimal",
            TokenKind::String(_) => "String",
            TokenKind::Time(_) => "Time",
            TokenKind::Eof => "Eof",
        };
        println!(
            "{name} {} {} {} {} {}",
            token.span.start, token.span.end, token.space_before, token.line, token.end_line
        );
    }
    for issue in diagnostics.into_vec() {
        let (category, rule) = match issue.code {
            Code::Rule(id) => ("rule", id),
            Code::Undecided(id) => ("undecided", id),
            other => panic!("{other:?}"),
        };
        println!(
            "{category} {} {} {}",
            rule.as_str(),
            issue.span.start,
            issue.span.end
        );
    }
}
