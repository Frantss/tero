use std::collections::BTreeSet;

use tero_ast::{Item, TestBody};
use tero_base::Diagnostics;
use tero_resolve::DefId;
use tero_types::{Builtins, CatchError, CatchInfo, Ty, TyId, TypeTable, TypedProgram};

use crate::CheckInput;
use crate::capabilities::Ctx;
use walk::{Boundary, Walker};

mod lines;
#[cfg(test)]
mod tests;
mod walk;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let facts = {
        let ctx = Ctx::new(input, typed);
        let facts = bodies(&ctx, diagnostics);
        lines::operation_lines(&ctx, diagnostics);
        facts
    };
    for (def, fails, cases) in facts {
        let body = typed.bodies.entry(def).or_default();
        body.fails = fails;
        body.cases = cases;
    }
}

type Failures = (DefId, BTreeSet<TyId>, Vec<BTreeSet<TyId>>);

fn bodies(ctx: &Ctx, diagnostics: &mut Diagnostics) -> Vec<Failures> {
    let mut facts = Vec::new();
    for site in ctx.sites() {
        let Some(def) = site.def else { continue };
        let name = ctx.def(def).name.as_str();
        let declared: Vec<TyId> = ctx
            .signature(def)
            .map(|signature| signature.fails.clone())
            .unwrap_or_default();
        match site.item {
            Item::Function(function) => {
                let Some(body) = &function.body else { continue };
                let mut walker = Walker::new(ctx, diagnostics, Boundary::Body, def);
                walker.block(body);
                let outcome = walker.take_outcome();
                let fails = lines::compare(
                    ctx,
                    name,
                    &declared,
                    &function.lines.fails,
                    &outcome,
                    diagnostics,
                );
                facts.push((def, fails, Vec::new()));
            }
            Item::Handler(handler) => {
                let Some(body) = &handler.body else { continue };
                let mut walker = Walker::new(ctx, diagnostics, Boundary::Body, def);
                for setup in &body.setup {
                    walker.let_statement(setup);
                }
                let outcome = walker.take_outcome();
                let fails = lines::compare(
                    ctx,
                    name,
                    &declared,
                    &handler.lines.fails,
                    &outcome,
                    diagnostics,
                );
                facts.push((def, fails, Vec::new()));
                let effect = ctx.resolved_def(handler.capability.id);
                for operation in &body.operations {
                    let mut walker = Walker::new(ctx, diagnostics, Boundary::Body, def);
                    walker.block(&operation.body);
                    let sink = walker.take_outcome().sites;
                    let declared_operation = effect
                        .and_then(|effect| ctx.input.resolved.member(effect, &operation.name.text));
                    if let Some(operation_def) = declared_operation {
                        lines::operation_failures(ctx, operation_def, &sink, diagnostics);
                    }
                }
                if let Some(cleanup) = &body.cleanup {
                    let mut walker = Walker::new(ctx, diagnostics, Boundary::Cleanup, def);
                    walker.block(cleanup);
                }
            }
            Item::HandlerGroup(group) => {
                let mut walker = Walker::new(ctx, diagnostics, Boundary::Body, def);
                for clause in &group.installs {
                    walker.clause_statement(clause);
                }
                let outcome = walker.take_outcome();
                let fails = lines::compare(
                    ctx,
                    name,
                    &declared,
                    &group.lines.fails,
                    &outcome,
                    diagnostics,
                );
                facts.push((def, fails, Vec::new()));
            }
            Item::Test(test) => {
                let fails = test_body_failures(ctx, diagnostics, def, &test.body);
                facts.push((def, fails, Vec::new()));
            }
            Item::Suite(suite) => {
                let cases: Vec<BTreeSet<TyId>> = suite
                    .cases
                    .iter()
                    .map(|case| test_body_failures(ctx, diagnostics, def, &case.body))
                    .collect();
                let fails = cases.iter().flatten().copied().collect();
                facts.push((def, fails, cases));
            }
            _ => {}
        }
    }
    facts
}

