use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"rules\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";

const WORLD: &str = r#"type Primary = {};
type Replica = {};

type DbFailure =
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

handler fixed_db() -> Db {
  find(id) {
    return id;
  }
}

handler fixed_quiet() -> Quiet {
  peek() {
    return 1i;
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

fn rejected(rule: &str, source: &str, expected: &[&str]) {
    assert_eq!(findings(source), expected, "{rule} {source}");
}

fn accepted(rule: &str, source: &str) {
    assert_eq!(findings(source), Vec::<String>::new(), "{rule} {source}");
}

#[test]
fn an_operation_is_called_with_its_capability_and_tag_as_the_namespace() {
    rejected(
        "[capabilities.call.qualified]",
        "needs Quiet\nfn read() -> Int {\n  return peek();\n}\n",
        &["[expressions.call.qualified]"],
    );
    accepted(
        "[capabilities.call.qualified]",
        "needs Quiet\nfn read() -> Int {\n  return Quiet.peek();\n}\n",
    );
    rejected(
        "[capabilities.call.qualified]",
        "needs Db<Primary>\nfails DbFailure\nfn read() -> Int {\n  return try Db.find(1i);\n}\n",
        &["[capabilities.needs.complete]"],
    );
}

#[test]
fn a_tagged_capability_is_listed_and_installed_with_its_tag() {
    accepted(
        "[capabilities.tag.form]",
        "needs Db<Primary>, Db<Replica>\nfails DbFailure\nfn compare_copies() -> Bool {\n  let primary = try Db<Primary>.find(1i);\n  let replica = try Db<Replica>.find(1i);\n  return primary == replica;\n}\n\nfails DbFailure\nfn compare_in_place() -> Bool {\n  with fixed_db() for Db<Primary>;\n  with fixed_db() for Db<Replica>;\n  return try compare_copies();\n}\n",
    );
    rejected(
        "[capabilities.tag.listed]",
        "needs Db<Primary>\nfails DbFailure\nfn read_replica() -> Int {\n  return try Db<Replica>.find(1i);\n}\n",
        &["[capabilities.needs.complete]"],
    );
    rejected(
        "[capabilities.tag.listed]",
        "needs Db<Primary>, Db<Replica>\nfails DbFailure\nfn read_primary() -> Int {\n  return try Db<Primary>.find(1i);\n}\n",
        &["[capabilities.needs.used]"],
    );
}

#[test]
fn a_with_block_gives_the_value_of_its_block() {
    accepted(
        "[capabilities.with.block_value]",
        "fn read() -> Int {\n  let value = with fixed_quiet() { return Quiet.peek(); };\n  return value;\n}\n",
    );
    rejected(
        "[capabilities.with.block_value]",
        "fn read() -> Int {\n  return with fixed_quiet() { let _ = Quiet.peek(); return \"text\"; };\n}\n",
        &["[types.literal.type]"],
    );
}

#[test]
fn a_cleanup_block_cannot_fail() {
    rejected(
        "[failures.elsewhere.cleanup]",
        "handler cleaning() -> Quiet {\n  peek() {\n    return 1i;\n  }\n  cleanup {\n    fail DbFailure.Corrupt;\n  }\n}\n",
        &["[capabilities.cleanup.no_fail]"],
    );
    rejected(
        "[failures.elsewhere.cleanup]",
        "needs Db\nhandler cleaning() -> Quiet {\n  peek() {\n    return 1i;\n  }\n  cleanup {\n    let _ = try Db.find(1i);\n  }\n}\n",
        &["[capabilities.cleanup.no_fail]"],
    );
}

#[test]
fn a_function_value_and_a_machine_cannot_fail() {
    rejected(
        "[failures.elsewhere.none]",
        "needs Db\nfn read() -> Int {\n  let load = () => try Db.find(1i);\n  return load();\n}\n",
        &["[failures.lambda.no_fail]"],
    );
    rejected(
        "[failures.elsewhere.none]",
        "fn read() -> Int {\n  let load = () => fail DbFailure.Corrupt;\n  return load();\n}\n",
        &["[failures.lambda.no_fail]"],
    );
    rejected(
        "[failures.elsewhere.machine]",
        "type LampEvent =\n  | Toggle;\n\nfails DbFailure\nmachine Lamp() -> Machine<Unit, LampEvent, Never> {\n  start state Dark {\n    on LampEvent.Toggle => Lit;\n  }\n  state Lit {\n    on LampEvent.Toggle => Dark;\n  }\n}\n",
        &["[machines.decl.no_fails]"],
    );
}

#[test]
fn an_operation_fails_only_with_the_failures_its_declaration_lists() {
    rejected(
        "[capabilities.effect.fails]",
        "handler failing() -> Quiet {\n  peek() {\n    fail DbFailure.Corrupt;\n  }\n}\n",
        &["[capabilities.handler.operation_fails]"],
    );
    rejected(
        "[capabilities.handler.fails]",
        "needs Db\nfails DbFailure\nhandler failing() -> Quiet {\n  let _ = try Db.find(1i);\n  peek() {\n    fail DbFailure.Corrupt;\n  }\n}\n",
        &["[capabilities.handler.operation_fails]"],
    );
    accepted(
        "[capabilities.handler.fails]",
        "needs Db\nfails DbFailure\nhandler flaky() -> Quiet {\n  let found = try Db.find(1i);\n  peek() {\n    return found;\n  }\n}\n",
    );
    rejected(
        "[capabilities.effect.fails]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  return Db.find(1i);\n}\n",
        &["[failures.try.marked]"],
    );
}

#[test]
fn catch_handles_only_the_failure_types_it_names() {
    accepted(
        "[failures.catch.some]",
        "needs Db\nfails MailFailure\nfn read() -> Int {\n  let handled = try catch<DbFailure> both();\n  let _ = handled;\n  return 1i;\n}\n",
    );
    rejected(
        "[failures.catch.some]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  let handled = try catch<DbFailure> both();\n  let _ = handled;\n  return 1i;\n}\n",
        &["[failures.fails.complete]", "[failures.fails.used]"],
    );
}

#[test]
fn try_passes_a_failure_on_only_when_the_function_lists_its_type() {
    accepted(
        "[failures.try.passes_on]",
        "needs Db\nfails DbFailure\nfn read() -> Int {\n  return try Db.find(1i);\n}\n",
    );
    rejected(
        "[failures.try.passes_on]",
        "needs Db\nfn read() -> Int {\n  return try Db.find(1i);\n}\n",
        &["[failures.fails.complete]"],
    );
    rejected(
        "[failures.try.passes_on]",
        "needs Db\nfails MailFailure\nfn read() -> Int {\n  return try Db.find(1i);\n}\n",
        &["[failures.fails.complete]", "[failures.fails.used]"],
    );
}

#[test]
fn a_failure_is_a_value_of_a_sum_type() {
    rejected(
        "[failures.type.sum]",
        "fails DbFailure\nfn read() -> Int {\n  fail 1i;\n}\n",
        &["[failures.type.only_sum]"],
    );
    rejected(
        "[failures.type.sum]",
        "fails Int\nfn read() -> Int {\n  return 1i;\n}\n",
        &["[failures.type.only_sum]"],
    );
}

#[test]
fn a_union_names_each_sum_type_once_and_in_any_order() {
    accepted(
        "[failures.union.identity]",
        "needs Db\nfn read() -> Int {\n  let first = catch<MailFailure | DbFailure> both();\n  let second = catch<DbFailure | MailFailure> both();\n  let _ = first;\n  let _ = second;\n  return 1i;\n}\n",
    );
    rejected(
        "[failures.union.identity]",
        "needs Db\nfn read() -> Int {\n  let first = catch<DbFailure | DbFailure | MailFailure> both();\n  let _ = first;\n  return 1i;\n}\n",
        &["[failures.union.identity]"],
    );
    rejected(
        "[failures.union.members]",
        "fn read(_: Result<Int, DbFailure | Int>) -> Int {\n  return 1i;\n}\n",
        &["[failures.union.members]"],
    );
}

#[test]
fn a_failure_type_parameter_is_filled_with_a_sum_type() {
    let unwrap = "fails E\nfn unwrap<T, E>(result: Result<T, E>) -> T {\n  return match result {\n    Result.Ok { value } => value,\n    Result.Err { error } => fail error,\n  };\n}\n\n";
    accepted(
        "[failures.generic.fill]",
        &format!(
            "{unwrap}fails MailFailure\nfn sent_or_fail(sent: Result<Unit, MailFailure>) -> Unit {{\n  try unwrap(sent);\n}}\n"
        ),
    );
    rejected(
        "[failures.generic.fill]",
        &format!(
            "{unwrap}fn label_of(label: Result<String, String>) -> Result<String, String> {{\n  return catch unwrap(label);\n}}\n"
        ),
        &["[failures.generic.fill]"],
    );
}
