mod support;

use std::collections::HashSet;
use support::*;
use tero_core::{
    ArgMode, BlockEnd, Element, EvidenceRef, Expr, FieldDef, Function, FunctionId, FunctionKind,
    LocalId, Operand, RegionId, Stmt, TypeDef, TypeId, TypeKind,
};

const POINT: TypeId = TypeId(6);
const ARRAY: TypeId = TypeId(7);
const MAP: TypeId = TypeId(8);
const SET: TypeId = TypeId(9);
const CALLBACK: TypeId = TypeId(10);
const BOXED: TypeId = TypeId(11);
const CONSOLE_RECORD: EvidenceRef = EvidenceRef::Installed(RegionId(0));

fn probe(name: &str, ty: Option<TypeId>) -> Function {
    let params: Vec<_> = ty.into_iter().map(|ty| ("input", ty)).collect();
    let mut f = function(
        declared(name, &params, &[], 0, INT, None),
        block(vec![], BlockEnd::Unreachable(main_span())),
    );
    f.instance.type_args = ty.into_iter().collect();
    if ty == Some(CALLBACK) {
        f.instance.callback_suspends.push(false);
    }
    f
}

#[derive(Default)]
struct Fixture {
    functions: Vec<Function>,
    locals: Vec<(String, TypeId)>,
    statements: Vec<Stmt>,
}

impl Fixture {
    fn add(&mut self, f: Function) -> u32 {
        self.functions.push(f);
        self.functions.len() as u32
    }

    fn bind(&mut self, ty: TypeId, value: Expr) -> Operand {
        let id = self.locals.len() as u32 + 1;
        self.locals.push((format!("v{id}"), ty));
        self.statements.push(let_(id, value));
        local(id)
    }

    fn run(mut self, name: &str, observations: Vec<Operand>) -> Vec<i64> {
        let parts = observations
            .into_iter()
            .flat_map(|value| [int_part(value), text(" ")])
            .collect();
        let output = self.bind(STRING, Expr::Interpolate { parts });
        self.statements.push(print(CONSOLE_RECORD, output));
        let locals: Vec<_> = self
            .locals
            .iter()
            .map(|(name, ty)| (name.as_str(), *ty))
            .collect();
        let main = console_main(&locals, self.statements, exit_success());
        let mut p = program(vec![], 0);
        for (name, kind) in [
            (
                "Point",
                TypeKind::Record {
                    fields: vec![FieldDef {
                        name: "x".into(),
                        ty: INT,
                    }],
                },
            ),
            ("Array", TypeKind::Array(INT)),
            ("Map", TypeKind::Map(INT, INT)),
            ("Set", TypeKind::Set(INT)),
            (
                "Callback",
                TypeKind::Function {
                    params: vec![],
                    result: INT,
                },
            ),
            (
                "Boxed",
                TypeKind::Record {
                    fields: vec![FieldDef {
                        name: "point".into(),
                        ty: POINT,
                    }],
                },
            ),
        ] {
            p.types.push(TypeDef {
                name: name.into(),
                kind,
            });
        }
        p.functions.push(main);
        p.functions.extend(self.functions);
        p.finalize();
        let (written, rest) = printed(&run_everywhere(name, &emit_valid(&p), &Host::Web));
        assert_eq!(rest, [exit_line(0)], "[memory.value.semantics]");
        written
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect()
    }
}

fn read(id: u32, args: Vec<Operand>) -> Expr {
    Expr::Call(call(id, args, vec![], INT))
}

fn point(value: Operand) -> Expr {
    Expr::Record {
        ty: POINT,
        fields: vec![value],
    }
}

fn x(value: Operand) -> Expr {
    Expr::Field {
        ty: POINT,
        field: 0,
        value,
    }
}

