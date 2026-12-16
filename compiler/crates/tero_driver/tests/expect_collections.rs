use tero_base::{BuildMode, VirtualProject};
use tero_core::{FunctionKind, Program};
use tero_driver::{Compilation, Phase, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"collections\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const EXPECT_FAILURE: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";
const FILE: &str = "app/collections_test.tero";
const PLAIN: BuildMode = BuildMode::Tests { integration: false };
const COUNTER: &str = "type Event =\n  | Tick;\n\nmachine Counter() -> Machine<Unit, Event, Never> {\n  start state Idle {\n    on Event.Tick => stay;\n  }\n}\n\n";

fn lowered(test_file: &str) -> Compilation {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, test_file);
    compile(&project, PLAIN, Stop::AfterLower)
}

fn core(compilation: &Compilation) -> &Program {
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert_eq!(compilation.completed, Phase::Lowered, "{rendered:?}");
    compilation.core.as_ref().expect("a Core program")
}

fn test_with(body: &str) -> String {
    format!("{EXPECT}test \"collection\" {{\n{body}}}\n")
}

fn printed(source: &str) -> String {
    let compilation = lowered(source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    tero_core::print_program(program)
}

fn function_named<'p>(program: &'p Program, name: &str) -> &'p tero_core::Function {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

fn intrinsic_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = text
        .split("call intrinsic ")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|character| character.is_alphanumeric())
                .collect()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn every_is_a_declared_routine_called_with_the_predicate_as_written() {
    let compilation = lowered(&test_with("  try Expect.every([1i, 2i], (n) => n > 0i);\n"));
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let every = function_named(program, "Expect.every<Int>");
    assert_eq!(every.kind, FunctionKind::Declared);
    assert_eq!(every.params.len(), 3);
    assert_eq!(program.types[every.result.0 as usize].name, "Unit");
    let text = tero_core::print_program(program);
    assert!(text.contains("\"(n) => n > 0i\""), "{text}");
}

#[test]
fn some_is_a_declared_routine_called_with_the_predicate_as_written() {
    let compilation = lowered(&test_with(
        "  try Expect.some([\"a\", \"b\"], (word) => word == \"b\");\n",
    ));
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let some = function_named(program, "Expect.some<String>");
    assert_eq!(some.kind, FunctionKind::Declared);
    assert_eq!(some.params.len(), 3);
    let text = tero_core::print_program(program);
    assert!(text.contains("(word) => word == "), "{text}");
}

#[test]
fn the_predicate_text_keeps_the_spelling_of_the_call() {
    let source = format!(
        "{EXPECT}test \"spelling\" {{\n  let positive = (n) => n > 0i;\n  try Expect.every([1i], positive);\n  try Expect.every([1i], (n) =>   n  >  0i);\n  try Expect.some([1i], ((n) => n > 0i));\n  try Expect.every(\n    [1i],\n    (n) => {{\n      return n > 0i;\n    }},\n  );\n  let _ = [1i] |> Array.reverse(%) |> try Expect.every(%, positive);\n}}\n"
    );
    let text = printed(&source);
    for written in [
        "\"positive\"",
        "\"(n) =>   n  >  0i\"",
        "\"((n) => n > 0i)\"",
        "\"(n) => {\\n      return n > 0i;\\n    }\"",
    ] {
        assert!(text.contains(written), "{written} in {text}");
    }
    assert_eq!(text.matches("\"positive\"").count(), 2, "{text}");
}

#[test]
fn a_check_in_tail_position_and_a_program_defined_check_carry_the_predicate() {
    let source = format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn all_positive(items: Array<Int>) -> Unit {{\n  try Expect.every(items, (n) => n > 0i);\n}}\n\ntest \"tail\" {{\n  try all_positive([1i]);\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let text = tero_core::print_program(program);
    assert!(text.contains("\"(n) => n > 0i\""), "{text}");
    assert_eq!(function_named(program, "all_positive").fails.len(), 1);
}

#[test]
fn call_sites_with_different_predicates_share_one_instance_and_keep_their_own_text() {
    let compilation = lowered(&test_with(
        "  try Expect.every([1i], (n) => n > 0i);\n  try Expect.every([2i], (n) => n > 1i);\n",
    ));
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let instances = program
        .functions
        .iter()
        .filter(|function| function.name == "Expect.every<Int>")
        .count();
    assert_eq!(instances, 1);
    let text = tero_core::print_program(program);
    assert!(text.contains("\"(n) => n > 0i\""), "{text}");
    assert!(text.contains("\"(n) => n > 1i\""), "{text}");
}

#[test]
fn only_the_item_writer_is_an_intrinsic_of_the_two_checks() {
    let text = printed(&test_with(
        "  try Expect.every([1i, 2i], (n) => n > 0i);\n  try Expect.some([\"a\"], (word) => word == \"a\");\n",
    ));
    let names = intrinsic_names(&text);
    assert!(names.iter().any(|name| name == "ExpectLiteral"), "{text}");
    let checks: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with("Expect"))
        .collect();
    assert_eq!(checks, ["ExpectLiteral"], "{text}");
}

