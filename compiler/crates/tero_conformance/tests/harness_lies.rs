use std::collections::BTreeMap;

use tero_base::{BuildMode, Code, Diagnostic, Pass, Span, VirtualProject};
use tero_conformance::{
    Outcome, Region, Shape, Suite, declarations, declares_main, fnv_hash, harvest_chapter,
    parse_metadata, region_at, shape_of,
};
use tero_driver::{Compilation, Phase, sources_for};
use tero_rules::RuleId;

const INVALID: &str =
    "```tero\n// Invalid: [types.nominal]\nfn f() -> Int {\n  return 1i;\n}\n```\n";
const VALID: &str = "```tero\n// Valid\nfn f() -> Int {\n  return 1i;\n}\n```\n";
const INVOICE_INVALID: &str =
    "```tero\n// Invalid: [types.nominal]\nfn f(invoice: Invoice) -> Int {\n  return 1i;\n}\n```\n";
const STATEMENT_VALID: &str = "```tero\n// Valid\nlet total = 1i;\n```\n";

fn suite(markdown: &str, actions: &[&str]) -> Suite {
    let chapter = harvest_chapter("99-test", markdown);
    let hash = chapter.examples[0].hash.clone();
    let metadata: String = actions
        .iter()
        .map(|action| format!("99-test#1 {hash} {action}\n"))
        .collect();
    let mut base = BTreeMap::new();
    base.insert("app/mod.tero".to_string(), "fn module() {}\n".to_string());
    base.insert(
        "billing/pricing/base.tero".to_string(),
        "type Price = {};\n".to_string(),
    );
    Suite {
        chapters: vec![chapter],
        base,
        fixtures: declarations("type Invoice = {\n  id: Int,\n};\n"),
        metadata: parse_metadata(&metadata).expect("metadata"),
        ..Suite::default()
    }
}

fn run(suite: &Suite, compiler: &dyn Fn(&VirtualProject, BuildMode) -> Compilation) -> Outcome {
    let chapter = &suite.chapters[0];
    suite.run_with(chapter, &chapter.examples[0], compiler)
}

fn compilation(
    project: &VirtualProject,
    mode: BuildMode,
    completed: Phase,
    diagnostics: impl FnOnce(&tero_base::SourceMap) -> Vec<Diagnostic>,
) -> Compilation {
    let sources = sources_for(project, mode);
    let diagnostics = diagnostics(&sources);
    Compilation {
        sources,
        diagnostics,
        core: None,
        completed,
    }
}

fn rule(id: &str) -> RuleId {
    RuleId::find(id).expect("rule")
}

fn at(sources: &tero_base::SourceMap, path: &str, start: u32) -> Span {
    Span::new(sources.find(path).expect(path).id, start, start + 1)
}

fn clean(project: &VirtualProject, mode: BuildMode) -> Compilation {
    compilation(project, mode, Phase::Checked, |_| Vec::new())
}

fn reports(
    id: &'static str,
    path: &'static str,
    offset: impl Fn(&VirtualProject) -> u32 + 'static,
) -> impl Fn(&VirtualProject, BuildMode) -> Compilation {
    move |project, mode| {
        let start = offset(project);
        compilation(project, mode, Phase::Parsed, |sources| {
            vec![Diagnostic::rule(
                rule(id),
                at(sources, path, start),
                "broken",
            )]
        })
    }
}

fn the_example_starts(path: &'static str) -> impl Fn(&VirtualProject) -> u32 {
    move |project| project.files[path].find("fn f").expect("example") as u32
}

#[test]
fn runtime_defect_cannot_pass_by_checking_or_reporting_the_rule() {
    let suite = suite(
        &INVALID.replace("types.nominal", "memory.defect.overflow"),
        &["runtime-defect f"],
    );
    for result in [
        run(&suite, &clean),
        run(
            &suite,
            &reports(
                "memory.defect.overflow",
                "app/example.tero",
                the_example_starts("app/example.tero"),
            ),
        ),
    ] {
        assert!(
            matches!(result, Outcome::Fail(reason) if reason.contains("expected runtime defect [memory.defect.overflow]"))
        );
    }
}

