use tero_base::{Diagnostics, Pass};
use tero_types::{Builtins, CatchError, CatchInfo, Ty, TyId, TypeTable, TypedProgram};

use crate::CheckInput;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    input.not_implemented(Pass::Failures, diagnostics);
}

pub fn catch_result(
    types: &mut TypeTable,
    builtins: &Builtins,
    value: TyId,
    call_fails: &[TyId],
    named: Option<&[TyId]>,
) -> Result<CatchInfo, CatchError> {
    if call_fails.is_empty() {
        return Err(CatchError::NothingToCatch);
    }
    let handled: Vec<TyId> = named.unwrap_or(call_fails).to_vec();
    let unknown: Vec<TyId> = handled
        .iter()
        .copied()
        .filter(|ty| !call_fails.contains(ty))
        .collect();
    if !unknown.is_empty() {
        return Err(CatchError::NotFailedWith(unknown));
    }
    let rest: Vec<TyId> = call_fails
        .iter()
        .copied()
        .filter(|ty| !handled.contains(ty))
        .collect();
    let error = types.union(&handled).map_err(CatchError::Union)?;
    let result = types.intern(Ty::Named {
        def: builtins.result,
        args: vec![value, error],
    });
    Ok(CatchInfo {
        handled,
        rest,
        error,
        result,
    })
}
