use tero_base::{BuildMode, VirtualProject};
use tero_driver::{Stop, compile};
use tero_wasm::EmitError;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"plain\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const TESTS: &str = "from \"@tero/test\" import { Expect };\n\ntest \"equal numbers\" {\n  try Expect.equal(1i, 1i);\n}\n";

fn emitted(mode: BuildMode) -> (Result<Vec<u8>, EmitError>, tero_base::SourceMap) {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file("app/plain_test.tero", TESTS);
    let compilation = compile(&project, mode, Stop::AfterLower);
    let program = compilation.core.expect("lowered Core");
    (
        tero_wasm::emit(&program, &compilation.sources),
        compilation.sources,
    )
}

#[test]
fn a_test_build_is_not_emitted_as_if_it_were_the_program() {
    let (result, sources) = emitted(BuildMode::Tests { integration: false });
    let Err(EmitError::NotImplemented {
        feature,
        span: Some(span),
    }) = result
    else {
        panic!("the emitter must refuse a program that lists tests: {result:?}");
    };
    assert!(feature.contains("[host.test.run]"), "{feature}");
    let file = sources.get(span.file);
    assert_eq!(file.path, "app/plain_test.tero");
    assert_eq!(file.line_col(span.start), (3, 1));
}

#[test]
fn a_program_build_with_test_files_beside_it_is_emitted() {
    let (result, _) = emitted(BuildMode::Program);
    assert!(result.is_ok(), "{result:?}");
}
