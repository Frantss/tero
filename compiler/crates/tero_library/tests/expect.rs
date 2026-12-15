mod common;

use std::collections::BTreeSet;

use common::*;
use tero_library::{INTRINSICS, Intrinsic, StdModule};

const NEEDS_A_FUNCTION_VALUE: [&str; 2] = ["Expect.every", "Expect.some"];

fn chapter() -> String {
    reference("18-testing.md")
}

fn declared() -> BTreeSet<String> {
    library_functions(StdModule::Test)
        .into_iter()
        .map(|(_, signature)| signature)
        .collect()
}

fn reference_rows() -> Vec<Row> {
    table_rows(&chapter())
        .into_iter()
        .filter(|row| row.signature.contains("fn Expect."))
        .collect()
}

fn row_name(row: &Row) -> String {
    qualified_name(&row.signature).expect("a function row")
}

#[test]
fn every_check_of_the_table_in_18_9_but_the_two_that_take_a_function_value_has_the_same_declaration()
 {
    let rows = reference_rows();
    assert_eq!(rows.len(), 12);
    let declared = declared();
    let (deferred, due): (Vec<&Row>, Vec<&Row>) = rows
        .iter()
        .partition(|row| NEEDS_A_FUNCTION_VALUE.contains(&row_name(row).as_str()));
    assert_eq!(deferred.len(), 2);
    assert_eq!(due.len(), 10);
    let missing: Vec<&str> = due
        .iter()
        .filter(|row| !declared.contains(&row.signature))
        .map(|row| row.signature.as_str())
        .collect();
    assert!(
        missing.is_empty(),
        "rows without the same declaration: {missing:#?}"
    );
    for row in deferred {
        assert!(row.signature.contains("=>"), "{}", row.signature);
        assert!(!declared.contains(&row.signature), "{}", row.signature);
    }
}

#[test]
fn the_test_module_declares_no_function_that_the_table_does_not_list() {
    let listed: BTreeSet<String> = reference_rows()
        .into_iter()
        .map(|row| row.signature)
        .collect();
    let unlisted: Vec<String> = declared().difference(&listed).cloned().collect();
    assert!(
        unlisted.is_empty(),
        "declared but not listed: {unlisted:#?}"
    );
}

#[test]
fn the_checks_are_declared_without_a_body_and_every_one_fails_with_the_expect_failure() {
    for (name, signature) in library_functions(StdModule::Test) {
        assert!(name.starts_with("Expect."), "{signature}");
        assert!(
            signature.starts_with("fails ExpectFailure fn "),
            "{signature}"
        );
    }
    let bodiless: BTreeSet<String> = module_declarations(StdModule::Test)
        .iter()
        .filter_map(|declaration| bodiless_name(declaration))
        .collect();
    let functions: BTreeSet<String> = library_functions(StdModule::Test)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(bodiless, functions);
}

#[test]
fn expect_failure_is_declared_as_18_9_writes_it() {
    let chapter = chapter();
    let written = fenced_blocks(&chapter)
        .into_iter()
        .filter(|(language, _)| language == "tero")
        .flat_map(|(_, body)| declarations(&body))
        .map(|declaration| normalize(&declaration))
        .find(|declaration| declaration.starts_with("type ExpectFailure ="))
        .expect("the Reference declares ExpectFailure");
    assert!(normalize(&module_text(StdModule::Test)).contains(&written));
}

#[test]
fn expect_is_an_opaque_record_type_with_no_fields_declared_once() {
    let text = normalize(&module_text(StdModule::Test));
    assert_eq!(text.matches("opaque type Expect = {};").count(), 1);
    assert_eq!(text.matches("type Expect ").count(), 1);
}

#[test]
fn no_check_takes_or_gives_a_value_of_expect() {
    for (name, signature) in library_functions(StdModule::Test) {
        let without_name = signature.replacen(&name, "", 1);
        let mentions = without_name
            .split(|character: char| !(character.is_alphanumeric() || character == '_'))
            .any(|word| word == "Expect");
        assert!(!mentions, "{signature}");
    }
}

#[test]
fn the_test_module_has_one_intrinsic_per_declared_check_and_no_defect() {
    let keys: BTreeSet<String> = INTRINSICS
        .iter()
        .filter(|entry| entry.module == StdModule::Test)
        .map(|entry| entry.key.to_string())
        .collect();
    let functions: BTreeSet<String> = library_functions(StdModule::Test)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(keys, functions);
    assert_eq!(keys.len(), 10);
    for entry in INTRINSICS
        .iter()
        .filter(|entry| entry.module == StdModule::Test)
    {
        assert!(
            matches!(entry.intrinsic, Intrinsic::Function(_)),
            "{}",
            entry.key
        );
        assert!(entry.defects.is_empty(), "{}", entry.key);
    }
}
