#![allow(dead_code)]

use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Phase, Stop, compile};

#[path = "../prune/mod.rs"]
mod prune;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"semantics\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";
fn host_import(body: &str) -> &'static str {
    if body.contains("Console") {
        "from \"@tero/host\" import { Console, native_console };\n"
    } else {
        "from \"@tero/host\" import { native_console };\n"
    }
}

pub struct Outcome {
    pub findings: Vec<String>,
    pub rendered: String,
    pub checked: bool,
    pub lowered: bool,
}

pub fn compile_app(source: &str, stop: Stop) -> Outcome {
    let mut project = VirtualProject::new();
    project.insert("project.tero", PROJECT);
    project.insert("app/mod.tero", MODULE);
    project.insert("app/main.tero", &prune::prune_imports(source));
    let compilation = compile(&project, BuildMode::Program, stop);
    let findings = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let kind = match diagnostic.code {
                Code::Undecided(_) => " undecided",
                Code::Unsupported(_) => " unsupported",
                Code::NotImplemented(_) => " not implemented",
                Code::Rule(_) => "",
            };
            format!(
                "{}{kind}",
                diagnostic
                    .rule_id()
                    .map_or("none".to_string(), |rule| rule.to_string())
            )
        })
        .collect();
    Outcome {
        findings,
        rendered: compilation
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&compilation.sources))
            .collect::<Vec<_>>()
            .join("\n"),
        checked: compilation.completed >= Phase::Checked,
        lowered: compilation.core.is_some(),
    }
}

pub fn pure_program(declarations: &str, statements: &str) -> String {
    format!(
        "{declarations}\nfn main() -> ExitCode {{\n  {statements}\n  return ExitCode.Success;\n}}\n"
    )
}

pub fn console_program(declarations: &str, statements: &str) -> String {
    let body = format!("{declarations}{statements}");
    if !body.contains("Console") {
        return pure_program(declarations, statements);
    }
    let host = host_import(&body);
    format!(
        "{host}{declarations}\nfn main() -> ExitCode {{\n  with native_console();\n  {statements}\n  return ExitCode.Success;\n}}\n"
    )
}

pub fn rejected(source: &str, expected: &[&str]) {
    let outcome = compile_app(source, Stop::AfterLower);
    assert_eq!(outcome.findings, expected, "{source}\n{}", outcome.rendered);
    assert!(
        !outcome.lowered,
        "a rejected program must not lower: {source}"
    );
}

pub fn accepted(source: &str) {
    let outcome = compile_app(source, Stop::AfterCheck);
    assert!(
        outcome.findings.is_empty(),
        "{:?}: {source}\n{}",
        outcome.findings,
        outcome.rendered
    );
    assert!(outcome.checked, "{}: {source}", outcome.rendered);
}

pub fn lowers(source: &str) {
    let outcome = compile_app(source, Stop::AfterLower);
    assert!(
        outcome.findings.is_empty() && outcome.lowered,
        "{:?}: {source}\n{}",
        outcome.findings,
        outcome.rendered
    );
}

pub fn rejected_findings(source: &str) -> Vec<String> {
    let outcome = compile_app(source, Stop::AfterLower);
    assert!(
        !outcome.lowered,
        "a rejected program must not lower: {source}"
    );
    outcome.findings
}
