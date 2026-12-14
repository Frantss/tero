#![allow(dead_code)]

use tero_base::{BuildMode, VirtualProject};
use tero_driver::{Compilation, Stop, compile};

pub const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"hello\", layers: [Layer.App], packages: [] };\n}\n";
pub const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";
pub const MAIN: &str = "from \"@tero/host\" import { Console, native_console };\n\nfn main() -> ExitCode {\n  with native_console();\n  Console.print(\"hello\");\n  return ExitCode.Success;\n}\n";

pub fn hello_with(changes: &[(&str, &str)]) -> VirtualProject {
    let mut project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN);
    for (path, text) in changes {
        project.insert(path, text);
    }
    project
}

pub fn compile_files(changes: &[(&str, &str)]) -> Compilation {
    compile(&hello_with(changes), BuildMode::Program, Stop::AfterLower)
}

pub fn rendered(compilation: &Compilation) -> Vec<String> {
    compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect()
}

pub fn rules(compilation: &Compilation) -> Vec<String> {
    compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}
