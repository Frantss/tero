use std::path::PathBuf;

use tero_base::{Code, FileKind};
use tero_rules::RuleId;

use super::lex_as;

#[derive(Debug)]
enum Expectation {
    Valid,
    Invalid(RuleId),
}

struct Example {
    key: String,
    expectation: Expectation,
    code: String,
}

const OTHER_PHASES: [&str; 5] = [
    "lexical.comma.",
    "lexical.end.",
    "lexical.interpolation.printable",
    "lexical.interpolation.not_printable",
    "lexical.interpolation.text",
];

fn lexer_decides(rule: RuleId) -> bool {
    let id = rule.as_str();
    id == "types.literal.int.fraction"
        || (id.starts_with("lexical.") && !OTHER_PHASES.iter().any(|prefix| id.starts_with(prefix)))
}

fn reference_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../spec/reference")
}

fn harvest(chapter: &str, text: &str) -> Vec<Example> {
    let lines: Vec<&str> = text.lines().collect();
    let mut examples = Vec::new();
    let mut ordinal = 0;
    let mut index = 0;
    while index < lines.len() {
        if lines[index].trim_end() != "```tero" {
            index += 1;
            continue;
        }
        let mut close = index + 1;
        while close < lines.len() && lines[close].trim_end() != "```" {
            close += 1;
        }
        ordinal += 1;
        let body = &lines[index + 1..close];
        let first = body.first().map_or("", |line| line.trim());
        let expectation = if first == "// Valid" {
            Some(Expectation::Valid)
        } else {
            first
                .strip_prefix("// Invalid: [")
                .and_then(|rest| RuleId::find(rest.trim_end_matches(']')))
                .map(Expectation::Invalid)
        };
        if let Some(expectation) = expectation {
            let mut code = String::new();
            for line in &body[1..] {
                code.push_str(line);
                code.push('\n');
            }
            examples.push(Example {
                key: format!("{chapter}#{ordinal}"),
                expectation,
                code,
            });
        }
        index = close + 1;
    }
    examples
}

fn chapters() -> Vec<(String, Vec<Example>)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(reference_folder())
        .expect("the reference folder exists")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let stem = path.file_stem()?.to_string_lossy().to_string();
            if !stem.as_bytes().first()?.is_ascii_digit() {
                return None;
            }
            let text = std::fs::read_to_string(&path).expect("a readable chapter");
            let examples = harvest(&stem, &text);
            Some((stem, examples))
        })
        .collect()
}

fn lexing_result(example: &Example) -> Result<(), String> {
    let (_, diagnostics) = lex_as(&example.code, FileKind::Source);
    let codes: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    match &example.expectation {
        Expectation::Valid if diagnostics.is_empty() => Ok(()),
        Expectation::Valid => Err(format!("rejected with {}", codes.join(", "))),
        Expectation::Invalid(rule) if lexer_decides(*rule) => {
            if !diagnostics.is_empty()
                && diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.code == Code::Rule(*rule))
            {
                Ok(())
            } else {
                Err(format!("expected {rule}, got [{}]", codes.join(", ")))
            }
        }
        Expectation::Invalid(rule) if diagnostics.is_empty() => {
            let _ = rule;
            Ok(())
        }
        Expectation::Invalid(rule) => Err(format!(
            "{rule} belongs to a later phase, yet lexing gave [{}]",
            codes.join(", ")
        )),
    }
}

#[test]
fn chapter_three_examples_have_the_expected_lexing_result() {
    let chapters = chapters();
    let (_, examples) = chapters
        .iter()
        .find(|(stem, _)| stem == "03-lexical-structure")
        .expect("chapter 3 exists");
    assert_eq!(examples.len(), 32);
    let failures: Vec<String> = examples
        .iter()
        .filter_map(|example| {
            lexing_result(example)
                .err()
                .map(|reason| format!("{}: {reason}", example.key))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let decided_here = examples
        .iter()
        .filter(|example| matches!(&example.expectation, Expectation::Invalid(rule) if lexer_decides(*rule)))
        .count();
    assert_eq!(decided_here, 15, "lexer-decided examples");
}

#[test]
fn every_example_of_the_reference_has_the_expected_lexing_result() {
    let failures: Vec<String> = chapters()
        .iter()
        .flat_map(|(_, examples)| examples.iter())
        .filter_map(|example| {
            lexing_result(example)
                .err()
                .map(|reason| format!("{}: {reason}", example.key))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
