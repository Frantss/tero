use tero_base::{FileId, Span};
use tero_library::{HostCapability, IntrinsicFunction};

use crate::tests::{block, call, function, int, last, let_, local, program_with, read, yield_};
use crate::*;

const BOOL: TypeId = TypeId(0);
const INT: TypeId = TypeId(1);
const UNIT: TypeId = TypeId(3);
const EXIT: TypeId = TypeId(4);
const INTS: TypeId = TypeId(5);
const PAIR: TypeId = TypeId(6);
const OOPS: TypeId = TypeId(7);

fn span() -> Span {
    Span::start_of(FileId(0))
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

fn success() -> BlockEnd {
    yield_(Expr::Variant {
        ty: EXIT,
        variant: 0,
        fields: vec![],
    })
}

fn main_with(locals: Vec<LocalDecl>, statements: Vec<Stmt>) -> Program {
    let mut program = program_with(vec![]);
    program.functions[0].locals = locals;
    program.functions[0].body = block(statements, success());
    program
}

fn scalar(name: &str, ty: TypeId) -> LocalDecl {
    local(name, ty, Ownership::Scalar)
}

fn owned(name: &str, ty: TypeId) -> LocalDecl {
    local(name, ty, Ownership::Owned)
}

fn console() -> Capability {
    Capability {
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
    }
}

fn with_console(mut program: Program) -> Program {
    program.capabilities.push(console());
    program.handlers.push(Handler {
        name: "native_console".into(),
        capability: CapabilityId(0),
        kind: HandlerKind::Host(HostCapability::Console),
        span: span(),
    });
    program
}

fn print_call(evidence: EvidenceRef) -> Call {
    let mut c = call(
        Callee::Operation {
            capability: CapabilityId(0),
            operation: 0,
            handler: evidence,
        },
        vec![int(1)],
        UNIT,
    );
    c.defects = tero_library::host_defects(HostCapability::Console).to_vec();
    c
}

fn constants_for_pair(program: &mut Program) {
    program.constants.push(Constant {
        name: "empty".into(),
        ty: INTS,
        value: tero_base::Value::Array(vec![].into()),
    });
}

#[test]
fn record_and_variant_values_match_their_types() {
    let record = |fields: Vec<Operand>| {
        main_with(
            vec![owned("p", PAIR)],
            vec![let_(0, Expr::Record { ty: PAIR, fields })],
        )
    };
    refused(&record(vec![int(1)]), "wrong number of fields");
    refused(&record(vec![int(1), int(2)]), "operand has type");
    let variant = |variant: u32, fields: Vec<Operand>| {
        main_with(
            vec![owned("e", EXIT)],
            vec![let_(
                0,
                Expr::Variant {
                    ty: EXIT,
                    variant,
                    fields,
                },
            )],
        )
    };
    refused(&variant(5, vec![]), "out of range");
    refused(&variant(1, vec![]), "wrong number of fields");
}

#[test]
fn projections_stay_inside_their_types() {
    let project = |expr: Expr| {
        let mut program = main_with(
            vec![owned("p", PAIR), scalar("x", INT)],
            vec![
                let_(
                    0,
                    Expr::Record {
                        ty: PAIR,
                        fields: vec![int(1), Operand::Constant(ConstantId(0))],
                    },
                ),
                let_(1, expr),
            ],
        );
        constants_for_pair(&mut program);
        program
    };
    refused(
        &project(Expr::Field {
            value: read(0),
            ty: PAIR,
            field: 9,
        }),
        "field is out of range",
    );
    refused(
        &project(Expr::Field {
            value: read(0),
            ty: INTS,
            field: 0,
        }),
        "not a record",
    );
    refused(
        &project(Expr::VariantField {
            value: read(0),
            ty: EXIT,
            variant: 1,
            field: 4,
        }),
        "out of range",
    );
    refused(
        &project(Expr::UnionMember {
            value: read(0),
            ty: PAIR,
            member: 0,
        }),
        "not a union",
    );
    refused(
        &project(Expr::ArrayItem {
            value: read(0),
            ty: PAIR,
            index: ArrayIndex::FromFront(0),
        }),
        "not an array",
    );
}

#[test]
fn collection_expressions_match_their_element_types() {
    let with = |expr: Expr| main_with(vec![owned("a", INTS)], vec![let_(0, expr)]);
    refused(
        &with(Expr::Array {
            ty: INTS,
            items: vec![Element::Item(Operand::Literal(Literal::Bool(true)))],
        }),
        "operand has type",
    );
    refused(
        &with(Expr::Map {
            ty: INTS,
            entries: vec![],
        }),
        "not a map",
    );
    refused(
        &with(Expr::Set {
            ty: INTS,
            items: vec![],
        }),
        "not a set",
    );
    refused(
        &with(Expr::RecordUpdate {
            ty: INTS,
            base: int(0),
            fields: vec![],
            consumes: false,
        }),
        "not a record",
    );
    refused(
        &with(Expr::Interpolate {
            parts: vec![TextPart::Value {
                value: int(1),
                ty: BOOL,
            }],
        }),
        "operand has type",
    );
}

#[test]
fn conditions_and_switched_values_have_their_types() {
    let branch = || block(vec![], yield_(Expr::Operand(int(1))));
    let mut program = main_with(
        vec![scalar("r", INT)],
        vec![let_(
            0,
            Expr::If {
                condition: int(1),
                then: branch(),
                otherwise: branch(),
                result: INT,
            },
        )],
    );
    refused(&program, "if condition");
    program.functions[0].body.statements = vec![let_(
        0,
        Expr::Switch(Switch {
            on: int(1),
            on_type: BOOL,
            cases: vec![],
            default: Some(branch()),
            result: INT,
        }),
    )];
    refused(&program, "switch");
}

fn closure_function(kind: FunctionKind) -> Function {
    let mut f = function(
        "closure",
        kind,
        vec![("n", INT)],
        INT,
        vec![],
        block(vec![], yield_(Expr::Operand(int(1)))),
    );
    f.instance.source = "closure".into();
    f
}

#[test]
fn a_closure_names_a_function_value_and_supplies_what_it_captures() {
    let build = |kind: FunctionKind, captures: Vec<Operand>, evidence: Vec<EvidenceRef>| {
        let mut program = program_with(vec![closure_function(kind)]);
        program.types.push(TypeDef {
            name: "callback".into(),
            kind: TypeKind::Function {
                params: vec![INT],
                result: INT,
            },
        });
        program.functions[0].locals = vec![owned("f", TypeId(8))];
        program.functions[0].body = block(
            vec![let_(
                0,
                Expr::Closure {
                    function: FunctionId(1),
                    captures,
                    evidence,
                },
            )],
            success(),
        );
        program
    };
    refused(
        &build(FunctionKind::Declared, vec![], vec![]),
        "makes a function value",
    );
    refused(
        &build(FunctionKind::FunctionValue, vec![int(1)], vec![]),
        "wrong number of captures",
    );
    refused(
        &build(
            FunctionKind::FunctionValue,
            vec![],
            vec![EvidenceRef::Param(0)],
        ),
        "wrong number of evidence",
    );
}

fn with_expr(handler: u32, region: u32, scope: ScopeKind, suspends: bool) -> With {
    let mut body = block(vec![], yield_(Expr::Operand(int(1))));
    body.scope = scope;
    With {
        region: RegionId(region),
        handler: HandlerId(handler),
        args: vec![],
        evidence: vec![],
        setup_failure: vec![],
        suspends,
        body,
        result: INT,
        span: span(),
    }
}

#[test]
fn a_with_names_a_handler_and_a_source_scope_body() {
    let build = |with: With| {
        with_console(main_with(
            vec![scalar("r", INT)],
            vec![let_(0, Expr::With(with))],
        ))
    };
    refused(
        &build(with_expr(4, 0, ScopeKind::Source, false)),
        "handler is out of range",
    );
    refused(
        &build(with_expr(0, 0, ScopeKind::Synthetic, false)),
        "source scope",
    );
}

#[test]
fn one_region_is_not_used_by_two_regions_of_a_function() {
    let mut outer = with_expr(0, 0, ScopeKind::Source, false);
    let inner = with_expr(0, 0, ScopeKind::Source, false);
    outer.body = block(
        vec![Stmt::Let {
            local: LocalId(1),
            value: Expr::With(inner),
            span: span(),
        }],
        yield_(Expr::Operand(int(2))),
    );
    let program = with_console(main_with(
        vec![scalar("r", INT), scalar("s", INT)],
        vec![let_(0, Expr::With(outer))],
    ));
    refused(&program, "used twice");
}

#[test]
fn a_catch_body_is_a_source_scope() {
    let mut body = block(vec![], yield_(Expr::Operand(int(1))));
    body.scope = ScopeKind::Synthetic;
    let program = main_with(
        vec![scalar("r", INT)],
        vec![let_(
            0,
            Expr::Catch(Catch {
                region: RegionId(0),
                body,
                handled: vec![OOPS],
                error: OOPS,
                result: INT,
            }),
        )],
    );
    refused(&program, "source scope");
}

#[test]
fn a_fail_end_names_a_failure_the_exit_accepts() {
    let mut program = program_with(vec![]);
    program.functions[0].locals = vec![scalar("e", OOPS)];
    program.functions[0].body = block(
        vec![let_(
            0,
            Expr::Variant {
                ty: OOPS,
                variant: 0,
                fields: vec![],
            },
        )],
        BlockEnd::Fail {
            value: Operand::Local {
                local: LocalId(0),
                last_use: true,
            },
            failure: OOPS,
            exit: FailExit::Function,
            span: span(),
        },
    );
    refused(&program, "fails line");
}

fn failing_callee() -> Function {
    let mut f = function(
        "failing",
        FunctionKind::Declared,
        vec![],
        INT,
        vec![scalar("e", OOPS)],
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
                value: Operand::Local {
                    local: LocalId(0),
                    last_use: true,
                },
                failure: OOPS,
                exit: FailExit::Function,
                span: span(),
            },
        ),
    );
    f.fails = vec![OOPS];
    f
}

