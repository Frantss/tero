use crate::tests::{block, call, function, int, let_, local, program_with, read, yield_};
use crate::*;

const BOOL: TypeId = TypeId(0);
const INT: TypeId = TypeId(1);
const UNIT: TypeId = TypeId(3);
const INTS: TypeId = TypeId(5);
const PAIR: TypeId = TypeId(6);

fn tail(target: u32, args: Vec<Operand>, result: TypeId) -> BlockEnd {
    BlockEnd::TailCall(Box::new(TailCall {
        call: call(Callee::Function(FunctionId(target)), args, result),
        arg_modes: vec![],
    }))
}

fn finalized(functions: Vec<Function>) -> Program {
    let mut program = program_with(functions);
    finalize_ownership(&mut program.functions, &program.types, &program.constants);
    program
}

fn modes_of(function: &Function) -> Vec<ArgMode> {
    fn find(block: &Block) -> Option<Vec<ArgMode>> {
        if let BlockEnd::TailCall(tail) = &block.end {
            return Some(tail.arg_modes.clone());
        }
        if let BlockEnd::Yield(expr) = &block.end {
            return match expr.as_ref() {
                Expr::If {
                    then, otherwise, ..
                } => find(then).or_else(|| find(otherwise)),
                Expr::Switch(switch) => switch
                    .cases
                    .iter()
                    .find_map(|case| find(&case.body))
                    .or_else(|| switch.default.as_ref().and_then(find)),
                _ => None,
            };
        }
        None
    }
    find(&function.body).expect("a tail call")
}

fn ownership(function: &Function, local: u32) -> Ownership {
    function.locals[local as usize].ownership
}

fn counting_loop(
    name: &str,
    params: Vec<(&str, TypeId)>,
    body_locals: Vec<LocalDecl>,
    then_value: Operand,
    statements: Vec<Stmt>,
    end: BlockEnd,
    result: TypeId,
) -> Function {
    let done = params.len() as u32;
    let mut locals = vec![local("done", BOOL, Ownership::Scalar)];
    locals.extend(body_locals);
    let compare = let_(
        done,
        Expr::Prim {
            op: PrimOp::GreaterEqual(INT),
            args: vec![read(1), read(2)],
            defect: None,
        },
    );
    function(
        name,
        FunctionKind::Declared,
        params,
        result,
        locals,
        block(
            vec![compare],
            yield_(Expr::If {
                condition: read(done),
                then: block(vec![], yield_(Expr::Operand(then_value))),
                otherwise: block(statements, end),
                result,
            }),
        ),
    )
}

#[test]
fn an_accumulator_loop_appending_to_an_array_reuses_the_accumulator() {
    let next = local("next", INTS, Ownership::Owned);
    let step = local("step", INT, Ownership::Scalar);
    let f = counting_loop(
        "build",
        vec![("acc", INTS), ("i", INT), ("n", INT)],
        vec![next, step],
        read(0),
        vec![
            let_(
                4,
                Expr::Grow {
                    op: GrowOp::Append,
                    ty: INTS,
                    base: read(0),
                    args: vec![read(1)],
                    consumes: false,
                },
            ),
            let_(
                5,
                Expr::Prim {
                    op: PrimOp::IntAdd,
                    args: vec![read(1), int(1)],
                    defect: None,
                },
            ),
        ],
        tail(1, vec![read(4), read(5), read(2)], INTS),
        INTS,
    );
    let program = finalized(vec![f]);
    let build = &program.functions[1];
    assert_eq!(build.tail_group, Some(0));
    assert_eq!(ownership(build, 0), Ownership::Owned);
    assert_eq!(
        modes_of(build),
        vec![
            ArgMode::Reuses(LocalId(0)),
            ArgMode::Scalar,
            ArgMode::Scalar
        ]
    );
    validate(&program).unwrap();
    let text = print_program(&program);
    assert!(text.contains("consumes true"), "{text}");
    assert!(text.contains("modes [reuses l0, scalar, scalar]"), "{text}");
}

