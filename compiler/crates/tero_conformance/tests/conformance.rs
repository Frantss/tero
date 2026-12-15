use std::collections::{BTreeMap, BTreeSet};

use tero_base::{BuildMode, Code};
use tero_conformance::{
    Action, Expectation, Outcome, Suite, conformance_root, declarations, is_build_file,
    reference_root, render_report, render_tracks,
};
use tero_driver::{Stop, compile};

fn suite() -> Suite {
    Suite::load(&reference_root(), &conformance_root()).expect("suite loads")
}

fn passing_keys() -> BTreeSet<String> {
    let folder = conformance_root().join("passing");
    let mut keys = BTreeSet::new();
    for entry in std::fs::read_dir(&folder).expect("passing folder") {
        let path = entry.expect("entry").path();
        let text = std::fs::read_to_string(&path).expect("passing list");
        keys.extend(
            text.lines()
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
    }
    keys
}

#[test]
fn harvest_finds_every_marked_example() {
    let suite = suite();
    let (reports, _) = suite.report();
    let valid: usize = reports.iter().map(|report| report.valid).sum();
    let invalid: usize = reports.iter().map(|report| report.invalid).sum();
    println!("{}", render_report(&reports));
    let (_, outcomes) = suite.report();
    println!("{}", render_tracks(&suite.track_report(&outcomes)));
    assert_eq!(valid, 241);
    assert_eq!(invalid, 274);
}

fn cites(code: &str, words: &[&str]) -> bool {
    words.iter().any(|word| code.contains(word))
}

#[test]
fn every_marked_example_has_a_placement_or_a_reviewed_exclusion() {
    let suite = suite();
    let mut problems = Vec::new();
    for (chapter, example) in suite.examples() {
        let excluded = suite
            .actions(&example.key)
            .iter()
            .any(|action| matches!(action, Action::Exclude { .. } | Action::ReferenceError(_)));
        match example.expectation {
            Expectation::Unmarked => {}
            Expectation::InvalidUnknownRule(_) => {
                problems.push(format!("{}: cites a rule the index lacks", example.key));
            }
            _ if excluded => {}
            _ => {
                if let Err(reason) = suite.place(chapter, example) {
                    problems.push(format!("{}: {reason}", example.key));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_region_holds_the_example_text() {
    let suite = suite();
    let mut problems = Vec::new();
    for (chapter, example) in suite.examples() {
        let Ok(placed) = suite.place(chapter, example) else {
            continue;
        };
        for region in &placed.regions {
            let text = &placed.project.files[&region.path][region.start..region.end];
            if !example.segments.iter().any(|(_, code)| code == text) {
                problems.push(format!("{}: {} holds other text", example.key, region.path));
            }
        }
        if placed.regions.is_empty() {
            problems.push(format!("{}: no region", example.key));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_exclusion_has_a_true_reason_tied_to_its_milestone() {
    let suite = suite();
    let machine_words = [
        "machine ",
        "Machine<",
        "Address<",
        "Outbox",
        "OrderWorkflow",
    ];
    let tasks_words = ["Tasks"];
    let mut problems = Vec::new();
    for (_, example) in suite.examples() {
        for action in suite.actions(&example.key) {
            let Action::Exclude { milestone, reason } = action else {
                continue;
            };
            let code = &example.code;
            let true_reason = match (milestone.as_str(), reason.as_str()) {
                ("M3", reason) if reason.contains("Tasks") => cites(code, &tasks_words),
                ("M3", reason) if reason.contains("machine") => cites(code, &machine_words),
                ("later", reason) if reason.contains("package") => {
                    code.contains("from \"@") && !code.contains("from \"@tero/")
                }
                ("later", reason) if reason.contains("test") => {
                    cites(code, &["test \"", "integration test", "suite "])
                }
                _ => false,
            };
            if !true_reason {
                problems.push(format!("{}: {milestone} {reason}", example.key));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn no_exclusion_hides_an_example_that_could_run_now() {
    let suite = suite();
    let mut problems = Vec::new();
    for (_, example) in suite.examples() {
        let excluded = suite
            .actions(&example.key)
            .iter()
            .any(|action| matches!(action, Action::Exclude { .. }));
        if !excluded {
            continue;
        }
        let words = [
            "machine ",
            "Machine<",
            "Address<",
            "Outbox",
            "OrderWorkflow",
            "Tasks",
            "test \"",
            "from \"@",
        ];
        if !cites(&example.code, &words) {
            problems.push(format!(
                "{}: nothing in it waits for M3 or later",
                example.key
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn no_fixture_declaration_goes_unused() {
    let suite = suite();
    let mut used = BTreeSet::new();
    for (chapter, example) in suite.examples() {
        let Ok(placed) = suite.place(chapter, example) else {
            continue;
        };
        for (path, text) in &placed.project.files {
            if path.ends_with("fixtures.tero") {
                for declaration in &suite.fixtures {
                    if text.contains(&declaration.text) {
                        used.insert(declaration.key.clone());
                    }
                }
            }
        }
    }
    let unused: Vec<&str> = suite
        .fixtures
        .iter()
        .map(|declaration| declaration.key.as_str())
        .filter(|key| !used.contains(*key))
        .collect();
    assert!(unused.is_empty(), "unused fixtures: {unused:?}");
}

#[test]
fn a_placed_project_declares_each_name_once_per_module() {
    let suite = suite();
    let on_purpose = [
        "functions.declaration.no_overloading",
        "modules.module.unique",
    ];
    let mut problems = Vec::new();
    for (chapter, example) in suite.examples() {
        if matches!(example.expectation, Expectation::Invalid(rule) if on_purpose.contains(&rule.as_str()))
        {
            continue;
        }
        let Ok(placed) = suite.place(chapter, example) else {
            continue;
        };
        let mut seen: BTreeMap<(String, String), String> = BTreeMap::new();
        for (path, text) in &placed.project.files {
            if is_build_file(path) {
                continue;
            }
            let folder = path
                .rsplit_once('/')
                .map_or("", |(folder, _)| folder)
                .to_string();
            for declaration in declarations(text) {
                if let Some(first) =
                    seen.insert((folder.clone(), declaration.key.clone()), path.clone())
                {
                    problems.push(format!(
                        "{}: {} is declared in {first} and {path}",
                        example.key, declaration.key
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_wrapper_and_companion_is_used_and_metadata_is_current() {
    let suite = suite();
    assert_eq!(suite.stale_metadata(), Vec::<String>::new());
}

#[test]
fn metadata_matches_current_examples() {
    assert_eq!(suite().stale_metadata(), Vec::<String>::new());
}

#[test]
fn base_project_breaks_no_rule() {
    let suite = suite();
    let compilation = compile(&suite.base_project(), BuildMode::Program, Stop::AfterCheck);
    let broken: Vec<String> = compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn runtime_defect_requires_the_reference_overflow_on_execution() {
    let suite = suite();
    let (chapter, example) = suite
        .examples()
        .find(|(_, example)| example.key == "15-memory-and-execution#11")
        .unwrap();
    let Expectation::Invalid(rule) = example.expectation else {
        panic!("expected the Reference defect marker");
    };
    assert_eq!(rule.as_str(), "memory.defect.overflow");
    assert_eq!(suite.run(chapter, example), Outcome::Pass);

    let mut safe = example.clone();
    safe.segments[0].1 = safe.segments[0].1.replace("21i", "20i");
    assert_eq!(
        suite.run(chapter, &safe),
        Outcome::Fail(format!("expected runtime defect {rule}, got exit 0"))
    );

    let mut other = example.clone();
    other.expectation =
        Expectation::Invalid(tero_rules::RuleId::find("memory.defect.memory").unwrap());
    let Outcome::Fail(reason) = suite.run(chapter, &other) else {
        panic!("a different defect must not pass");
    };
    assert!(
        reason.contains("got defect memory.defect.overflow "),
        "{reason}"
    );
}

#[test]
fn passing_examples_keep_passing() {
    let suite = suite();
    let expected = passing_keys();
    let (_, outcomes) = suite.report();
    let known: BTreeSet<&String> = outcomes.iter().map(|(key, _)| key).collect();
    let mut regressions = Vec::new();
    for key in &expected {
        if !known.contains(key) {
            regressions.push(format!("{key}: no such example"));
        }
    }
    for (key, outcome) in &outcomes {
        let listed = expected.contains(key);
        match outcome {
            Outcome::Pass if !listed => println!("newly passing: {key}"),
            Outcome::Pass | Outcome::Unmarked => {}
            Outcome::Fail(reason) | Outcome::Excluded(reason) if listed => {
                regressions.push(format!("{key}: {reason}"));
            }
            Outcome::Fail(_) | Outcome::Excluded(_) => {}
        }
    }
    assert!(regressions.is_empty(), "{}", regressions.join("\n"));
}

#[test]
fn chapters_three_to_twelve_have_no_failure() {
    let suite = suite();
    let (_, outcomes) = suite.report();
    let failures: Vec<String> = outcomes
        .iter()
        .filter(|(key, _)| {
            let chapter: u32 = key[..2].parse().unwrap_or(0);
            (3..=12).contains(&chapter)
        })
        .filter_map(|(key, outcome)| match outcome {
            Outcome::Fail(reason) => Some(format!("{key}: {reason}")),
            _ => None,
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_chapter_selection_keeps_only_the_named_chapters_and_refuses_unknown_names() {
    let mut selected = suite();
    selected
        .retain_chapters(&["06-types".to_string(), "09-matching".to_string()])
        .expect("both chapters exist");
    let names: Vec<&str> = selected
        .chapters
        .iter()
        .map(|chapter| chapter.chapter.as_str())
        .collect();
    assert_eq!(names, ["06-types", "09-matching"]);
    let (reports, _) = selected.report();
    assert_eq!(reports.len(), 2);
    assert!(
        suite()
            .retain_chapters(&["99-nothing".to_string()])
            .is_err()
    );
}