fn mapped_program(mapper: Function, route_suspends: bool, caller_suspends: bool) -> Program {
    let mut c = call(Callee::Function(FunctionId(1)), vec![], INT);
    c.on_failure = vec![FailRoute {
        failure: OOPS,
        action: FailAction::Map {
            mapper: FunctionId(2),
            captures: vec![],
            evidence: vec![],
            mapped: OOPS,
            exit: FailExit::Function,
            suspends: route_suspends,
        },
    }];
    let mut caller = function(
        "caller",
        FunctionKind::Declared,
        vec![],
        INT,
        vec![],
        block(vec![], yield_(Expr::Call(c))),
    );
    caller.fails = vec![OOPS];
    caller.suspends = caller_suspends;
    program_with(vec![failing_callee(), mapper, caller])
}

fn mapper(kind: FunctionKind, param: TypeId, suspends: bool) -> Function {
    let mut f = function(
        "mapper",
        kind,
        vec![("error", param)],
        OOPS,
        vec![scalar("e", OOPS)],
        block(
            vec![let_(
                1,
                Expr::Variant {
                    ty: OOPS,
                    variant: 0,
                    fields: vec![],
                },
            )],
            yield_(Expr::Operand(Operand::Local {
                local: LocalId(1),
                last_use: true,
            })),
        ),
    );
    f.suspends = suspends;
    f
}

