use tero_base::{BuildMode, Code, Pass, VirtualProject};
use tero_core::Program;
use tero_driver::{Compilation, Phase, Stop, compile};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"evidence\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/test\"], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
const EXPECT: &str = "from \"@tero/test\" import { Expect };\n\n";
const JOURNAL: &str = "effect Journal {\n  write(text: String) -> Unit;\n}\n\nhandler memory_journal() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n}\n\nhandler other_journal() -> Journal {\n  write(text) {\n    let _ = text;\n  }\n}\n\n";
const CACHE: &str = "effect Cache {\n  get(key: String) -> Int;\n}\n\nhandler memory_cache() -> Cache {\n  get(key) {\n    let _ = key;\n    return 0i;\n  }\n}\n\n";
const WRITER: &str = "needs Journal\nsuite Writer {\n  \"writes\" {\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }\n}\n\n";
const FILE: &str = "app/evidence_test.tero";
const PLAIN: BuildMode = BuildMode::Tests { integration: false };

fn compiled(test_file: &str, stop: Stop) -> Compilation {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, test_file);
    compile(&project, PLAIN, stop)
}

fn rendered(compilation: &Compilation) -> Vec<String> {
    compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect()
}

fn lowered(test_file: &str) -> Compilation {
    let compilation = compiled(test_file, Stop::AfterLower);
    assert_eq!(
        compilation.completed,
        Phase::Lowered,
        "{:?}",
        rendered(&compilation)
    );
    let program = core(&compilation);
    assert_eq!(tero_core::validate(program), Ok(()), "{test_file}");
    compilation
}

fn core(compilation: &Compilation) -> &Program {
    compilation.core.as_ref().expect("a Core program")
}

fn function_text(text: &str, name: &str) -> String {
    let start = text
        .find(&format!(" {name}("))
        .unwrap_or_else(|| panic!("no function {name} in {text}"));
    let rest = &text[start..];
    rest[..rest.find("\nfn f").unwrap_or(rest.len())].to_string()
}

fn checks(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.contains("check suite"))
        .map(str::trim)
        .collect()
}

fn capability_names(program: &Program, capabilities: &[tero_core::CapabilityId]) -> Vec<String> {
    capabilities
        .iter()
        .map(|capability| program.capabilities[capability.0 as usize].name.clone())
        .collect()
}

fn rejected_rules(test_file: &str) -> Vec<String> {
    let compilation = compiled(test_file, Stop::AfterLower);
    assert!(compilation.core.is_none(), "{test_file}");
    assert!(
        compilation
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != Code::NotImplemented(Pass::Tests)),
        "{:?}",
        rendered(&compilation)
    );
    compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.rule_id().expect("a rule").to_string())
        .collect()
}

#[test]
fn a_suite_lists_what_it_needs_and_each_case_takes_it_as_evidence() {
    let source = format!(
        "{EXPECT}{JOURNAL}{CACHE}needs Cache, Journal\nsuite Both {{\n  \"journal\" {{\n    Journal.write(\"x\");\n    try Expect.equal(1i, 1i);\n  }}\n  \"cache\" {{\n    try Expect.equal(Cache.get(\"k\"), 0i);\n  }}\n}}\n\n{WRITER}suite Plain {{\n  \"is\" {{\n    try Expect.equal(1i, 1i);\n  }}\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    let both = &program.suites[0];
    assert_eq!(capability_names(program, &both.needs), ["Journal", "Cache"]);
    for case in &both.cases {
        assert_eq!(program.function(case.function).evidence, both.needs);
    }
    assert_eq!(
        capability_names(program, &program.suites[1].needs),
        ["Journal"]
    );
    assert!(program.suites[2].needs.is_empty());
    assert!(
        program
            .function(program.suites[2].cases[0].function)
            .evidence
            .is_empty()
    );
    let text = tero_core::print_program(program);
    assert!(text.contains("suite Both needs [c0, c1]"), "{text}");
    assert!(text.contains("suite Plain needs []"), "{text}");
}

#[test]
fn a_case_reaches_its_needs_through_its_evidence_parameters() {
    let source = format!("{EXPECT}{JOURNAL}{WRITER}");
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    let case = function_text(&text, "suite Writer case \"writes\"");
    assert!(case.contains("evidence [c0]"), "{case}");
    assert!(
        case.contains("do call operation c0.0 via param 0(\"x\")"),
        "{case}"
    );
}

#[test]
fn a_check_gives_the_handler_in_place_where_the_check_stands() {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}test \"provided\" {{\n  with memory_journal();\n  check Writer;\n}}\n"
    );
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    let provided = function_text(&text, "test \"provided\"");
    assert_eq!(
        checks(&provided),
        ["do check suite 0 () evidence [region 0]"],
        "{provided}"
    );
}

