use tero_core::MachineId;
use tero_resolve::DefId;

use crate::{LowerInput, TypeMap};

pub(crate) fn lower_machine(
    input: &LowerInput,
    types: &mut TypeMap,
    machine: DefId,
) -> Option<MachineId> {
    let _ = (input, types, machine);
    None
}