#[test]
fn o5_nonconsuming_record_update_does_not_overwrite_the_base() {
    let mut f = Fixture::default();
    let top = f.add(probe("probe_stack_top", None));
    let address = f.add(probe("probe_storage_address", Some(POINT)));
    let original = f.bind(POINT, point(int(42)));
    let before = f.bind(INT, read(address, vec![original.clone()]));
    let start = f.bind(INT, read(top, vec![]));
    let updated = f.bind(
        POINT,
        Expr::RecordUpdate {
            ty: POINT,
            base: original.clone(),
            fields: vec![(0, int(7))],
            consumes: false,
        },
    );
    let end = f.bind(INT, read(top, vec![]));
    let after = f.bind(INT, read(address, vec![updated.clone()]));
    let old_x = f.bind(INT, x(original));
    let new_x = f.bind(INT, x(updated));
    let values = f.run("o5", vec![before, start, after, end, old_x, new_x]);
    let [base, start, changed, end, old_x, new_x] = values[..] else {
        panic!("observations")
    };
    assert!(
        base < start && start <= changed && changed < end,
        "[memory.reuse.in_place]"
    );
    assert_eq!((old_x, new_x), (42, 7), "[memory.value.semantics]");
}

#[test]
fn o6_every_dynamic_constructor_gives_distinct_live_roots() {
    let mut f = Fixture::default();
    let top = f.add(probe("probe_stack_top", None));
    let mut closure = function(
        declared("read_number", &[], &[("n", INT)], 0, INT, None),
        block(vec![], yield_operand(local(0))),
    );
    closure.kind = FunctionKind::FunctionValue;
    closure.captures = vec![LocalId(0)];
    let closure = FunctionId(f.add(closure));
    let n = f.bind(INT, Expr::Operand(int(23)));
    let start = f.bind(INT, read(top, vec![]));
    let mut roots = vec![];
    for (ty, build) in [
        (POINT, point(n.clone())),
        (
            EXIT_CODE,
            Expr::Variant {
                ty: EXIT_CODE,
                variant: 1,
                fields: vec![n.clone()],
            },
        ),
        (
            ARRAY,
            Expr::Array {
                ty: ARRAY,
                items: vec![Element::Item(n.clone())],
            },
        ),
        (
            MAP,
            Expr::Map {
                ty: MAP,
                entries: vec![(n.clone(), int(9))],
            },
        ),
        (
            SET,
            Expr::Set {
                ty: SET,
                items: vec![n.clone()],
            },
        ),
        (
            STRING,
            Expr::Interpolate {
                parts: vec![int_part(n.clone())],
            },
        ),
        (
            CALLBACK,
            Expr::Closure {
                function: closure,
                captures: vec![n],
                evidence: vec![],
            },
        ),
    ] {
        let address = f.add(probe("probe_storage_address", Some(ty)));
        for _ in 0..2 {
            let value = f.bind(ty, build.clone());
            roots.push((address, value));
        }
    }
    let end = f.bind(INT, read(top, vec![]));
    let mut observations = vec![start, end];
    for (address, value) in roots {
        observations.push(f.bind(INT, read(address, vec![value])));
    }
    let values = f.run("o6", observations);
    let [start, end, ref addresses @ ..] = values[..] else {
        panic!("stack bounds")
    };
    assert_eq!(addresses.len(), 14);
    assert!(
        addresses.iter().all(|p| (start..end).contains(p)),
        "[memory.alloc.model] {values:?}"
    );
    assert_eq!(
        addresses.iter().collect::<HashSet<_>>().len(),
        14,
        "[memory.value.semantics] {values:?}"
    );
}