#[test]
fn evidence_follows_the_order_of_the_suite_needs_not_the_order_of_the_handlers() {
    let source = format!(
        "{EXPECT}{JOURNAL}{CACHE}needs Cache, Journal\nsuite Both {{\n  \"journal\" {{\n    Journal.write(\"x\");\n    try Expect.equal(Cache.get(\"k\"), 0i);\n  }}\n}}\n\ntest \"journal first\" {{\n  with memory_journal();\n  with memory_cache();\n  check Both;\n}}\n\ntest \"cache first\" {{\n  with memory_cache();\n  with memory_journal();\n  check Both;\n}}\n"
    );
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    let journal_first = function_text(&text, "test \"journal first\"");
    assert_eq!(
        checks(&journal_first),
        ["do check suite 0 () evidence [region 0, region 1]"],
        "{journal_first}"
    );
    let cache_first = function_text(&text, "test \"cache first\"");
    assert_eq!(
        checks(&cache_first),
        ["do check suite 0 () evidence [region 1, region 0]"],
        "{cache_first}"
    );
}

#[test]
fn an_inner_handler_for_a_capability_replaces_the_outer_one_at_the_check() {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}test \"shadowed\" {{\n  with memory_journal();\n  check Writer;\n  with other_journal();\n  check Writer;\n}}\n"
    );
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    let test = function_text(&text, "test \"shadowed\"");
    assert_eq!(
        checks(&test),
        [
            "do check suite 0 () evidence [region 0]",
            "do check suite 0 () evidence [region 1]"
        ],
        "{test}"
    );
}

#[test]
fn a_suite_forwards_its_needs_to_the_suite_it_checks_unless_a_case_shadows_them() {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}needs Journal\nsuite Outer {{\n  \"forwards\" {{\n    check Writer;\n  }}\n  \"shadows\" {{\n    with other_journal();\n    check Writer;\n  }}\n  \"uses\" {{\n    Journal.write(\"y\");\n    try Expect.equal(1i, 1i);\n  }}\n}}\n\ntest \"outer\" {{\n  with memory_journal();\n  check Outer;\n}}\n"
    );
    let compilation = lowered(&source);
    let program = core(&compilation);
    let text = tero_core::print_program(program);
    let forwards = function_text(&text, "suite Outer case \"forwards\"");
    assert_eq!(
        checks(&forwards),
        ["do check suite 0 () evidence [param 0]"],
        "{forwards}"
    );
    let shadows = function_text(&text, "suite Outer case \"shadows\"");
    assert_eq!(
        checks(&shadows),
        ["do check suite 0 () evidence [region 0]"],
        "{shadows}"
    );
    let test = function_text(&text, "test \"outer\"");
    assert_eq!(
        checks(&test),
        ["do check suite 1 () evidence [region 0]"],
        "{test}"
    );
}

