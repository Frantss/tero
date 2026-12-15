use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"ordered\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "type Stage =\n  | Gentle\n  | Firm;\n\nfn main() -> ExitCode {\n  let _ = Stage.Gentle;\n  return ExitCode.Success;\n}\n";

fn rules(test: &str) -> Vec<String> {
    let mut project = VirtualProject::new();
    project.insert("project.tero", PROJECT);
    project.insert("app/mod.tero", MODULE);
    project.insert("app/main.tero", MAIN);
    project.insert("app/main_test.tero", test);
    let compilation = compile(
        &project,
        BuildMode::Tests { integration: false },
        Stop::AfterCheck,
    );
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| {
            diagnostic
                .rule_id()
                .map_or("none".to_string(), |rule| rule.to_string())
        })
        .collect()
}

#[test]
fn a_test_that_orders_a_sum_type_with_a_check_is_rejected() {
    assert_eq!(
        rules(
            "from \"@tero/test\" import { Expect };\n\ntest \"gentle comes before firm\" {\n  try Expect.at_most(Stage.Gentle, Stage.Firm);\n}\n"
        ),
        ["[host.test.expect_ordered]"]
    );
}

#[test]
fn a_test_that_orders_built_in_values_with_the_checks_is_accepted() {
    assert!(
        rules(
            "from \"@tero/test\" import { Expect };\n\ntest \"dates and numbers\" {\n  try Expect.at_most(1i, 2i);\n  try Expect.at_least(@2026-12-15, @2026-12-14);\n}\n"
        )
        .is_empty()
    );
}

#[test]
fn a_wrapper_in_a_test_file_is_checked_at_the_tests_that_use_it() {
    let wrapper = "from \"@tero/test\" import { Expect, ExpectFailure };\n\nfails ExpectFailure\nfn within<T>(actual: T, limit: T) -> Unit {\n  try Expect.at_most(actual, limit);\n}\n\n";
    assert!(
        rules(&format!(
            "{wrapper}test \"numbers\" {{\n  try within(1i, 2i);\n}}\n"
        ))
        .is_empty()
    );
    assert_eq!(
        rules(&format!(
            "{wrapper}test \"stages\" {{\n  try within(Stage.Gentle, Stage.Firm);\n}}\n"
        )),
        ["[host.test.expect_ordered]"]
    );
}
