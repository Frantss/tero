use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

fn project(main: &str, case: &str) -> VirtualProject {
    VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", main)
        .with_file("app/case.tero", case)
}

const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";

fn run(main: &str, case: &str) -> Vec<String> {
    let compilation = compile(&project(main, case), BuildMode::Program, Stop::AfterCheck);
    compilation
        .diagnostics
        .iter()
        .map(|d| {
            let kind = match d.code {
                Code::Rule(_) => "",
                Code::Undecided(_) => " undecided",
                Code::Unsupported(_) => " unsupported",
                Code::NotImplemented(_) => " not-implemented",
            };
            let rule = d.rule_id().map_or("none".to_string(), |r| r.to_string());
            let file = compilation.sources.get(d.span.file);
            let before = &file.text[..d.span.start as usize];
            let line = before.matches('\n').count() + 1;
            format!("{rule}{kind} {}:{line}", file.path)
        })
        .collect()
}

fn rejects_with(main: &str, case: &str, expected: &[&str]) {
    let found = run(main, case);
    assert_eq!(found, expected, "{case}");
}

fn rejects(case: &str, expected: &[&str]) {
    rejects_with(MAIN, case, expected);
}

fn accepts(case: &str) {
    rejects_with(MAIN, case, &[]);
}

#[test]
fn a_block_that_ends_with_a_unit_call_gives_no_value_for_an_int() {
    rejects(
        "fn tick() -> Unit { let _ = 0i; }\nfn broken() -> Int { tick(); }\n",
        &["[bindings.block.value] app/case.tero:2"],
    );
    accepts("fn tick() -> Unit { let _ = 0i; }\nfn fine() -> Unit { tick(); }\n");
}

#[test]
fn a_never_function_cannot_end_normally() {
    rejects(
        "fn impossible() -> Never { let _ = 0i; }\nfn broken() -> Int { return impossible(); }\n",
        &["[functions.body.return_type] app/case.tero:1"],
    );
    accepts("type Stop = | Halt;\nfails Stop\nfn impossible() -> Never { fail Stop.Halt; }\n");
}
