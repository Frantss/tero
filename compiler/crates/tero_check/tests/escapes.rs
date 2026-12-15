use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Phase, Stop, compile};

mod prune;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"escapes\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };

effect Greeter {
  greet(name: String) -> Unit;
}

needs Console
handler console_greeter() -> Greeter {
  greet(name) {
    Console.print(name);
  }
}

type Job = {
  run: () => Unit,
};

fn keep<T>(value: T) -> T {
  return value;
}

fn wrap<T>(value: T) -> Option<T> {
  return Option.Some { value };
}

"#;

struct Outcome {
    findings: Vec<String>,
    checked: bool,
    lowered: bool,
    rendered: String,
}

fn compile_app(source: &str, stop: Stop) -> Outcome {
    let mut project = VirtualProject::new();
    project.insert("project.tero", PROJECT);
    project.insert("app/mod.tero", MODULE);
    project.insert(
        "app/main.tero",
        &prune::prune_imports(&format!("{PRELUDE}{source}")),
    );
    let compilation = compile(&project, BuildMode::Program, stop);
    let findings = compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| {
            let kind = match diagnostic.code {
                Code::Undecided(_) => " undecided",
                Code::Unsupported(_) => " unsupported",
                _ => "",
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
        checked: compilation.completed >= Phase::Checked,
        lowered: compilation.core.is_some(),
        rendered: compilation
            .diagnostics
            .iter()
            .map(|d| d.render(&compilation.sources))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn rejected(source: &str, expected: &[&str]) {
    let outcome = compile_app(source, Stop::AfterLower);
    assert_eq!(outcome.findings, expected, "{source}");
    assert!(
        !outcome.lowered,
        "a rejected program must not lower: {source}"
    );
}

fn accepted(source: &str) {
    let outcome = compile_app(source, Stop::AfterCheck);
    assert!(
        outcome.findings.is_empty(),
        "{:?}: {source}",
        outcome.findings
    );
    assert!(outcome.checked, "{}: {source}", outcome.rendered);
}

const REGION: &str = "[capabilities.with.region] unsupported";
const ESCAPE: &str = "[capabilities.lambda.escape] unsupported";
const STORED: &str = "[capabilities.lambda.escape]";

#[test]
fn a_function_value_cannot_leave_the_with_block_of_the_handler_it_uses() {
    rejected(
        "fn main() -> ExitCode {\n  with native_console();\n  let late = with console_greeter() { return () => Greeter.greet(\"late\"); };\n  late();\n  return ExitCode.Success;\n}\n",
        &[REGION],
    );
    rejected(
        "fn main() -> ExitCode {\n  with native_console();\n  let late = with console_greeter() {\n    let greeting = () => Greeter.greet(\"late\");\n    return greeting;\n  };\n  late();\n  return ExitCode.Success;\n}\n",
        &[REGION],
    );
    rejected(
        "fn main() -> ExitCode {\n  with native_console();\n  let late = {\n    with console_greeter();\n    return () => Greeter.greet(\"late\");\n  };\n  late();\n  return ExitCode.Success;\n}\n",
        &[REGION],
    );
    rejected(
        "fn main() -> ExitCode {\n  with native_console();\n  let late = with console_greeter() {\n    return match 1i {\n      _ => () => Greeter.greet(\"late\"),\n    };\n  };\n  late();\n  return ExitCode.Success;\n}\n",
        &[REGION],
    );
}

#[test]
fn a_function_value_may_use_a_handler_inside_its_region_or_leave_a_region_it_does_not_use() {
    accepted(
        "fn main() -> ExitCode {\n  with native_console();\n  with console_greeter() {\n    let now = () => Greeter.greet(\"in\");\n    now();\n  };\n  return ExitCode.Success;\n}\n",
    );
    accepted(
        "fn main() -> ExitCode {\n  with native_console();\n  let later = with console_greeter() {\n    Greeter.greet(\"in\");\n    return () => Console.print(\"outer handler\");\n  };\n  later();\n  return ExitCode.Success;\n}\n",
    );
}

#[test]
fn a_capability_using_function_value_cannot_reach_a_returned_collection_through_a_call() {
    rejected(
        "needs Console\nfn make() -> Array<() => Unit> {\n  return Array.append([], () => Console.print(\"x\"));\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let jobs = make();\n  let _ = Array.length(jobs);\n  return ExitCode.Success;\n}\n",
        &[ESCAPE],
    );
}

#[test]
fn a_capability_using_function_value_cannot_pass_through_a_type_parameter() {
    let main = "\nfn main() -> ExitCode {\n  with native_console();\n  let later = make();\n  let _ = Option.is_some(later);\n  return ExitCode.Success;\n}\n";
    rejected(
        &format!(
            "needs Console\nfn make() -> Option<() => Unit> {{\n  return wrap(() => Console.print(\"x\"));\n}}\n{main}"
        ),
        &[ESCAPE],
    );
    rejected(
        &format!(
            "needs Console\nfn make() -> Option<() => Unit> {{\n  return (() => Console.print(\"x\")) |> wrap(%) |> keep(%);\n}}\n{main}"
        ),
        &[ESCAPE],
    );
    rejected(
        "fn make(task: () => Unit) -> Option<() => Unit> {\n  return wrap(task);\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let later = make(() => Console.print(\"x\"));\n  let _ = Option.is_some(later);\n  return ExitCode.Success;\n}\n",
        &[ESCAPE],
    );
}

#[test]
fn a_function_value_without_capabilities_may_pass_through_a_type_parameter() {
    accepted(
        "fn make() -> Option<(Int) => Int> {\n  return wrap((amount) => amount + 1i);\n}\n\nfn main() -> ExitCode {\n  let later = make();\n  let _ = Option.is_some(later);\n  return ExitCode.Success;\n}\n",
    );
    accepted(
        "fn count<T>(first: T, second: T) -> Int {\n  let _ = Option.is_some(wrap(first));\n  let _ = Option.is_some(wrap(second));\n  return 2i;\n}\n\nfn ready(task: () => Unit) -> Int {\n  return count(task, task);\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let _ = ready(() => Console.print(\"x\"));\n  return ExitCode.Success;\n}\n",
    );
}

#[test]
fn a_stored_function_value_cannot_call_a_local_function_value_that_uses_capabilities() {
    rejected(
        "needs Console\nfn make() -> Job {\n  let print = () => Console.print(\"x\");\n  return Job { run: () => print() };\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let job = make();\n  let task = job.run;\n  task();\n  return ExitCode.Success;\n}\n",
        &[STORED],
    );
}

#[test]
fn a_function_value_may_return_a_function_value_that_uses_capabilities_to_its_caller() {
    accepted(
        "needs Console\nfn make() -> Int {\n  let outer = () => () => Console.print(\"x\");\n  let inner = outer();\n  inner();\n  return 1i;\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let _ = make();\n  return ExitCode.Success;\n}\n",
    );
}