#[test]
fn a_record_fold_over_a_borrowed_array_reuses_the_record_and_borrows_the_slice() {
    let mut f = function(
        "fold",
        FunctionKind::Declared,
        vec![("items", INTS), ("acc", PAIR)],
        PAIR,
        vec![
            local("first", INT, Ownership::Scalar),
            local("rest", INTS, Ownership::Borrowed),
            local("total", INT, Ownership::Scalar),
            local("sum", INT, Ownership::Scalar),
            local("next", PAIR, Ownership::Owned),
        ],
        block(
            vec![],
            BlockEnd::Unreachable(tero_base::Span::start_of(tero_base::FileId(0))),
        ),
    );
    let nonempty = block(
        vec![
            let_(
                2,
                Expr::ArrayItem {
                    value: read(0),
                    ty: INTS,
                    index: ArrayIndex::FromFront(0),
                },
            ),
            let_(
                3,
                Expr::ArraySlice {
                    value: read(0),
                    ty: INTS,
                    skip_front: 1,
                    skip_back: 0,
                },
            ),
            let_(
                4,
                Expr::Field {
                    value: read(1),
                    ty: PAIR,
                    field: 0,
                },
            ),
            let_(
                5,
                Expr::Prim {
                    op: PrimOp::IntAdd,
                    args: vec![read(4), read(2)],
                    defect: None,
                },
            ),
            let_(
                6,
                Expr::RecordUpdate {
                    ty: PAIR,
                    base: read(1),
                    fields: vec![(0, read(5))],
                    consumes: false,
                },
            ),
        ],
        BlockEnd::TailCall(Box::new(TailCall {
            call: call(
                Callee::Function(FunctionId(1)),
                vec![read(3), read(6)],
                PAIR,
            ),
            arg_modes: vec![],
        })),
    );
    let empty = block(vec![], yield_(Expr::Operand(read(1))));
    f.body = block(
        vec![],
        yield_(Expr::Switch(Switch {
            on: read(0),
            on_type: INTS,
            cases: vec![
                Case {
                    test: CaseTest::ArrayLength {
                        length: 1,
                        or_more: true,
                    },
                    body: nonempty,
                },
                Case {
                    test: CaseTest::ArrayLength {
                        length: 0,
                        or_more: false,
                    },
                    body: empty,
                },
            ],
            default: None,
            result: PAIR,
        })),
    );
    let program = finalized(vec![f]);
    let fold = &program.functions[1];
    assert_eq!(ownership(fold, 0), Ownership::Borrowed);
    assert_eq!(ownership(fold, 1), Ownership::Owned);
    assert_eq!(
        modes_of(fold),
        vec![ArgMode::Borrowed, ArgMode::Reuses(LocalId(1))]
    );
    validate(&program).unwrap();
}

#[test]
fn a_string_build_passes_the_new_string_as_fresh() {
    let string = TypeId(2);
    let piece = local("piece", string, Ownership::Owned);
    let next = local("next", string, Ownership::Owned);
    let step = local("step", INT, Ownership::Scalar);
    let mut f = counting_loop(
        "text",
        vec![("acc", string), ("i", INT), ("n", INT)],
        vec![piece, next, step],
        read(0),
        vec![
            let_(
                4,
                Expr::Interpolate {
                    parts: vec![TextPart::Value {
                        value: read(1),
                        ty: INT,
                    }],
                },
            ),
            let_(
                5,
                Expr::Interpolate {
                    parts: vec![
                        TextPart::Value {
                            value: read(0),
                            ty: string,
                        },
                        TextPart::Value {
                            value: read(4),
                            ty: string,
                        },
                    ],
                },
            ),
            let_(
                6,
                Expr::Prim {
                    op: PrimOp::IntAdd,
                    args: vec![read(1), int(1)],
                    defect: None,
                },
            ),
        ],
        tail(1, vec![read(5), read(6), read(2)], string),
        string,
    );
    f.result = string;
    let program = finalized(vec![f]);
    let text = &program.functions[1];
    assert_eq!(ownership(text, 0), Ownership::Owned);
    assert_eq!(
        modes_of(text),
        vec![ArgMode::Fresh, ArgMode::Scalar, ArgMode::Scalar]
    );
    validate(&program).unwrap();
}

