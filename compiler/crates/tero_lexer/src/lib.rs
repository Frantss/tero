mod token;

pub use token::{Keyword, LexMode, Punct, Token, TokenKind};

use tero_base::{Diagnostic, Diagnostics, FileKind, Pass, SourceFile, Span};

pub fn lex(file: &SourceFile, diagnostics: &mut Diagnostics) -> Vec<Token> {
    let _mode = LexMode::of(file.kind);
    diagnostics.push(Diagnostic::not_implemented(
        Pass::Lex,
        Span::start_of(file.id),
    ));
    vec![Token {
        kind: TokenKind::Eof,
        span: Span::new(file.id, file.text.len() as u32, file.text.len() as u32),
        space_before: false,
        line: 0,
        end_line: 0,
    }]
}

impl LexMode {
    pub fn of(kind: FileKind) -> LexMode {
        match kind {
            FileKind::Project | FileKind::Module => LexMode::Build,
            FileKind::Test => LexMode::Test,
            FileKind::Source => LexMode::Source,
            FileKind::Library => LexMode::Library,
        }
    }
}
