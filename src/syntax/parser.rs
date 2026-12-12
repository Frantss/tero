use crate::diagnostic::Diagnostic;
use crate::source::FileId;
use crate::syntax::ast;

pub fn parse(file: FileId, source: &str, next_node_id: &mut u32) -> Result<ast::File, Vec<Diagnostic>> {
    let _ = (file, source, next_node_id);
    todo!("parser")
}
