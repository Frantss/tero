mod support;

use support::*;
use tero_core::{
    Callee, EvidenceRef, Expr, FieldDef, Function, FunctionId, FunctionKind, LocalId, Operand,
    Program, RegionId, TypeDef, TypeId, TypeKind,
};

const SHOUT: TypeId = TypeId(6);
const HOLDER: TypeId = TypeId(7);
const PRINT_UNIT: TypeId = TypeId(8);
const INSTALLED: EvidenceRef = EvidenceRef::Installed(RegionId(0));

const ROUNDTRIP_SHOUT: u32 = 1;
const ROUNDTRIP_HOLDER: u32 = 2;
const SHOUTING: u32 = 4;
const PLAIN: u32 = 5;
const AGAIN: u32 = 6;
const PRINTER: u32 = 7;

fn value_types() -> Vec<TypeDef> {
    vec![
        TypeDef {
            name: "Shout".to_string(),
            kind: TypeKind::Function {
                params: vec![STRING],
                result: STRING,
            },
        },
        TypeDef {
            name: "Holder".to_string(),
            kind: TypeKind::Record {
                fields: vec![
                    FieldDef {
                        name: "label".to_string(),
                        ty: STRING,
                    },
                    FieldDef {
                        name: "change".to_string(),
                        ty: SHOUT,
                    },
                ],
            },
        },
        TypeDef {
            name: "Say".to_string(),
            kind: TypeKind::Function {
                params: vec![STRING],
                result: UNIT,
            },
        },
    ]
}

fn probe(name: &str, ty: TypeId) -> Function {
    let mut function = function(
        declared(name, &[("value", ty)], &[], 0, ty, None),
        block(vec![], tero_core::BlockEnd::Unreachable(main_span())),
    );
    function.instance.type_args = vec![ty];
    if ty == SHOUT || ty == PRINT_UNIT {
        function.instance.callback_suspends = vec![false];
    }
    function
}

fn closure_function(
    name: &str,
    params: &[(&str, TypeId)],
    locals: &[(&str, TypeId)],
    captures: &[u32],
    evidence: usize,
    result: TypeId,
    body: tero_core::Block,
) -> Function {
    let mut built = function(
        FunctionSpec {
            name,
            kind: FunctionKind::FunctionValue,
            params,
            locals,
            evidence,
            result,
            tail_group: None,
        },
        body,
    );
    built.captures = captures.iter().map(|&index| LocalId(index)).collect();
    built
}

fn closure(function: u32, captures: Vec<Operand>, evidence: Vec<EvidenceRef>) -> Expr {
    Expr::Closure {
        function: FunctionId(function),
        captures,
        evidence,
    }
}

fn invoke(callee: Operand, args: Vec<Operand>, result: TypeId) -> Expr {
    Expr::Call(tero_core::Call {
        callee: Callee::Closure(callee),
        args,
        evidence: Vec::new(),
        type_args: Vec::new(),
        result,
        on_failure: Vec::new(),
        suspends: false,
        defects: Vec::new(),
        span: main_span(),
    })
}

fn roundtrip(function: u32, value: Operand, result: TypeId) -> Expr {
    Expr::Call(call(function, vec![value], Vec::new(), result))
}

fn functions(main: Function) -> Vec<Function> {
    let suffix = closure_function(
        "suffix",
        &[("text", STRING)],
        &[("mark", STRING)],
        &[1],
        0,
        STRING,
        block(
            vec![],
            yield_expr(Expr::Interpolate {
                parts: vec![string_part(local(0)), string_part(local(1))],
            }),
        ),
    );
    let plain = closure_function(
        "plain",
        &[("text", STRING)],
        &[],
        &[],
        0,
        STRING,
        block(vec![], yield_operand(local(0))),
    );
    let again = closure_function(
        "again",
        &[("text", STRING)],
        &[("inner", SHOUT), ("once", STRING)],
        &[1],
        0,
        STRING,
        block(
            vec![let_(2, invoke(local(1), vec![local(0)], STRING))],
            yield_expr(invoke(local(1), vec![local(2)], STRING)),
        ),
    );
    let printer = closure_function(
        "printer",
        &[("text", STRING)],
        &[("tag", STRING)],
        &[1],
        1,
        UNIT,
        block(
            vec![
                print(EvidenceRef::Param(0), local(1)),
                print(EvidenceRef::Param(0), local(0)),
            ],
            yield_operand(Operand::Literal(tero_core::Literal::Unit)),
        ),
    );
    vec![
        main,
        probe("probe_roundtrip", SHOUT),
        probe("probe_roundtrip", HOLDER),
        probe("probe_roundtrip", PRINT_UNIT),
        suffix,
        plain,
        again,
        printer,
    ]
}

