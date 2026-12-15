use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Compilation, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"suite_failures\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const FILE: &str = "app/suite_failures_test.tero";
const PRELUDE: &str = "from \"@tero/test\" import { Expect };\n\ntype Broken =\n  | Broken;\n\nfails Broken\nfn explode() -> Unit {\n  fail Broken.Broken;\n}\n\nfails Broken\nfn risky() -> Int {\n  fail Broken.Broken;\n}\n\nfn lost(error: Broken) -> Int {\n  let _ = error;\n  return 0i;\n}\n\nfn settled(result: Result<Int, Broken>) -> Int {\n  return match result {\n    Result.Ok { value } => value,\n    Result.Err { error } => lost(error),\n  };\n}\n\nsuite Table(left: Int, right: Int) {\n  \"is equal\" {\n    try Expect.equal(left, right);\n  }\n}\n\n";

fn compiled(source: &str) -> Compilation {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, &format!("{PRELUDE}{source}"));
    compile(
        &project,
        BuildMode::Tests { integration: true },
        Stop::AfterCheck,
    )
}

fn diagnosed(source: &str) -> Vec<String> {
    let compilation = compiled(source);
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| {
            let rendered = diagnostic.render(&compilation.sources);
            let end = rendered.find(']').expect("a rule in brackets");
            let line_end = rendered.find('\n').unwrap_or(rendered.len());
            rendered[..=end.min(line_end)].to_string()
        })
        .collect()
}

fn assert_clean(source: &str) {
    assert_eq!(diagnosed(source), Vec::<String>::new(), "{source}");
}

fn at(line: usize, column: usize, rule: &str) -> String {
    format!("{FILE}:{}:{column}: {rule}", line + PRELUDE.lines().count())
}

#[test]
fn an_unmarked_call_that_can_fail_in_a_suite_case_is_diagnosed() {
    assert_eq!(
        diagnosed(
            "suite Stages {\n  \"explodes\" {\n    explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n"
        ),
        [at(3, 5, "[failures.try.marked]")]
    );
}

#[test]
fn a_marked_call_in_a_suite_case_passes_its_failure_on_to_the_case() {
    assert_clean(
        "suite Stages {\n  \"explodes\" {\n    try explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n",
    );
}

#[test]
fn a_call_a_suite_case_catches_needs_no_mark() {
    assert_clean(
        "suite Stages {\n  \"explodes\" {\n    let _ = catch explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n",
    );
}

#[test]
fn a_statement_of_a_suite_case_holds_one_call_that_can_fail() {
    assert_eq!(
        diagnosed(
            "suite Stages {\n  \"two\" {\n    let _ = [try risky(), try risky()];\n    try Expect.equal(1i, 1i);\n  }\n}\n"
        ),
        [at(3, 31, "[failures.try.one_per_statement]")]
    );
}

#[test]
fn every_case_of_a_suite_is_walked_on_its_own() {
    assert_eq!(
        diagnosed(
            "suite Stages {\n  \"first\" {\n    try explode();\n    try Expect.equal(1i, 1i);\n  }\n  \"second\" {\n    explode();\n    try Expect.equal(1i, 1i);\n  }\n  \"third\" {\n    try explode();\n    try Expect.equal(1i, 1i);\n  }\n}\n"
        ),
        [at(7, 5, "[failures.try.marked]")]
    );
}

#[test]
fn a_call_in_a_check_argument_that_can_fail_is_marked() {
    assert_eq!(
        diagnosed("test \"table\" {\n  check Table(risky(), 1i);\n}\n"),
        [at(2, 15, "[failures.try.marked]")]
    );
    assert_clean("test \"table\" {\n  check Table(try risky(), 1i);\n}\n");
}

#[test]
fn a_call_in_a_check_argument_that_a_test_catches_needs_no_mark() {
    assert_clean(
        "test \"table\" {\n  check Table(settled(catch risky()), 1i);\n  check Table(1i, 1i);\n}\n",
    );
}

#[test]
fn a_check_holds_one_call_that_can_fail_across_its_arguments() {
    assert_eq!(
        diagnosed("test \"table\" {\n  check Table(try risky(), try risky());\n}\n"),
        [at(2, 32, "[failures.try.one_per_statement]")]
    );
}

#[test]
fn separate_checks_count_their_calls_on_their_own() {
    assert_clean(
        "test \"table\" {\n  check Table(try risky(), 1i);\n  check Table(1i, try risky());\n}\n",
    );
}

#[test]
fn a_mark_covers_only_its_own_call_in_a_check_argument() {
    assert_eq!(
        diagnosed(
            "fails Broken\nfn nested(value: Int) -> Int {\n  let _ = value;\n  fail Broken.Broken;\n}\n\ntest \"table\" {\n  check Table(try nested(risky()), 1i);\n}\n"
        ),
        [
            at(8, 26, "[failures.try.one_call]"),
            at(8, 26, "[failures.try.one_per_statement]"),
        ]
    );
}

#[test]
fn a_check_does_not_need_a_mark_whatever_its_suite_can_fail_with() {
    assert_clean("test \"table\" {\n  check Table(1i, 1i);\n}\n");
}

#[test]
fn a_call_in_a_check_argument_of_a_suite_case_is_walked() {
    assert_eq!(
        diagnosed(
            "suite Outer(days: Int) {\n  \"nests\" {\n    check Table(days, risky());\n  }\n  \"marked\" {\n    check Table(days, try risky());\n  }\n}\n"
        ),
        [at(3, 23, "[failures.try.marked]")]
    );
}

#[test]
fn a_check_argument_failure_does_not_leak_into_the_next_statement() {
    assert_clean(
        "test \"table\" {\n  check Table(try risky(), 1i);\n  try explode();\n  try Expect.equal(1i, 1i);\n}\n",
    );
}

fn unimplemented_count(source: &str) -> usize {
    compiled(source)
        .diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic.code, Code::NotImplemented(_)))
        .count()
}

#[test]
fn a_plain_check_with_a_failing_argument_no_longer_stops_the_build() {
    assert_eq!(
        unimplemented_count("test \"table\" {\n  check Table(try risky(), 1i);\n}\n"),
        0
    );
}

#[test]
fn a_generated_argument_still_stops_the_build_as_not_implemented() {
    assert_eq!(
        unimplemented_count("test \"table\" {\n  check Table(any Int, 1i);\n}\n"),
        1
    );
}
