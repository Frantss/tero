use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use tero_driver::{Compilation, Phase};
use tero_rules::RuleId;

use crate::{Outcome, compiler_root};

pub fn check_defect(compilation: &Compilation, expected: RuleId) -> Outcome {
    let Some(core) = compilation
        .core
        .as_ref()
        .filter(|_| compilation.completed == Phase::Lowered && compilation.diagnostics.is_empty())
    else {
        return Outcome::Fail(format!(
            "expected runtime defect {expected}, but compilation stopped at {:?}: {:?}",
            compilation.completed, compilation.diagnostics
        ));
    };
    let bytes = match tero_wasm::emit(core, &compilation.sources) {
        Ok(bytes) => bytes,
        Err(error) => return Outcome::Fail(format!("wasm emission failed: {error}")),
    };
    let end = match execute(&bytes) {
        Ok(end) => end,
        Err(error) => return Outcome::Fail(format!("runtime harness: {error}")),
    };
    let mut fields = end.split_whitespace();
    if fields.next() == Some("defect") && fields.next() == Some(expected.as_str()) {
        Outcome::Pass
    } else {
        Outcome::Fail(format!(
            "expected runtime defect {expected}, got {}",
            end.trim()
        ))
    }
}

fn execute(bytes: &[u8]) -> io::Result<String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let tmp = compiler_root().join("target/tmp");
    let target = tmp.join("runtime-target-web");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(compiler_root())
        .args([
            "build",
            "-q",
            "-p",
            "tero_rt",
            "--profile",
            "web",
            "--target",
            "wasm32-unknown-unknown",
            "--target-dir",
        ])
        .arg(&target)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("building tero_rt: {status}")));
    }
    let runtime = target.join("wasm32-unknown-unknown/web/tero_rt.wasm");
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = tmp.join(format!("conformance-{}-{id}", std::process::id()));
    fs::create_dir(&dir)?;
    let end = run_batch(&dir, &runtime, bytes);
    fs::remove_dir_all(dir)?;
    end
}

fn run_batch(dir: &Path, runtime: &Path, bytes: &[u8]) -> io::Result<String> {
    fs::write(dir.join("example.wasm"), bytes)?;
    fs::write(
        dir.join("jobs.json"),
        r#"[{"id":"example","module":"example.wasm"}]"#,
    )?;
    let output = Command::new("bun")
        .current_dir(dir)
        .arg(compiler_root().join("web/test/run-batch.ts"))
        .arg(runtime)
        .arg("jobs.json")
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "wasm host {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    fs::read_to_string(dir.join("example.wasm.end"))
}