#[test]
fn a_predicate_that_suspends_makes_its_instance_and_the_test_suspend() {
    let source = format!(
        "{EXPECT}{COUNTER}test \"waits\" {{\n  with Counter.run();\n  let address = Counter.start();\n  try Expect.every([1i, 2i], (n) => {{\n    let _ = catch Counter.snapshot(address);\n    return n > 0i;\n  }},);\n}}\n\ntest \"plain\" {{\n  try Expect.every([1i, 2i], (n) => n > 0i);\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let instances: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.name == "Expect.every<Int>")
        .collect();
    assert_eq!(instances.len(), 2);
    let bits: Vec<bool> = instances
        .iter()
        .map(|function| function.instance.callback_suspends[0])
        .collect();
    assert!(bits.contains(&true) && bits.contains(&false));
    for instance in instances {
        assert_eq!(instance.suspends, instance.instance.callback_suspends[0]);
    }
    assert!(function_named(program, "test \"waits\"").suspends);
    assert!(!function_named(program, "test \"plain\"").suspends);
}

#[test]
fn a_suspending_predicate_reaches_some_and_the_suite_case_and_test_that_check_it() {
    let source = format!(
        "{EXPECT}{COUNTER}suite Waits {{\n  \"some\" {{\n    with Counter.run();\n    let address = Counter.start();\n    try Expect.some([1i], (n) => {{\n      let _ = catch Counter.snapshot(address);\n      return n > 0i;\n    }},);\n  }}\n}}\n\ntest \"checks\" {{\n  check Waits;\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    assert!(function_named(program, "Expect.some<Int>").suspends);
    assert!(function_named(program, "suite Waits case \"some\"").suspends);
    assert!(function_named(program, "test \"checks\"").suspends);
}

#[test]
fn the_private_helpers_are_unknown_names_to_a_program() {
    let rendered = |name: &str| -> Vec<String> {
        let source = format!(
            "from \"@tero/test\" import {{ Expect, {name} }};\n\ntest \"private\" {{\n  try Expect.equal(1i, 1i);\n}}\n"
        );
        let compilation = lowered(&source);
        compilation
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&compilation.sources))
            .collect()
    };
    let unknown = rendered("unknown_function_xyz");
    assert!(!unknown.is_empty());
    for name in [
        "expect_every_loop",
        "expect_some_rest",
        "expect_literal",
        "expect_call_source",
    ] {
        let expected: Vec<String> = unknown
            .iter()
            .map(|line| line.replace("unknown_function_xyz", name))
            .collect();
        assert_eq!(rendered(name), expected, "{name}");
    }
}

fn functions_named<'p>(program: &'p Program, name: &str) -> Vec<&'p tero_core::Function> {
    program
        .functions
        .iter()
        .filter(|function| function.name == name)
        .collect()
}

#[test]
fn a_program_function_named_like_the_every_helper_stays_a_function_of_its_own() {
    let source = format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn expect_every_loop<T>(item: T, predicate: (T) => Bool) -> Unit {{\n  try Expect.equal(predicate(item), true);\n}}\n\ntest \"collision\" {{\n  try expect_every_loop(1i, (n) => n > 0i);\n  try Expect.every([1i], (n) => n > 0i);\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let mut arities: Vec<usize> = functions_named(program, "expect_every_loop<Int>")
        .iter()
        .map(|function| function.params.len())
        .collect();
    arities.sort();
    assert_eq!(arities, [2, 4]);
}

#[test]
fn a_program_function_named_like_the_some_helper_stays_a_function_of_its_own() {
    let source = format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn expect_some_rest<T>(item: T, predicate: (T) => Bool) -> Unit {{\n  try Expect.equal(predicate(item), true);\n}}\n\ntest \"collision\" {{\n  try expect_some_rest(1i, (n) => n > 0i);\n  try Expect.some([0i, 1i], (n) => n > 0i);\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    let mut arities: Vec<usize> = functions_named(program, "expect_some_rest<Int>")
        .iter()
        .map(|function| function.params.len())
        .collect();
    arities.sort();
    assert_eq!(arities, [2, 4]);
}

#[test]
fn program_functions_with_the_signature_of_a_helper_keep_their_own_bodies() {
    let source = format!(
        "{EXPECT_FAILURE}fails ExpectFailure\nfn expect_every_loop<T>(_: Array<T>, _: (T) => Bool, predicate: String, index: Int) -> Unit {{\n  fail ExpectFailure.Mismatch {{ path: \"program\", expected: predicate, actual: \"{{index}}\" }};\n}}\n\nfails ExpectFailure\nfn expect_some_rest<T>(_: Array<T>, _: (T) => Bool, predicate: String, _: T) -> Unit {{\n  fail ExpectFailure.Mismatch {{ path: \"program\", expected: predicate, actual: \"some\" }};\n}}\n\ntest \"collision\" {{\n  try expect_every_loop([1i], (n) => n > 0i, \"p\", 0i);\n  try expect_some_rest([1i], (n) => n > 0i, \"p\", 0i);\n  try Expect.every([1i], (n) => n > 0i);\n  try Expect.some([1i], (n) => n > 0i);\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()));
    for name in ["expect_every_loop<Int>", "expect_some_rest<Int>"] {
        let instances = functions_named(program, name);
        assert_eq!(instances.len(), 2, "{name}");
        assert_ne!(instances[0].body, instances[1].body, "{name}");
    }
}