#[test]
fn a_wrapper_without_a_placeholder_is_refused() {
    let mut suite = suite(VALID, &[]);
    suite.wrappers.insert(
        "empty.tero".to_string(),
        "fn main() -> ExitCode {}\n".to_string(),
    );
    assert!(suite.validate().unwrap_err().contains("0 placeholders"));
}

#[test]
fn a_wrapper_with_two_placeholders_is_refused() {
    let mut suite = suite(VALID, &[]);
    suite.wrappers.insert(
        "twice.tero".to_string(),
        "{{example}}\n{{example}}\n".to_string(),
    );
    assert!(suite.validate().unwrap_err().contains("2 placeholders"));
}

#[test]
fn a_placeholder_inside_a_comment_or_a_string_is_refused() {
    for wrapper in ["// {{example}}\n", "let text = \"{{example}}\";\n"] {
        let mut suite = suite(VALID, &[]);
        suite
            .wrappers
            .insert("hidden.tero".to_string(), wrapper.to_string());
        assert!(
            suite
                .validate()
                .unwrap_err()
                .contains("comment or a string"),
            "{wrapper}"
        );
    }
}

#[test]
fn a_wrapper_cannot_drop_the_files_an_example_names() {
    let markdown = "```tero\n// Valid\n// In billing/pricing/other.tero:\ntype Other = {};\n```\n";
    let mut suite = suite(markdown, &["wrap body"]);
    suite.wrappers.insert(
        "body.tero".to_string(),
        "fn main() -> ExitCode {\n{{example}}}\n".to_string(),
    );
    let outcome = run(&suite, &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("exactly one segment")),
        "{outcome:?}"
    );
}

#[test]
fn a_missing_wrapper_file_is_a_failure_not_a_skip() {
    let suite = suite(STATEMENT_VALID, &["wrap nowhere"]);
    let outcome = run(&suite, &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("wrapper nowhere is missing")),
        "{outcome:?}"
    );
}

#[test]
fn an_example_cannot_overwrite_a_file_of_the_base_project() {
    let markdown = "```tero\n// Valid\n// In billing/pricing/base.tero:\ntype Other = {};\n```\n";
    let outcome = run(&suite(markdown, &[]), &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("would overwrite")),
        "{outcome:?}"
    );
}

#[test]
fn two_segments_cannot_share_a_path() {
    let markdown = "```tero\n// Valid\n// In app/one.tero:\ntype One = {};\n// In app/one.tero:\ntype Two = {};\n```\n";
    let outcome = run(&suite(markdown, &[]), &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("two segments")),
        "{outcome:?}"
    );
}

#[test]
fn a_companion_cannot_overwrite_a_file_of_the_base_project() {
    let mut suite = suite(VALID, &[]);
    let mut files = BTreeMap::new();
    files.insert(
        "billing/pricing/base.tero".to_string(),
        "type Price = {};\n".to_string(),
    );
    suite.companions.insert("99-test#1".to_string(), files);
    assert!(suite.validate().unwrap_err().contains("would overwrite"));
}

#[test]
fn a_companion_cannot_collide_with_an_example_file_at_placement() {
    let markdown = "```tero\n// Valid\n// In app/one.tero:\ntype One = {};\n```\n";
    let mut suite = suite(markdown, &[]);
    let mut files = BTreeMap::new();
    files.insert("app/one.tero".to_string(), "type Two = {};\n".to_string());
    suite.companions.insert("99-test#1".to_string(), files);
    let outcome = run(&suite, &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("would overwrite")),
        "{outcome:?}"
    );
}

#[test]
fn an_invalid_does_not_pass_on_a_diagnostic_in_a_fixture() {
    let suite = suite(INVOICE_INVALID, &[]);
    let compiler = reports("types.nominal", "app/fixtures.tero", |_| 0);
    let outcome = run(&suite, &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("outside the example")),
        "{outcome:?}"
    );
}

