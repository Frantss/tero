use tero_base::{FileId, Span};
use tero_library::HostCapability;

use crate::*;

const BOOL: TypeId = TypeId(0);
const INT: TypeId = TypeId(1);
const UNIT: TypeId = TypeId(3);
const EXIT: TypeId = TypeId(4);
const INTS: TypeId = TypeId(5);
const PAIR: TypeId = TypeId(6);
const OOPS: TypeId = TypeId(7);
const CALLBACK: TypeId = TypeId(8);

fn span() -> Span {
    Span::start_of(FileId(0))
}

fn types() -> Vec<TypeDef> {
    let def = |name: &str, kind| TypeDef {
        name: name.to_string(),
        kind,
    };
    vec![
        def("Bool", TypeKind::Bool),
        def("Int", TypeKind::Int),
        def("String", TypeKind::String),
        def("Unit", TypeKind::Unit),
        def(
            "ExitCode",
            TypeKind::Sum {
                variants: vec![
                    VariantDef {
                        name: "Success".into(),
                        fields: vec![],
                    },
                    VariantDef {
                        name: "Failure".into(),
                        fields: vec![FieldDef {
                            name: "code".into(),
                            ty: INT,
                        }],
                    },
                ],
            },
        ),
        def("Array", TypeKind::Array(INT)),
        def(
            "Pair",
            TypeKind::Record {
                fields: vec![
                    FieldDef {
                        name: "first".into(),
                        ty: INT,
                    },
                    FieldDef {
                        name: "rest".into(),
                        ty: INTS,
                    },
                ],
            },
        ),
        def(
            "Oops",
            TypeKind::Sum {
                variants: vec![VariantDef {
                    name: "Oops".into(),
                    fields: vec![],
                }],
            },
        ),
        def(
            "callback",
            TypeKind::Function {
                params: vec![INT],
                result: INT,
            },
        ),
        def("Pairs", TypeKind::Array(PAIR)),
    ]
}

pub fn local(name: &str, ty: TypeId, ownership: Ownership) -> LocalDecl {
    LocalDecl {
        name: name.to_string(),
        ty,
        ownership,
        span: span(),
    }
}

pub fn read(local: u32) -> Operand {
    Operand::Local {
        local: LocalId(local),
        last_use: false,
    }
}

pub fn last(local: u32) -> Operand {
    Operand::Local {
        local: LocalId(local),
        last_use: true,
    }
}

pub fn int(value: i64) -> Operand {
    Operand::Literal(Literal::Int(value))
}

pub fn block(statements: Vec<Stmt>, end: BlockEnd) -> Block {
    Block {
        scope: ScopeKind::Source,
        statements,
        end,
        span: span(),
    }
}

pub fn yield_(expr: Expr) -> BlockEnd {
    BlockEnd::Yield(Box::new(expr))
}

pub fn let_(local: u32, value: Expr) -> Stmt {
    Stmt::Let {
        local: LocalId(local),
        value,
        span: span(),
    }
}

pub fn function(
    name: &str,
    kind: FunctionKind,
    params: Vec<(&str, TypeId)>,
    result: TypeId,
    extra_locals: Vec<LocalDecl>,
    body: Block,
) -> Function {
    let table = types();
    let mut locals: Vec<LocalDecl> = params
        .iter()
        .map(|(name, ty)| {
            let ownership = if is_scalar_type(&table, *ty) {
                Ownership::Scalar
            } else {
                Ownership::Borrowed
            };
            local(name, *ty, ownership)
        })
        .collect();
    let param_ids = (0..locals.len() as u32).map(LocalId).collect();
    locals.extend(extra_locals);
    Function {
        name: name.to_string(),
        instance: InstanceKey {
            source: name.to_string(),
            definition: None,
            type_args: vec![],
            callback_suspends: vec![],
        },
        kind,
        span: span(),
        params: param_ids,
        captures: vec![],
        evidence: vec![],
        result,
        fails: vec![],
        suspends: false,
        tail_group: None,
        locals,
        body,
    }
}

pub fn success() -> Expr {
    Expr::Variant {
        ty: EXIT,
        variant: 0,
        fields: vec![],
    }
}

