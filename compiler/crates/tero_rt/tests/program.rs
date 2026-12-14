use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use tero_abi::{ABI_VERSION, NO_SITE, RuntimeRule, export, module, name, offset, status};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, CustomSection, DataSection, ElementSection, Elements,
    EntityType, ExportKind, ExportSection, Function, FunctionSection, GlobalSection, GlobalType,
    ImportSection, InstructionSink, MemArg, MemArgTarget, MemoryType, Module, RefType, TableType,
    TypeSection, ValType,
};
use wasmparser::{Validator, WasmFeatures};

const STATIC_SIZE: u32 = 64;
const INIT_ARGS_AT: i32 = 16;
const BLOCK_SIZE: i32 = 40_000;
const EXIT_CODE: i32 = 7;
const LIMITED_MAXIMUM_PAGES: u32 = 100;
const SITE_PATH: &str = "app/main.tero";
const SITE_LINE: u32 = 4;
const SITE_COLUMN: u32 = 3;

const WRITE: u32 = 0;
const RT_INIT: u32 = 1;
const RT_RUN: u32 = 2;
const RT_EXIT_CODE: u32 = 3;
const RT_SET_EXIT: u32 = 4;
const RT_STACK_GROW: u32 = 5;
const RT_STACK_RESET: u32 = 6;
const RT_WRITE_INT: u32 = 7;
const TERO_INIT: u32 = 8;
const TERO_RUN: u32 = 9;
const TERO_EXIT_CODE: u32 = 10;
const SYNC_OUT: u32 = 11;
const SYNC_IN: u32 = 12;
const ALLOC: u32 = 13;
const RELEASE: u32 = 14;
const PRINT_INT: u32 = 15;
const MAIN_TASK: u32 = 16;

const STATIC_BASE: u32 = 0;
const TABLE_BASE: u32 = 1;
const SP: u32 = 2;
const LIMIT: u32 = 3;
const BASE: u32 = 4;
const REGISTERS: u32 = 5;

#[derive(Clone, Copy)]
enum Scenario {
    ThreeSegments,
    HugeRequests,
    ExhaustMemory,
}

impl Scenario {
    fn label(self) -> &'static str {
        match self {
            Scenario::ThreeSegments => "three-segments",
            Scenario::HugeRequests => "huge-requests",
            Scenario::ExhaustMemory => "exhaust-memory",
        }
    }
}

fn word(offset: u32) -> MemArg {
    MemArg {
        offset: u64::from(offset),
        align: 2,
        target: MemArgTarget::Memory(0),
        ordering: None,
    }
}

fn long(offset: u32) -> MemArg {
    MemArg {
        offset: u64::from(offset),
        align: 3,
        target: MemArgTarget::Memory(0),
        ordering: None,
    }
}

fn store_register(sink: &mut InstructionSink, field: u32, global: u32) {
    sink.global_get(REGISTERS)
        .global_get(global)
        .i32_store(word(field));
}

fn load_register(sink: &mut InstructionSink, global: u32, field: u32) {
    sink.global_get(REGISTERS)
        .i32_load(word(field))
        .global_set(global);
}

fn static_store(sink: &mut InstructionSink, field: u32, value: impl FnOnce(&mut InstructionSink)) {
    sink.global_get(STATIC_BASE).i32_const(INIT_ARGS_AT);
    sink.i32_add();
    value(sink);
    sink.i32_store(word(field));
}

fn tero_init() -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    static_store(sink, 0, |sink| {
        sink.i32_const(ABI_VERSION as i32);
    });
    static_store(sink, 4, |sink| {
        sink.global_get(STATIC_BASE);
    });
    static_store(sink, 8, |sink| {
        sink.global_get(STATIC_BASE)
            .i32_const(STATIC_SIZE as i32)
            .i32_add();
    });
    static_store(sink, 12, |sink| {
        sink.global_get(TABLE_BASE);
    });
    static_store(sink, 16, |sink| {
        sink.i32_const(1);
    });
    static_store(sink, 20, |sink| {
        sink.global_get(TABLE_BASE);
    });
    sink.global_get(STATIC_BASE)
        .i32_const(INIT_ARGS_AT)
        .i32_add()
        .call(RT_INIT)
        .global_set(REGISTERS)
        .global_get(REGISTERS)
        .i32_eqz()
        .end();
    function
}

