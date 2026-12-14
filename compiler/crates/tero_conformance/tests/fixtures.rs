use std::collections::BTreeSet;

use tero_conformance::{declarations, declared_keys, select};

const RENAMED_IMPORT: &str = "from \"billing/invoices\" import { Invoice as BillingInvoice };\n";

#[test]
fn an_import_with_a_rename_declares_the_original_name_and_the_new_one() {
    let keys = declared_keys(RENAMED_IMPORT);
    assert_eq!(
        keys,
        BTreeSet::from(["Invoice".to_string(), "BillingInvoice".to_string()])
    );
}

#[test]
fn no_fixture_is_added_for_the_original_name_of_a_renamed_import() {
    let fixtures = declarations("type Invoice = {\n  id: Int,\n};\n");
    let selection = select(RENAMED_IMPORT, &[&fixtures], &[], &BTreeSet::new());
    assert!(selection.declarations.is_empty());
}