#[test]
fn needs_pass_through_a_chain_of_suites_to_the_handler_of_the_test() {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}needs Journal\nsuite Middle {{\n  \"middle\" {{\n    check Writer;\n  }}\n}}\n\nneeds Journal\nsuite Top {{\n  \"top\" {{\n    check Middle;\n  }}\n}}\n\ntest \"chain\" {{\n  with memory_journal();\n  check Top;\n}}\n"
    );
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    for (case, suite, evidence) in [
        ("suite Middle case \"middle\"", 0, "param 0"),
        ("suite Top case \"top\"", 1, "param 0"),
        ("test \"chain\"", 2, "region 0"),
    ] {
        let function = function_text(&text, case);
        assert_eq!(
            checks(&function),
            [format!("do check suite {suite} () evidence [{evidence}]")],
            "{function}"
        );
    }
}

#[test]
fn a_check_with_arguments_keeps_them_before_its_evidence() {
    let source = format!(
        "{EXPECT}{JOURNAL}needs Journal\nsuite Count(total: Int) {{\n  \"writes\" {{\n    Journal.write(\"x\");\n    try Expect.equal(total, total);\n  }}\n}}\n\ntest \"counted\" {{\n  with memory_journal();\n  check Count(3i);\n}}\n"
    );
    let compilation = lowered(&source);
    let text = tero_core::print_program(core(&compilation));
    let test = function_text(&text, "test \"counted\"");
    assert_eq!(
        checks(&test),
        ["do check suite 0 (3i) evidence [region 0]"],
        "{test}"
    );
}

#[test]
fn a_suite_with_a_needs_line_runs_as_a_check_of_an_integration_test_with_the_handler_it_puts_in_place()
 {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}integration test \"real\" {{\n  with memory_journal();\n  check Writer;\n}}\n"
    );
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file(FILE, &source);
    let compilation = compile(
        &project,
        BuildMode::Tests { integration: true },
        Stop::AfterLower,
    );
    assert_eq!(
        compilation.completed,
        Phase::Lowered,
        "{:?}",
        rendered(&compilation)
    );
    assert_eq!(tero_core::validate(core(&compilation)), Ok(()));
}

#[test]
fn a_check_of_a_suite_with_a_needs_line_is_rejected_when_no_handler_is_in_place() {
    let source = format!("{EXPECT}{JOURNAL}{WRITER}test \"bare\" {{\n  check Writer;\n}}\n");
    assert_eq!(rejected_rules(&source), ["[capabilities.needs.complete]"]);
}

#[test]
fn a_suite_that_forwards_a_need_it_does_not_list_is_rejected() {
    let source = format!(
        "{EXPECT}{JOURNAL}{WRITER}suite Outer {{\n  \"forwards\" {{\n    check Writer;\n  }}\n}}\n"
    );
    assert_eq!(rejected_rules(&source), ["[capabilities.needs.complete]"]);
}

#[test]
fn a_provider_of_another_capability_does_not_provide_the_suite() {
    let source = format!(
        "{EXPECT}{JOURNAL}{CACHE}{WRITER}test \"other\" {{\n  with memory_cache();\n  check Writer;\n}}\n"
    );
    assert_eq!(
        rejected_rules(&source),
        [
            "[capabilities.needs.complete]",
            "[capabilities.with.unused]"
        ]
    );
}

#[test]
fn a_generated_argument_of_a_suite_with_needs_still_stops_as_not_implemented() {
    let source = format!(
        "{EXPECT}{JOURNAL}needs Journal\nsuite Count(total: Int) {{\n  \"writes\" {{\n    Journal.write(\"x\");\n    try Expect.equal(total, total);\n  }}\n}}\n\ntest \"generated\" {{\n  with memory_journal();\n  check Count(any Int);\n}}\n"
    );
    let compilation = compiled(&source, Stop::AfterLower);
    assert!(compilation.core.is_none());
    assert_eq!(
        compilation
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::NotImplemented(Pass::Tests))
            .count(),
        1,
        "{:?}",
        rendered(&compilation)
    );
}