fn forwarding(callee: u32, parameters: u32) -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    for index in 0..parameters {
        sink.local_get(index);
    }
    sink.call(callee).end();
    function
}

fn sync_out() -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    store_register(sink, offset::REGISTERS_SP, SP);
    store_register(sink, offset::REGISTERS_LIMIT, LIMIT);
    store_register(sink, offset::REGISTERS_BASE, BASE);
    sink.end();
    function
}

fn sync_in() -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    load_register(sink, SP, offset::REGISTERS_SP);
    load_register(sink, LIMIT, offset::REGISTERS_LIMIT);
    load_register(sink, BASE, offset::REGISTERS_BASE);
    sink.end();
    function
}

fn alloc() -> Function {
    let mut function = Function::new([(2, ValType::I32)]);
    let sink = &mut function.instructions();
    sink.global_get(SP)
        .local_tee(2)
        .local_get(0)
        .i32_add()
        .local_tee(3)
        .global_get(LIMIT)
        .i32_gt_u()
        .if_(BlockType::Empty)
        .call(SYNC_OUT)
        .local_get(0)
        .local_get(1)
        .call(RT_STACK_GROW)
        .local_set(2)
        .call(SYNC_IN)
        .else_()
        .local_get(3)
        .global_set(SP)
        .end()
        .local_get(2)
        .end();
    function
}

fn release() -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    sink.local_get(0)
        .global_get(BASE)
        .i32_ge_u()
        .local_get(0)
        .global_get(SP)
        .i32_le_u()
        .i32_and()
        .if_(BlockType::Empty)
        .local_get(0)
        .global_set(SP)
        .else_()
        .call(SYNC_OUT)
        .local_get(0)
        .call(RT_STACK_RESET)
        .call(SYNC_IN)
        .end()
        .end();
    function
}

fn print_int() -> Function {
    let mut function = Function::new([(1, ValType::I32)]);
    let sink = &mut function.instructions();
    sink.global_get(SP)
        .local_set(1)
        .call(SYNC_OUT)
        .local_get(0)
        .i32_const(NO_SITE)
        .call(RT_WRITE_INT)
        .call(SYNC_IN)
        .i32_const(1)
        .local_get(1)
        .global_get(SP)
        .local_get(1)
        .i32_sub()
        .call(WRITE)
        .i32_const(1)
        .global_get(STATIC_BASE)
        .i32_const(1)
        .call(WRITE)
        .local_get(1)
        .global_set(SP)
        .end();
    function
}

fn print_segment_of(sink: &mut InstructionSink, address_local: u32) {
    sink.local_get(address_local)
        .i32_const(16)
        .i32_shr_u()
        .i64_extend_i32_u()
        .call(PRINT_INT);
}

fn three_segments() -> Function {
    let mut function = Function::new([(5, ValType::I32)]);
    let sink = &mut function.instructions();
    sink.call(SYNC_IN).global_get(SP).local_set(0);
    let values = [1, i64::MIN, i64::MAX];
    for (index, value) in values.iter().enumerate() {
        sink.i32_const(BLOCK_SIZE)
            .i32_const(0)
            .call(ALLOC)
            .local_tee(1 + index as u32)
            .i64_const(*value)
            .i64_store(long(0));
    }
    for index in 0..3 {
        print_segment_of(sink, 1 + index);
    }
    for index in 0..3 {
        sink.local_get(1 + index).i64_load(long(0)).call(PRINT_INT);
    }
    sink.local_get(0).call(RELEASE);
    sink.global_get(SP)
        .local_get(0)
        .i32_eq()
        .i64_extend_i32_u()
        .call(PRINT_INT);
    for _ in 0..2 {
        sink.i32_const(BLOCK_SIZE)
            .i32_const(0)
            .call(ALLOC)
            .local_set(4);
        print_segment_of(sink, 4);
    }
    sink.i32_const(EXIT_CODE)
        .call(RT_SET_EXIT)
        .call(SYNC_OUT)
        .i32_const(status::READY)
        .end();
    function
}

