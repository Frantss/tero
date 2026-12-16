#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use tero_base::{FileId, FileKind, Origin, SourceMap, Span};
use tero_core::{
    ArgMode, Block, BlockEnd, Call, Callee, Capability, CapabilityId, EvidenceRef, Expr, FieldDef,
    Function, FunctionId, FunctionKind, Handler, HandlerId, HandlerKind, InstanceKey, Literal,
    LocalDecl, LocalId, Operand, OperationSig, Ownership, Program, RegionId, ScopeKind, Stmt,
    TailCall, TextPart, TypeDef, TypeId, TypeKind, VariantDef, With,
};
use tero_library::HostCapability;
use wasmparser::{Validator, WasmFeatures};

pub fn scratch_folder() -> &'static Path {
    Path::new(option_env!("CARGO_TARGET_TMPDIR").unwrap_or("target"))
}

pub const UNIT: TypeId = TypeId(0);
pub const STRING: TypeId = TypeId(1);
pub const INT: TypeId = TypeId(2);
pub const BOOL: TypeId = TypeId(3);
pub const EXIT_CODE: TypeId = TypeId(4);
pub const OPTION_STRING: TypeId = TypeId(5);
pub const CONSOLE: CapabilityId = CapabilityId(0);
pub const NATIVE_CONSOLE: HandlerId = HandlerId(0);

pub const SOURCE: &str =
    "// the program under test\nfn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
pub const MAIN_START: u32 = 26;

pub fn span(start: u32, end: u32) -> Span {
    Span {
        file: FileId(0),
        start,
        end,
    }
}

pub fn main_span() -> Span {
    span(MAIN_START, SOURCE.len() as u32)
}

pub fn sources() -> SourceMap {
    let mut map = SourceMap::default();
    map.add("app/main.tero", SOURCE, FileKind::Source, Origin::User);
    map
}

fn type_def(name: &str, kind: TypeKind) -> TypeDef {
    TypeDef {
        name: name.to_string(),
        kind,
    }
}

fn variant(name: &str, fields: &[(&str, TypeId)]) -> VariantDef {
    VariantDef {
        name: name.to_string(),
        fields: fields
            .iter()
            .map(|(name, ty)| FieldDef {
                name: name.to_string(),
                ty: *ty,
            })
            .collect(),
    }
}

fn operation(name: &str, index: u32, params: &[TypeId], result: TypeId) -> OperationSig {
    OperationSig {
        name: name.to_string(),
        declaration_index: index,
        type_args: Vec::new(),
        implicit_evidence: Vec::new(),
        params: params.to_vec(),
        result,
        fails: Vec::new(),
    }
}

pub fn program(functions: Vec<Function>, entry: u32) -> Program {
    let mut built = Program {
        brands: Vec::new(),
        types: vec![
            type_def("Unit", TypeKind::Unit),
            type_def("String", TypeKind::String),
            type_def("Int", TypeKind::Int),
            type_def("Bool", TypeKind::Bool),
            type_def(
                "ExitCode",
                TypeKind::Sum {
                    variants: vec![
                        variant("Success", &[]),
                        variant("Failure", &[("code", INT)]),
                    ],
                },
            ),
            type_def(
                "Option",
                TypeKind::Sum {
                    variants: vec![variant("None", &[]), variant("Some", &[("value", STRING)])],
                },
            ),
        ],
        capabilities: vec![Capability {
            name: "Console".to_string(),
            tag: None,
            host: Some(HostCapability::Console),
            operations: vec![
                operation("print", 0, &[STRING], UNIT),
                operation("print_error", 1, &[STRING], UNIT),
                operation("write", 2, &[STRING], UNIT),
                operation("write_error", 3, &[STRING], UNIT),
                operation("read_line", 4, &[], OPTION_STRING),
            ],
        }],
        functions,
        handlers: vec![Handler {
            name: "native_console".to_string(),
            capability: CONSOLE,
            kind: HandlerKind::Host(HostCapability::Console),
            span: span(0, 1),
        }],
        machines: Vec::new(),
        constants: Vec::new(),
        entry: FunctionId(entry),
        tests: Vec::new(),
        suites: Vec::new(),
        undecided: Vec::new(),
    };
    built.finalize();
    built
}

pub fn local(index: u32) -> Operand {
    Operand::Local {
        local: LocalId(index),
        last_use: false,
    }
}

pub fn int(value: i64) -> Operand {
    Operand::Literal(Literal::Int(value))
}

pub fn boolean(value: bool) -> Operand {
    Operand::Literal(Literal::Bool(value))
}

pub fn string(text: &str) -> Operand {
    Operand::Literal(Literal::String(text.to_string()))
}