#[test]
fn a_mapper_route_names_a_function_value_that_takes_the_failure() {
    refused(
        &mapped_program(mapper(FunctionKind::Declared, OOPS, false), false, false),
        "a mapper is a function value",
    );
    refused(
        &mapped_program(
            mapper(FunctionKind::FunctionValue, INT, false),
            false,
            false,
        ),
        "one parameter",
    );
}

#[test]
fn a_mapper_that_suspends_needs_a_route_and_a_function_that_say_so() {
    refused(
        &mapped_program(
            mapper(FunctionKind::FunctionValue, OOPS, true),
            false,
            false,
        ),
        "Map.suspends",
    );
    refused(
        &mapped_program(mapper(FunctionKind::FunctionValue, OOPS, true), true, false),
        "the function says it does not",
    );
}

#[test]
fn a_with_whose_handler_setup_suspends_says_so() {
    let mut program = main_with(vec![scalar("r", INT)], vec![]);
    let mut setup = function(
        "setup",
        FunctionKind::HandlerSetup(HandlerId(0)),
        vec![],
        UNIT,
        vec![],
        block(
            vec![],
            yield_(Expr::Operand(Operand::Literal(Literal::Unit))),
        ),
    );
    setup.suspends = true;
    program.functions.push(setup);
    program.capabilities.push(console());
    program.handlers.push(Handler {
        name: "slow".into(),
        capability: CapabilityId(0),
        kind: HandlerKind::Defined {
            setup: FunctionId(1),
            environment: UNIT,
            operations: vec![],
            cleanup: None,
        },
        span: span(),
    });
    program.capabilities[0].operations.clear();
    program.functions[0].body.statements = vec![let_(
        0,
        Expr::With(with_expr(0, 0, ScopeKind::Source, false)),
    )];
    refused(&program, "With.suspends");
}

#[test]
fn a_defined_handler_has_one_operation_function_per_slot_of_the_right_kind() {
    let mut program = with_console(program_with(vec![]));
    let setup = function(
        "setup",
        FunctionKind::HandlerSetup(HandlerId(1)),
        vec![],
        UNIT,
        vec![],
        block(
            vec![],
            yield_(Expr::Operand(Operand::Literal(Literal::Unit))),
        ),
    );
    program.functions.push(setup);
    program.capabilities.push(Capability {
        name: "Log".into(),
        tag: None,
        host: None,
        operations: vec![OperationSig {
            name: "line".into(),
            declaration_index: 0,
            type_args: vec![],
            implicit_evidence: vec![],
            params: vec![],
            result: UNIT,
            fails: vec![],
        }],
    });
    program.handlers.push(Handler {
        name: "log".into(),
        capability: CapabilityId(1),
        kind: HandlerKind::Defined {
            setup: FunctionId(1),
            environment: UNIT,
            operations: vec![],
            cleanup: None,
        },
        span: span(),
    });
    refused(&program, "operation functions for");
    if let HandlerKind::Defined { operations, .. } = &mut program.handlers[1].kind {
        operations.push(FunctionId(1));
    }
    refused(&program, "operation 0 has the wrong kind");
}

#[test]
fn a_host_handler_belongs_to_the_host_capability_it_names() {
    let mut program = with_console(program_with(vec![]));
    program.handlers[0].kind = HandlerKind::Host(HostCapability::Clock);
    refused(&program, "host handler");
}

#[test]
fn the_operations_of_a_capability_are_sorted_by_declaration_index() {
    let mut program = with_console(program_with(vec![]));
    let mut second = program.capabilities[0].operations[0].clone();
    second.declaration_index = 0;
    program.capabilities[0].operations[0].declaration_index = 3;
    program.capabilities[0].operations.push(second);
    refused(&program, "not sorted");
}

#[test]
fn call_defects_are_the_catalogue_of_the_callee() {
    let operation = |defects: Vec<RuleId>| {
        let mut c = print_call(EvidenceRef::Param(0));
        c.defects = defects;
        let mut program = with_console(program_with(vec![]));
        program.functions[0].evidence = vec![CapabilityId(0)];
        program.functions[0].locals = vec![scalar("u", UNIT)];
        program.functions[0].body = block(vec![let_(0, Expr::Call(c))], success());
        program
    };
    refused(&operation(vec![]), "host catalogue");
    refused(&operation(tero_core_universal()), "universal defect");
    let mut c = call(
        Callee::Intrinsic(IntrinsicFunction::IntAbs),
        vec![int(-1)],
        INT,
    );
    c.defects = vec![];
    let mut program = program_with(vec![]);
    program.functions[0].locals = vec![scalar("x", INT)];
    program.functions[0].body = block(vec![let_(0, Expr::Call(c))], success());
    refused(&program, "catalogue");
}

#[test]
fn type_arguments_of_a_call_belong_to_intrinsics_and_name_known_types() {
    let mut c = call(
        Callee::Intrinsic(IntrinsicFunction::ArrayLength),
        vec![int(1)],
        INT,
    );
    c.type_args = vec![TypeId(9_999)];
    let mut program = program_with(vec![]);
    program.functions[0].locals = vec![scalar("x", INT)];
    program.functions[0].body = block(vec![let_(0, Expr::Call(c))], success());
    refused(&program, "type argument");

    let mut c = call(Callee::Function(FunctionId(0)), vec![], EXIT);
    c.type_args = vec![INT];
    let mut program = program_with(vec![]);
    program.functions[0].locals = vec![local("x", EXIT, Ownership::Owned)];
    program.functions[0].body = block(vec![let_(0, Expr::Call(c))], success());
    refused(&program, "Call.type_args belongs to intrinsic calls");
}