#[test]
fn o1_a_borrowed_block_stays_below_the_mark_across_tail_calls_and_return() {
    let mut f = Fixture::default();
    let top = f.add(probe("probe_stack_top", None));
    let mark = f.add(probe("probe_frame_mark", None));
    let address = f.add(probe("probe_storage_address", Some(POINT)));
    let loop_id = f.functions.len() as u32 + 1;
    let param = EvidenceRef::Param(0);
    let step = function(
        declared(
            "step",
            &[("p", POINT), ("more", BOOL), ("last", BOOL)],
            &[
                ("address", INT),
                ("mark", INT),
                ("content", INT),
                ("line", STRING),
            ],
            1,
            POINT,
            Some(0),
        ),
        block(
            vec![
                let_(3, read(address, vec![local(0)])),
                let_(4, read(mark, vec![])),
                let_(5, x(local(0))),
                let_(
                    6,
                    Expr::Interpolate {
                        parts: vec![
                            int_part(local(3)),
                            text(" "),
                            int_part(local(4)),
                            text(" "),
                            int_part(local(5)),
                        ],
                    },
                ),
                print(param, local(6)),
            ],
            yield_expr(if_(
                local(1),
                block(
                    vec![],
                    tail_call(
                        loop_id,
                        vec![local(0), local(2), boolean(false)],
                        vec![param],
                        vec![ArgMode::Borrowed, ArgMode::Scalar, ArgMode::Scalar],
                        POINT,
                    ),
                ),
                block(vec![], yield_operand(local(0))),
                POINT,
            )),
        ),
    );
    f.add(step);
    let p = f.bind(POINT, point(int(723)));
    let start = f.bind(INT, read(address, vec![p.clone()]));
    let checksum = f.bind(INT, x(p.clone()));
    let before = f.bind(INT, read(top, vec![]));
    let returned = f.bind(
        POINT,
        Expr::Call(call(
            loop_id,
            vec![p.clone(), boolean(true), boolean(true)],
            vec![CONSOLE_RECORD],
            POINT,
        )),
    );
    let at = f.bind(INT, read(address, vec![returned]));
    let after = f.bind(INT, x(p));
    let values = f.run("o1", vec![start, before, checksum, at, after]);
    let (observed, caller) = values.split_at(9);
    let [start, before, checksum, at, after] = *caller else {
        panic!("caller observations")
    };
    assert!(start < before, "[memory.scope.lifetime]");
    assert_eq!((start, checksum), (at, after), "[memory.value.semantics]");
    assert_eq!(checksum, 723);
    for &step in observed.as_chunks::<3>().0 {
        assert_eq!(
            step,
            [start, before, checksum],
            "[functions.tail.guaranteed]"
        );
    }
}

#[test]
fn slices_starting_at_zero_never_grant_ownership_over_their_base() {
    for skip_back in [0, 1] {
        let mut p = program(vec![], 0);
        let array = TypeId(p.types.len() as u32);
        p.types.push(TypeDef {
            name: "Array".into(),
            kind: TypeKind::Array(INT),
        });
        p.functions.push(console_main(
            &[("base", array), ("slice", array), ("update", array)],
            vec![
                let_(
                    1,
                    Expr::Array {
                        ty: array,
                        items: vec![Element::Item(int(4)), Element::Item(int(5))],
                    },
                ),
                let_(
                    2,
                    Expr::ArraySlice {
                        value: local(1),
                        ty: array,
                        skip_front: 0,
                        skip_back,
                    },
                ),
                let_(
                    3,
                    Expr::Grow {
                        op: tero_core::GrowOp::Append,
                        ty: array,
                        base: local(2),
                        args: vec![int(6)],
                        consumes: false,
                    },
                ),
            ],
            exit_success(),
        ));
        p.finalize();
        tero_core::validate(&p).expect("valid slice");
        let slice = &mut p.functions[0].locals[2];
        assert_eq!(
            slice.ownership,
            tero_core::Ownership::Borrowed,
            "[memory.reuse.in_place]"
        );
        slice.ownership = tero_core::Ownership::Owned;
        let error = tero_wasm::emit(&p, &sources()).expect_err("a slice is not private");
        assert!(
            error
                .to_string()
                .contains("ownership of l2 cannot be proven"),
            "[memory.value.semantics] {error}"
        );
    }
}

