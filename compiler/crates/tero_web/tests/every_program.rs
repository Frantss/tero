mod support;

use support::*;
use tero_web::{CompileOutput, compile_project};

fn program_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(programs_root())
        .expect("programs folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.is_dir())
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

fn read(name: &str, file: &str) -> Option<String> {
    std::fs::read_to_string(programs_root().join(name).join(file)).ok()
}

fn expected_end(name: &str) -> String {
    match (read(name, "expected.defect"), read(name, "expected.exit")) {
        (Some(defect), None) => format!("defect {}", defect.trim()),
        (None, Some(exit)) => format!("exit {}", exit.trim()),
        _ => panic!("{name} needs exactly one of expected.exit and expected.defect"),
    }
}

fn outcome(name: &str) -> Result<(), String> {
    let bytes = match compile_project(&program(name)) {
        CompileOutput::Module(bytes) => bytes,
        CompileOutput::Diagnostics(json) => return Err(format!("does not compile: {json}")),
    };
    wasmparser::Validator::new_with_features(features())
        .validate_all(&bytes)
        .map_err(|error| format!("invalid module: {error}"))?;
    let run = run_everywhere(name, &bytes);
    let actual = (run.stdout.clone(), run.stderr.clone(), run.end_text());
    let wanted = (
        read(name, "expected.stdout").expect("expected.stdout"),
        read(name, "expected.stderr").unwrap_or_default(),
        expected_end(name),
    );
    if actual == wanted {
        Ok(())
    } else {
        Err(format!("got {actual:?}\nwanted {wanted:?}"))
    }
}

#[test]
fn every_program_prints_and_ends_as_expected_in_node_and_bun() {
    let failures: Vec<String> = program_names()
        .iter()
        .filter_map(|name| outcome(name).err().map(|error| format!("{name}: {error}")))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