#[test]
fn an_operation_call_carries_no_type_arguments() {
    let build = |type_args: Vec<TypeId>| {
        let mut c = print_call(EvidenceRef::Param(0));
        c.type_args = type_args;
        let mut program = with_console(program_with(vec![]));
        program.functions[0].evidence = vec![CapabilityId(0)];
        program.functions[0].locals = vec![scalar("u", UNIT)];
        program.functions[0].body = block(vec![let_(0, Expr::Call(c))], success());
        program
    };
    validate(&build(vec![])).unwrap();
    refused(
        &build(vec![INT]),
        "Call.type_args belongs to intrinsic calls",
    );
}

fn tero_core_universal() -> Vec<RuleId> {
    UNIVERSAL_DEFECTS.to_vec()
}

#[test]
fn evidence_refers_to_a_parameter_or_an_installed_region() {
    let build = |evidence: EvidenceRef| {
        let mut program = with_console(program_with(vec![]));
        program.functions[0].locals = vec![scalar("u", UNIT)];
        program.functions[0].body =
            block(vec![let_(0, Expr::Call(print_call(evidence)))], success());
        program
    };
    refused(&build(EvidenceRef::Param(3)), "does not exist");
    refused(&build(EvidenceRef::Installed(RegionId(0))), "not installed");
}

#[test]
fn a_function_body_is_a_source_scope() {
    let mut program = program_with(vec![]);
    program.functions[0].body.scope = ScopeKind::Synthetic;
    refused(&program, "source scope");
}

#[test]
fn test_and_suite_entries_name_functions_of_their_kind() {
    let mut program = program_with(vec![]);
    program.tests.push(TestEntry {
        name: "t".into(),
        integration: false,
        function: FunctionId(0),
        span: span(),
    });
    refused(&program, "kind Test");
    let mut program = program_with(vec![]);
    program.suites.push(SuiteDef {
        name: "s".into(),
        params: vec![],
        needs: vec![],
        cases: vec![SuiteCase {
            name: "c".into(),
            function: FunctionId(0),
        }],
    });
    refused(&program, "SuiteCase");
}

fn program_with_test(change: impl FnOnce(&mut Function)) -> Program {
    let mut test = function(
        "test",
        FunctionKind::Test,
        vec![],
        UNIT,
        vec![],
        block(vec![], unit_end()),
    );
    change(&mut test);
    let mut program = program_with(vec![test]);
    program.tests.push(TestEntry {
        name: "t".into(),
        integration: false,
        function: FunctionId(1),
        span: span(),
    });
    program
}

#[test]
fn a_test_entry_takes_nothing_and_returns_unit() {
    validate(&program_with_test(|_| {})).unwrap();
    validate(&program_with_test(|test| {
        test.fails = vec![OOPS];
        test.suspends = true;
    }))
    .unwrap();
    refused(
        &program_with_test(|test| {
            test.locals = vec![scalar("n", INT)];
            test.params = vec![LocalId(0)];
        }),
        "takes parameters",
    );
    refused(
        &program_with_test(|test| {
            test.locals = vec![scalar("n", INT)];
            test.captures = vec![LocalId(0)];
        }),
        "captures locals",
    );
    refused(
        &program_with_test(|test| test.evidence = vec![CapabilityId(0)]),
        "takes evidence",
    );
    refused(
        &program_with_test(|test| test.result = INT),
        "does not return Unit",
    );
    refused(
        &program_with_test(|test| test.result = TypeId(999)),
        "does not return Unit",
    );
}

#[test]
fn a_closure_cannot_carry_installed_evidence_past_cleanup() {
    let mut callback = closure_function(FunctionKind::FunctionValue);
    callback.evidence.push(CapabilityId(0));
    callback.body.statements.push(Stmt::Do {
        value: Expr::Call(print_call(EvidenceRef::Param(0))),
        span: span(),
    });
    let mut program = with_console(program_with(vec![callback]));
    let mut with = with_expr(0, 0, ScopeKind::Source, false);
    with.result = TypeId(8);
    with.body.end = yield_(Expr::Closure {
        function: FunctionId(1),
        captures: vec![],
        evidence: vec![EvidenceRef::Installed(with.region)],
    });
    program.functions[0].locals = vec![local("later", TypeId(8), Ownership::Borrowed)];
    program.functions[0].body = block(
        vec![
            let_(0, Expr::With(with)),
            Stmt::Do {
                value: Expr::Call(call(
                    Callee::Closure(crate::tests::last(0)),
                    vec![int(1)],
                    INT,
                )),
                span: span(),
            },
        ],
        success(),
    );
    refused(&program, "[capabilities.with.region]");
}

fn straight_line(count: u32) -> Program {
    let mut statements = vec![let_(
        0,
        Expr::Prim {
            op: PrimOp::IntAdd,
            args: vec![int(1), int(1)],
            defect: None,
        },
    )];
    for index in 1..count {
        statements.push(let_(
            index,
            Expr::Prim {
                op: PrimOp::IntAdd,
                args: vec![last(index - 1), int(1)],
                defect: None,
            },
        ));
    }
    let locals = (0..count)
        .map(|index| local(&format!("v{index}"), INT, Ownership::Scalar))
        .collect();
    let body = block(statements, yield_(Expr::Operand(last(count - 1))));
    program_with(vec![function(
        "long",
        FunctionKind::Declared,
        vec![],
        INT,
        locals,
        body,
    )])
}