pub fn text(text: &str) -> TextPart {
    TextPart::Text(text.to_string())
}

pub fn int_part(operand: Operand) -> TextPart {
    TextPart::Value {
        value: operand,
        ty: INT,
    }
}

pub fn string_part(operand: Operand) -> TextPart {
    TextPart::Value {
        value: operand,
        ty: STRING,
    }
}

pub fn block(statements: Vec<Stmt>, end: BlockEnd) -> Block {
    Block {
        scope: ScopeKind::Source,
        statements,
        end,
        span: main_span(),
    }
}

pub fn yield_expr(expr: Expr) -> BlockEnd {
    BlockEnd::Yield(Box::new(expr))
}

pub fn yield_operand(operand: Operand) -> BlockEnd {
    yield_expr(Expr::Operand(operand))
}

pub fn let_(local: u32, value: Expr) -> Stmt {
    Stmt::Let {
        local: LocalId(local),
        value,
        span: main_span(),
    }
}

pub fn do_(value: Expr) -> Stmt {
    Stmt::Do {
        value,
        span: main_span(),
    }
}

pub fn exit_success() -> Expr {
    Expr::Variant {
        ty: EXIT_CODE,
        variant: 0,
        fields: Vec::new(),
    }
}

pub fn exit_failure(code: i64) -> Expr {
    Expr::Variant {
        ty: EXIT_CODE,
        variant: 1,
        fields: vec![int(code)],
    }
}

pub fn call(function: u32, args: Vec<Operand>, evidence: Vec<EvidenceRef>, result: TypeId) -> Call {
    Call {
        callee: Callee::Function(FunctionId(function)),
        args,
        evidence,
        type_args: Vec::new(),
        result,
        on_failure: Vec::new(),
        suspends: false,
        defects: Vec::new(),
        span: main_span(),
    }
}

pub fn console_operation(
    slot: u32,
    handler: EvidenceRef,
    args: Vec<Operand>,
    result: TypeId,
) -> Expr {
    Expr::Call(Call {
        callee: Callee::Operation {
            capability: CONSOLE,
            operation: slot,
            handler,
        },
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

pub fn print(handler: EvidenceRef, operand: Operand) -> Stmt {
    do_(console_operation(0, handler, vec![operand], UNIT))
}

pub fn tail_call(
    function: u32,
    args: Vec<Operand>,
    evidence: Vec<EvidenceRef>,
    modes: Vec<ArgMode>,
    result: TypeId,
) -> BlockEnd {
    BlockEnd::TailCall(Box::new(TailCall {
        call: call(function, args, evidence, result),
        arg_modes: modes,
        frontiers: vec![],
    }))
}

pub fn if_(condition: Operand, then: Block, otherwise: Block, result: TypeId) -> Expr {
    Expr::If {
        condition,
        then,
        otherwise,
        result,
    }
}

fn ownership_of(ty: TypeId, parameter: bool) -> Ownership {
    if ty == STRING || ty == EXIT_CODE || ty == OPTION_STRING {
        if parameter {
            Ownership::Borrowed
        } else {
            Ownership::Owned
        }
    } else {
        Ownership::Scalar
    }
}

pub struct FunctionSpec<'a> {
    pub name: &'a str,
    pub kind: FunctionKind,
    pub params: &'a [(&'a str, TypeId)],
    pub locals: &'a [(&'a str, TypeId)],
    pub evidence: usize,
    pub result: TypeId,
    pub tail_group: Option<u32>,
}

pub fn function(spec: FunctionSpec<'_>, body: Block) -> Function {
    let mut locals = Vec::new();
    for (name, ty) in spec.params {
        locals.push(LocalDecl {
            name: name.to_string(),
            ty: *ty,
            ownership: ownership_of(*ty, true),
            span: main_span(),
        });
    }
    for (name, ty) in spec.locals {
        locals.push(LocalDecl {
            name: name.to_string(),
            ty: *ty,
            ownership: ownership_of(*ty, false),
            span: main_span(),
        });
    }
    Function {
        name: spec.name.to_string(),
        instance: InstanceKey {
            source: spec.name.to_string(),
            definition: None,
            type_args: Vec::new(),
            callback_suspends: Vec::new(),
        },
        kind: spec.kind,
        span: main_span(),
        params: (0..spec.params.len() as u32).map(LocalId).collect(),
        captures: Vec::new(),
        evidence: vec![CONSOLE; spec.evidence],
        result: spec.result,
        fails: Vec::new(),
        suspends: false,
        tail_group: spec.tail_group,
        locals,
        body,
    }
}