fn run_lines(main: Function, name: &str) -> Vec<String> {
    let mut built: Program = program(Vec::new(), 0);
    built.types.extend(value_types());
    built.functions = functions(main);
    built.finalize();
    let bytes = emit_valid(&built);
    let events = run_everywhere(name, &bytes, &Host::Web);
    let (written, rest) = decode(&events);
    assert_eq!(rest, [exit_line(0)], "{name}");
    written.lines().map(str::to_string).collect()
}

fn decode(events: &[String]) -> (String, Vec<String>) {
    const OUTPUT: &str = r#"{"event":"output","stream":"stdout","text":""#;
    let mut written = String::new();
    let mut rest = Vec::new();
    for event in events {
        match event
            .strip_prefix(OUTPUT)
            .and_then(|tail| tail.strip_suffix(r#""}"#))
        {
            Some(text) => written.push_str(&unescape(text)),
            None => rest.push(event.clone()),
        }
    }
    (written, rest)
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[test]
fn function_values_survive_a_copy_and_a_relocation() {
    let locals = [
        ("suffix", SHOUT),
        ("moved", SHOUT),
        ("said", STRING),
        ("plain", SHOUT),
        ("plain_moved", SHOUT),
        ("plain_said", STRING),
        ("holder", HOLDER),
        ("holder_moved", HOLDER),
        ("held", SHOUT),
        ("held_said", STRING),
        ("again", SHOUT),
        ("again_moved", SHOUT),
        ("again_said", STRING),
    ];
    let statements = vec![
        let_(1, closure(SHOUTING, vec![string("!?")], vec![])),
        let_(2, roundtrip(ROUNDTRIP_SHOUT, local(1), SHOUT)),
        let_(3, invoke(local(2), vec![string("hey")], STRING)),
        print(INSTALLED, local(3)),
        let_(4, closure(PLAIN, vec![], vec![])),
        let_(5, roundtrip(ROUNDTRIP_SHOUT, local(4), SHOUT)),
        let_(6, invoke(local(5), vec![string("same")], STRING)),
        print(INSTALLED, local(6)),
        let_(
            7,
            Expr::Record {
                ty: HOLDER,
                fields: vec![string("box"), local(1)],
            },
        ),
        let_(8, roundtrip(ROUNDTRIP_HOLDER, local(7), HOLDER)),
        let_(
            9,
            Expr::Field {
                value: local(8),
                ty: HOLDER,
                field: 1,
            },
        ),
        let_(10, invoke(local(9), vec![string("held")], STRING)),
        print(INSTALLED, local(10)),
        let_(11, closure(AGAIN, vec![local(1)], vec![])),
        let_(12, roundtrip(ROUNDTRIP_SHOUT, local(11), SHOUT)),
        let_(13, invoke(local(12), vec![string("go")], STRING)),
        print(INSTALLED, local(13)),
    ];
    let main = console_main(&locals, statements, exit_success());
    assert_eq!(
        run_lines(main, "closures-roundtrip"),
        ["hey!?", "same", "held!?", "go!?!?"]
    );
}

#[test]
fn a_function_value_keeps_the_handler_it_was_written_under() {
    let locals = [("printer", PRINT_UNIT), ("first", UNIT), ("second", UNIT)];
    let statements = vec![
        let_(1, closure(PRINTER, vec![string("note:")], vec![INSTALLED])),
        let_(2, invoke(local(1), vec![string("one")], UNIT)),
        let_(3, invoke(local(1), vec![string("two")], UNIT)),
    ];
    let main = console_main(&locals, statements, exit_success());
    assert_eq!(
        run_lines(main, "closures-evidence"),
        ["note:", "one", "note:", "two"]
    );
}
