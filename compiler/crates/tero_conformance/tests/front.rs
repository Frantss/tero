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

fn uses(list: &str) -> String {
    MODULE.replace("[\"@tero/host\"]", list)
}

#[test]
fn a_cycle_of_modules_breaks_the_cycle_rule_once() {
    let two = compile_owned(&[
        ("a/mod.tero", uses("[\"b\"]")),
        ("b/mod.tero", uses("[\"a\"]")),
        (
            "a/x.tero",
            "from \"b\" import { Y };\ntype X = {};\n".to_string(),
        ),
        (
            "b/y.tero",
            "from \"a\" import { X };\ntype Y = {};\n".to_string(),
        ),
    ]);
    assert_eq!(
        rule_names(&two),
        [rule(tero_rules::modules::cycle::NONE)],
        "{:?}",
        rendered(&two)
    );
    let three = compile_owned(&[
        ("a/mod.tero", uses("[\"b\"]")),
        ("b/mod.tero", uses("[\"c\"]")),
        ("c/mod.tero", uses("[\"a\"]")),
        (
            "a/x.tero",
            "from \"b\" import { Y };\ntype X = {};\n".to_string(),
        ),
        (
            "b/y.tero",
            "from \"c\" import { Z };\ntype Y = {};\n".to_string(),
        ),
        (
            "c/z.tero",
            "from \"a\" import { X };\ntype Z = {};\n".to_string(),
        ),
    ]);
    assert_eq!(
        rule_names(&three),
        [rule(tero_rules::modules::cycle::NONE)],
        "{:?}",
        rendered(&three)
    );
}

#[test]
fn two_separate_cycles_are_two_faults() {
    let compilation = compile_owned(&[
        ("a/mod.tero", uses("[\"b\"]")),
        ("b/mod.tero", uses("[\"a\"]")),
        ("c/mod.tero", uses("[\"d\"]")),
        ("d/mod.tero", uses("[\"c\"]")),
        (
            "a/x.tero",
            "from \"b\" import { Y };\ntype X = {};\n".to_string(),
        ),
        (
            "b/y.tero",
            "from \"a\" import { X };\ntype Y = {};\n".to_string(),
        ),
        (
            "c/z.tero",
            "from \"d\" import { W };\ntype Z = {};\n".to_string(),
        ),
        (
            "d/w.tero",
            "from \"c\" import { Z };\ntype W = {};\n".to_string(),
        ),
    ]);
    assert_eq!(
        rule_names(&compilation),
        [
            rule(tero_rules::modules::cycle::NONE),
            rule(tero_rules::modules::cycle::NONE)
        ],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn a_reserved_folder_with_several_files_breaks_the_reserved_rule_once() {
    let compilation = compile_owned(&[
        ("project/mod.tero", MODULE.to_string()),
        ("project/a.tero", "type A = {};\n".to_string()),
        ("project/b.tero", "type B = {};\n".to_string()),
        ("project/deeper/c.tero", "type C = {};\n".to_string()),
    ]);
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::path::PROJECT_RESERVED)],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn a_misspelled_folder_with_several_files_breaks_the_folder_case_rule_once() {
    let compilation = compile_owned(&[
        ("Billing/mod.tero", MODULE.to_string()),
        ("Billing/a.tero", "type A = {};\n".to_string()),
        ("Billing/b.tero", "type B = {};\n".to_string()),
        ("Billing/sub/c.tero", "type C = {};\n".to_string()),
    ]);
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::path::FOLDER_CASE)],
        "{:?}",
        rendered(&compilation)
    );
}

fn single_diagnostic_in(text: &str) -> tero_base::Diagnostic {
    let compilation = compile_files(&[("app/values.tero", text)]);
    assert_eq!(
        compilation.diagnostics.len(),
        1,
        "{:?}",
        rendered(&compilation)
    );
    compilation.diagnostics[0].clone()
}

#[test]
fn a_trailing_comma_in_a_multi_line_list_the_grammar_closes_without_one_does_not_claim_one_line() {
    let diagnostic = single_diagnostic_in("type Page<\n  T,\n  E,\n> = { item: T, error: E };\n");
    assert_eq!(
        diagnostic.code,
        tero_base::Code::Rule(tero_rules::notation::GRAMMAR)
    );
    assert!(
        !diagnostic.message.contains("one line"),
        "{}",
        diagnostic.message
    );
}

#[test]
fn a_trailing_comma_before_a_bracket_on_the_last_items_line_says_what_the_compiler_reads() {
    let diagnostic = single_diagnostic_in("let highest = Int.max(1i,\n  2i,);\n");
    assert_eq!(
        diagnostic.code,
        tero_base::Code::Rule(tero_rules::lexical::comma::ONE_LINE)
    );
    assert!(
        diagnostic.message.contains("closing bracket"),
        "{}",
        diagnostic.message
    );
}

#[test]
fn a_trailing_comma_in_a_list_on_one_line_still_breaks_the_one_line_rule() {
    let diagnostic = single_diagnostic_in("let highest = Int.max(1i, 2i,);\n");
    assert_eq!(
        diagnostic.code,
        tero_base::Code::Rule(tero_rules::lexical::comma::ONE_LINE)
    );
    assert_eq!(
        diagnostic.message,
        "a list on one line has no trailing comma"
    );
}

#[test]
fn the_uses_of_a_name_whose_import_failed_stay_silent() {
    let source = "from \"billing\" import { Stagee };\n\nfn first(_: Stagee) -> Int {\n  return 1i;\n}\n\nfn second(_: Stagee) -> Stagee {\n  return Stagee.NotDue;\n}\n";
    let mut changes = with_billing(source);
    changes.pop();
    changes.push(("app/uses.tero", source.to_string()));
    let compilation = compile_owned(&changes);
    assert_eq!(
        rule_names(&compilation),
        [rule(tero_rules::modules::visible::DECLARATIONS)],
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn a_name_that_is_never_imported_is_still_reported_at_each_use() {
    let source = "fn first(_: Stagee) -> Int {\n  return 1i;\n}\n\nfn second(_: Stagee) -> Int {\n  return 2i;\n}\n";
    let compilation = compile_files(&[("app/uses.tero", source)]);
    assert_eq!(
        rule_names(&compilation).len(),
        2,
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn a_float_literal_beyond_every_finite_value_is_unsupported_and_names_no_broken_rule() {
    let digits = format!("2{}", "0".repeat(308));
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    let text = format!("let big = {grouped}.0f;\n");
    let diagnostic = single_diagnostic_in(&text);
    assert_eq!(
        diagnostic.code,
        tero_base::Code::Unsupported(tero_rules::lexical::number::RANGE)
    );
}
