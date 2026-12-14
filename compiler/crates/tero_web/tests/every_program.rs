mod support;

use support::*;
use tero_base::{BuildMode, Roots};
use tero_driver::Stop;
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

fn rooted_module(name: &str) -> Result<Vec<u8>, String> {
    let compilation = tero_driver::compile_rooted(
        &program(name),
        BuildMode::Program,
        Stop::AfterLower,
        Roots::Every,
    );
    if let Some(diagnostic) = compilation.diagnostics.first() {
        return Err(format!(
            "does not compile with every declaration a root: {}",
            diagnostic.render(&compilation.sources)
        ));
    }
    let core = compilation
        .core
        .ok_or("no Core IR and no diagnostic".to_string())?;
    tero_wasm::emit(&core, &compilation.sources).map_err(|error| error.to_string())
}

fn outcome(name: &str, roots: Roots) -> Result<(), String> {
    let bytes = match roots {
        Roots::Entry => match compile_project(&program(name)) {
            CompileOutput::Module(bytes) => bytes,
            CompileOutput::Diagnostics(json) => return Err(format!("does not compile: {json}")),
        },
        Roots::Every => rooted_module(name)?,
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

fn failures(roots: Roots) -> Vec<String> {
    program_names()
        .iter()
        .filter_map(|name| {
            outcome(name, roots)
                .err()
                .map(|error| format!("{name}: {error}"))
        })
        .collect()
}

#[test]
fn every_program_prints_and_ends_as_expected_in_node_and_bun() {
    let failures = failures(Roots::Entry);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_program_still_prints_and_ends_as_expected_with_every_declaration_a_root() {
    let failures = failures(Roots::Every);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