#[test]
fn o4_a_projection_and_a_capturing_closure_survive_the_last_tail_frame() {
    let mut f = Fixture::default();
    let address = f.add(probe("probe_storage_address", Some(POINT)));
    let top = f.add(probe("probe_stack_top", None));
    let mut read_x = function(
        declared("read_x", &[], &[("point", POINT)], 0, INT, None),
        block(vec![], yield_expr(x(local(0)))),
    );
    read_x.kind = FunctionKind::FunctionValue;
    read_x.captures = vec![LocalId(0)];
    let reader = FunctionId(f.add(read_x));
    let mut walk = |name, input, ty, finish| {
        let id = f.functions.len() as u32 + 1;
        f.add(function(
            declared(
                name,
                &[("input", input), ("again", BOOL)],
                &[("temporary", ARRAY)],
                0,
                ty,
                Some(id),
            ),
            block(
                vec![let_(
                    2,
                    Expr::Array {
                        ty: ARRAY,
                        items: vec![Element::Item(int(123)); 64],
                    },
                )],
                yield_expr(if_(
                    local(1),
                    block(
                        vec![],
                        tail_call(
                            id,
                            vec![local(0), boolean(false)],
                            vec![],
                            vec![ArgMode::Borrowed, ArgMode::Scalar],
                            ty,
                        ),
                    ),
                    block(vec![], yield_expr(finish)),
                    ty,
                )),
            ),
        ))
    };
    let identity = walk("identity", POINT, POINT, Expr::Operand(local(0)));
    let project = walk(
        "project",
        BOXED,
        POINT,
        Expr::Field {
            ty: BOXED,
            value: local(0),
            field: 0,
        },
    );
    let capture = walk(
        "capture",
        POINT,
        CALLBACK,
        Expr::Closure {
            function: reader,
            captures: vec![local(0)],
            evidence: vec![],
        },
    );
    let p = f.bind(POINT, point(int(47)));
    let boxed = f.bind(
        BOXED,
        Expr::Record {
            ty: BOXED,
            fields: vec![p.clone()],
        },
    );
    let before = f.bind(INT, read(address, vec![p.clone()]));
    let start = f.bind(INT, read(top, vec![]));
    let from = |id, ty| Expr::Call(call(id, vec![p.clone(), boolean(true)], vec![], ty));
    let same = f.bind(POINT, from(identity, POINT));
    let returned = f.bind(INT, read(address, vec![same]));
    let projection = f.bind(
        POINT,
        Expr::Call(call(project, vec![boxed, boolean(true)], vec![], POINT)),
    );
    let projected = f.bind(INT, read(address, vec![projection]));
    let callback = f.bind(CALLBACK, from(capture, CALLBACK));
    let callback_address = f.add(probe("probe_storage_address", Some(CALLBACK)));
    let block = f.bind(INT, read(callback_address, vec![callback.clone()]));
    let end = f.bind(INT, read(top, vec![]));
    let mut invoke = call(0, vec![], vec![], INT);
    invoke.callee = tero_core::Callee::Closure(callback);
    let from_closure = f.bind(INT, Expr::Call(invoke));
    let after = f.bind(INT, read(address, vec![p.clone()]));
    let original = f.bind(INT, x(p));
    let seen = f.run(
        "o4",
        vec![
            before,
            start,
            returned,
            projected,
            block,
            end,
            from_closure,
            after,
            original,
        ],
    );
    let [
        before,
        start,
        returned,
        projected,
        block,
        end,
        from_closure,
        after,
        original,
    ] = seen[..]
    else {
        panic!("return observations")
    };
    assert_eq!(
        (returned, after),
        (before, before),
        "[memory.value.semantics]"
    );
    assert!(
        before < start && start <= block && block < end,
        "[memory.scope.return]"
    );
    assert_eq!(
        (projected, from_closure, original),
        (before, 47, 47),
        "[memory.copy.invisible]"
    );
}
