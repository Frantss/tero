mod support;

use support::*;
use tero_core::{ArgMode, EvidenceRef, Expr, Literal, Operand, PrimOp, Program, RegionId};
use tero_wasm::EmitError;
use wasmparser::{Parser, Payload, Validator};

const INSTALLED: EvidenceRef = EvidenceRef::Installed(RegionId(0));
const PARAM: EvidenceRef = EvidenceRef::Param(0);

fn hello() -> Program {
    let main = console_main(
        &[],
        vec![print(INSTALLED, string("Hello, Tero"))],
        exit_success(),
    );
    program(vec![main], 0)
}

fn reported_lines(program: &Program, name: &str, expected: &[&str], code: i32) {
    let bytes = emit_valid(program);
    let (written, rest) = printed(&run_everywhere(name, &bytes, &Host::Web));
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(written, want, "{name}");
    assert_eq!(rest, [exit_line(code)], "{name}");
}

fn imports_of(bytes: &[u8]) -> Vec<String> {
    let mut imports = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ImportSection(section) = payload.expect("a payload") {
            for import in section.into_imports() {
                let import = import.expect("an import");
                imports.push(format!("{}.{}", import.module, import.name));
            }
        }
    }
    imports
}

fn link_section(bytes: &[u8]) -> String {
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CustomSection(section) = payload.expect("a payload")
            && section.name() == "tero"
        {
            return String::from_utf8(section.data().to_vec()).expect("UTF-8");
        }
    }
    panic!("no link section");
}

#[test]
fn hello_prints_and_exits_zero_in_node_and_bun() {
    reported_lines(&hello(), "hello", &["Hello, Tero"], 0);
}

#[test]
fn hello_imports_only_what_it_uses() {
    let mut imports = imports_of(&emit_valid(&hello()));
    imports.sort();
    assert_eq!(
        imports,
        [
            "env.__indirect_function_table",
            "env.memory",
            "tero_host.defect",
            "tero_host.write",
            "tero_link.static_base",
            "tero_link.table_base",
            "tero_rt.rt_exit_code",
            "tero_rt.rt_init",
            "tero_rt.rt_run",
            "tero_rt.rt_set_exit",
        ]
    );
}