pub fn call(callee: Callee, args: Vec<Operand>, result: TypeId) -> Call {
    Call {
        callee,
        args,
        evidence: vec![],
        type_args: Vec::new(),
        result,
        on_failure: vec![],
        suspends: false,
        defects: vec![],
        span: span(),
    }
}

pub fn program_with(functions: Vec<Function>) -> Program {
    let mut all = vec![function(
        "main",
        FunctionKind::Entry,
        vec![],
        EXIT,
        vec![],
        block(vec![], yield_(success())),
    )];
    all.extend(functions);
    Program {
        types: types(),
        brands: vec![],
        capabilities: vec![],
        functions: all,
        handlers: vec![],
        machines: vec![],
        constants: vec![],
        entry: FunctionId(0),
        tests: vec![],
        suites: vec![],
        undecided: vec![],
    }
}

fn refused(program: &Program, expected: &str) {
    match validate(program) {
        Ok(()) => panic!("expected the validator to refuse: {expected}"),
        Err(message) => assert!(
            message.contains(expected),
            "message {message:?} does not contain {expected:?}"
        ),
    }
}

fn minimal() -> Program {
    program_with(vec![])
}

#[test]
fn a_minimal_program_is_valid() {
    validate(&minimal()).unwrap();
}

#[test]
fn entry_must_be_in_range_and_of_kind_entry() {
    let mut program = minimal();
    program.entry = FunctionId(7);
    refused(&program, "entry");
    let mut program = minimal();
    program.functions[0].kind = FunctionKind::Declared;
    refused(&program, "kind Entry");
}

#[test]
fn ids_must_be_in_range() {
    let mut program = minimal();
    program.functions[0].result = TypeId(99);
    refused(&program, "out of range");
    let mut program = minimal();
    program.handlers.push(Handler {
        name: "h".into(),
        capability: CapabilityId(3),
        kind: HandlerKind::Host(HostCapability::Console),
        span: span(),
    });
    refused(&program, "capability");
}

#[test]
fn ownership_must_match_scalar_types() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Owned));
    refused(&program, "scalar type");
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INTS, Ownership::Scalar));
    refused(&program, "non-scalar type");
}

#[test]
fn a_local_is_defined_once() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            let_(0, Expr::Operand(int(2))),
        ],
        yield_(success()),
    );
    refused(&program, "defined twice");
}

#[test]
fn a_local_is_not_read_before_it_is_defined() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0]
        .locals
        .push(local("y", INT, Ownership::Scalar));
    program.functions[0].body = block(
        vec![
            let_(1, Expr::Operand(read(0))),
            let_(0, Expr::Operand(int(1))),
        ],
        yield_(success()),
    );
    refused(&program, "before its definition");
}

#[test]
fn a_local_is_not_read_outside_its_block() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0]
        .locals
        .push(local("y", INT, Ownership::Scalar));
    let inner = block(
        vec![let_(0, Expr::Operand(int(1)))],
        yield_(Expr::Operand(read(0))),
    );
    program.functions[0].body = block(
        vec![
            Stmt::Do {
                value: Expr::Block(inner),
                span: span(),
            },
            let_(1, Expr::Operand(read(0))),
        ],
        yield_(success()),
    );
    refused(&program, "outside its scope");
}

#[test]
fn last_use_must_be_exact() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0]
        .locals
        .push(local("y", INT, Ownership::Scalar));
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            let_(1, Expr::Operand(last(0))),
        ],
        yield_(success()),
    );
    validate(&program).unwrap();
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            let_(1, Expr::Operand(read(0))),
        ],
        yield_(success()),
    );
    refused(&program, "last_use");
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            let_(1, Expr::Operand(last(0))),
            Stmt::Do {
                value: Expr::Operand(read(0)),
                span: span(),
            },
        ],
        yield_(success()),
    );
    refused(&program, "last_use");
}

#[test]
fn a_read_in_a_branch_keeps_the_local_live_for_the_other_reads() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0]
        .locals
        .push(local("c", BOOL, Ownership::Scalar));
    program.functions[0]
        .locals
        .push(local("y", INT, Ownership::Scalar));
    let then = block(vec![], yield_(Expr::Operand(last(0))));
    let otherwise = block(vec![], yield_(Expr::Operand(int(0))));
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            let_(1, Expr::Operand(Operand::Literal(Literal::Bool(true)))),
            let_(
                2,
                Expr::If {
                    condition: last(1),
                    then,
                    otherwise,
                    result: INT,
                },
            ),
        ],
        yield_(success()),
    );
    validate(&program).unwrap();
}

