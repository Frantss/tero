use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"rules\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";

const WORLD: &str = r#"type DbFailure =
  | Unreachable
  | Corrupt;

type MailFailure =
  | Refused;

effect Db {
  fails DbFailure
  find(id: Int) -> Int;
}

effect Quiet {
  peek() -> Int;
}

fn double(value: Int) -> Int {
  return value;
}

handler fixed_quiet() -> Quiet {
  peek() {
    return 1i;
  }
}

needs Db
fails DbFailure
handler seeded() -> Quiet {
  let found = try Db.find(1i);

  peek() {
    return found;
  }
}

needs Db
fails DbFailure, MailFailure
fn both() -> Int {
  let _ = try Db.find(1i);
  fail MailFailure.Refused;
}

"#;

const MAIN: &str = "\nfn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";

fn findings(source: &str) -> Vec<String> {
    let mut project = VirtualProject::new();
    project.insert("project.tero", PROJECT);
    project.insert("app/mod.tero", MODULE);
    project.insert("app/main.tero", &format!("{WORLD}{source}{MAIN}"));
    let compilation = compile(&project, BuildMode::Program, Stop::AfterCheck);
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| {
            let rule = diagnostic
                .rule_id()
                .map_or("none".to_string(), |rule| rule.to_string());
            match diagnostic.code {
                Code::Undecided(_) => format!("{rule} undecided"),
                Code::Unsupported(_) => format!("{rule} unsupported"),
                _ => rule,
            }
        })
        .collect()
}

fn one_fault(rule: &str, source: &str) {
    assert_eq!(findings(source), [rule], "{source}");
}

#[test]
fn an_unmarked_call_is_one_diagnostic_whether_or_not_the_fails_line_lists_its_failure() {
    one_fault(
        "[failures.try.marked]",
        "needs Db\nfn read() -> Int {\n  return Db.find(1i);\n}\n",
    );
    one_fault(
        "[failures.try.marked]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  return Db.find(1i);\n}\n",
    );
}

#[test]
fn an_unmarked_call_in_a_handler_setup_is_one_diagnostic() {
    one_fault(
        "[failures.try.marked]",
        "needs Db\nhandler unmarked() -> Quiet {\n  let found = Db.find(1i);\n\n  peek() {\n    return found;\n  }\n}\n",
    );
}

#[test]
fn an_unmarked_call_in_a_handler_operation_is_one_diagnostic() {
    one_fault(
        "[failures.try.marked]",
        "needs Db\nhandler unmarked() -> Quiet {\n  peek() {\n    return Db.find(1i);\n  }\n}\n",
    );
}

#[test]
fn an_unmarked_pipe_step_is_one_diagnostic() {
    one_fault(
        "[failures.try.pipe]",
        "needs Db\nfn read() -> Int {\n  return 1i\n    |> Db.find(%)\n    |> double(%);\n}\n",
    );
}

#[test]
fn a_call_inside_the_arguments_of_a_marked_call_is_one_diagnostic() {
    one_fault(
        "[failures.try.one_call]",
        "needs Db\nfn read() -> Int {\n  return try double(Db.find(1i));\n}\n",
    );
}

#[test]
fn a_partial_catch_without_try_is_one_diagnostic() {
    one_fault(
        "[failures.catch.rest]",
        "needs Db\nfn read() -> Int {\n  let _ = catch<MailFailure> both();\n  return 1i;\n}\n",
    );
    one_fault(
        "[failures.catch.rest]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  let _ = catch<MailFailure> both();\n  return 1i;\n}\n",
    );
}

#[test]
fn a_with_whose_setup_can_fail_and_has_no_try_is_one_diagnostic() {
    one_fault(
        "[capabilities.with.fails]",
        "needs Db\nfn read() -> Int {\n  with seeded();\n  return Quiet.peek();\n}\n",
    );
    one_fault(
        "[capabilities.with.fails]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  with seeded();\n  return Quiet.peek();\n}\n",
    );
}

#[test]
fn a_handler_group_with_an_unmarked_failing_setup_is_one_diagnostic() {
    one_fault(
        "[capabilities.with.fails]",
        "needs Db\nhandler world() {\n  with seeded();\n}\n",
    );
}

#[test]
fn a_handler_missing_an_operation_is_one_diagnostic_even_where_the_operation_is_used() {
    one_fault(
        "[capabilities.handler.complete]",
        "handler empty() -> Quiet {\n}\n\nfn read() -> Int {\n  with empty();\n  return Quiet.peek();\n}\n",
    );
}

#[test]
fn a_needs_line_naming_an_unknown_capability_is_one_diagnostic() {
    let found = findings("needs Nothing\nfn read() -> Int {\n  return Quiet.peek();\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found.contains(&"[capabilities.needs.complete]".to_string()));
}

#[test]
fn a_call_of_an_unknown_capability_operation_is_one_diagnostic() {
    let found = findings("needs Quiet\nfn read() -> Int {\n  return Nothing.peek();\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
}

fn unmarked_calls(count: usize) -> String {
    let mut source = String::from("needs Db\nfn read() -> Int {\n");
    for _ in 0..count {
        source.push_str("  let _ = Db.find(1i);\n");
    }
    source.push_str("  return 1i;\n}\n");
    source
}

#[test]
fn unmarked_calls_give_one_diagnostic_each_at_every_size() {
    for count in [4, 16, 64] {
        let found = findings(&unmarked_calls(count));
        assert_eq!(found.len(), count, "{found:?}");
        assert!(found.iter().all(|rule| rule == "[failures.try.marked]"));
    }
}