#[test]
fn mutual_tail_recursion_shares_one_group_and_owns_the_record() {
    let make = |name: &str, target: u32| {
        let mut f = function(
            name,
            FunctionKind::Declared,
            vec![("acc", PAIR), ("n", INT)],
            PAIR,
            vec![
                local("next", PAIR, Ownership::Owned),
                local("m", INT, Ownership::Scalar),
            ],
            block(
                vec![],
                BlockEnd::Unreachable(tero_base::Span::start_of(tero_base::FileId(0))),
            ),
        );
        f.body = block(
            vec![
                let_(
                    2,
                    Expr::RecordUpdate {
                        ty: PAIR,
                        base: read(0),
                        fields: vec![(0, read(1))],
                        consumes: false,
                    },
                ),
                let_(
                    3,
                    Expr::Prim {
                        op: PrimOp::IntSubtract,
                        args: vec![read(1), int(1)],
                        defect: None,
                    },
                ),
            ],
            BlockEnd::TailCall(Box::new(TailCall {
                call: call(
                    Callee::Function(FunctionId(target)),
                    vec![read(2), read(3)],
                    PAIR,
                ),
                arg_modes: vec![],
            })),
        );
        f
    };
    let program = finalized(vec![make("ping", 2), make("pong", 1)]);
    assert_eq!(program.functions[1].tail_group, Some(0));
    assert_eq!(program.functions[2].tail_group, Some(0));
    for index in 1..=2 {
        assert_eq!(ownership(&program.functions[index], 0), Ownership::Owned);
        assert_eq!(
            modes_of(&program.functions[index]),
            vec![ArgMode::Reuses(LocalId(0)), ArgMode::Scalar]
        );
    }
    validate(&program).unwrap();
}

#[test]
fn a_dead_temporary_between_the_accumulator_and_the_piece_does_not_stop_reuse() {
    let scratch = local("scratch", INTS, Ownership::Owned);
    let piece = local("piece", INT, Ownership::Scalar);
    let next = local("next", INTS, Ownership::Owned);
    let step = local("step", INT, Ownership::Scalar);
    let f = counting_loop(
        "build",
        vec![("acc", INTS), ("i", INT), ("n", INT)],
        vec![scratch, piece, next, step],
        read(0),
        vec![
            let_(
                4,
                Expr::Array {
                    ty: INTS,
                    items: vec![Element::Item(read(1)), Element::Item(read(1))],
                },
            ),
            let_(
                5,
                Expr::ArrayItem {
                    value: read(4),
                    ty: INTS,
                    index: ArrayIndex::FromFront(0),
                },
            ),
            let_(
                6,
                Expr::Grow {
                    op: GrowOp::Append,
                    ty: INTS,
                    base: read(0),
                    args: vec![read(5)],
                    consumes: false,
                },
            ),
            let_(
                7,
                Expr::Prim {
                    op: PrimOp::IntAdd,
                    args: vec![read(1), int(1)],
                    defect: None,
                },
            ),
        ],
        tail(1, vec![read(6), read(7), read(2)], INTS),
        INTS,
    );
    let program = finalized(vec![f]);
    let build = &program.functions[1];
    assert_eq!(
        modes_of(build),
        vec![
            ArgMode::Reuses(LocalId(0)),
            ArgMode::Scalar,
            ArgMode::Scalar
        ]
    );
    assert_eq!(ownership(build, 4), Ownership::Owned);
    assert_eq!(ownership(build, 5), Ownership::Scalar);
    validate(&program).unwrap();
}