#[test]
fn the_link_section_lists_rules_and_the_site_of_the_exit_code_defect() {
    let link = link_section(&emit_valid(&hello()));
    assert!(
        link.starts_with(&format!(
            r#"{{"abi":{},"static_size":"#,
            tero_abi::ABI_VERSION
        )),
        "{link}"
    );
    assert!(link.contains(r#""rules":["memory.defect.memory","functions.recursion.stack","memory.defect.overflow","host.entry.exit_code","#), "{link}");
    assert!(
        link.contains(r#""sites":[{"path":"app/main.tero","line":2,"column":1}]"#),
        "{link}"
    );
}

fn describe_and_report() -> Program {
    let describe = function(
        declared(
            "describe",
            &[("count", INT), ("name", STRING)],
            &[],
            0,
            STRING,
            None,
        ),
        block(
            vec![],
            yield_expr(Expr::Interpolate {
                parts: vec![
                    int_part(local(0)),
                    text(" items for "),
                    string_part(local(1)),
                ],
            }),
        ),
    );
    let report = function(
        declared(
            "report",
            &[("count", INT), ("name", STRING)],
            &[("line", STRING)],
            1,
            UNIT,
            None,
        ),
        block(
            vec![
                let_(
                    2,
                    Expr::Call(call(1, vec![local(0), local(1)], vec![], STRING)),
                ),
                print(PARAM, local(2)),
            ],
            yield_operand(Operand::Literal(Literal::Unit)),
        ),
    );
    let reports = [
        (3, "Tero"),
        (0, ""),
        (-1, "minus"),
        (i64::MIN, "smallest"),
        (i64::MAX, "é✓ largest"),
    ];
    let statements = reports
        .iter()
        .map(|(count, name)| {
            do_(Expr::Call(call(
                2,
                vec![int(*count), string(name)],
                vec![INSTALLED],
                UNIT,
            )))
        })
        .chain([
            print(INSTALLED, string("unused")),
            do_(console_operation(0, INSTALLED, vec![string("")], UNIT)),
            let_(
                1,
                Expr::Interpolate {
                    parts: vec![text("a"), int_part(int(42)), string_part(string("b"))],
                },
            ),
            print(INSTALLED, local(1)),
        ])
        .collect();
    let main = console_main(&[("folded", STRING)], statements, exit_success());
    program(vec![main, describe, report], 0)
}

#[test]
fn interpolation_of_int_and_string_prints_the_right_text() {
    reported_lines(
        &describe_and_report(),
        "interpolation",
        &[
            "3 items for Tero",
            "0 items for ",
            "-1 items for minus",
            "-9223372036854775808 items for smallest",
            "9223372036854775807 items for é✓ largest",
            "unused",
            "",
            "a42b",
        ],
        0,
    );
}

#[test]
fn literal_parts_fold_into_one_literal_with_no_runtime_call() {
    let folded = console_main(
        &[("folded", STRING)],
        vec![
            let_(
                1,
                Expr::Interpolate {
                    parts: vec![text("a"), int_part(int(42)), string_part(string("b"))],
                },
            ),
            print(INSTALLED, local(1)),
        ],
        exit_success(),
    );
    let imports = imports_of(&emit_valid(&program(vec![folded], 0)));
    assert!(
        imports
            .iter()
            .all(|import| !import.contains("write_int") && !import.contains("stack_")),
        "{imports:?}"
    );
}

fn mutual_recursion() -> Program {
    let step = |name: &str, other: u32, finished: &str| {
        function(
            declared(
                name,
                &[("first", BOOL), ("second", BOOL)],
                &[],
                0,
                STRING,
                Some(0),
            ),
            block(
                vec![],
                yield_expr(if_(
                    local(0),
                    block(
                        vec![],
                        tail_call(
                            other,
                            vec![local(1), boolean(false)],
                            vec![],
                            vec![ArgMode::Scalar, ArgMode::Scalar],
                            STRING,
                        ),
                    ),
                    block(vec![], yield_operand(string(finished))),
                    STRING,
                )),
            ),
        )
    };
    let statements = [(true, true), (true, false), (false, true)]
        .iter()
        .enumerate()
        .flat_map(|(index, (first, second))| {
            let target = 1;
            let result = 1 + index as u32;
            vec![
                let_(
                    result,
                    Expr::Call(call(
                        target,
                        vec![boolean(*first), boolean(*second)],
                        vec![],
                        STRING,
                    )),
                ),
                print(INSTALLED, local(result)),
            ]
        })
        .collect();
    let main = console_main(
        &[("first", STRING), ("second", STRING), ("third", STRING)],
        statements,
        exit_success(),
    );
    program(
        vec![
            main,
            step("ping", 2, "ping done"),
            step("pong", 1, "pong done"),
        ],
        0,
    )
}

#[test]
fn a_tail_call_between_two_functions_is_a_return_call() {
    let program = mutual_recursion();
    let bytes = emit_valid(&program);
    reported_lines(
        &program,
        "mutual",
        &["ping done", "pong done", "ping done"],
        0,
    );
    let without_tail_calls = features().difference(wasmparser::WasmFeatures::TAIL_CALL);
    let Err(error) = Validator::new_with_features(without_tail_calls).validate_all(&bytes) else {
        panic!("return_call needs the tail-call feature");
    };
    assert!(error.to_string().contains("tail"), "{error}");
}

fn rotation() -> Program {
    let rotate = function(
        declared(
            "rotate",
            &[("first", BOOL), ("second", BOOL), ("third", BOOL)],
            &[],
            1,
            UNIT,
            Some(0),
        ),
        block(
            vec![print(PARAM, string("x"))],
            yield_expr(if_(
                local(0),
                block(
                    vec![],
                    tail_call(
                        1,
                        vec![local(1), local(2), local(0)],
                        vec![PARAM],
                        vec![ArgMode::Scalar; 3],
                        UNIT,
                    ),
                ),
                block(vec![], yield_operand(Operand::Literal(Literal::Unit))),
                UNIT,
            )),
        ),
    );
    let main = console_main(
        &[],
        vec![do_(Expr::Call(call(
            1,
            vec![boolean(true), boolean(true), boolean(false)],
            vec![INSTALLED],
            UNIT,
        )))],
        exit_success(),
    );
    program(vec![main, rotate], 0)
}

#[test]
fn a_self_tail_call_is_a_loop_that_assigns_its_parameters_together() {
    reported_lines(&rotation(), "rotation", &["x", "x", "x"], 0);
}

const BIG: usize = 400_000;
const LIMITED_PAGES: u32 = 40;

fn churn() -> Program {
    let big = "a".repeat(BIG);
    let churn = function(
        declared(
            "churn",
            &[
                ("first", BOOL),
                ("second", BOOL),
                ("third", BOOL),
                ("number", INT),
            ],
            &[("text", STRING)],
            1,
            UNIT,
            Some(0),
        ),
        block(
            vec![
                let_(
                    4,
                    Expr::Interpolate {
                        parts: vec![text(&big), int_part(local(3))],
                    },
                ),
                print(PARAM, string("tick")),
            ],
            yield_expr(if_(
                local(0),
                block(
                    vec![],
                    tail_call(
                        1,
                        vec![local(1), local(2), boolean(false), local(3)],
                        vec![PARAM],
                        vec![ArgMode::Scalar; 4],
                        UNIT,
                    ),
                ),
                block(vec![], yield_operand(Operand::Literal(Literal::Unit))),
                UNIT,
            )),
        ),
    );
    let main = console_main(
        &[],
        vec![do_(Expr::Call(call(
            1,
            vec![boolean(true), boolean(true), boolean(true), int(7)],
            vec![INSTALLED],
            UNIT,
        )))],
        exit_success(),
    );
    program(vec![main, churn], 0)
}

fn hoarding() -> Program {
    let big = "a".repeat(BIG);
    let hoard = function(
        declared(
            "hoard",
            &[("number", INT)],
            &[("a", STRING), ("b", STRING), ("c", STRING), ("d", STRING)],
            0,
            UNIT,
            None,
        ),
        block(
            (1..=4)
                .map(|index| {
                    let_(
                        index,
                        Expr::Interpolate {
                            parts: vec![text(&big), int_part(local(0))],
                        },
                    )
                })
                .collect(),
            yield_operand(Operand::Literal(Literal::Unit)),
        ),
    );
    let main = console_main(
        &[],
        vec![do_(Expr::Call(call(1, vec![int(7)], vec![], UNIT)))],
        exit_success(),
    );
    program(vec![main, hoard], 0)
}

fn memory_defect_line() -> String {
    r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"memory.defect.memory","site":{"path":"app/main.tero","line":2,"column":1}}}}"#.to_string()
}

