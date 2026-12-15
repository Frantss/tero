use std::collections::BTreeMap;

use tero_conformance::compiler_root;
use tero_rules::{Kind, RuleId};

const TRACKS: &[&str] = &[
    "T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "T9", "T10", "T11", "T12", "T13", "T14",
];
const MILESTONES: &[&str] = &["M1", "M2", "M3", "M4", "later"];

#[test]
fn every_annex_b_rule_has_exactly_one_owner() {
    let text =
        std::fs::read_to_string(compiler_root().join("rule-owners.txt")).expect("rule-owners.txt");
    let mut owners: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut problems = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [id, track, milestone] = fields[..] else {
            problems.push(format!("bad line: {line}"));
            continue;
        };
        match RuleId::find(id) {
            None => problems.push(format!("unknown rule {id}")),
            Some(rule) if rule.kind() == Kind::Uncatalogued => {
                problems.push(format!("{id} is not in Annex B"))
            }
            Some(_) => {}
        }
        if !TRACKS.contains(&track) || !MILESTONES.contains(&milestone) {
            problems.push(format!("bad track or milestone: {line}"));
        }
        if owners
            .insert(id.to_string(), (track.to_string(), milestone.to_string()))
            .is_some()
        {
            problems.push(format!("{id} has two owners"));
        }
    }
    for rule in RuleId::all().filter(|rule| rule.kind() != Kind::Uncatalogued) {
        if !owners.contains_key(rule.as_str()) {
            problems.push(format!("{} has no owner", rule.as_str()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