#[test]
fn a_function_value_never_owns_its_parameters() {
    let mut f = function(
        "closure",
        FunctionKind::FunctionValue,
        vec![("items", INTS)],
        UNIT,
        vec![],
        block(
            vec![],
            yield_(Expr::Operand(Operand::Literal(Literal::Unit))),
        ),
    );
    f.instance.source = "closure".into();
    let program = finalized(vec![f]);
    assert_eq!(ownership(&program.functions[1], 0), Ownership::Borrowed);
}

#[test]
fn a_local_is_not_consumed_while_a_view_of_it_is_still_read() {
    let mut f = function(
        "views",
        FunctionKind::Declared,
        vec![("acc", INTS)],
        INTS,
        vec![
            local("rest", INTS, Ownership::Borrowed),
            local("next", INTS, Ownership::Owned),
            local("copy", INTS, Ownership::Owned),
        ],
        block(
            vec![],
            BlockEnd::Unreachable(tero_base::Span::start_of(tero_base::FileId(0))),
        ),
    );
    f.body = block(
        vec![
            let_(
                1,
                Expr::ArraySlice {
                    value: read(0),
                    ty: INTS,
                    skip_front: 1,
                    skip_back: 0,
                },
            ),
            let_(
                2,
                Expr::Grow {
                    op: GrowOp::Append,
                    ty: INTS,
                    base: read(0),
                    args: vec![int(1)],
                    consumes: false,
                },
            ),
            let_(
                3,
                Expr::Array {
                    ty: INTS,
                    items: vec![Element::Spread(read(1))],
                },
            ),
        ],
        yield_(Expr::Operand(read(2))),
    );
    let mut program = program_with(vec![f]);
    program.functions[1].tail_group = None;
    finalize_ownership(&mut program.functions, &program.types, &program.constants);
    let text = print_program(&program);
    assert!(
        text.contains("grow append Array<Int> base l0 args [1i] consumes false"),
        "{text}"
    );
    assert!(text.contains("array_slice l0 skip 1..0"), "{text}");
    validate(&program).unwrap();
}

fn copies(program: &Program) -> Vec<&Function> {
    program
        .functions
        .iter()
        .filter(|f| f.instance.source == "$copy")
        .collect()
}

fn unreachable_body() -> Block {
    block(
        vec![],
        BlockEnd::Unreachable(tero_base::Span::start_of(tero_base::FileId(0))),
    )
}

#[test]
fn an_owned_local_passed_twice_is_copied_for_one_of_the_arguments() {
    let mut f = function(
        "twice",
        FunctionKind::Declared,
        vec![("a", INTS), ("b", INTS), ("n", INT)],
        INTS,
        vec![
            local("fresh", INTS, Ownership::Owned),
            local("m", INT, Ownership::Scalar),
        ],
        unreachable_body(),
    );
    f.body = block(
        vec![
            let_(
                3,
                Expr::Array {
                    ty: INTS,
                    items: vec![Element::Spread(read(0))],
                },
            ),
            let_(
                4,
                Expr::Prim {
                    op: PrimOp::IntSubtract,
                    args: vec![read(2), int(1)],
                    defect: None,
                },
            ),
        ],
        tail(1, vec![read(3), read(3), read(4)], INTS),
    );
    let program = finalized(vec![f]);
    assert_eq!(program.functions[1].tail_group, Some(0));
    assert_eq!(copies(&program).len(), 1);
    assert_eq!(
        modes_of(&program.functions[1]),
        vec![ArgMode::Fresh, ArgMode::Fresh, ArgMode::Scalar]
    );
    validate(&program).unwrap();
}