#[test]
fn a_record_update_consumes_exactly_an_owned_last_use_base() {
    let build = |consumes: bool, last_read: bool| {
        let mut program = minimal();
        program.functions[0]
            .locals
            .push(local("p", PAIR, Ownership::Owned));
        program.functions[0]
            .locals
            .push(local("q", PAIR, Ownership::Owned));
        let base = if last_read { last(0) } else { read(0) };
        let mut statements = vec![
            let_(
                0,
                Expr::Record {
                    ty: PAIR,
                    fields: vec![int(1), Operand::Constant(ConstantId(0))],
                },
            ),
            let_(
                1,
                Expr::RecordUpdate {
                    ty: PAIR,
                    base,
                    fields: vec![(0, int(2))],
                    consumes,
                },
            ),
        ];
        if !last_read {
            statements.push(Stmt::Do {
                value: Expr::Operand(read(0)),
                span: span(),
            });
        }
        program.constants.push(Constant {
            name: "empty".into(),
            ty: INTS,
            value: tero_base::Value::Array(vec![].into()),
        });
        program.functions[0].body = block(statements, yield_(success()));
        program
    };
    validate(&build(true, true)).unwrap();
    refused(&build(false, true), "consumes");
    refused(&build(true, false), "consumes");
}

#[test]
fn a_tail_call_is_a_node_in_tail_position_with_one_mode_per_argument() {
    let mut recursive = function(
        "loop",
        FunctionKind::Declared,
        vec![("n", INT)],
        INT,
        vec![],
        block(
            vec![],
            BlockEnd::TailCall(Box::new(TailCall {
                call: call(Callee::Function(FunctionId(1)), vec![read(0)], INT),
                arg_modes: vec![ArgMode::Scalar],
                frontiers: vec![],
            })),
        ),
    );
    recursive.tail_group = Some(0);
    recursive.body = block(
        vec![],
        BlockEnd::TailCall(Box::new(TailCall {
            call: call(Callee::Function(FunctionId(1)), vec![last(0)], INT),
            arg_modes: vec![ArgMode::Scalar],
            frontiers: vec![],
        })),
    );
    let program = program_with(vec![recursive.clone()]);
    validate(&program).unwrap();

    let mut wrong_modes = recursive.clone();
    if let BlockEnd::TailCall(tail) = &mut wrong_modes.body.end {
        tail.arg_modes = vec![];
    }
    refused(&program_with(vec![wrong_modes]), "one argument mode");

    let mut no_group = recursive.clone();
    no_group.tail_group = None;
    refused(&program_with(vec![no_group]), "tail_group");
}

#[test]
fn a_tail_call_is_refused_under_a_with_or_a_catch() {
    let mut recursive = function(
        "loop",
        FunctionKind::Declared,
        vec![("n", INT)],
        INT,
        vec![local("r", INT, Ownership::Scalar)],
        block(vec![], BlockEnd::Unreachable(span())),
    );
    recursive.tail_group = Some(0);
    let tail = block(
        vec![],
        BlockEnd::TailCall(Box::new(TailCall {
            call: call(Callee::Function(FunctionId(1)), vec![last(0)], INT),
            arg_modes: vec![ArgMode::Scalar],
            frontiers: vec![],
        })),
    );
    recursive.body = block(
        vec![],
        yield_(Expr::Catch(Catch {
            region: RegionId(0),
            body: tail,
            handled: vec![],
            error: OOPS,
            result: INT,
        })),
    );
    refused(&program_with(vec![recursive]), "tail position");
}