#[test]
fn an_invalid_does_not_pass_on_a_diagnostic_in_the_wrapper() {
    let mut suite = suite(INVALID, &["wrap body"]);
    suite.wrappers.insert(
        "body.tero".to_string(),
        "fn wrapper_only() -> Unit {}\n{{example}}".to_string(),
    );
    let compiler = reports("types.nominal", "app/example.tero", |_| 0);
    let outcome = run(&suite, &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("outside the example")),
        "{outcome:?}"
    );
}

#[test]
fn an_invalid_passes_on_the_expected_rule_inside_the_example() {
    let suite = suite(INVALID, &[]);
    let compiler = reports(
        "types.nominal",
        "app/example.tero",
        the_example_starts("app/example.tero"),
    );
    assert_eq!(run(&suite, &compiler), Outcome::Pass);
}

#[test]
fn an_invalid_passes_on_an_example_inside_a_wrapper() {
    let mut suite = suite(INVALID, &["wrap body"]);
    suite.wrappers.insert(
        "body.tero".to_string(),
        "fn wrapper_only() -> Unit {}\n{{example}}".to_string(),
    );
    let compiler = reports(
        "types.nominal",
        "app/example.tero",
        the_example_starts("app/example.tero"),
    );
    assert_eq!(run(&suite, &compiler), Outcome::Pass);
}

#[test]
fn an_invalid_with_one_unexpected_diagnostic_fails() {
    let suite = suite(INVALID, &[]);
    let compiler = |project: &VirtualProject, mode: BuildMode| {
        compilation(project, mode, Phase::Parsed, |sources| {
            let start = project.files["app/example.tero"].find("fn f").unwrap() as u32;
            let span = at(sources, "app/example.tero", start);
            vec![
                Diagnostic::rule(rule("types.nominal"), span, "expected"),
                Diagnostic::rule(rule("types.alias.none"), span, "unrelated"),
            ]
        })
    };
    let outcome = run(&suite, &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("expected [types.nominal], got")),
        "{outcome:?}"
    );
}

#[test]
fn an_invalid_that_ends_in_undecided_or_not_implemented_fails() {
    let suite = suite(INVALID, &[]);
    for code in [
        Code::Undecided(rule("types.nominal")),
        Code::NotImplemented(Pass::Parse),
    ] {
        let compiler = move |project: &VirtualProject, mode: BuildMode| {
            compilation(project, mode, Phase::Lexed, |sources| {
                let span = at(sources, "app/example.tero", 0);
                let mut diagnostic = Diagnostic::rule(rule("types.nominal"), span, "stand-in");
                diagnostic.code = code;
                vec![diagnostic]
            })
        };
        assert!(
            matches!(run(&suite, &compiler), Outcome::Fail(_)),
            "{code:?}"
        );
    }
}

#[test]
fn an_invalid_with_no_diagnostic_fails() {
    let outcome = run(&suite(INVALID, &[]), &clean);
    assert!(matches!(&outcome, Outcome::Fail(reason) if reason.contains("accepted")));
}

#[test]
fn a_valid_that_the_compiler_never_checked_does_not_pass() {
    let compiler = |project: &VirtualProject, mode: BuildMode| {
        compilation(project, mode, Phase::Parsed, |_| Vec::new())
    };
    let outcome = run(&suite(VALID, &[]), &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("was not checked")),
        "{outcome:?}"
    );
}

#[test]
fn a_valid_whose_file_never_reached_the_compiler_does_not_pass() {
    let compiler = |_: &VirtualProject, mode: BuildMode| {
        compilation(&VirtualProject::new(), mode, Phase::Checked, |_| Vec::new())
    };
    let outcome = run(&suite(VALID, &[]), &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("never saw")),
        "{outcome:?}"
    );
}

#[test]
fn a_valid_whose_text_the_compiler_changed_does_not_pass() {
    let compiler = |project: &VirtualProject, mode: BuildMode| {
        let mut changed = project.clone();
        changed.files.insert(
            "app/example.tero".to_string(),
            "fn other() -> Unit {}\n".to_string(),
        );
        compilation(&changed, mode, Phase::Checked, |_| Vec::new())
    };
    let outcome = run(&suite(VALID, &[]), &compiler);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.contains("other text")),
        "{outcome:?}"
    );
}

