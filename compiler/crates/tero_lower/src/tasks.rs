use tero_core::{Call, CapabilityId};
use tero_types::CallInfo;

use crate::FunctionBuilder;

pub(crate) fn lower_tasks_call(
    function: &mut FunctionBuilder,
    tasks: CapabilityId,
    call: &CallInfo,
) -> Option<Call> {
    let _ = (function, tasks, call);
    None
}
