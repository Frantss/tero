use std::collections::BTreeSet;

use tero_base::{BuildMode, Code};
use tero_conformance::{Outcome, Suite, conformance_root, reference_root, render_report};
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
    assert_eq!(valid, 214);
    assert_eq!(invalid, 212);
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
#[ignore = "the M2 gate: enable when M2 is claimed"]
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