#[test]
fn validation_work_is_linear_in_straight_line_statements() {
    let count = |size| {
        let program = straight_line(size);
        work::take();
        validate(&program).unwrap();
        work::take()[1]
    };
    let small = count(4_000);
    let large = count(32_000);
    assert!(
        small >= 4_000 && large > small && large <= 9 * small,
        "{small} -> {large}"
    );
}

#[test]
fn an_early_last_use_in_either_failure_arm_reaches_the_catch_continuation() {
    let arm = |value| {
        block(
            vec![Stmt::Do {
                value: Expr::Operand(value),
                span: span(),
            }],
            BlockEnd::Fail {
                value: last(1),
                failure: OOPS,
                exit: FailExit::Catch(RegionId(0)),
                span: span(),
            },
        )
    };
    let build = |a, b| {
        main_with(
            vec![
                owned("items", INTS),
                scalar("error", OOPS),
                scalar("n", INT),
            ],
            vec![
                let_(
                    0,
                    Expr::Array {
                        ty: INTS,
                        items: vec![],
                    },
                ),
                let_(
                    1,
                    Expr::Variant {
                        ty: OOPS,
                        variant: 0,
                        fields: vec![],
                    },
                ),
                let_(
                    2,
                    Expr::Catch(Catch {
                        region: RegionId(0),
                        handled: vec![OOPS],
                        error: OOPS,
                        result: INT,
                        body: block(
                            vec![],
                            yield_(Expr::If {
                                condition: Operand::Literal(Literal::Bool(false)),
                                then: arm(a),
                                otherwise: arm(b),
                                result: INT,
                            }),
                        ),
                    }),
                ),
                Stmt::Do {
                    value: Expr::Operand(last(0)),
                    span: span(),
                },
            ],
        )
    };
    let mut program = build(last(0), last(0));
    recompute_last_use(&mut program.functions[0], &program.types);
    validate(&program).unwrap();
    validate(&build(read(0), read(0))).unwrap();
    refused(&build(last(0), read(0)), "after last_use");
    refused(&build(read(0), last(0)), "after last_use");
}

fn time_ids() -> [TypeId; 4] {
    let first = program_with(vec![]).types.len() as u32;
    [
        TypeId(first),
        TypeId(first + 1),
        TypeId(first + 2),
        TypeId(first + 3),
    ]
}

fn time_read(receiver: TypeId, ty: TypeId, field: u32, result: TypeId) -> Program {
    let scalar_type = |id: TypeId| !owned_time(id) && id != PAIR;
    let mut probe = crate::tests::function(
        "probe",
        FunctionKind::Declared,
        vec![],
        UNIT,
        vec![],
        block(
            vec![let_(
                1,
                Expr::TimeField {
                    value: if scalar_type(receiver) {
                        last(0)
                    } else {
                        read(0)
                    },
                    ty,
                    field,
                },
            )],
            yield_(Expr::Operand(Operand::Literal(Literal::Unit))),
        ),
    );
    probe.locals = vec![
        local(
            "t",
            receiver,
            if scalar_type(receiver) {
                Ownership::Scalar
            } else {
                Ownership::Borrowed
            },
        ),
        local(
            "x",
            result,
            if scalar_type(result) {
                Ownership::Scalar
            } else {
                Ownership::Owned
            },
        ),
    ];
    probe.params = vec![LocalId(0)];
    let mut program = program_with(vec![probe]);
    for (name, kind) in [
        ("Duration", TimeKind::Duration),
        ("Date", TimeKind::Date),
        ("TimeZone", TimeKind::TimeZone),
        ("ZonedDateTime", TimeKind::ZonedDateTime),
    ] {
        program.types.push(TypeDef {
            name: name.into(),
            kind: TypeKind::Time(kind),
        });
    }
    program
}

fn owned_time(ty: TypeId) -> bool {
    let [_, _, zone, zoned] = time_ids();
    ty == zone || ty == zoned
}

#[test]
fn a_time_field_read_names_a_time_type_and_a_field_of_it() {
    let [duration, date, _, _] = time_ids();
    validate(&time_read(duration, duration, 4, INT)).unwrap();
    refused(&time_read(duration, duration, 99, INT), "out of range");
    refused(&time_read(PAIR, PAIR, 0, INT), "not a time type");
    refused(&time_read(duration, date, 0, INT), "operand has type");
}

#[test]
fn a_time_field_has_the_type_the_library_table_gives_it() {
    let [_, date, zone, zoned] = time_ids();
    validate(&time_read(date, date, 0, INT)).unwrap();
    validate(&time_read(date, date, 11, BOOL)).unwrap();
    validate(&time_read(zoned, zoned, 19, zone)).unwrap();
    refused(&time_read(date, date, 0, BOOL), "type");
    refused(&time_read(zoned, zoned, 19, INT), "type");
}

const PAIRS: TypeId = TypeId(9);

fn growing(element: (TypeId, Expr), base: TypeId, update: fn(Operand, Operand) -> Expr) -> Program {
    let (item, element) = element;
    let done = local("done", BOOL, Ownership::Scalar);
    let mut f = crate::tests::function(
        "grow",
        FunctionKind::Declared,
        vec![("acc", base), ("i", INT), ("n", INT)],
        base,
        vec![
            done,
            local("empty", INTS, Ownership::Owned),
            local("item", item, Ownership::Owned),
            local("next", base, Ownership::Owned),
            local("step", INT, Ownership::Scalar),
        ],
        block(vec![], success()),
    );
    let compare = let_(
        3,
        Expr::Prim {
            op: PrimOp::GreaterEqual(INT),
            args: vec![read(1), read(2)],
            defect: None,
        },
    );
    let otherwise = block(
        vec![
            let_(
                4,
                Expr::Array {
                    ty: INTS,
                    items: vec![],
                },
            ),
            let_(5, element),
            let_(6, update(read(0), read(5))),
            let_(
                7,
                Expr::Prim {
                    op: PrimOp::IntAdd,
                    args: vec![read(1), int(1)],
                    defect: None,
                },
            ),
        ],
        BlockEnd::TailCall(Box::new(TailCall {
            call: call(
                Callee::Function(FunctionId(1)),
                vec![read(6), read(7), read(2)],
                base,
            ),
            arg_modes: vec![],
            frontiers: vec![],
        })),
    );
    f.body = block(
        vec![compare],
        yield_(Expr::If {
            condition: read(3),
            then: block(vec![], yield_(Expr::Operand(read(0)))),
            otherwise,
            result: base,
        }),
    );
    let mut program = program_with(vec![f]);
    finalize_ownership(&mut program.functions, &program.types, &program.constants);
    program
}

