use std::path::Path;

use tero_conformance::compiler_root;
use tero_rules::RuleId;

fn cited_ids(text: &str, strings_only: bool) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut in_string = false;
        let chars: Vec<char> = line.chars().collect();
        let mut index = 0;
        while index < chars.len() {
            let c = chars[index];
            if c == '"' {
                in_string = !in_string;
            }
            if c == '[' && (in_string || !strings_only) {
                let rest: String = chars[index + 1..].iter().collect();
                if let Some(end) = rest.find(']') {
                    let candidate = &rest[..end];
                    if looks_like_rule_id(candidate) {
                        found.push(candidate.to_string());
                    }
                }
            }
            index += 1;
        }
    }
    found
}

fn looks_like_rule_id(text: &str) -> bool {
    text.contains('.')
        && text.split('.').all(|segment| {
            segment
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase())
                && segment
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

fn is_scanned_folder(name: &str) -> bool {
    !matches!(name, "target" | "node_modules")
}

fn walk(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).expect("folder") {
        let path = entry.expect("entry").path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if is_scanned_folder(&name) {
                walk(&path, found);
            }
            continue;
        }
        if name == "generated.rs" {
            continue;
        }
        let strings_only = name.ends_with(".rs");
        if !(strings_only
            || name.ends_with(".md")
            || name.ends_with(".txt")
            || name.ends_with(".tero"))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("text");
        for id in cited_ids(&text, strings_only) {
            found.push((path.display().to_string(), id));
        }
    }
}

#[test]
fn every_cited_rule_exists() {
    let mut cited = Vec::new();
    walk(&compiler_root(), &mut cited);
    let unknown: Vec<String> = cited
        .iter()
        .filter(|(_, id)| RuleId::find(id).is_none())
        .map(|(file, id)| format!("{file}: [{id}]"))
        .collect();
    assert!(
        unknown.is_empty(),
        "unknown rule IDs:\n{}",
        unknown.join("\n")
    );
}

#[test]
fn the_scanner_sees_citations() {
    assert_eq!(
        cited_ids("see [failures.try.marked] and xs[i]", false),
        vec!["failures.try.marked"]
    );
    assert_eq!(
        cited_ids("let x = \"[host.wasm]\";", true),
        vec!["host.wasm"]
    );
}

#[test]
fn the_scanner_skips_build_output_and_installed_packages() {
    assert!(!is_scanned_folder("target"));
    assert!(!is_scanned_folder("node_modules"));
    assert!(is_scanned_folder("web"));
    assert!(is_scanned_folder("programs"));
}