#[test]
fn a_self_tail_loop_gives_its_memory_back_at_each_iteration() {
    let bytes = emit_valid(&churn());
    let (written, rest) = printed(&run_everywhere(
        "churn",
        &bytes,
        &Host::Limited(LIMITED_PAGES),
    ));
    assert_eq!(written, "tick\n".repeat(4));
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn the_same_allocations_without_a_loop_exhaust_the_same_memory() {
    let bytes = emit_valid(&hoarding());
    let events = run_everywhere("hoarding", &bytes, &Host::Limited(LIMITED_PAGES));
    assert_eq!(events, [memory_defect_line()]);
}

#[test]
fn a_function_that_gives_back_an_int_releases_what_it_allocated_across_segments() {
    let big = "a".repeat(BIG);
    let work = function(
        declared(
            "work",
            &[("number", INT)],
            &[("text", STRING)],
            0,
            INT,
            None,
        ),
        block(
            vec![let_(
                1,
                Expr::Interpolate {
                    parts: vec![text(&big), int_part(local(0))],
                },
            )],
            yield_operand(int(7)),
        ),
    );
    let calls = (1..=4)
        .map(|index| let_(index, Expr::Call(call(1, vec![int(1)], vec![], INT))))
        .chain([
            let_(
                5,
                Expr::Interpolate {
                    parts: vec![int_part(local(1)), text(" done")],
                },
            ),
            print(INSTALLED, local(5)),
        ])
        .collect();
    let main = console_main(
        &[
            ("a", INT),
            ("b", INT),
            ("c", INT),
            ("d", INT),
            ("line", STRING),
        ],
        calls,
        exit_success(),
    );
    let bytes = emit_valid(&program(vec![main, work], 0));
    let (written, rest) = printed(&run_everywhere(
        "release",
        &bytes,
        &Host::Limited(LIMITED_PAGES),
    ));
    assert_eq!(written, "7 done\n");
    assert_eq!(rest, [exit_line(0)]);
}

fn exiting(code: i64) -> Program {
    program(vec![console_main(&[], vec![], exit_failure(code))], 0)
}

#[test]
fn the_exit_code_of_main_is_the_exit_status() {
    for code in [1, 3, 255] {
        let bytes = emit_valid(&exiting(code));
        assert_eq!(
            run_everywhere("exit", &bytes, &Host::Web),
            [exit_line(code as i32)]
        );
    }
}

#[test]
fn an_exit_code_outside_one_to_two_hundred_fifty_five_is_the_defect_at_main() {
    let want = r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"host.entry.exit_code","site":{"path":"app/main.tero","line":2,"column":1}}}}"#;
    for code in [0, 256, -1] {
        let bytes = emit_valid(&exiting(code));
        assert_eq!(
            run_everywhere("bad-exit", &bytes, &Host::Web),
            [want],
            "{code}"
        );
    }
}

