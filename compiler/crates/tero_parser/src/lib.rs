use tero_ast::{FileAst, NodeIdGen};
use tero_base::{Diagnostic, Diagnostics, Pass, SourceFile, Span};
use tero_lexer::Token;

pub fn parse(
    file: &SourceFile,
    tokens: &[Token],
    ids: &mut NodeIdGen,
    diagnostics: &mut Diagnostics,
) -> FileAst {
    let _ = (tokens, ids);
    diagnostics.push(Diagnostic::not_implemented(
        Pass::Parse,
        Span::start_of(file.id),
    ));
    FileAst {
        file: file.id,
        imports: Vec::new(),
        items: Vec::new(),
    }
}
