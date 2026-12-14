#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use tero_base::VirtualProject;
use tero_web::{CompileOutput, compile_project};
use wasmparser::{Validator, WasmFeatures};

pub fn programs_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs")
}

fn read_tree(root: &Path, folder: &Path, project: &mut VirtualProject) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            read_tree(root, &path, project);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "tero")
        {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            project.insert(&relative, &std::fs::read_to_string(&path).expect("source"));
        }
    }
}

pub fn program(name: &str) -> VirtualProject {
    let root = programs_root().join(name);
    let mut project = VirtualProject::new();
    read_tree(&root, &root, &mut project);
    project
}

pub fn expected(name: &str) -> (String, i32) {
    let folder = programs_root().join(name);
    let stdout = std::fs::read_to_string(folder.join("expected.stdout")).expect("expected.stdout");
    let exit = std::fs::read_to_string(folder.join("expected.exit")).expect("expected.exit");
    (stdout, exit.trim().parse().expect("an exit code"))
}

pub fn features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

pub fn compile_valid(project: &VirtualProject) -> Vec<u8> {
    match compile_project(project) {
        CompileOutput::Module(bytes) => {
            Validator::new_with_features(features())
                .validate_all(&bytes)
                .expect("a valid module");
            bytes
        }
        CompileOutput::Diagnostics(json) => panic!("diagnostics instead of a module: {json}"),
    }
}

pub fn diagnostics(project: &VirtualProject) -> String {
    match compile_project(project) {
        CompileOutput::Module(_) => panic!("a module instead of diagnostics"),
        CompileOutput::Diagnostics(json) => json,
    }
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
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target");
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

pub struct Run {
    pub stdout: String,
    pub stderr: String,
    pub end: String,
}

fn run_on(javascript: &str, name: &str, bytes: &[u8]) -> Run {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("m1-{name}-{javascript}.wasm"));
    std::fs::write(&path, bytes).expect("the module is written");
    let output = Command::new(javascript)
        .arg(web_dir().join("test/run-module.ts"))
        .arg(&path)
        .arg(runtime_module())
        .output()
        .expect("the host runs");
    let events = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{javascript} failed:\n{events}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut run = Run {
        stdout: String::new(),
        stderr: String::new(),
        end: String::new(),
    };
    for line in events.lines() {
        let output_of = |stream: &str| {
            line.strip_prefix(&format!(
                r#"{{"event":"output","stream":"{stream}","text":""#
            ))
            .and_then(|tail| tail.strip_suffix(r#""}"#))
            .map(|text| text.replace("\\n", "\n"))
        };
        if let Some(text) = output_of("stdout") {
            run.stdout.push_str(&text);
        } else if let Some(text) = output_of("stderr") {
            run.stderr.push_str(&text);
        } else {
            run.end.push_str(line);
        }
    }
    run
}

pub fn run_everywhere(name: &str, bytes: &[u8]) -> Run {
    let mut runs = javascript_runtimes()
        .into_iter()
        .map(|javascript| (javascript, run_on(javascript, name, bytes)));
    let (first_runtime, first) = runs.next().expect("a JavaScript runtime");
    for (javascript, run) in runs {
        assert_eq!(
            (&run.stdout, &run.stderr, &run.end),
            (&first.stdout, &first.stderr, &first.end),
            "{javascript} and {first_runtime} disagree on {name}"
        );
    }
    first
}

pub fn exit_line(code: i32) -> String {
    format!(r#"{{"event":"exit","code":{code}}}"#)
}