#[test]
fn a_join_of_a_fresh_and_a_borrowed_value_is_copied_before_a_tail_call() {
    let mut f = function(
        "joined",
        FunctionKind::Declared,
        vec![("acc", INTS), ("other", INTS), ("c", BOOL)],
        INTS,
        vec![
            local("grown", INTS, Ownership::Owned),
            local("pick", INTS, Ownership::Borrowed),
        ],
        unreachable_body(),
    );
    let grown = block(
        vec![let_(
            3,
            Expr::Grow {
                op: GrowOp::Append,
                ty: INTS,
                base: read(0),
                args: vec![int(1)],
                consumes: false,
            },
        )],
        yield_(Expr::Operand(read(3))),
    );
    let other = block(vec![], yield_(Expr::Operand(read(1))));
    f.body = block(
        vec![let_(
            4,
            Expr::If {
                condition: read(2),
                then: grown,
                otherwise: other,
                result: INTS,
            },
        )],
        tail(1, vec![read(4), read(1), read(2)], INTS),
    );
    let program = finalized(vec![f]);
    let joined = &program.functions[1];
    assert_eq!(copies(&program).len(), 1);
    assert_eq!(ownership(joined, 4), Ownership::Borrowed);
    assert_eq!(
        modes_of(joined),
        vec![ArgMode::Fresh, ArgMode::Borrowed, ArgMode::Scalar]
    );
    validate(&program).unwrap();
}

#[test]
fn a_view_of_a_live_local_is_copied_before_a_tail_call() {
    let mut f = function(
        "viewing",
        FunctionKind::Declared,
        vec![("acc", INTS), ("n", INT)],
        INTS,
        vec![
            local("built", INTS, Ownership::Owned),
            local("rest", INTS, Ownership::Borrowed),
        ],
        unreachable_body(),
    );
    f.body = block(
        vec![
            let_(
                2,
                Expr::Array {
                    ty: INTS,
                    items: vec![Element::Item(read(1)), Element::Item(read(1))],
                },
            ),
            let_(
                3,
                Expr::ArraySlice {
                    value: read(2),
                    ty: INTS,
                    skip_front: 1,
                    skip_back: 0,
                },
            ),
        ],
        tail(1, vec![read(3), read(1)], INTS),
    );
    let program = finalized(vec![f]);
    assert_eq!(copies(&program).len(), 1);
    assert_eq!(
        modes_of(&program.functions[1]),
        vec![ArgMode::Fresh, ArgMode::Scalar]
    );
    validate(&program).unwrap();
}

#[test]
fn a_borrowed_argument_into_a_parameter_that_other_calls_own_is_copied() {
    let mut f = function(
        "mixed",
        FunctionKind::Declared,
        vec![("acc", INTS), ("fixed", INTS), ("n", INT)],
        INTS,
        vec![local("grown", INTS, Ownership::Owned)],
        unreachable_body(),
    );
    let then = block(
        vec![let_(
            3,
            Expr::Grow {
                op: GrowOp::Append,
                ty: INTS,
                base: read(0),
                args: vec![int(1)],
                consumes: false,
            },
        )],
        tail(1, vec![read(3), read(1), int(0)], INTS),
    );
    let otherwise = block(vec![], tail(1, vec![read(1), read(1), int(0)], INTS));
    f.body = block(
        vec![],
        yield_(Expr::If {
            condition: Operand::Literal(Literal::Bool(true)),
            then,
            otherwise,
            result: INTS,
        }),
    );
    let program = finalized(vec![f]);
    let mixed = &program.functions[1];
    assert_eq!(ownership(mixed, 0), Ownership::Owned);
    assert_eq!(ownership(mixed, 1), Ownership::Borrowed);
    let text = print_program(&program);
    assert!(
        text.contains("modes [reuses l0, borrowed, scalar]"),
        "{text}"
    );
    assert!(text.contains("modes [fresh, borrowed, scalar]"), "{text}");
    assert_eq!(copies(&program).len(), 1);
    validate(&program).unwrap();
}

