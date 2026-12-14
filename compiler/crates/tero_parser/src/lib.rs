mod effects;
mod exprs;
mod items;
mod machines;
mod parser;
mod patterns;
mod stmts;
mod testing;
mod types;

#[cfg(test)]
mod tests;

use tero_ast::{FileAst, NodeIdGen};
use tero_base::{Diagnostics, SourceFile};
use tero_lexer::{Token, TokenKind};

pub use crate::parser::NESTING_LIMIT;
use crate::parser::Parser;

pub fn parse(
    file: &SourceFile,
    tokens: &[Token],
    ids: &mut NodeIdGen,
    diagnostics: &mut Diagnostics,
) -> FileAst {
    let fallback;
    let tokens = if tokens.is_empty() {
        fallback = [Token {
            kind: TokenKind::Eof,
            span: file.whole(),
            space_before: false,
            line: 0,
            end_line: 0,
        }];
        &fallback[..]
    } else {
        tokens
    };
    let mut parser = Parser::new(file.kind, tokens, ids);
    let ast = parser.parse_file(file.id);
    for diagnostic in parser.diagnostics {
        diagnostics.push(diagnostic);
    }
    ast
}
