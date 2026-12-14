use std::path::{Path, PathBuf};
use std::process::Command;

use tero_abi::{HostImport, RunStatus, Stream, export, status};
use tero_wasm::{EmitError, LINK_GLOBAL_STATIC_BASE, LINK_GLOBAL_TABLE_BASE, ModuleBuilder};
use wasm_encoder::{ConstExpr, Function, ValType};
use wasmparser::{Validator, WasmFeatures};

const GREETING: &str = "Tero runs on wasm\n";
const EXIT_CODE: i32 = 3;

fn baseline_features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

fn smoke_module() -> Result<Vec<u8>, EmitError> {
    let mut module = ModuleBuilder::new();
    let write = module.import_host(HostImport::Write)?;
    let exit = module.add_global(ValType::I32, true, &ConstExpr::i32_const(0));
    let greeting = module.add_static(GREETING.as_bytes(), 1);

    let task_type = module.signature(&[], &[ValType::I32]);
    let run_type = module.signature(&[ValType::I32], &[ValType::I32]);
    let main_task = module.declare_function(task_type);
    let run_main = module.declare_function(run_type);
    let run = module.declare_function(run_type);
    let init = module.declare_function(task_type);
    let exit_code = module.declare_function(task_type);
    let main_slot = module.add_table_entry(main_task);

    let mut body = Function::new([]);
    body.instructions()
        .i32_const(Stream::Stdout as i32)
        .global_get(LINK_GLOBAL_STATIC_BASE)
        .i32_const(greeting as i32)
        .i32_add()
        .i32_const(GREETING.len() as i32)
        .call(write)
        .i32_const(EXIT_CODE)
        .global_set(exit)
        .i32_const(status::READY)
        .end();
    module.define_function(main_task, body)?;

    let mut body = Function::new([]);
    body.instructions()
        .global_get(LINK_GLOBAL_TABLE_BASE)
        .i32_const(main_slot as i32)
        .i32_add()
        .call_indirect(0, task_type)
        .drop()
        .i32_const(RunStatus::Done as i32)
        .end();
    module.define_function(run_main, body)?;

    let mut body = Function::new([]);
    body.instructions().local_get(0).return_call(run_main).end();
    module.define_function(run, body)?;

    let mut body = Function::new([]);
    body.instructions().i32_const(0).end();
    module.define_function(init, body)?;

    let mut body = Function::new([]);
    body.instructions().global_get(exit).end();
    module.define_function(exit_code, body)?;

    module.export_function(export::INIT, init);
    module.export_function(export::RUN, run);
    module.export_function(export::EXIT_CODE, exit_code);
    module.finish()
}

fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web")
}

fn javascript_runtime() -> Option<&'static str> {
    ["node", "bun"].into_iter().find(|program| {
        Command::new(program)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

#[test]
fn smoke_module_validates_with_the_baseline_features() {
    let bytes = smoke_module().expect("a module");
    Validator::new_with_features(baseline_features())
        .validate_all(&bytes)
        .expect("a valid module");
}

#[test]
fn smoke_module_needs_tail_calls() {
    let bytes = smoke_module().expect("a module");
    let without_tail_calls = baseline_features().difference(WasmFeatures::TAIL_CALL);
    let Err(error) = Validator::new_with_features(without_tail_calls).validate_all(&bytes) else {
        panic!("return_call must need the tail-call feature");
    };
    assert!(error.to_string().contains("tail"), "{error}");
}

fn runtime_module() -> PathBuf {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target");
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
    target.join("wasm32-unknown-unknown/debug/tero_rt.wasm")
}

fn run_on_the_web_host(name: &str, runtime: Option<PathBuf>) {
    let bytes = smoke_module().expect("a module");
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, &bytes).expect("the module is written");
    let runtime_program = javascript_runtime().expect("node or bun on the PATH");
    let output = Command::new(runtime_program)
        .arg(web_dir().join("test/run-module.ts"))
        .arg(&path)
        .args(runtime)
        .output()
        .expect("the host runs");
    let runtime = runtime_program;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{runtime} failed:\n{stdout}\n{stderr}"
    );
    let events: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        events,
        vec![
            r#"{"event":"output","stream":"stdout","text":"Tero runs on wasm\n"}"#,
            r#"{"event":"exit","code":3}"#,
        ],
        "{stderr}"
    );
}

#[test]
fn smoke_module_runs_under_the_web_host() {
    run_on_the_web_host("smoke.wasm", None);
}

#[test]
fn smoke_module_links_with_the_runtime_module() {
    run_on_the_web_host("smoke-linked.wasm", Some(runtime_module()));
}

#[test]
fn emit_reports_what_is_missing_instead_of_panicking() {
    let program = tero_core::Program {
        types: Vec::new(),
        capabilities: Vec::new(),
        functions: Vec::new(),
        handlers: Vec::new(),
        machines: Vec::new(),
        constants: Vec::new(),
        entry: tero_core::FunctionId(0),
        tests: Vec::new(),
        suites: Vec::new(),
        undecided: Vec::new(),
    };
    let sources = tero_base::SourceMap::default();
    let error = tero_wasm::emit(&program, &sources).expect_err("not implemented yet");
    assert!(matches!(
        error,
        EmitError::NotImplemented { span: None, .. }
    ));
}