#[test]
fn a_valid_with_a_not_implemented_diagnostic_does_not_pass() {
    let compiler = |project: &VirtualProject, mode: BuildMode| {
        compilation(project, mode, Phase::Parsed, |sources| {
            vec![Diagnostic::not_implemented(
                Pass::Project,
                at(sources, "app/example.tero", 0),
            )]
        })
    };
    assert!(matches!(
        run(&suite(VALID, &[]), &compiler),
        Outcome::Fail(_)
    ));
}

#[test]
fn a_valid_passes_only_when_checked_and_clean() {
    assert_eq!(run(&suite(VALID, &[]), &clean), Outcome::Pass);
}

#[test]
fn an_unplaced_example_fails_with_its_reason_instead_of_being_skipped() {
    let outcome = run(&suite(STATEMENT_VALID, &[]), &clean);
    assert!(
        matches!(&outcome, Outcome::Fail(reason) if reason.starts_with("needs placement")),
        "{outcome:?}"
    );
}

#[test]
fn only_a_reviewed_entry_excludes_an_example() {
    let reason = "uses a machine; machines and their checks are M3 work";
    let excluded = suite(VALID, &[&format!("exclude M3 {reason}")]);
    assert_eq!(
        run(&excluded, &clean),
        Outcome::Excluded(format!("M3: {reason}"))
    );
    assert_eq!(run(&suite(VALID, &[]), &clean), Outcome::Pass);
}

#[test]
fn exclusions_without_a_milestone_or_a_reason_are_refused() {
    for line in [
        "99-test#1 00000000 exclude",
        "99-test#1 00000000 exclude M3",
        "99-test#1 00000000 exclude M3 later",
        "99-test#1 00000000 exclude M9 a reason that is long enough",
        "99-test#1 00000000 exclude soon a reason that is long enough",
        "99-test#1 00000000 skip uses a machine",
    ] {
        assert!(parse_metadata(line).is_err(), "{line}");
    }
}

#[test]
fn a_reference_error_must_name_existing_rules() {
    let unknown = "no.such.rule";
    for line in [
        "99-test#1 00000000 reference-error no rule is named".to_string(),
        format!("99-test#1 00000000 reference-error breaks [{unknown}]"),
    ] {
        assert!(parse_metadata(&line).is_err(), "{line}");
    }
    assert!(parse_metadata("99-test#1 00000000 reference-error breaks [types.nominal]").is_ok());
}

#[test]
fn an_exclusion_stands_alone_and_actions_do_not_repeat() {
    let reason = "uses a machine; machines and their checks are M3 work";
    let combined =
        format!("99-test#1 00000000 exclude M3 {reason}\n99-test#1 00000000 wrap body\n");
    assert!(parse_metadata(&combined).is_err());
    let twice = "99-test#1 00000000 wrap a\n99-test#1 00000000 wrap b\n";
    assert!(parse_metadata(twice).is_err());
}

#[test]
fn the_hash_covers_the_marker_and_the_placement_lines() {
    let hash = |markdown: &str| {
        harvest_chapter("99-test", markdown).examples[0]
            .hash
            .clone()
    };
    let valid = "```tero\n// Valid\ntype A = {};\n```\n";
    let invalid = "```tero\n// Invalid: [types.nominal]\ntype A = {};\n```\n";
    let placed = "```tero\n// Valid\n// In app/a.tero:\ntype A = {};\n```\n";
    let moved = "```tero\n// Valid\n// In app/b.tero:\ntype A = {};\n```\n";
    let hashes = [hash(valid), hash(invalid), hash(placed), hash(moved)];
    for (index, first) in hashes.iter().enumerate() {
        for second in &hashes[index + 1..] {
            assert_ne!(first, second);
        }
    }
    assert_eq!(hashes[0], fnv_hash("// Valid\ntype A = {};"));
}

