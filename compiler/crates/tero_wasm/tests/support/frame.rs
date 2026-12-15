use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use tero_base::{BuildMode, SourceMap, VirtualProject};
use tero_core::Program;
use tero_driver::{Stop, compile};

include!("prune.rs");

pub fn lower(source: &str) -> (Program, SourceMap) {
    let project = VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", &prune_imports(source));
    let built = compile(&project, BuildMode::Program, Stop::AfterLower);
    assert!(
        built.diagnostics.is_empty(),
        "{:?}\n{source}",
        built.diagnostics
    );
    (built.core.unwrap(), built.sources)
}

pub fn optimized_runtime() -> std::path::PathBuf {
    use std::sync::OnceLock;
    static BUILT: OnceLock<std::path::PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let target = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target");
            let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
                .args([
                    "build",
                    "-p",
                    "tero_rt",
                    "--profile",
                    "web",
                    "--target",
                    "wasm32-unknown-unknown",
                    "--target-dir",
                ])
                .arg(&target)
                .status()
                .unwrap();
            assert!(status.success());
            target.join("wasm32-unknown-unknown/web/tero_rt.wasm")
        })
        .clone()
}

#[allow(dead_code)]
pub struct Node {
    process: Child,
    output: BufReader<ChildStdout>,
}

#[allow(dead_code)]
impl Node {
    pub fn new() -> Self {
        Self::spawn(None)
    }
    pub fn stepping(cancel: u32) -> Self {
        Self::spawn(Some(cancel))
    }
    fn spawn(cancel: Option<u32>) -> Self {
        let mut process = Command::new("node")
            .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
            .args([
                "--no-liftoff",
                "--input-type=module",
                "-e",
                include_str!("frame.mjs"),
            ])
            .arg(optimized_runtime())
            .args(cancel.map(|i| i.to_string()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        Self { process, output }
    }

    pub fn run(&mut self, bytes: &[u8]) -> String {
        let input = self.process.stdin.as_mut().unwrap();
        input
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        input.write_all(bytes).unwrap();
        let mut line = String::new();
        assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "node exited");
        line.trim().to_string()
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.process.stdin.take();
        let _ = self.process.wait();
    }
}
