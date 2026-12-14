use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use tero_base::{BuildMode, SourceMap, VirtualProject};
use tero_core::Program;
use tero_driver::{Stop, compile};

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
        .with_file("app/main.tero", source);
    let built = compile(&project, BuildMode::Program, Stop::AfterLower);
    assert!(
        built.diagnostics.is_empty(),
        "{:?}\n{source}",
        built.diagnostics
    );
    (built.core.unwrap(), built.sources)
}

pub struct Node {
    process: Child,
    output: BufReader<ChildStdout>,
}

impl Node {
    pub fn new() -> Self {
        let mut process = Command::new("node")
            .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
            .args([
                "--no-liftoff",
                "--input-type=module",
                "-e",
                include_str!("frame.mjs"),
            ])
            .arg(crate::support::runtime_module())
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
