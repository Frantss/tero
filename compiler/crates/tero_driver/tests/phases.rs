use tero_base::{BuildMode, Origin, VirtualProject};
use tero_driver::{Phase, Stop, compile};

fn project(main: &str) -> VirtualProject {
    VirtualProject::new().with_file("app/main.tero", main)
}

#[test]
fn a_lexical_error_in_any_file_stops_the_driver_before_any_file_is_parsed() {
    let compilation = compile(
        &project("fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n")
            .with_file("app/other.tero", "let count = 42;\n"),
        BuildMode::Program,
        Stop::AfterLower,
    );
    assert!(compilation.completed < Phase::Lexed);
    assert!(compilation.core.is_none());
    assert!(
        compilation
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.rule_id().is_some()),
        "only the lexer spoke, so no phase said it was not implemented"
    );
}

#[test]
fn the_completed_phase_is_the_last_one_that_finished_without_a_diagnostic() {
    let compilation = compile(
        &project("fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n"),
        BuildMode::Program,
        Stop::AfterParse,
    );
    let expected = if compilation.diagnostics.is_empty() {
        Phase::Parsed
    } else {
        Phase::Lexed
    };
    assert_eq!(compilation.completed, expected);
    assert!(compilation.core.is_none());
}

#[test]
fn program_mode_leaves_test_files_out_and_test_mode_keeps_them() {
    let project = project("fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n")
        .with_file("app/main_test.tero", "test \"a\" {\n}\n");
    let program = compile(&project, BuildMode::Program, Stop::AfterParse);
    let tests = compile(
        &project,
        BuildMode::Tests { integration: true },
        Stop::AfterParse,
    );
    let origin = |compilation: &tero_driver::Compilation| {
        compilation
            .sources
            .find("app/main_test.tero")
            .map(|file| file.origin)
    };
    assert_eq!(origin(&program), Some(Origin::Excluded));
    assert_eq!(origin(&tests), Some(Origin::User));
}

#[test]
fn a_missing_project_file_stays_in_the_source_map_as_file_zero() {
    let compilation = compile(
        &project("fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n"),
        BuildMode::Program,
        Stop::AfterParse,
    );
    let first = compilation.sources.project_file();
    assert_eq!(first.path, "project.tero");
    assert_eq!(first.origin, Origin::Missing);
}
