mod common;

use tero_base::{BuildMode, Code, Roots};
use tero_driver::{Stop, compile};

#[test]
fn a_program_selection_keeps_only_the_named_programs() {
    let all = vec![
        "hello".to_string(),
        "refunds".to_string(),
        "stages".to_string(),
    ];
    assert_eq!(common::selected_programs(all.clone(), None), all);
    assert_eq!(
        common::selected_programs(all.clone(), Some("stages, hello,nothing")),
        ["hello", "stages"]
    );
}

#[test]
fn every_program_breaks_no_rule() {
    let mut problems = Vec::new();
    for name in common::program_names() {
        for broken in common::broken_rules(&name) {
            problems.push(format!("{name}: {broken}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_program_breaks_no_rule_with_every_declaration_a_root() {
    let mut problems = Vec::new();
    for name in common::program_names() {
        for broken in common::broken_rules_with(&name, Roots::Every) {
            problems.push(format!("{name}: {broken}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_program_has_the_project_a_milestone_needs() {
    for name in common::program_names() {
        let files = common::program(&name).files;
        for path in ["project.tero", "app/mod.tero", "app/main.tero"] {
            assert!(files.contains_key(path), "{name} lacks {path}");
        }
        let mains = files
            .values()
            .map(|text| text.matches("fn main() -> ExitCode").count())
            .sum::<usize>();
        assert_eq!(mains, 1, "{name} must have exactly one main");
    }
}

#[test]
fn every_program_states_its_output_and_how_it_ends() {
    for name in common::program_names() {
        let folder = common::programs_root().join(&name);
        let stdout = std::fs::read_to_string(folder.join("expected.stdout"))
            .unwrap_or_else(|_| panic!("{name} lacks expected.stdout"));
        assert!(stdout.ends_with('\n') && !stdout.is_empty(), "{name}");
        let exit = std::fs::read_to_string(folder.join("expected.exit")).ok();
        let defect = std::fs::read_to_string(folder.join("expected.defect")).ok();
        match (exit, defect) {
            (Some(exit), None) => {
                let code: u8 = exit
                    .trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("{name}: exit code"));
                assert_eq!(exit, format!("{code}\n"), "{name}");
            }
            (None, Some(defect)) => {
                let (rule, place) = defect.trim_end().split_once(' ').unwrap_or_else(|| {
                    panic!("{name}: expected.defect holds a rule ID and path:line:column")
                });
                assert!(
                    tero_rules::RuleId::find(rule).is_some(),
                    "{name}: unknown rule {rule}"
                );
                let parts: Vec<&str> = place.split(':').collect();
                assert!(
                    parts.len() == 3
                        && parts[1..]
                            .iter()
                            .all(|n| n.parse::<u32>().is_ok_and(|n| n > 0)),
                    "{name}: expected.defect place {place}"
                );
                assert!(
                    defect.ends_with('\n') && defect.lines().count() == 1,
                    "{name}"
                );
            }
            _ => panic!("{name} needs exactly one of expected.exit and expected.defect"),
        }

        let main = &common::program(&name).files["app/main.tero"];
        let prints = main.matches("Console.print(").count();
        assert_eq!(
            stdout.lines().count(),
            prints,
            "{name} prints once per Console.print call and has no loop"
        );
    }
}

#[test]
fn a_program_without_main_reports_only_the_entry_count_rule_once_the_checks_exist() {
    let mut project = common::program("hello");
    project.insert("app/main.tero", "fn helper() -> Int {\n  return 1i;\n}\n");
    let compilation = compile(&project, BuildMode::Program, Stop::AfterCheck);
    assert!(
        !compilation.diagnostics.is_empty(),
        "a program without main must not check clean"
    );
    let entry_count = tero_rules::RuleId::find("host.entry.count");
    assert!(
        compilation
            .diagnostics
            .iter()
            .all(|diagnostic| match diagnostic.code {
                Code::NotImplemented(_) => true,
                Code::Rule(rule) => Some(rule) == entry_count,
                _ => false,
            })
    );
}
