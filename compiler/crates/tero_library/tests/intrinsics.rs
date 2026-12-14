use std::collections::BTreeSet;

use tero_library::{FILES, INTRINSICS, IntrinsicFunction};

fn declarations(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    for line in text.lines() {
        if depth == 0 && current.is_empty() && line.trim().is_empty() {
            continue;
        }
        current.push_str(line);
        current.push('\n');
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
        let trimmed = line.trim_end();
        if depth == 0 && (trimmed.ends_with(';') || trimmed == "}") {
            found.push(std::mem::take(&mut current));
        }
    }
    found
}

fn bodiless_name(declaration: &str) -> Option<String> {
    let head = declaration.trim();
    if !head.ends_with(';') || head.contains('{') || head.contains('=') {
        return None;
    }
    let head = head.trim_start_matches("opaque ");
    let skip_lines: Vec<&str> = head
        .lines()
        .filter(|line| !line.starts_with("needs ") && !line.starts_with("fails "))
        .collect();
    let head = skip_lines.join(" ");
    for keyword in ["type ", "fn ", "handler "] {
        if let Some(rest) = head.strip_prefix(keyword) {
            return rest.split(['<', '(', ' ', ';']).next().map(str::to_string);
        }
    }
    None
}

fn bodiless_declarations() -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for file in FILES {
        for declaration in declarations(file.text) {
            if let Some(name) = bodiless_name(&declaration) {
                found.insert((file.module.path().to_string(), name));
            }
        }
    }
    found
}

#[test]
fn every_bodiless_declaration_has_one_intrinsic() {
    let declared = bodiless_declarations();
    let table: BTreeSet<(String, String)> = INTRINSICS
        .iter()
        .map(|entry| (entry.module.path().to_string(), entry.key.to_string()))
        .collect();
    assert_eq!(table.len(), INTRINSICS.len(), "duplicate intrinsic keys");
    assert_eq!(declared, table);
}

#[test]
fn the_scanner_ignores_declarations_with_bodies() {
    let text = "type Primary = {};\n\ntype Stage =\n  | Firm\n  | Final;\n\nfn Int.abs(value: Int) -> Int;\n\nfn Int.max(\n  first: Int,\n  second: Int,\n) -> Int;\n";
    let names: Vec<String> = declarations(text)
        .iter()
        .filter_map(|d| bodiless_name(d))
        .collect();
    assert_eq!(names, vec!["Int.abs".to_string(), "Int.max".to_string()]);
}

#[test]
fn template_matching_is_an_intrinsic_without_a_declaration() {
    assert!(!INTRINSICS.iter().any(|entry| matches!(
        entry.intrinsic,
        tero_library::Intrinsic::Function(IntrinsicFunction::MatchTemplate)
    )));
}