fn test_body_failures(
    ctx: &Ctx,
    diagnostics: &mut Diagnostics,
    def: DefId,
    body: &TestBody,
) -> BTreeSet<TyId> {
    let mut walker = Walker::new(ctx, diagnostics, Boundary::Body, def);
    walker.test_body(body);
    walker
        .take_outcome()
        .sites
        .iter()
        .map(|site| site.ty)
        .collect()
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
    let error = match handled.as_slice() {
        [only] => *only,
        _ => types.union(&handled).map_err(CatchError::Union)?,
    };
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

#[cfg(test)]
mod catch_result_tests {
    use tero_resolve::DefId;
    use tero_types::{Builtins, CatchError, Ty, TyId, TypeTable, UnionError};

    use super::catch_result;

    const RESULT: DefId = DefId(1);
    const MAIL: DefId = DefId(10);
    const STORE: DefId = DefId(11);
    const LATE: DefId = DefId(12);
    const UNIT: DefId = DefId(2);

    fn builtins() -> Builtins {
        let any = DefId(3);
        Builtins {
            bool: any,
            int: any,
            float: any,
            decimal: any,
            string: any,
            unit: UNIT,
            never: any,
            array: any,
            map: any,
            set: any,
            non_zero: any,
            option: any,
            result: RESULT,
            ordering: any,
            exit_code: any,
            instant: any,
            zoned_date_time: any,
            date_time: any,
            date: any,
            time: any,
            year_month: any,
            month_day: any,
            duration: any,
            time_zone: any,
            machine: any,
            address: any,
            snapshot: any,
            final_snapshot: any,
            tasks: any,
            timed_out: any,
            machine_ended: any,
            temporal_failure: any,
        }
    }

    fn named(types: &mut TypeTable, def: DefId) -> TyId {
        types.intern(Ty::Named {
            def,
            args: Vec::new(),
        })
    }

    #[test]
    fn a_call_that_cannot_fail_has_nothing_to_catch() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        assert_eq!(
            catch_result(&mut types, &builtins(), value, &[], None),
            Err(CatchError::NothingToCatch)
        );
    }

    #[test]
    fn catch_without_a_list_handles_every_failure_and_leaves_no_rest() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let store = named(&mut types, STORE);
        let info = catch_result(&mut types, &builtins(), value, &[store, mail], None).unwrap();
        assert_eq!(info.handled, vec![store, mail]);
        assert!(info.rest.is_empty());
        let union = types.union(&[mail, store]).unwrap();
        assert_eq!(info.error, union);
        assert_eq!(
            types.get(info.result),
            &Ty::Named {
                def: RESULT,
                args: vec![value, union]
            }
        );
    }

    #[test]
    fn catch_with_a_list_leaves_the_other_failures_as_rest() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let store = named(&mut types, STORE);
        let info = catch_result(
            &mut types,
            &builtins(),
            value,
            &[mail, store],
            Some(&[mail]),
        )
        .unwrap();
        assert_eq!(info.handled, vec![mail]);
        assert_eq!(info.rest, vec![store]);
        assert_eq!(info.error, mail);
        assert_eq!(
            types.get(info.result),
            &Ty::Named {
                def: RESULT,
                args: vec![value, mail]
            }
        );
    }

    #[test]
    fn a_union_of_handled_types_is_in_canonical_order_whatever_the_written_order() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let store = named(&mut types, STORE);
        let late = named(&mut types, LATE);
        let fails = [late, store, mail];
        let first =
            catch_result(&mut types, &builtins(), value, &fails, Some(&[store, mail])).unwrap();
        let second =
            catch_result(&mut types, &builtins(), value, &fails, Some(&[mail, store])).unwrap();
        assert_eq!(first.error, second.error);
        assert_eq!(first.rest, vec![late]);
    }

    #[test]
    fn a_named_type_the_call_cannot_fail_with_is_reported() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let store = named(&mut types, STORE);
        assert_eq!(
            catch_result(&mut types, &builtins(), value, &[mail], Some(&[store])),
            Err(CatchError::NotFailedWith(vec![store]))
        );
    }

    #[test]
    fn a_type_named_twice_is_a_duplicate_union_member() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let store = named(&mut types, STORE);
        assert_eq!(
            catch_result(
                &mut types,
                &builtins(),
                value,
                &[mail, store],
                Some(&[mail, mail])
            ),
            Err(CatchError::Union(UnionError::Duplicate(mail)))
        );
    }

    #[test]
    fn a_function_type_is_not_a_union_member() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let mail = named(&mut types, MAIL);
        let function = types.intern(Ty::Function {
            params: Vec::new(),
            result: value,
        });
        assert_eq!(
            catch_result(
                &mut types,
                &builtins(),
                value,
                &[mail, function],
                Some(&[mail, function])
            ),
            Err(CatchError::Union(UnionError::NotASumType(function)))
        );
    }

    #[test]
    fn a_single_type_parameter_is_its_own_error_type() {
        let mut types = TypeTable::default();
        let value = named(&mut types, UNIT);
        let parameter = types.intern(Ty::Param {
            owner: DefId(20),
            index: 0,
        });
        let info = catch_result(&mut types, &builtins(), value, &[parameter], None).unwrap();
        assert_eq!(info.error, parameter);
        assert!(info.rest.is_empty());
    }
}
