use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");

struct Case {
    name: String,
    entry: PathBuf,
    expected: PathBuf,
}

fn cases(directory: &str, expectation: &str) -> Vec<Case> {
    let filter = std::env::var("TERO_EXAMPLE").unwrap_or_default();
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<Case> = entries
        .map(|entry| entry.expect("readable directory entry").path())
        .filter_map(|path| case(&path, expectation))
        .filter(|case| case.name.contains(&filter))
        .collect();
    found.sort_by(|left, right| left.name.cmp(&right.name));
    found
}

fn case(path: &Path, expectation: &str) -> Option<Case> {
    let name = path.display().to_string();
    if path.is_dir() {
        let expected = path.join(format!("expected.{expectation}"));
        return expected.exists().then(|| Case {
            name,
            entry: path.join("main"),
            expected,
        });
    }
    if path
        .extension()
        .is_some_and(|extension| extension == "tero")
    {
        return Some(Case {
            name,
            entry: path.to_path_buf(),
            expected: path.with_extension(expectation),
        });
    }
    None
}

fn compile(entry: &Path) -> Result<Result<String, String>, String> {
    catch_unwind(AssertUnwindSafe(|| tero::compile_path(entry))).map_err(|payload| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
            .unwrap_or_else(|| "unknown panic".to_string())
    })
}

fn expectation(case: &Case) -> String {
    fs::read_to_string(&case.expected)
        .unwrap_or_else(|_| panic!("missing {}", case.expected.display()))
}

fn run_javascript(case: &Case, javascript: &str) -> Result<String, String> {
    let file_name = case.name.replace(['/', '.'], "_");
    let script = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{file_name}.js"));
    fs::write(&script, javascript).expect("writable target directory");
    let engine = std::env::var("TERO_JS").unwrap_or_else(|_| "bun".to_string());
    let output = Command::new(&engine)
        .arg(&script)
        .output()
        .map_err(|error| format!("cannot run {engine}: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "{engine} exited with {}\nstdout:\n{stdout}\nstderr:\n{}",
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

fn check_runs(cases: Vec<Case>) {
    let mut failures = Vec::new();
    for case in cases {
        let expected = expectation(&case);
        match compile(&case.entry) {
            Err(panic) => failures.push(format!("{}: compiler panicked: {panic}", case.name)),
            Ok(Err(diagnostics)) => {
                failures.push(format!("{}: did not compile:\n{diagnostics}", case.name))
            }
            Ok(Ok(javascript)) => match run_javascript(&case, &javascript) {
                Err(problem) => failures.push(format!("{}: {problem}", case.name)),
                Ok(actual) if actual != expected => failures.push(format!(
                    "{}: wrong output\nexpected:\n{expected}\nactual:\n{actual}",
                    case.name
                )),
                Ok(_) => {}
            },
        }
    }
    report(failures);
}

fn check_errors(cases: Vec<Case>) {
    let mut failures = Vec::new();
    for case in cases {
        let expected = expectation(&case).trim().to_string();
        match compile(&case.entry) {
            Err(panic) => failures.push(format!("{}: compiler panicked: {panic}", case.name)),
            Ok(Ok(_)) => failures.push(format!(
                "{}: compiled, expected an error containing: {expected}",
                case.name
            )),
            Ok(Err(diagnostics)) if !diagnostics.contains(&expected) => failures.push(format!(
                "{}: expected an error containing: {expected}\nactual:\n{diagnostics}",
                case.name
            )),
            Ok(Err(_)) => {}
        }
    }
    report(failures);
}

#[test]
fn examples_print_expected_output() {
    check_runs(cases(EXAMPLES, "out"));
}

#[test]
fn project_examples_print_expected_output() {
    check_runs(cases(&format!("{EXAMPLES}/projects"), "out"));
}

#[test]
fn error_examples_fail_with_expected_message() {
    check_errors(cases(&format!("{EXAMPLES}/errors"), "err"));
}

#[test]
fn project_error_examples_fail_with_expected_message() {
    check_errors(cases(&format!("{EXAMPLES}/errors/projects"), "err"));
}
