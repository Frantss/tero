use std::collections::BTreeSet;

use tero_conformance::{Outcome, Suite, conformance_root, reference_root, render_report};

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
fn overrides_match_current_examples() {
    assert_eq!(suite().stale_overrides(), Vec::<String>::new());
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
            Outcome::Fail(reason) | Outcome::Skip(reason) if listed => {
                regressions.push(format!("{key}: {reason}"));
            }
            Outcome::Fail(_) | Outcome::Skip(_) => {}
        }
    }
    assert!(regressions.is_empty(), "{}", regressions.join("\n"));
}
