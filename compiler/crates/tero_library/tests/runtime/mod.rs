use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use tero_base::{BuildMode, VirtualProject};
use tero_driver::{Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"callbacks\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";

fn compiler_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runtime_module() -> PathBuf {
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
            .current_dir(compiler_root())
            .status()
            .expect("cargo runs");
        assert!(status.success(), "tero_rt builds for wasm32");
    });
    target.join("wasm32-unknown-unknown/debug/tero_rt.wasm")
}

fn javascript() -> &'static str {
    ["node", "bun"]
        .into_iter()
        .find(|program| {
            Command::new(program)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .expect("node or bun on the PATH")
}

pub struct Run {
    pub lines: Vec<String>,
    pub exit_code: i32,
}

pub fn run(name: &str, source: &str) -> Run {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", source);
    let compilation = compile(&project, BuildMode::Program, Stop::AfterLower);
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(rendered.is_empty(), "{name}: {rendered:#?}");
    let core = compilation.core.as_ref().expect("a lowered program");
    let bytes = tero_wasm::emit(core, &compilation.sources).expect("the program emits");
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("callbacks-{name}.wasm"));
    std::fs::write(&path, bytes).expect("the module is written");
    let output = Command::new(javascript())
        .arg(compiler_root().join("web/test/run-module.ts"))
        .arg(&path)
        .arg(runtime_module())
        .output()
        .expect("the host runs");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{name}: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut printed = String::new();
    let mut exit_code = None;
    for line in stdout.lines() {
        if let Some(text) = line
            .strip_prefix(r#"{"event":"output","stream":"stdout","text":""#)
            .and_then(|tail| tail.strip_suffix(r#""}"#))
        {
            printed.push_str(&text.replace("\\n", "\n"));
        } else if let Some(code) = line
            .strip_prefix(r#"{"event":"exit","code":"#)
            .and_then(|tail| tail.strip_suffix('}'))
        {
            exit_code = code.parse().ok();
        } else {
            panic!("{name}: unexpected host event {line}");
        }
    }
    Run {
        lines: printed.lines().map(str::to_string).collect(),
        exit_code: exit_code.unwrap_or_else(|| panic!("{name}: no exit event: {stdout}")),
    }
}