fn huge_requests() -> Function {
    let mut function = Function::new([]);
    let sink = &mut function.instructions();
    sink.call(SYNC_IN);
    for round in 1..=3 {
        sink.i32_const(0x6000_0000)
            .i32_const(0)
            .call(RT_STACK_GROW)
            .drop()
            .i64_const(round)
            .call(PRINT_INT);
    }
    sink.call(SYNC_OUT).i32_const(status::READY).end();
    function
}

fn exhaust_memory() -> Function {
    let mut function = Function::new([(1, ValType::I64)]);
    let sink = &mut function.instructions();
    sink.call(SYNC_IN)
        .global_get(BASE)
        .i32_const(16)
        .i32_shr_u()
        .i64_extend_i32_u()
        .call(PRINT_INT)
        .loop_(BlockType::Empty)
        .i32_const(60_000)
        .i32_const(0)
        .call(ALLOC)
        .drop()
        .local_get(0)
        .i64_const(1)
        .i64_add()
        .local_tee(0)
        .call(PRINT_INT)
        .br(0)
        .end()
        .call(SYNC_OUT)
        .i32_const(status::READY)
        .end();
    function
}

fn program(scenario: Scenario) -> Vec<u8> {
    let mut types = TypeSection::new();
    let signatures: [(&[ValType], &[ValType]); 10] = [
        (&[ValType::I32, ValType::I32, ValType::I32], &[]),
        (&[ValType::I32], &[ValType::I32]),
        (&[], &[ValType::I32]),
        (&[ValType::I32], &[]),
        (&[ValType::I32, ValType::I32], &[ValType::I32]),
        (&[ValType::I64, ValType::I32], &[]),
        (&[], &[]),
        (&[ValType::I32, ValType::I32], &[]),
        (&[ValType::I64], &[]),
        (&[ValType::I32], &[]),
    ];
    for (params, results) in signatures {
        types
            .ty()
            .function(params.iter().copied(), results.iter().copied());
    }
    const T_WRITE: u32 = 0;
    const T_I32_TO_I32: u32 = 1;
    const T_NOTHING_TO_I32: u32 = 2;
    const T_I32_TO_NOTHING: u32 = 3;
    const T_GROW: u32 = 4;
    const T_WRITE_INT: u32 = 5;
    const T_SYNC: u32 = 6;
    const T_PRINT: u32 = 8;

    let mut imports = ImportSection::new();
    imports.import(
        module::MEMORY,
        name::MEMORY,
        EntityType::Memory(MemoryType {
            minimum: 1,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        }),
    );
    imports.import(
        module::MEMORY,
        name::TABLE,
        EntityType::Table(TableType {
            element_type: RefType::FUNCREF,
            table64: false,
            minimum: 0,
            maximum: None,
            shared: false,
        }),
    );
    for link_global in [name::STATIC_BASE, name::TABLE_BASE] {
        imports.import(
            module::LINK,
            link_global,
            EntityType::Global(GlobalType {
                val_type: ValType::I32,
                mutable: false,
                shared: false,
            }),
        );
    }
    imports.import(module::HOST, "write", EntityType::Function(T_WRITE));
    imports.import(
        module::RUNTIME,
        "rt_init",
        EntityType::Function(T_I32_TO_I32),
    );
    imports.import(
        module::RUNTIME,
        "rt_run",
        EntityType::Function(T_I32_TO_I32),
    );
    imports.import(
        module::RUNTIME,
        "rt_exit_code",
        EntityType::Function(T_NOTHING_TO_I32),
    );
    imports.import(
        module::RUNTIME,
        "rt_set_exit",
        EntityType::Function(T_I32_TO_NOTHING),
    );
    imports.import(
        module::RUNTIME,
        "rt_stack_grow",
        EntityType::Function(T_GROW),
    );
    imports.import(
        module::RUNTIME,
        "rt_stack_reset",
        EntityType::Function(T_I32_TO_NOTHING),
    );
    imports.import(
        module::RUNTIME,
        "rt_write_int",
        EntityType::Function(T_WRITE_INT),
    );

    let mut functions = FunctionSection::new();
    for type_index in [
        T_NOTHING_TO_I32,
        T_I32_TO_I32,
        T_NOTHING_TO_I32,
        T_SYNC,
        T_SYNC,
        T_GROW,
        T_I32_TO_NOTHING,
        T_PRINT,
        T_NOTHING_TO_I32,
    ] {
        functions.function(type_index);
    }

    let mut globals = GlobalSection::new();
    for _ in 0..4 {
        globals.global(
            GlobalType {
                val_type: ValType::I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(0),
        );
    }

    let mut exports = ExportSection::new();
    exports.export(export::INIT, ExportKind::Func, TERO_INIT);
    exports.export(export::RUN, ExportKind::Func, TERO_RUN);
    exports.export(export::EXIT_CODE, ExportKind::Func, TERO_EXIT_CODE);

    let mut elements = ElementSection::new();
    elements.active(
        None,
        &ConstExpr::global_get(TABLE_BASE),
        Elements::Functions(Cow::Owned(vec![MAIN_TASK])),
    );

    let main_task = match scenario {
        Scenario::ThreeSegments => three_segments(),
        Scenario::HugeRequests => huge_requests(),
        Scenario::ExhaustMemory => exhaust_memory(),
    };
    let mut code = CodeSection::new();
    for body in [
        tero_init(),
        forwarding(RT_RUN, 1),
        forwarding(RT_EXIT_CODE, 0),
        sync_out(),
        sync_in(),
        alloc(),
        release(),
        print_int(),
        main_task,
    ] {
        code.function(&body);
    }

    let mut data = DataSection::new();
    data.active(0, &ConstExpr::global_get(STATIC_BASE), *b"\n");

    let rules: Vec<&str> = RuntimeRule::ALL.iter().map(|rule| rule.id()).collect();
    let link = format!(
        "{{\"abi\":{ABI_VERSION},\"static_size\":{STATIC_SIZE},\"table_size\":1,\"rules\":{rules:?},\"sites\":[{{\"path\":\"{SITE_PATH}\",\"line\":{SITE_LINE},\"column\":{SITE_COLUMN}}}]}}"
    );

    let mut wasm = Module::new();
    wasm.section(&types);
    wasm.section(&imports);
    wasm.section(&functions);
    wasm.section(&globals);
    wasm.section(&exports);
    wasm.section(&elements);
    wasm.section(&code);
    wasm.section(&data);
    wasm.section(&CustomSection {
        name: Cow::Borrowed(name::LINK_SECTION),
        data: Cow::Owned(link.into_bytes()),
    });
    wasm.finish()
}

fn features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web")
}

