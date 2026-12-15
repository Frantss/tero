mod common;

use std::collections::BTreeSet;

use common::*;
use tero_library::{
    FILES, HostCapability, INTRINSICS, Intrinsic, IntrinsicFunction, StdModule, host_defects,
    intrinsic_entry,
};
use tero_rules::Kind;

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
    let text = "type Primary = {};\n\ntype Stage =\n  | Firm\n  | Final;\n\nfn Int.abs(value: Int) -> Int;\n\nfn Int.max(\n  first: Int,\n  second: Int,\n) -> Int;\n\nfn String.is_empty(text: String) -> Bool {\n  return text == \"{\";\n}\n";
    let names: Vec<String> = declarations(text)
        .iter()
        .filter_map(|declaration| bodiless_name(declaration))
        .collect();
    assert_eq!(names, vec!["Int.abs".to_string(), "Int.max".to_string()]);
}

#[test]
fn template_matching_is_an_intrinsic_without_a_declaration() {
    assert!(!INTRINSICS.iter().any(|entry| matches!(
        entry.intrinsic,
        Intrinsic::Function(IntrinsicFunction::MatchTemplate)
    )));
}

#[test]
fn an_intrinsic_function_never_takes_a_function_value() {
    let with_callbacks: Vec<String> = [StdModule::Prelude, StdModule::Host, StdModule::Test]
        .into_iter()
        .flat_map(|module| {
            module_declarations(module)
                .into_iter()
                .filter(|declaration| bodiless_name(declaration).is_some())
                .filter_map(|declaration| function_signature(&declaration))
                .filter(|(_, signature)| signature.contains("=>"))
                .map(|(name, _)| name)
        })
        .collect();
    assert!(
        with_callbacks.is_empty(),
        "a function that takes a function value is written in Tero: {with_callbacks:?}"
    );
}

#[test]
fn every_catalogued_defect_names_a_binding_defect_rule() {
    for entry in INTRINSICS {
        for rule in entry.defects {
            assert!(rule.binds(), "{} cites {rule}", entry.key);
            assert_ne!(
                rule.kind(),
                Kind::CompileError,
                "{} cites {rule}",
                entry.key
            );
        }
    }
    for capability in [
        HostCapability::Console,
        HostCapability::Clock,
        HostCapability::Tasks,
        HostCapability::Args,
        HostCapability::Env,
        HostCapability::Fs,
        HostCapability::Http,
        HostCapability::Net,
        HostCapability::Random,
    ] {
        for rule in host_defects(capability) {
            assert!(rule.binds(), "{capability:?} cites {rule}");
            assert_ne!(
                rule.kind(),
                Kind::CompileError,
                "{capability:?} cites {rule}"
            );
        }
    }
}

#[test]
fn the_defects_of_the_reference_are_in_the_catalogue() {
    let defects = |key: &str| {
        intrinsic_entry(StdModule::Prelude, key)
            .unwrap_or_else(|| panic!("no intrinsic {key}"))
            .defects
            .to_vec()
    };
    assert_eq!(
        defects("Never.unreachable"),
        vec![tero_rules::memory::defect::EXPLICIT]
    );
    assert_eq!(defects("Int.abs"), vec![tero_rules::prelude::int::DEFECTS]);
    assert_eq!(defects("Int.sum"), vec![tero_rules::prelude::int::DEFECTS]);
    assert_eq!(
        defects("Decimal.round"),
        vec![tero_rules::prelude::decimal::ROUND]
    );
    assert_eq!(
        defects("Decimal.sum"),
        vec![tero_rules::prelude::decimal::EMPTY]
    );
    assert!(defects("Duration.add").contains(&tero_rules::prelude::duration::ADD));
    assert!(defects("Instant.add").contains(&tero_rules::prelude::instant::ADD));
    assert_eq!(
        defects("Duration.compare"),
        vec![tero_rules::prelude::time::COMPARE]
    );
    assert!(defects("Int.to_string").is_empty());
    assert_eq!(
        host_defects(HostCapability::Console),
        &[tero_rules::host::console::NO_FAIL]
    );
    assert!(host_defects(HostCapability::Tasks).contains(&tero_rules::tasks::limit::BELOW_ONE));
    assert!(host_defects(HostCapability::Random).contains(&tero_rules::host::random::RANGE));
}

#[test]
fn every_host_capability_has_a_native_handler_named_as_the_reference_says() {
    let expected = [
        (HostCapability::Console, "native_console"),
        (HostCapability::Clock, "native_clock"),
        (HostCapability::Tasks, "native_tasks"),
        (HostCapability::Args, "native_args"),
        (HostCapability::Env, "native_env"),
        (HostCapability::Fs, "native_fs"),
        (HostCapability::Http, "native_http"),
        (HostCapability::Net, "native_net"),
        (HostCapability::Random, "native_random"),
    ];
    for (capability, name) in expected {
        let entry = intrinsic_entry(StdModule::Host, name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(entry.intrinsic, Intrinsic::NativeHandler(capability));
    }
    let handlers = INTRINSICS
        .iter()
        .filter(|entry| matches!(entry.intrinsic, Intrinsic::NativeHandler(_)))
        .count();
    assert_eq!(handlers, expected.len());
}
