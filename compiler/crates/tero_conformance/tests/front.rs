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

#[test]
fn the_names_in_a_project_file_follow_the_case_rules() {
    let project = format!("{PROJECT}\ntype extra_info = {{ Note: Nonsense }};\n");
    let compilation = compile_files(&[("project.tero", project.as_str())]);
    assert_eq!(
        rule_names(&compilation),
        [
            rule(tero_rules::names::case::PASCAL),
            rule(tero_rules::names::case::SNAKE),
            rule(tero_rules::prelude::NO_IMPORT),
        ],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn the_names_in_a_module_file_follow_the_case_and_scope_rules() {
    let module =
        format!("{MODULE}\ntype Junk = {{ a: Missing }};\ntype Page<t> = {{ item: t }};\n");
    let compilation = compile_files(&[("app/mod.tero", module.as_str())]);
    assert_eq!(
        rule_names(&compilation),
        [
            rule(tero_rules::prelude::NO_IMPORT),
            rule(tero_rules::names::case::TYPE_PARAMETER),
        ],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn types_in_a_build_file_may_use_the_prelude_imports_and_their_own_parameters() {
    let module = format!(
        "{MODULE}\ntype Pair<A, B> = {{ first: A, second: Array<B> }};\ntype Wrapped = {{ pair: Pair<Int, Option<String>>, layer: Layer }};\n"
    );
    let compilation = compile_files(&[("app/mod.tero", module.as_str())]);
    assert_eq!(
        rule_names(&compilation),
        Vec::<String>::new(),
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn a_layer_variant_that_is_not_pascal_case_breaks_the_layer_case_rule_once() {
    let project = PROJECT
        .replace("| App;", "| App\n  | domain;")
        .replace("[Layer.App]", "[Layer.App, Layer.domain]");
    let compilation = compile_files(&[("project.tero", project.as_str())]);
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::names::case::LAYER)],
        "{:?}",
        rendered(&compilation)
    );
}
