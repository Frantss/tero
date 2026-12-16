mod common;

use std::collections::BTreeSet;

use common::*;
use tero_library::{INTRINSICS, Intrinsic, StdModule, call_site_text_argument, is_internal};

const NEEDS_A_FUNCTION_VALUE: [&str; 2] = ["Expect.every", "Expect.some"];

fn chapter() -> String {
    reference("18-testing.md")
}

fn declared() -> BTreeSet<String> {
    library_functions(StdModule::Test)
        .into_iter()
        .filter(|(name, _)| !is_internal(StdModule::Test, name))
        .map(|(_, signature)| signature)
        .collect()
}

fn public_names() -> BTreeSet<String> {
    library_functions(StdModule::Test)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !is_internal(StdModule::Test, name))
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
fn every_check_of_the_table_in_18_9_has_the_same_declaration() {
    let rows = reference_rows();
    assert_eq!(rows.len(), 12);
    let declared = declared();
    let missing: Vec<&str> = rows
        .iter()
        .filter(|row| !declared.contains(&row.signature))
        .map(|row| row.signature.as_str())
        .collect();
    assert!(
        missing.is_empty(),
        "rows without the same declaration: {missing:#?}"
    );
    for name in NEEDS_A_FUNCTION_VALUE {
        let row = rows.iter().find(|row| row_name(row) == name).expect(name);
        assert!(row.signature.contains("=>"), "{}", row.signature);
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
fn every_public_check_fails_with_the_expect_failure() {
    for (name, signature) in library_functions(StdModule::Test) {
        if is_internal(StdModule::Test, &name) {
            continue;
        }
        assert!(name.starts_with("Expect."), "{signature}");
        assert!(
            signature.starts_with("fails ExpectFailure fn "),
            "{signature}"
        );
    }
}

#[test]
fn only_the_two_checks_that_take_a_function_value_have_a_body_in_tero() {
    let bodiless: BTreeSet<String> = module_declarations(StdModule::Test)
        .iter()
        .filter_map(|declaration| bodiless_name(declaration))
        .filter(|name| !is_internal(StdModule::Test, name))
        .collect();
    let with_body: BTreeSet<String> = public_names().difference(&bodiless).cloned().collect();
    let expected: BTreeSet<String> = NEEDS_A_FUNCTION_VALUE
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(with_body, expected);
}

#[test]
fn the_two_checks_quote_the_predicate_argument_of_their_call() {
    for name in NEEDS_A_FUNCTION_VALUE {
        assert_eq!(call_site_text_argument(StdModule::Test, name), Some(1));
    }
    for name in public_names() {
        if !NEEDS_A_FUNCTION_VALUE.contains(&name.as_str()) {
            assert_eq!(call_site_text_argument(StdModule::Test, &name), None);
        }
    }
}

#[test]
fn the_helpers_of_the_two_checks_are_internal_and_only_two_of_them_have_no_body() {
    let private: BTreeSet<String> = library_functions(StdModule::Test)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| is_internal(StdModule::Test, name))
        .collect();
    assert_eq!(
        private,
        BTreeSet::from([
            "expect_call_source".to_string(),
            "expect_every_loop".to_string(),
            "expect_literal".to_string(),
            "expect_some_rest".to_string(),
        ])
    );
    let bodiless: BTreeSet<String> = module_declarations(StdModule::Test)
        .iter()
        .filter_map(|declaration| bodiless_name(declaration))
        .filter(|name| is_internal(StdModule::Test, name))
        .collect();
    assert_eq!(
        bodiless,
        BTreeSet::from([
            "expect_call_source".to_string(),
            "expect_literal".to_string()
        ])
    );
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
fn the_test_module_has_one_intrinsic_per_bodiless_function_and_no_defect() {
    let keys: BTreeSet<String> = INTRINSICS
        .iter()
        .filter(|entry| entry.module == StdModule::Test)
        .map(|entry| entry.key.to_string())
        .collect();
    let bodiless: BTreeSet<String> = module_declarations(StdModule::Test)
        .iter()
        .filter_map(|declaration| bodiless_name(declaration))
        .collect();
    assert_eq!(keys, bodiless);
    assert_eq!(keys.len(), 12);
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
