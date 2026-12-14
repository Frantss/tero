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

fn single_rule_in(file_text: &str) -> (Vec<String>, Vec<(u32, u32)>) {
    let compilation = compile_files(&[("app/values.tero", file_text)]);
    let spans = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.span.start, diagnostic.span.end))
        .collect();
    (rule_names(&compilation), spans)
}

#[test]
fn an_offset_after_a_clock_or_a_date_breaks_forms_only_once() {
    let clock = "let opens = @09:00+01:00;\n";
    let (rules, spans) = single_rule_in(clock);
    assert_eq!(rules, [rule(tero_rules::lexical::time::FORMS_ONLY)]);
    assert_eq!(spans, [(12, 24)]);
    let date = "let opens = @2026-12-14+01:00;\n";
    let (rules, spans) = single_rule_in(date);
    assert_eq!(rules, [rule(tero_rules::lexical::time::FORMS_ONLY)]);
    assert_eq!(spans, [(12, 29)]);
}

#[test]
fn a_leap_second_is_a_time_literal_as_temporal_reads_it() {
    let compilation = compile_files(&[("app/values.tero", "let late = @23:59:60;\n")]);
    assert_eq!(
        rule_names(&compilation),
        Vec::<String>::new(),
        "{:?}",
        rendered(&compilation)
    );
    let compilation = compile_files(&[("app/values.tero", "let late = @23:59:61;\n")]);
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::lexical::time::CHECKED)]
    );
}

#[test]
fn a_carriage_return_in_a_comment_is_undecided_like_one_between_tokens() {
    let compilation = compile_files(&[("app/values.tero", "// note\r\nlet limit = 30i;\n")]);
    assert_eq!(
        compilation.diagnostics.len(),
        1,
        "{:?}",
        rendered(&compilation)
    );
    assert_eq!(
        compilation.diagnostics[0].code,
        tero_base::Code::Undecided(tero_rules::lexical::source::LINE_END)
    );
}
