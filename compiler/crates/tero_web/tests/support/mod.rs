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
            .map(unescape_json)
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

pub fn count_calls(name: &str, bytes: &[u8], watched: &[&str]) -> Vec<u64> {
    let javascript = javascript_runtimes()[0];
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("calls-{name}-{javascript}.wasm"));
    std::fs::write(&path, bytes).expect("the module is written");
    let output = Command::new(javascript)
        .arg(web_dir().join("test/count-calls.ts"))
        .arg(&path)
        .arg(runtime_module())
        .args(watched)
        .output()
        .expect("the host runs");
    let events = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{javascript} failed:\n{events}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = events
        .lines()
        .find(|line| line.starts_with(r#"{"event":"calls""#))
        .expect("a calls event");
    assert!(line.ends_with(r#""end":"exit"}"#), "{line}");
    watched
        .iter()
        .map(|call| {
            let key = format!("\"{call}\":");
            let start = line.find(&key).expect("a counted call") + key.len();
            let digits: String = line[start..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().expect("a count")
        })
        .collect()
}

pub fn exit_line(code: i32) -> String {
    format!(r#"{{"event":"exit","code":{code}}}"#)
}

fn unescape_json(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('u') => {
                let code: String = chars.by_ref().take(4).collect();
                let unit = u32::from_str_radix(&code, 16).expect("a \\u escape");
                out.push(char::from_u32(unit).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn json_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let start = line.find(&format!("\"{key}\":"))? + key.len() + 3;
    let rest = &line[start..];
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let end = rest.find(['"', ',', '}']).unwrap_or(rest.len());
    Some(&rest[..end])
}

impl Run {
    pub fn end_text(&self) -> String {
        let line = self.end.as_str();
        match json_field(line, "event") {
            Some("exit") => format!("exit {}", json_field(line, "code").unwrap_or("?")),
            Some(kind @ ("defect" | "undecided")) => {
                let rule = json_field(line, "rule").unwrap_or("?");
                match (
                    json_field(line, "path"),
                    json_field(line, "line"),
                    json_field(line, "column"),
                ) {
                    (Some(path), Some(row), Some(column)) => {
                        format!("{kind} {rule} {path}:{row}:{column}")
                    }
                    _ => format!("{kind} {rule}"),
                }
            }
            _ => line.to_string(),
        }
    }
}

/// Drops the names of a `from "..." import { ... };` line that the rest of the source never writes, and the line when none is left. A fixture header lists every name some test may need, and [modules.import.unused] makes an unused one an error.
pub fn prune_imports(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut kept = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some((head, items)) = line
            .strip_prefix("from \"")
            .and_then(|rest| rest.split_once("import { "))
            .and_then(|(head, rest)| Some((head, rest.strip_suffix(" };")?)))
        else {
            kept.push(line.to_string());
            continue;
        };
        let others: String = lines
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, other)| *other)
            .collect::<Vec<_>>()
            .join("\n");
        let used: Vec<&str> = items
            .split(", ")
            .filter(|item| {
                let name = item.split(" as ").last().unwrap_or(item);
                contains_word(&others, name)
            })
            .collect();
        if !used.is_empty() {
            kept.push(format!("from \"{head}import {{ {} }};", used.join(", ")));
        }
    }
    let mut text = kept.join("\n");
    if source.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn contains_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    text.match_indices(word).any(|(at, _)| {
        let before = at == 0 || !is_word(bytes[at - 1]);
        let after = bytes
            .get(at + word.len())
            .is_none_or(|byte| !is_word(*byte));
        before && after
    })
}