fn appending() -> Program {
    growing(
        (
            PAIR,
            Expr::Record {
                ty: PAIR,
                fields: vec![read(1), read(4)],
            },
        ),
        PAIRS,
        |base, item| Expr::Grow {
            op: GrowOp::Append,
            ty: PAIRS,
            base,
            args: vec![item],
            consumes: false,
        },
    )
}

fn replacing() -> Program {
    growing(
        (
            INTS,
            Expr::Array {
                ty: INTS,
                items: vec![Element::Item(read(1))],
            },
        ),
        PAIR,
        |base, rest| Expr::RecordUpdate {
            ty: PAIR,
            base,
            fields: vec![(1, rest)],
            consumes: false,
        },
    )
}

fn frontiers(program: &mut Program) -> &mut Vec<Frontier> {
    let BlockEnd::Yield(value) = &mut program.functions[1].body.end else {
        unreachable!()
    };
    let Expr::If { otherwise, .. } = value.as_mut() else {
        unreachable!()
    };
    let BlockEnd::TailCall(tail) = &mut otherwise.end else {
        unreachable!()
    };
    &mut tail.frontiers
}

#[test]
fn a_tail_argument_built_by_appending_to_an_old_array_names_that_array() {
    let mut program = appending();
    assert_eq!(
        *frontiers(&mut program),
        vec![
            Frontier::Appended(LocalId(0)),
            Frontier::Whole,
            Frontier::Whole
        ]
    );
    validate(&program).unwrap();
    for (wrong, expected) in [
        (Frontier::Clean, "frontier of tail argument 0"),
        (
            Frontier::Appended(LocalId(6)),
            "frontier of tail argument 0",
        ),
    ] {
        let mut changed = program.clone();
        frontiers(&mut changed)[0] = wrong;
        refused(&changed, expected);
    }
    let mut changed = program.clone();
    frontiers(&mut changed)[1] = Frontier::Appended(LocalId(0));
    refused(&changed, "frontier of tail argument 1");
    let mut changed = program.clone();
    frontiers(&mut changed).pop();
    refused(&changed, "one frontier per argument");
}

#[test]
fn a_consuming_update_of_an_address_field_keeps_the_whole_frontier() {
    let mut program = replacing();
    assert!(print_program(&program).contains("consumes true"));
    assert!(frontiers(&mut program).is_empty());
    validate(&program).unwrap();
    let mut changed = program.clone();
    *frontiers(&mut changed) = vec![Frontier::Clean, Frontier::Whole, Frontier::Whole];
    refused(&changed, "frontier of tail argument 0");
}

fn transferred(items: Operand, pair: Ownership) -> Program {
    main_with(
        vec![owned("items", INTS), local("pair", PAIR, pair)],
        vec![
            let_(
                0,
                Expr::Array {
                    ty: INTS,
                    items: vec![Element::Item(int(1))],
                },
            ),
            let_(
                1,
                Expr::Record {
                    ty: PAIR,
                    fields: vec![int(2), items],
                },
            ),
        ],
    )
}

#[test]
fn a_constructor_owns_what_it_takes_at_an_owned_last_use() {
    validate(&transferred(last(0), Ownership::Owned)).unwrap();
    validate(&transferred(read(0), Ownership::Borrowed)).unwrap();
    refused(&transferred(read(0), Ownership::Owned), "ownership of l1");
}

fn unit_end() -> BlockEnd {
    yield_(Expr::Operand(Operand::Literal(Literal::Unit)))
}

fn program_with_suite(case_params: Vec<(&str, TypeId)>, args: Vec<Operand>) -> Program {
    let case = function(
        "case",
        FunctionKind::SuiteCase,
        case_params,
        UNIT,
        vec![],
        block(vec![], unit_end()),
    );
    let check = function(
        "test",
        FunctionKind::Test,
        vec![],
        UNIT,
        vec![],
        block(
            vec![Stmt::Do {
                value: Expr::Check {
                    suite: SuiteId(0),
                    args,
                    evidence: vec![],
                    span: span(),
                },
                span: span(),
            }],
            unit_end(),
        ),
    );
    let mut program = program_with(vec![case, check]);
    program.tests.push(TestEntry {
        name: "t".into(),
        integration: false,
        function: FunctionId(2),
        span: span(),
    });
    program.suites.push(SuiteDef {
        name: "Same".into(),
        params: vec![INT],
        needs: vec![],
        cases: vec![SuiteCase {
            name: "c".into(),
            function: FunctionId(1),
        }],
    });
    program
}