#[test]
fn a_tail_group_is_a_connected_component() {
    let step = |name: &str, target: u32, group: Option<u32>| {
        let mut f = function(
            name,
            FunctionKind::Declared,
            vec![("n", INT)],
            INT,
            vec![],
            block(
                vec![],
                BlockEnd::TailCall(Box::new(TailCall {
                    call: call(Callee::Function(FunctionId(target)), vec![last(0)], INT),
                    arg_modes: vec![ArgMode::Scalar],
                    frontiers: vec![],
                })),
            ),
        );
        f.tail_group = group;
        f
    };
    refused(
        &program_with(vec![step("a", 1, Some(0)), step("b", 2, Some(0))]),
        "tail_group",
    );
    validate(&program_with(vec![
        step("a", 2, Some(0)),
        step("b", 1, Some(0)),
    ]))
    .unwrap();
    refused(
        &program_with(vec![step("a", 2, Some(0)), step("b", 1, Some(1))]),
        "tail_group",
    );
}

#[test]
fn a_function_that_has_a_suspending_call_must_say_so() {
    let mut waiting = function(
        "waiting",
        FunctionKind::Declared,
        vec![],
        UNIT,
        vec![local("u", UNIT, Ownership::Scalar)],
        block(
            vec![],
            yield_(Expr::Operand(Operand::Literal(Literal::Unit))),
        ),
    );
    waiting.suspends = true;
    let mut caller = function(
        "caller",
        FunctionKind::Declared,
        vec![],
        UNIT,
        vec![],
        block(
            vec![],
            yield_(Expr::Call(call(
                Callee::Function(FunctionId(1)),
                vec![],
                UNIT,
            ))),
        ),
    );
    refused(
        &program_with(vec![waiting.clone(), caller.clone()]),
        "suspends",
    );
    if let BlockEnd::Yield(expr) = &mut caller.body.end
        && let Expr::Call(call) = expr.as_mut()
    {
        call.suspends = true;
    }
    refused(
        &program_with(vec![waiting.clone(), caller.clone()]),
        "does not",
    );
    caller.suspends = true;
    validate(&program_with(vec![waiting, caller])).unwrap();
}

#[test]
fn a_call_matches_its_callee_signature() {
    let callee = function(
        "callee",
        FunctionKind::Declared,
        vec![("n", INT)],
        INT,
        vec![],
        block(vec![], yield_(Expr::Operand(last(0)))),
    );
    let make = |args: Vec<Operand>, result: TypeId| {
        let mut caller = function(
            "caller",
            FunctionKind::Declared,
            vec![],
            result,
            vec![],
            block(
                vec![],
                yield_(Expr::Call(call(
                    Callee::Function(FunctionId(1)),
                    args,
                    result,
                ))),
            ),
        );
        caller.result = result;
        program_with(vec![callee.clone(), caller])
    };
    validate(&make(vec![int(1)], INT)).unwrap();
    refused(&make(vec![], INT), "arguments");
    refused(
        &make(vec![Operand::Literal(Literal::Bool(true))], INT),
        "argument",
    );
    refused(&make(vec![int(1)], BOOL), "result type");
}

#[test]
fn failure_routes_are_one_per_callee_failure_and_end_in_a_listed_failure() {
    let mut failing = function(
        "failing",
        FunctionKind::Declared,
        vec![],
        INT,
        vec![local("e", OOPS, Ownership::Scalar)],
        block(
            vec![let_(
                0,
                Expr::Variant {
                    ty: OOPS,
                    variant: 0,
                    fields: vec![],
                },
            )],
            BlockEnd::Fail {
                value: last(0),
                failure: OOPS,
                exit: FailExit::Function,
                span: span(),
            },
        ),
    );
    failing.fails = vec![OOPS];
    let route = |exit: FailExit| FailRoute {
        failure: OOPS,
        action: FailAction::Exit(exit),
    };
    let make = |routes: Vec<FailRoute>, caller_fails: Vec<TypeId>| {
        let mut c = call(Callee::Function(FunctionId(1)), vec![], INT);
        c.on_failure = routes;
        let mut caller = function(
            "caller",
            FunctionKind::Declared,
            vec![],
            INT,
            vec![],
            block(vec![], yield_(Expr::Call(c))),
        );
        caller.fails = caller_fails;
        program_with(vec![failing.clone(), caller])
    };
    validate(&make(vec![route(FailExit::Function)], vec![OOPS])).unwrap();
    refused(&make(vec![], vec![OOPS]), "one route per failure");
    refused(&make(vec![route(FailExit::Function)], vec![]), "fails line");
    refused(
        &make(vec![route(FailExit::Catch(RegionId(0)))], vec![OOPS]),
        "not enclosing",
    );
}

