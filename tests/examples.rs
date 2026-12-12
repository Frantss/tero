use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
const ERROR_EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/errors");

fn selected_tero_files(directory: &str) -> Vec<PathBuf> {
    let filter = std::env::var("TERO_EXAMPLE").unwrap_or_default();
    let mut paths: Vec<PathBuf> = fs::read_dir(directory)
        .expect("examples directory exists")
        .map(|entry| entry.expect("readable directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "tero")
        })
        .filter(|path| path.to_string_lossy().contains(&filter))
        .collect();
    paths.sort();
    paths
}

fn compile(path: &Path) -> Result<Result<String, String>, String> {
    let file = path.display().to_string();
    let source = fs::read_to_string(path).expect("readable example");
    catch_unwind(AssertUnwindSafe(|| tero::compile_to_js(&source, &file)))
        .map(|compiled| {
            compiled
                .map_err(|diagnostics| tero::diagnostic::render_all(&diagnostics, &file, &source))
        })
        .map_err(|payload| {
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
                .unwrap_or_else(|| "unknown panic".to_string())
        })
}

fn expectation(path: &Path, extension: &str) -> String {
    let expected_path = path.with_extension(extension);
    fs::read_to_string(&expected_path)
        .unwrap_or_else(|_| panic!("missing {}", expected_path.display()))
}

fn run_javascript(path: &Path, javascript: &str) -> Result<String, String> {
    let name = path.file_stem().expect("file name").to_string_lossy();
    let script = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.js"));
    fs::write(&script, javascript).expect("writable target directory");
    let output = Command::new("bun")
        .arg(&script)
        .output()
        .map_err(|error| format!("cannot run bun: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "bun exited with {}\nstdout:\n{stdout}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

fn report(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "{} failing:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn examples_print_expected_output() {
    let mut failures = Vec::new();
    for path in selected_tero_files(EXAMPLES) {
        let expected = expectation(&path, "out");
        let name = path.display();
        match compile(&path) {
            Err(panic) => failures.push(format!("{name}: compiler panicked: {panic}")),
            Ok(Err(diagnostics)) => {
                failures.push(format!("{name}: did not compile:\n{diagnostics}"))
            }
            Ok(Ok(javascript)) => match run_javascript(&path, &javascript) {
                Err(problem) => failures.push(format!("{name}: {problem}")),
                Ok(actual) if actual != expected => failures.push(format!(
                    "{name}: wrong output\nexpected:\n{expected}\nactual:\n{actual}"
                )),
                Ok(_) => {}
            },
        }
    }
    report(failures);
}

#[test]
fn error_examples_fail_with_expected_message() {
    let mut failures = Vec::new();
    for path in selected_tero_files(ERROR_EXAMPLES) {
        let expected = expectation(&path, "err").trim().to_string();
        let name = path.display();
        match compile(&path) {
            Err(panic) => failures.push(format!("{name}: compiler panicked: {panic}")),
            Ok(Ok(_)) => failures.push(format!(
                "{name}: compiled, expected an error containing: {expected}"
            )),
            Ok(Err(diagnostics)) if !diagnostics.contains(&expected) => failures.push(format!(
                "{name}: expected an error containing: {expected}\nactual:\n{diagnostics}"
            )),
            Ok(Err(_)) => {}
        }
    }
    report(failures);
}
