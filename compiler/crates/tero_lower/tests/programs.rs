mod support;

use support::*;
use tero_base::{BuildMode, Code};
use tero_core::Program;
use tero_driver::{Stop, compile};

fn compile_program(name: &str) -> (Vec<String>, Vec<Code>, Option<Program>) {
    let compilation = compile(&read_program(name), BuildMode::Program, Stop::AfterLower);
    let messages = compilation
        .diagnostics
        .iter()
        .map(|d| d.render(&compilation.sources))
        .collect();
    let codes = compilation.diagnostics.iter().map(|d| d.code).collect();
    (messages, codes, compilation.core)
}

fn snapshot_of(name: &str) -> String {
    programs_root()
        .join(name)
        .join("expected.core")
        .to_string_lossy()
        .to_string()
}

fn lowers_and_validates(name: &str) {
    let (messages, _, core) = compile_program(name);
    assert!(messages.is_empty(), "{name}: {}", messages.join("\n"));
    let core = core.unwrap_or_else(|| panic!("{name} does not lower"));
    tero_core::validate(&core).expect("a valid program");
    snapshot_at(&snapshot_of(name), &core);
}

#[test]
fn hello_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("hello");
}

#[test]
fn greeter_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("greeter");
}

#[test]
fn stages_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("stages");
}

#[test]
fn refunds_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("refunds");
}