#[test]
fn host_operations_that_wait_must_suspend() {
    let mut program = minimal();
    program.capabilities.push(Capability {
        name: "Clock".into(),
        tag: None,
        host: Some(HostCapability::Clock),
        operations: vec![OperationSig {
            name: "wait".into(),
            declaration_index: 0,
            type_args: vec![],
            implicit_evidence: vec![],
            params: vec![],
            result: UNIT,
            fails: vec![],
        }],
    });
    program.handlers.push(Handler {
        name: "native_clock".into(),
        capability: CapabilityId(0),
        kind: HandlerKind::Host(HostCapability::Clock),
        span: span(),
    });
    let make = |suspends: bool| {
        let mut program = program.clone();
        program.functions[0].evidence = vec![CapabilityId(0)];
        let mut c = call(
            Callee::Operation {
                capability: CapabilityId(0),
                operation: 0,
                handler: EvidenceRef::Param(0),
            },
            vec![],
            UNIT,
        );
        c.suspends = suspends;
        c.defects = tero_library::host_defects(HostCapability::Clock).to_vec();
        program.functions[0]
            .locals
            .push(local("u", UNIT, Ownership::Scalar));
        program.functions[0].body = block(vec![let_(0, Expr::Call(c))], yield_(success()));
        program.functions[0].suspends = suspends;
        program
    };
    validate(&make(true)).unwrap();
    refused(&make(false), "waits");
}

#[test]
fn a_switch_without_a_default_covers_its_type() {
    let make = |tests: Vec<CaseTest>, on_type: TypeId| {
        let mut program = minimal();
        program.functions[0]
            .locals
            .push(local("x", on_type, Ownership::Scalar));
        program.functions[0]
            .locals
            .push(local("r", INT, Ownership::Scalar));
        let cases = tests
            .into_iter()
            .map(|test| Case {
                test,
                body: block(vec![], yield_(Expr::Operand(int(1)))),
            })
            .collect();
        program.functions[0].params = vec![];
        program.functions[0].body = block(
            vec![
                let_(
                    0,
                    match on_type {
                        BOOL => Expr::Operand(Operand::Literal(Literal::Bool(true))),
                        _ => Expr::Operand(int(1)),
                    },
                ),
                let_(
                    1,
                    Expr::Switch(Switch {
                        on: last(0),
                        on_type,
                        cases,
                        default: None,
                        result: INT,
                    }),
                ),
            ],
            yield_(success()),
        );
        program
    };
    validate(&make(
        vec![CaseTest::Bool(true), CaseTest::Bool(false)],
        BOOL,
    ))
    .unwrap();
    refused(&make(vec![CaseTest::Bool(true)], BOOL), "does not cover");
    validate(&make(
        vec![
            CaseTest::IntRange {
                low: i64::MIN,
                high: -1,
            },
            CaseTest::IntRange {
                low: 0,
                high: i64::MAX,
            },
        ],
        INT,
    ))
    .unwrap();
    refused(
        &make(
            vec![
                CaseTest::IntRange {
                    low: i64::MIN,
                    high: -1,
                },
                CaseTest::IntRange {
                    low: 1,
                    high: i64::MAX,
                },
            ],
            INT,
        ),
        "does not cover",
    );
    refused(&make(vec![CaseTest::Variant(0)], INT), "does not fit");
}

#[test]
fn an_undecided_use_is_listed_in_the_program() {
    let mut program = minimal();
    program.functions[0]
        .locals
        .push(local("b", BOOL, Ownership::Scalar));
    program.functions[0].body = block(
        vec![let_(
            0,
            Expr::Undecided {
                rule: tero_rules::expressions::comparison::COLLECTIONS,
                span: span(),
                operation: Box::new(Expr::Prim {
                    op: PrimOp::Equal(INTS),
                    args: vec![int(1), int(1)],
                    defect: None,
                }),
            },
        )],
        yield_(success()),
    );
    refused(&program, "Program.undecided");
    program.undecided.push(UndecidedUse {
        rule: tero_rules::expressions::comparison::COLLECTIONS,
        span: span(),
    });
    validate(&program).unwrap();
}

