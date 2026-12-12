use crate::check::program::CheckedProgram;
use crate::core::ir;

pub fn lower(checked: &CheckedProgram) -> ir::Program {
    let _ = checked;
    todo!("lower every definition reachable from main to the Core IR")
}
