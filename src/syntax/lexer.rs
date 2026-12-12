use crate::diagnostic::Diagnostic;
use crate::source::FileId;
use crate::syntax::token::Token;

pub fn tokenize(file: FileId, source: &str) -> Result<Vec<Token>, Diagnostic> {
    let _ = (file, source);
    todo!("lexer")
}