#[test]
fn instance_keys_are_unique_and_callback_bits_match_the_function_typed_parameters() {
    let a = function(
        "a",
        FunctionKind::Declared,
        vec![("f", CALLBACK)],
        INT,
        vec![],
        block(vec![], yield_(Expr::Operand(int(1)))),
    );
    refused(&program_with(vec![a.clone()]), "callback_suspends");
    let mut fixed = a.clone();
    fixed.instance.callback_suspends = vec![false];
    validate(&program_with(vec![fixed.clone()])).unwrap();
    let mut twin = fixed.clone();
    twin.name = "twin".into();
    refused(
        &program_with(vec![fixed.clone(), twin.clone()]),
        "same instance key",
    );
    twin.instance.definition = Some(7);
    validate(&program_with(vec![fixed, twin])).unwrap();
}

#[test]
fn owned_parameters_need_owned_modes_from_every_tail_call() {
    let mut f = function(
        "fold",
        FunctionKind::Declared,
        vec![("acc", INTS), ("n", INT)],
        INTS,
        vec![local("next", INTS, Ownership::Owned)],
        block(vec![], BlockEnd::Unreachable(span())),
    );
    f.tail_group = Some(0);
    f.body = block(
        vec![let_(
            2,
            Expr::Grow {
                op: GrowOp::Append,
                ty: INTS,
                base: last(0),
                args: vec![read(1)],
                consumes: true,
            },
        )],
        BlockEnd::TailCall(Box::new(TailCall {
            call: call(
                Callee::Function(FunctionId(1)),
                vec![last(2), last(1)],
                INTS,
            ),
            arg_modes: vec![ArgMode::Reuses(LocalId(0)), ArgMode::Scalar],
            frontiers: vec![],
        })),
    );
    f.locals[0].ownership = Ownership::Owned;
    validate(&program_with(vec![f.clone()])).unwrap();

    let mut borrowed_mode = f.clone();
    if let BlockEnd::TailCall(tail) = &mut borrowed_mode.body.end {
        tail.arg_modes[0] = ArgMode::Borrowed;
    }
    refused(&program_with(vec![borrowed_mode]), "derived");

    let mut owned_without_group = f.clone();
    owned_without_group.tail_group = None;
    refused(&program_with(vec![owned_without_group]), "tail_group");
}

#[test]
fn the_printer_gives_a_stable_text() {
    let text = print_program(&minimal());
    let expected = "types
  t0 Bool
  t1 Int
  t2 String
  t3 Unit
  t4 sum ExitCode = Success | Failure { code: Int }
  t5 Array<Int>
  t6 record Pair { first: Int, rest: Array<Int> }
  t7 sum Oops = Oops
  t8 (Int) => Int
  t9 Array<Pair>
capabilities
handlers
entry f0
fn f0 main() -> ExitCode
  kind Entry; suspends false; tail_group -
  instance main <> []
  evidence []; captures []; fails []
  body source {
    yield variant ExitCode#0 ()
  }
";
    assert_eq!(text, expected);
    assert_eq!(minimal().dump(), text);
}

#[test]
fn finalize_completes_a_hand_built_program() {
    let mut program = minimal();
    program.capabilities.push(Capability {
        name: "Console".into(),
        tag: None,
        host: Some(HostCapability::Console),
        operations: vec![OperationSig {
            name: "print".into(),
            declaration_index: 0,
            type_args: vec![],
            implicit_evidence: vec![],
            params: vec![INT],
            result: UNIT,
            fails: vec![],
        }],
    });
    program.handlers.push(Handler {
        name: "native_console".into(),
        capability: CapabilityId(0),
        kind: HandlerKind::Host(HostCapability::Console),
        span: span(),
    });
    program.functions[0].evidence = vec![CapabilityId(0)];
    program.functions[0]
        .locals
        .push(local("x", INT, Ownership::Scalar));
    program.functions[0].body = block(
        vec![
            let_(0, Expr::Operand(int(1))),
            Stmt::Do {
                value: Expr::Call(call(
                    Callee::Operation {
                        capability: CapabilityId(0),
                        operation: 0,
                        handler: EvidenceRef::Param(0),
                    },
                    vec![read(0)],
                    UNIT,
                )),
                span: span(),
            },
        ],
        yield_(success()),
    );
    assert!(validate(&program).is_err());
    program.finalize();
    validate(&program).unwrap();
}
