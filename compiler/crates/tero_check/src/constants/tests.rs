use tero_ast::{NodeIdGen, Program};
use tero_base::{BuildMode, Code, Diagnostics, VirtualProject};

use crate::CheckInput;

fn project(source: &str) -> VirtualProject {
    VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../../programs/hello/app/mod.tero"),
        )
        .with_file(
            "app/main.tero",
            "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n",
        )
        .with_file("app/case.tero", source)
}

#[test]
fn a_constant_that_cannot_be_evaluated_without_an_earlier_diagnostic_is_reported() {
    let mode = BuildMode::Program;
    let sources = tero_driver::sources_for(&project("let limit = 3i;\n"), mode);
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    for file in sources.files() {
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        files.push(tero_parser::parse(
            file,
            &tokens,
            &mut ids,
            &mut diagnostics,
        ));
    }
    let program = Program { files };
    let graph = tero_project::build_graph(&sources, &program, &mut diagnostics);
    let resolved = tero_resolve::resolve(&sources, &program, &graph, &mut diagnostics);
    let input = CheckInput {
        sources: &sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode,
        roots: tero_base::Roots::Entry,
    };
    let mut typed = crate::check(&input, &mut diagnostics);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(typed.constants.len(), 1);

    typed.constants.clear();
    typed.expr_types.clear();
    let mut rerun = Diagnostics::new();
    super::evaluate(
        &input,
        &mut typed,
        &mut rerun,
        super::Dependencies::new(&input),
    );
    let found = rerun.into_vec();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(matches!(found[0].code, Code::Unsupported(_)));
    assert_eq!(
        found[0].rule_id(),
        Some(tero_rules::bindings::constant::COMPILE_TIME)
    );
}