#[test]
fn a_top_level_let_is_not_taken_for_a_declaration() {
    assert_eq!(shape_of("let total = 1i;\n"), Shape::TopLevelLet);
    assert_eq!(
        shape_of("type A = {};\n\nlet a = A {};\n"),
        Shape::TopLevelLet
    );
    assert_eq!(
        shape_of("let outcome = catch {\n  let x = 1i;\n  return x;\n};\n"),
        Shape::TopLevelLet
    );
    assert_eq!(shape_of("type A = {};\n"), Shape::Declarations);
    assert_eq!(
        shape_of("fn f() -> Int {\n  let x = 1i;\n  return x;\n}\n"),
        Shape::Declarations
    );
    assert_eq!(
        shape_of("return Notice {\n  a: 1i,\n};\n"),
        Shape::Statements
    );
    assert_eq!(shape_of("on A.B => stay;\n"), Shape::MachineItems);
    assert_eq!(shape_of("test \"a\" {\n}\n"), Shape::Tests);
}

#[test]
fn a_let_inside_a_string_or_a_comment_is_not_a_top_level_let() {
    assert_eq!(
        shape_of("fn f() -> String {\n  return `\nlet x = 1i;\n  `;\n}\n"),
        Shape::Declarations
    );
    assert_eq!(
        shape_of("// let x = 1i;\ntype A = {};\n"),
        Shape::Declarations
    );
}

#[test]
fn entry_point_detection_reads_declarations_not_text() {
    assert!(declares_main(
        "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n"
    ));
    assert!(declares_main(
        "fn   main  () -> ExitCode {\n  return ExitCode.Success;\n}\n"
    ));
    assert!(declares_main("needs Console\nfn main() -> ExitCode {\n}\n"));
    assert!(!declares_main("// fn main() -> ExitCode {}\n"));
    assert!(!declares_main("let text = \"fn main() -> ExitCode\";\n"));
    assert!(!declares_main("fn Machine.main() -> Unit {\n}\n"));
    assert!(!declares_main("fn main_menu() -> Unit {\n}\n"));
    assert!(!declares_main("fn helper() -> Unit {\n  main();\n}\n"));
    assert!(!declares_main(
        "let body = `\nfn main() -> ExitCode {\n`;\n"
    ));
}

#[test]
fn regions_tell_code_from_comments_and_strings() {
    let text = "a // b\n\"c\" d `e\nf` g";
    assert_eq!(region_at(text, 0), Region::Code);
    assert_eq!(region_at(text, 5), Region::Comment);
    assert_eq!(region_at(text, 8), Region::Text);
    assert_eq!(region_at(text, 12), Region::Code);
    assert_eq!(region_at(text, 16), Region::Text);
    assert_eq!(region_at(text, text.len() - 1), Region::Code);
}

#[test]
fn an_example_supplies_its_own_main_so_the_harness_adds_none() {
    let markdown =
        "```tero\n// Valid\nfn main() -> ExitCode {\n  return ExitCode.Success;\n}\n```\n";
    let suite = suite(markdown, &[]);
    let chapter = &suite.chapters[0];
    let placed = suite.place(chapter, &chapter.examples[0]).expect("placed");
    assert!(!placed.project.files.contains_key("app/entry.tero"));
    let other = self::suite(VALID, &[]);
    let chapter = &other.chapters[0];
    let placed = other.place(chapter, &chapter.examples[0]).expect("placed");
    assert!(placed.project.files.contains_key("app/entry.tero"));
}

#[test]
fn a_fixture_is_not_added_for_a_name_the_example_declares_or_imports() {
    let own = "```tero\n// Valid\ntype Invoice = {};\nfn f(invoice: Invoice) -> Unit {\n}\n```\n";
    let imported = "```tero\n// Valid\nfrom \"billing/invoices\" import { Invoice };\nfn f(invoice: Invoice) -> Unit {\n}\n```\n";
    for markdown in [own, imported] {
        let suite = suite(markdown, &[]);
        let chapter = &suite.chapters[0];
        let placed = suite.place(chapter, &chapter.examples[0]).expect("placed");
        assert!(
            !placed.project.files.contains_key("app/fixtures.tero"),
            "{markdown}"
        );
    }
}