#[test]
fn a_check_gives_its_suite_one_argument_of_each_parameter_type() {
    validate(&program_with_suite(vec![("n", INT)], vec![int(1)])).unwrap();
    refused(
        &program_with_suite(vec![("n", INT)], vec![]),
        "takes 1 arguments, the check gives 0",
    );
    refused(
        &program_with_suite(vec![("n", INT)], vec![int(1), int(2)]),
        "takes 1 arguments, the check gives 2",
    );
    refused(
        &program_with_suite(
            vec![("n", INT)],
            vec![Operand::Literal(Literal::Bool(true))],
        ),
        "check argument",
    );
}

#[test]
fn a_suite_case_takes_the_parameters_of_its_suite() {
    refused(
        &program_with_suite(vec![], vec![int(1)]),
        "takes 0 parameters, the suite 1",
    );
    refused(
        &program_with_suite(vec![("n", INT), ("m", INT)], vec![int(1)]),
        "takes 2 parameters, the suite 1",
    );
    refused(
        &program_with_suite(vec![("n", BOOL)], vec![int(1)]),
        "another type than the suite",
    );
}

#[test]
fn a_suite_case_parameter_local_has_a_type_in_range() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].locals[0].ty = TypeId(u32::MAX);
    refused(
        &program,
        "suite case parameter: type 4294967295 is out of range",
    );
}

#[test]
fn a_suite_case_captures_no_locals() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].locals.push(scalar("n", INT));
    program.functions[1].captures = vec![LocalId(1)];
    refused(&program, "captures locals");
}

#[test]
fn a_suite_case_returns_unit() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].result = INT;
    refused(&program, "does not return Unit");
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].result = TypeId(999);
    refused(&program, "does not return Unit");
}

#[test]
fn a_valid_suite_case_with_parameters_evidence_suspension_and_failures_is_accepted() {
    let mut case = function(
        "case",
        FunctionKind::SuiteCase,
        vec![("n", INT)],
        UNIT,
        vec![],
        block(vec![], unit_end()),
    );
    case.evidence = vec![CapabilityId(0)];
    case.suspends = true;
    case.fails = vec![OOPS];
    let mut check = function(
        "test",
        FunctionKind::Test,
        vec![],
        UNIT,
        vec![scalar("r", INT)],
        block(vec![], unit_end()),
    );
    check.suspends = true;
    let mut with = with_expr(0, 0, ScopeKind::Source, false);
    with.body.statements.push(Stmt::Do {
        value: Expr::Check {
            suite: SuiteId(0),
            args: vec![int(1)],
            evidence: vec![EvidenceRef::Installed(RegionId(0))],
            span: span(),
        },
        span: span(),
    });
    check.body = block(vec![let_(0, Expr::With(with))], unit_end());
    let mut program = with_console(program_with(vec![case, check]));
    program.tests.push(TestEntry {
        name: "t".into(),
        integration: false,
        function: FunctionId(2),
        span: span(),
    });
    program.suites.push(SuiteDef {
        name: "Same".into(),
        params: vec![INT],
        needs: vec![CapabilityId(0)],
        cases: vec![SuiteCase {
            name: "c".into(),
            function: FunctionId(1),
        }],
    });
    validate(&program).unwrap();
}

#[test]
fn a_check_of_a_suspending_suite_suspends_the_test() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].suspends = true;
    refused(&program, "suspends but the function says it does not");
    program.functions[2].suspends = true;
    validate(&program).unwrap();
}

#[test]
fn a_check_of_a_suspending_suite_suspends_the_suite_case() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[1].suspends = true;
    program.functions[2].kind = FunctionKind::SuiteCase;
    program.tests.clear();
    program.suites.push(SuiteDef {
        name: "Outer".into(),
        params: vec![],
        needs: vec![],
        cases: vec![SuiteCase {
            name: "o".into(),
            function: FunctionId(2),
        }],
    });
    refused(&program, "suspends but the function says it does not");
    program.functions[2].suspends = true;
    validate(&program).unwrap();
}

#[test]
fn only_a_test_or_a_suite_case_checks_a_suite() {
    let mut program = program_with_suite(vec![("n", INT)], vec![int(1)]);
    program.functions[2].kind = FunctionKind::Declared;
    program.tests.clear();
    refused(&program, "only a test or a suite case checks a suite");
    program.functions[2].kind = FunctionKind::SuiteCase;
    program.suites[0].cases.push(SuiteCase {
        name: "other".into(),
        function: FunctionId(2),
    });
    refused(&program, "takes 0 parameters, the suite 1");
}

fn other_console() -> Capability {
    Capability {
        name: "Other".into(),
        ..console()
    }
}

fn do_check(suite: u32, evidence: Vec<EvidenceRef>) -> Stmt {
    Stmt::Do {
        value: Expr::Check {
            suite: SuiteId(suite),
            args: vec![],
            evidence,
            span: span(),
        },
        span: span(),
    }
}

struct NeedySuites {
    inner_needs: Vec<CapabilityId>,
    inner_case_evidence: Vec<CapabilityId>,
    outer_needs: Vec<CapabilityId>,
    outer_forwards: Vec<EvidenceRef>,
    test_statements: Vec<Stmt>,
}

impl NeedySuites {
    fn forwarding() -> NeedySuites {
        NeedySuites {
            inner_needs: vec![CapabilityId(0)],
            inner_case_evidence: vec![CapabilityId(0)],
            outer_needs: vec![CapabilityId(0)],
            outer_forwards: vec![EvidenceRef::Param(0)],
            test_statements: vec![],
        }
    }

    fn checked_in_a_with(mut self, evidence: Vec<EvidenceRef>) -> NeedySuites {
        let mut with = with_expr(0, 0, ScopeKind::Source, false);
        with.body.statements.push(do_check(0, evidence));
        self.test_statements = vec![let_(0, Expr::With(with))];
        self
    }

