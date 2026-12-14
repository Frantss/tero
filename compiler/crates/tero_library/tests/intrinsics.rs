use std::collections::BTreeSet;

use tero_library::{FILES, INTRINSICS};

fn bodiless_declarations() -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for file in FILES {
        for line in file.text.lines() {
            let Some(head) = line.strip_suffix(';') else {
                continue;
            };
            let name = if let Some(rest) = head.strip_prefix("type ") {
                rest.split(['<', ' ']).next()
            } else if let Some(rest) = head.strip_prefix("fn ") {
                rest.split(['<', '(']).next()
            } else if let Some(rest) = head.strip_prefix("handler ") {
                rest.split('(').next()
            } else {
                None
            };
            if let Some(name) = name {
                found.insert((file.module.path().to_string(), name.to_string()));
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
