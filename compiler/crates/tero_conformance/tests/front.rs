mod support;

use support::*;

fn rule_names(compilation: &tero_driver::Compilation) -> Vec<String> {
    rules(compilation)
}

fn rule(id: tero_rules::RuleId) -> String {
    id.to_string()
}

const BILLING: &str = "type Stage =\n  | NotDue\n  | Final;\n\nfn Stage.label(stage: Stage) -> String {\n  return match stage {\n    Stage.NotDue => \"not due\",\n    Stage.Final => \"final\",\n  };\n}\n";

fn with_billing(import: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "app/mod.tero",
            MODULE.replace("[\"@tero/host\"]", "[\"@tero/host\", \"billing\"]"),
        ),
        ("billing/mod.tero", MODULE.to_string()),
        ("billing/stage.tero", BILLING.to_string()),
        ("app/imports.tero", format!("{import}\n")),
    ]
}

fn compile_owned(changes: &[(&str, String)]) -> tero_driver::Compilation {
    let refs: Vec<(&str, &str)> = changes
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    compile_files(&refs)
}

#[test]
fn importing_a_variant_breaks_the_member_import_rule() {
    let compilation = compile_owned(&with_billing("from \"billing\" import { NotDue };"));
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::import::MEMBER)],
        "{:?}",
        rendered(&compilation)
    );
    assert_eq!(compilation.diagnostics[0].span.start, 24);
}

#[test]
fn importing_a_function_of_a_type_namespace_breaks_the_member_import_rule() {
    let compilation = compile_owned(&with_billing("from \"billing\" import { label };"));
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::import::MEMBER)],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn importing_a_name_nothing_declares_still_breaks_the_declarations_rule() {
    let compilation = compile_owned(&with_billing("from \"billing\" import { Missing };"));
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::visible::DECLARATIONS)],
        "{:?}",
        rendered(&compilation)
    );
}
