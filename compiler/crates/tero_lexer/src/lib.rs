mod lexer;
mod number;
mod scan;
mod string;
mod time;
mod token;
mod word;

#[cfg(test)]
mod tests;

pub use token::{Keyword, LexMode, Punct, Token, TokenKind};

use tero_base::{Diagnostics, FileKind, SourceFile};

pub fn lex(file: &SourceFile, diagnostics: &mut Diagnostics) -> Vec<Token> {
    lexer::Lexer::new(file, LexMode::of(file.kind), diagnostics).run()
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