fn javascript_runtimes() -> Vec<&'static str> {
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

fn runtime_module(profile: &str) -> PathBuf {
    static BUILT: OnceLock<()> = OnceLock::new();
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target");
    BUILT.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        for profile in ["dev", "web"] {
            let status = Command::new(&cargo)
                .args([
                    "build",
                    "-p",
                    "tero_rt",
                    "--target",
                    "wasm32-unknown-unknown",
                ])
                .args(["--profile", profile])
                .arg("--target-dir")
                .arg(&target)
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .status()
                .expect("cargo runs");
            assert!(status.success(), "tero_rt builds for wasm32 with {profile}");
        }
    });
    let directory = if profile == "dev" { "debug" } else { profile };
    target
        .join("wasm32-unknown-unknown")
        .join(directory)
        .join("tero_rt.wasm")
}

enum Host {
    Web,
    Limited(u32),
}

fn run(scenario: Scenario, host: &Host, javascript: &str, profile: &str) -> Vec<String> {
    let bytes = program(scenario);
    Validator::new_with_features(features())
        .validate_all(&bytes)
        .expect("a valid program module");
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let program_path = directory.join(format!(
        "b1-{}-{javascript}-{profile}.wasm",
        scenario.label()
    ));
    std::fs::write(&program_path, &bytes).expect("the program is written");
    let mut command = Command::new(javascript);
    match host {
        Host::Web => {
            command.arg(web_dir().join("test/run-module.ts"));
            command.arg(&program_path).arg(runtime_module(profile));
        }
        Host::Limited(maximum_pages) => {
            let script =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/limited-host.ts");
            command.arg(script);
            command.arg(&program_path).arg(runtime_module(profile));
            command.arg(maximum_pages.to_string());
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

fn printed(events: &[String]) -> Vec<String> {
    const OUTPUT: &str = r#"{"event":"output","stream":"stdout","text":""#;
    let written: String = events
        .iter()
        .filter_map(|line| line.strip_prefix(OUTPUT)?.strip_suffix(r#""}"#))
        .collect();
    written
        .split("\\n")
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn last_event(events: &[String]) -> &str {
    events.last().expect("the host reports an end")
}

fn every_javascript_runtime_and_profile(check: impl Fn(&str, &str)) {
    for javascript in javascript_runtimes() {
        for profile in ["dev", "web"] {
            check(javascript, profile);
        }
    }
}

#[test]
fn the_hand_written_program_validates_for_every_scenario() {
    for scenario in [
        Scenario::ThreeSegments,
        Scenario::HugeRequests,
        Scenario::ExhaustMemory,
    ] {
        Validator::new_with_features(features())
            .validate_all(&program(scenario))
            .expect("a valid program module");
    }
}

#[test]
fn a_program_allocates_across_three_segments_writes_ints_and_exits_under_the_web_host() {
    every_javascript_runtime_and_profile(|javascript, profile| {
        let events = run(Scenario::ThreeSegments, &Host::Web, javascript, profile);
        let lines = printed(&events);
        let first: u64 = lines[0].parse().expect("a segment number");
        let expected: Vec<String> = [first, first + 1, first + 2]
            .iter()
            .map(u64::to_string)
            .chain([
                "1".to_string(),
                i64::MIN.to_string(),
                i64::MAX.to_string(),
                "1".to_string(),
                first.to_string(),
                (first + 1).to_string(),
            ])
            .collect();
        assert_eq!(lines, expected, "{javascript} {profile}");
        assert_eq!(
            last_event(&events),
            format!(r#"{{"event":"exit","code":{EXIT_CODE}}}"#),
            "{javascript} {profile}"
        );
    });
}

#[test]
fn a_request_past_the_memory_maximum_is_the_memory_defect_with_its_rule_and_site() {
    every_javascript_runtime_and_profile(|javascript, profile| {
        let events = run(Scenario::HugeRequests, &Host::Web, javascript, profile);
        assert_eq!(printed(&events), ["1", "2"], "{javascript} {profile}");
        assert_eq!(
            last_event(&events),
            format!(
                r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"memory.defect.memory","site":{{"path":"{SITE_PATH}","line":{SITE_LINE},"column":{SITE_COLUMN}}}}}}}}}"#
            ),
            "{javascript} {profile}"
        );
    });
}

#[test]
fn the_pool_uses_every_page_up_to_a_low_memory_maximum_and_then_reports_the_memory_defect() {
    every_javascript_runtime_and_profile(|javascript, profile| {
        let events = run(
            Scenario::ExhaustMemory,
            &Host::Limited(LIMITED_MAXIMUM_PAGES),
            javascript,
            profile,
        );
        let lines = printed(&events);
        let first_segment: u32 = lines[0].parse().expect("a segment number");
        let allocations: u32 = lines.last().expect("a count").parse().expect("a count");
        assert_eq!(
            allocations,
            LIMITED_MAXIMUM_PAGES - first_segment,
            "{javascript} {profile}"
        );
        assert_eq!(
            last_event(&events),
            format!(
                r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"memory.defect.memory","site":{{"path":"{SITE_PATH}","line":{SITE_LINE},"column":{SITE_COLUMN}}}}}}}}}"#
            ),
            "{javascript} {profile}"
        );
    });
}