pub fn declared<'a>(
    name: &'a str,
    params: &'a [(&'a str, TypeId)],
    locals: &'a [(&'a str, TypeId)],
    evidence: usize,
    result: TypeId,
    tail_group: Option<u32>,
) -> FunctionSpec<'a> {
    FunctionSpec {
        name,
        kind: FunctionKind::Declared,
        params,
        locals,
        evidence,
        result,
        tail_group,
    }
}

pub fn console_main(
    extra_locals: &[(&str, TypeId)],
    statements: Vec<Stmt>,
    exit: Expr,
) -> Function {
    let mut locals = vec![("exit", EXIT_CODE)];
    locals.extend_from_slice(extra_locals);
    let body = block(
        vec![let_(
            0,
            Expr::With(With {
                region: RegionId(0),
                handler: NATIVE_CONSOLE,
                args: Vec::new(),
                evidence: Vec::new(),
                setup_failure: Vec::new(),
                suspends: false,
                body: block(statements, yield_expr(exit)),
                result: EXIT_CODE,
                span: main_span(),
            }),
        )],
        yield_operand(local(0)),
    );
    let mut main = function(
        FunctionSpec {
            name: "main",
            kind: FunctionKind::Entry,
            params: &[],
            locals: &locals,
            evidence: 0,
            result: EXIT_CODE,
            tail_group: None,
        },
        body,
    );
    main.span = main_span();
    main
}

pub fn features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

pub fn emit_valid(program: &Program) -> Vec<u8> {
    let bytes = tero_wasm::emit(program, &sources()).expect("the program emits");
    Validator::new_with_features(features())
        .validate_all(&bytes)
        .expect("a valid module");
    bytes
}

fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web")
}

pub fn javascript_runtimes() -> Vec<&'static str> {
    let available: Vec<&str> = ["node", "bun"]
        .into_iter()
        .filter(|program| {
            Command::new(program)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(!available.is_empty(), "node or bun on the PATH");
    available
}

pub fn runtime_module() -> PathBuf {
    static BUILT: OnceLock<()> = OnceLock::new();
    let target = scratch_folder().join("runtime-target");
    BUILT.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let status = Command::new(cargo)
            .args([
                "build",
                "-p",
                "tero_rt",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .arg("--target-dir")
            .arg(&target)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("cargo runs");
        assert!(status.success(), "tero_rt builds for wasm32");
    });
    target.join("wasm32-unknown-unknown/debug/tero_rt.wasm")
}

pub enum Host {
    Web,
    FakeClock,
    Limited(u32),
}

pub fn run_on(javascript: &str, name: &str, bytes: &[u8], host: &Host) -> Vec<String> {
    let path = scratch_folder().join(format!("b2-{name}-{javascript}.wasm"));
    std::fs::write(&path, bytes).expect("the module is written");
    let mut command = Command::new(javascript);
    match host {
        Host::Web | Host::FakeClock => {
            command.arg(web_dir().join("test/run-module.ts"));
            command.arg(&path).arg(runtime_module());
            if matches!(host, Host::FakeClock) {
                command.arg("--fake-clock");
            }
        }
        Host::Limited(pages) => {
            command
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/limited-host.ts"));
            command
                .arg(&path)
                .arg(runtime_module())
                .arg(pages.to_string());
        }
    }
    let output = command.output().expect("the host runs");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{javascript} failed:\n{stdout}\n{stderr}"
    );
    stdout.lines().map(str::to_string).collect()
}

pub fn run_everywhere(name: &str, bytes: &[u8], host: &Host) -> Vec<String> {
    let mut runs = javascript_runtimes()
        .into_iter()
        .map(|javascript| (javascript, run_on(javascript, name, bytes, host)));
    let (first_runtime, first) = runs.next().expect("a JavaScript runtime");
    for (javascript, events) in runs {
        assert_eq!(
            events, first,
            "{javascript} and {first_runtime} disagree on {name}"
        );
    }
    first
}

pub fn printed(events: &[String]) -> (String, Vec<String>) {
    const OUTPUT: &str = r#"{"event":"output","stream":"stdout","text":""#;
    let mut written = String::new();
    let mut rest = Vec::new();
    for event in events {
        match event
            .strip_prefix(OUTPUT)
            .and_then(|tail| tail.strip_suffix(r#""}"#))
        {
            Some(text) => written.push_str(&text.replace("\\n", "\n")),
            None => rest.push(event.clone()),
        }
    }
    (written, rest)
}

pub fn output_line(stream: &str, text: &str) -> String {
    format!(r#"{{"event":"output","stream":"{stream}","text":"{text}"}}"#)
}

pub fn exit_line(code: i32) -> String {
    format!(r#"{{"event":"exit","code":{code}}}"#)
}