fn undecided_program(reached: bool) -> Program {
    let undecided = Expr::Undecided {
        rule: tero_rules::host::clock::NOT_POSITIVE,
        span: span(MAIN_START + 4, MAIN_START + 8),
        operation: Box::new(Expr::Prim {
            op: PrimOp::Equal(INT),
            args: vec![int(1), int(2)],
            defect: None,
        }),
    };
    let statement = if reached {
        do_(undecided)
    } else {
        do_(if_(
            boolean(false),
            block(
                vec![do_(undecided)],
                yield_operand(Operand::Literal(Literal::Unit)),
            ),
            block(vec![], yield_operand(Operand::Literal(Literal::Unit))),
            UNIT,
        ))
    };
    let mut built = program(
        vec![console_main(
            &[],
            vec![print(INSTALLED, string("before")), statement],
            exit_success(),
        )],
        0,
    );
    built.undecided.push(tero_core::UndecidedUse {
        rule: tero_rules::host::clock::NOT_POSITIVE,
        span: span(MAIN_START + 4, MAIN_START + 8),
    });
    built
}

#[test]
fn an_undecided_operation_stops_the_program_only_when_it_is_reached() {
    let stopped = r#"{"event":"undecided","end":{"kind":"undecided","undecided":{"rule":"host.clock.not_positive","site":{"path":"app/main.tero","line":2,"column":5}}}}"#;
    let reached = emit_valid(&undecided_program(true));
    let (written, rest) = printed(&run_everywhere("undecided-reached", &reached, &Host::Web));
    assert_eq!(written, "before\n");
    assert_eq!(rest, [stopped]);
    let skipped = emit_valid(&undecided_program(false));
    let (written, rest) = printed(&run_everywhere("undecided-skipped", &skipped, &Host::Web));
    assert_eq!(written, "before\n");
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn what_the_emitter_cannot_lower_is_reported_with_its_span() {
    let measuring = Expr::Call(Call {
        callee: tero_core::Callee::Intrinsic(tero_library::IntrinsicFunction::BytesLength),
        args: vec![string("a")],
        evidence: vec![],
        type_args: Vec::new(),
        result: INT,
        on_failure: vec![],
        suspends: false,
        defects: vec![],
        span: main_span(),
    });
    let main = console_main(&[("length", INT)], vec![let_(1, measuring)], exit_success());
    let error = tero_wasm::emit(&program(vec![main], 0), &sources()).expect_err("not lowered yet");
    assert_eq!(
        error,
        EmitError::NotImplemented {
            feature: "this library function",
            span: Some(main_span()),
        }
    );
}

#[test]
fn the_expect_checks_are_reported_as_not_lowered_yet_with_their_span() {
    use tero_library::IntrinsicFunction as Check;
    for check in [
        Check::ExpectContains,
        Check::ExpectOk,
        Check::ExpectErr,
        Check::ExpectFails,
        Check::ExpectSomeValue,
        Check::ExpectNone,
    ] {
        let checking = Expr::Call(Call {
            callee: tero_core::Callee::Intrinsic(check),
            args: vec![string("a"), string("a")],
            evidence: vec![],
            type_args: Vec::new(),
            result: INT,
            on_failure: vec![],
            suspends: false,
            defects: vec![],
            span: main_span(),
        });
        let main = console_main(&[("checked", INT)], vec![let_(1, checking)], exit_success());
        let error =
            tero_wasm::emit(&program(vec![main], 0), &sources()).expect_err("not lowered yet");
        assert_eq!(
            error,
            EmitError::NotImplemented {
                feature: "this library function",
                span: Some(main_span()),
            },
            "{check:?}"
        );
    }
}

#[test]
fn an_item_of_a_type_without_a_literal_lowering_is_reported_with_its_span() {
    let writing = Expr::Call(Call {
        callee: tero_core::Callee::Intrinsic(tero_library::IntrinsicFunction::ExpectLiteral),
        args: vec![Operand::Literal(Literal::Unit)],
        evidence: vec![],
        type_args: vec![OPTION_STRING],
        result: STRING,
        on_failure: vec![],
        suspends: false,
        defects: vec![],
        span: main_span(),
    });
    let main = console_main(
        &[("written", STRING)],
        vec![let_(1, writing)],
        exit_success(),
    );
    let error = tero_wasm::emit(&program(vec![main], 0), &sources()).expect_err("not lowered yet");
    assert_eq!(
        error,
        EmitError::NotImplemented {
            feature: "Expect.every and Expect.some on items of a type other than Int, Bool, String, Unit, the time types and sums without fields",
            span: Some(main_span()),
        }
    );
}

#[test]
fn a_comparison_check_of_a_type_without_a_lowering_is_reported_with_its_span() {
    use tero_library::IntrinsicFunction as Check;
    for (check, ty, feature) in [
        (
            Check::ExpectEqual,
            OPTION_STRING,
            "Expect.equal on a type other than Int, Bool, String, Unit, the time types and sums without fields",
        ),
        (
            Check::ExpectNotEqual,
            OPTION_STRING,
            "Expect.not_equal on a type other than Int, Bool, String, Unit, the time types and sums without fields",
        ),
        (
            Check::ExpectAtMost,
            UNIT,
            "Expect.at_most on a type other than Int, String and the ordered time types",
        ),
        (
            Check::ExpectAtLeast,
            UNIT,
            "Expect.at_least on a type other than Int, String and the ordered time types",
        ),
    ] {
        let checking = Expr::Call(Call {
            callee: tero_core::Callee::Intrinsic(check),
            args: vec![
                Operand::Literal(Literal::Unit),
                Operand::Literal(Literal::Unit),
            ],
            evidence: vec![],
            type_args: vec![ty],
            result: INT,
            on_failure: vec![],
            suspends: false,
            defects: vec![],
            span: main_span(),
        });
        let main = console_main(&[("checked", INT)], vec![let_(1, checking)], exit_success());
        let error =
            tero_wasm::emit(&program(vec![main], 0), &sources()).expect_err("not lowered yet");
        assert_eq!(
            error,
            EmitError::NotImplemented {
                feature,
                span: Some(main_span()),
            },
            "{check:?}"
        );
    }
}

#[test]
fn a_program_with_no_entry_function_is_an_internal_error_not_a_panic() {
    let error = tero_wasm::emit(&program(Vec::new(), 0), &sources()).expect_err("no entry");
    assert!(matches!(error, EmitError::Internal(_)), "{error:?}");
}

#[test]
fn a_waiting_console_operation_returns_none_on_the_web() {
    let read = Expr::Call(Call {
        callee: tero_core::Callee::Operation {
            capability: CONSOLE,
            operation: 4,
            handler: INSTALLED,
        },
        args: vec![],
        evidence: vec![],
        type_args: Vec::new(),
        result: OPTION_STRING,
        on_failure: vec![],
        suspends: true,
        defects: tero_library::host_defects(tero_library::HostCapability::Console).to_vec(),
        span: main_span(),
    });
    let mut main = console_main(
        &[("line", OPTION_STRING)],
        vec![let_(1, read)],
        exit_success(),
    );
    main.suspends = true;
    reported_lines(&program(vec![main], 0), "read_line", &[], 0);
}

use tero_core::Call;