    fn checked_bare(mut self, evidence: Vec<EvidenceRef>) -> NeedySuites {
        self.test_statements = vec![do_check(0, evidence)];
        self
    }

    fn program(self) -> Program {
        let mut inner = function(
            "inner",
            FunctionKind::SuiteCase,
            vec![],
            UNIT,
            vec![],
            block(vec![], unit_end()),
        );
        inner.evidence = self.inner_case_evidence;
        let mut outer = function(
            "outer",
            FunctionKind::SuiteCase,
            vec![],
            UNIT,
            vec![],
            block(vec![do_check(0, self.outer_forwards)], unit_end()),
        );
        outer.evidence = self.outer_needs.clone();
        let mut test = function(
            "test",
            FunctionKind::Test,
            vec![],
            UNIT,
            vec![scalar("r", INT)],
            block(self.test_statements, unit_end()),
        );
        test.evidence = vec![];
        let mut program = with_console(program_with(vec![inner, outer, test]));
        program.capabilities.push(other_console());
        program.tests.push(TestEntry {
            name: "t".into(),
            integration: false,
            function: FunctionId(3),
            span: span(),
        });
        program.suites.push(SuiteDef {
            name: "Inner".into(),
            params: vec![],
            needs: self.inner_needs,
            cases: vec![SuiteCase {
                name: "c".into(),
                function: FunctionId(1),
            }],
        });
        program.suites.push(SuiteDef {
            name: "Outer".into(),
            params: vec![],
            needs: self.outer_needs,
            cases: vec![SuiteCase {
                name: "c".into(),
                function: FunctionId(2),
            }],
        });
        program
    }
}

#[test]
fn a_suite_case_forwards_the_evidence_it_was_given_to_the_suite_it_checks() {
    validate(&NeedySuites::forwarding().program()).unwrap();
}

#[test]
fn a_check_inside_a_with_takes_the_installed_region_as_evidence() {
    let suites =
        NeedySuites::forwarding().checked_in_a_with(vec![EvidenceRef::Installed(RegionId(0))]);
    validate(&suites.program()).unwrap();
}

#[test]
fn a_check_gives_one_evidence_for_each_capability_its_suite_needs() {
    let mut suites = NeedySuites::forwarding();
    suites.outer_forwards = vec![];
    refused(
        &suites.program(),
        "suite Inner needs 1 capabilities, the check gives 0 evidence",
    );
    let mut suites = NeedySuites::forwarding();
    suites.outer_forwards = vec![EvidenceRef::Param(0), EvidenceRef::Param(0)];
    refused(
        &suites.program(),
        "suite Inner needs 1 capabilities, the check gives 2 evidence",
    );
    let mut suites = NeedySuites::forwarding();
    suites.inner_needs = vec![];
    suites.inner_case_evidence = vec![];
    refused(
        &suites.program(),
        "suite Inner needs 0 capabilities, the check gives 1 evidence",
    );
}

#[test]
fn the_evidence_of_a_check_is_for_the_capability_the_suite_needs() {
    let mut suites = NeedySuites::forwarding();
    suites.outer_needs = vec![CapabilityId(1)];
    refused(
        &suites.program(),
        "evidence is for another capability than suite Inner needs",
    );
}

#[test]
fn the_evidence_of_a_check_is_in_scope_where_the_check_stands() {
    refused(
        &NeedySuites::forwarding()
            .checked_bare(vec![EvidenceRef::Installed(RegionId(0))])
            .program(),
        "region 0 is not installed here",
    );
    refused(
        &NeedySuites::forwarding()
            .checked_bare(vec![EvidenceRef::Param(0)])
            .program(),
        "evidence parameter 0 does not exist",
    );
    let mut with = with_expr(0, 0, ScopeKind::Source, false);
    with.body
        .statements
        .push(do_check(0, vec![EvidenceRef::Installed(RegionId(0))]));
    let mut suites = NeedySuites::forwarding();
    suites.test_statements = vec![
        let_(0, Expr::With(with)),
        do_check(0, vec![EvidenceRef::Installed(RegionId(0))]),
    ];
    refused(&suites.program(), "region 0 is not installed here");
}

#[test]
fn a_case_takes_the_evidence_its_suite_needs_in_the_same_order() {
    let mut suites = NeedySuites::forwarding();
    suites.inner_case_evidence = vec![];
    refused(
        &suites.program(),
        "the case \"c\" takes other evidence than the suite needs",
    );
    let mut suites = NeedySuites::forwarding();
    suites.inner_needs = vec![CapabilityId(0), CapabilityId(1)];
    suites.inner_case_evidence = vec![CapabilityId(1), CapabilityId(0)];
    suites.outer_needs = vec![CapabilityId(0), CapabilityId(1)];
    suites.outer_forwards = vec![EvidenceRef::Param(0), EvidenceRef::Param(1)];
    refused(
        &suites.program(),
        "takes other evidence than the suite needs",
    );
}

#[test]
fn a_suite_needs_only_capabilities_the_program_has() {
    let mut suites = NeedySuites::forwarding();
    suites.inner_needs = vec![CapabilityId(7)];
    suites.inner_case_evidence = vec![CapabilityId(7)];
    suites.outer_forwards = vec![EvidenceRef::Param(0)];
    refused(&suites.program(), "needed capability is out of range");
}

#[test]
fn the_printer_shows_what_a_suite_needs_and_the_evidence_of_a_check() {
    let text = print_program(&NeedySuites::forwarding().program());
    assert!(text.contains("suite Inner needs [c0] [\"c\" f1]"), "{text}");
    assert!(text.contains("suite Outer needs [c0] [\"c\" f2]"), "{text}");
    assert!(
        text.contains("do check suite 0 () evidence [param 0]"),
        "{text}"
    );
}