#[test]
fn a_closure_keeps_what_it_captures_live() {
    let mut f = function(
        "capturing",
        FunctionKind::Declared,
        vec![("acc", INTS)],
        INTS,
        vec![
            local("keep", TypeId(8), Ownership::Owned),
            local("grown", INTS, Ownership::Owned),
        ],
        unreachable_body(),
    );
    f.body = block(
        vec![
            let_(
                1,
                Expr::Closure {
                    function: FunctionId(0),
                    captures: vec![read(0)],
                    evidence: vec![],
                },
            ),
            let_(
                2,
                Expr::Grow {
                    op: GrowOp::Append,
                    ty: INTS,
                    base: read(0),
                    args: vec![int(1)],
                    consumes: false,
                },
            ),
            Stmt::Do {
                value: Expr::Operand(read(1)),
                span: tero_base::Span::start_of(tero_base::FileId(0)),
            },
        ],
        yield_(Expr::Operand(read(2))),
    );
    let mut parents_probe = f.clone();
    recompute_last_use(&mut parents_probe, &program_with(vec![]).types);
    let grow = parents_probe.body.statements.iter().find_map(|s| match s {
        Stmt::Let {
            value: Expr::Grow { base, .. },
            ..
        } => Some(base.clone()),
        _ => None,
    });
    assert_eq!(grow, Some(read(0)));
}

fn refused_with(program: &Program, expected: &str) {
    let message = validate(program).expect_err("a refusal");
    assert!(message.contains(expected), "{message}");
}

#[test]
fn the_validator_refuses_a_fresh_argument_for_a_borrowed_parameter() {
    let mut f = function(
        "loop_",
        FunctionKind::Declared,
        vec![("acc", INTS), ("n", INT)],
        INTS,
        vec![local("built", INTS, Ownership::Owned)],
        unreachable_body(),
    );
    f.body = block(
        vec![let_(
            2,
            Expr::Array {
                ty: INTS,
                items: vec![Element::Item(read(1))],
            },
        )],
        tail(1, vec![read(2), read(1)], INTS),
    );
    let mut program = finalized(vec![f]);
    validate(&program).unwrap();
    program.functions[1].locals[0].ownership = Ownership::Borrowed;
    refused_with(&program, "does not fit the borrowed parameter");
}

#[test]
fn the_validator_refuses_a_borrowed_argument_for_an_owned_parameter() {
    let mut f = function(
        "loop_",
        FunctionKind::Declared,
        vec![("acc", INTS), ("fixed", INTS)],
        INTS,
        vec![],
        unreachable_body(),
    );
    f.body = block(vec![], tail(1, vec![read(1), read(1)], INTS));
    let mut program = finalized(vec![f]);
    validate(&program).unwrap();
    program.functions[1].locals[0].ownership = Ownership::Owned;
    refused_with(&program, "does not fit the owned parameter");
}

#[test]
fn the_validator_refuses_a_tail_argument_whose_ownership_cannot_be_proven() {
    let mut f = function(
        "joined",
        FunctionKind::Declared,
        vec![("acc", INTS), ("other", INTS), ("c", BOOL)],
        INTS,
        vec![
            local("grown", INTS, Ownership::Owned),
            local("pick", INTS, Ownership::Borrowed),
        ],
        unreachable_body(),
    );
    let grown = block(
        vec![let_(
            3,
            Expr::Grow {
                op: GrowOp::Append,
                ty: INTS,
                base: read(0),
                args: vec![int(1)],
                consumes: false,
            },
        )],
        yield_(Expr::Operand(read(3))),
    );
    let other = block(vec![], yield_(Expr::Operand(read(1))));
    f.body = block(
        vec![let_(
            4,
            Expr::If {
                condition: read(2),
                then: grown,
                otherwise: other,
                result: INTS,
            },
        )],
        tail(1, vec![read(4), read(1), read(2)], INTS),
    );
    let mut program = finalized(vec![f]);
    validate(&program).unwrap();
    let joined = &mut program.functions[1];
    joined.body.statements.pop();
    if let BlockEnd::TailCall(tail) = &mut joined.body.end {
        tail.call.args[0] = read(4);
    }
    refused_with(&program, "cannot be proven");
}
