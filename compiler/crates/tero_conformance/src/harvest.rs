use std::path::Path;

use tero_rules::RuleId;

use crate::fixtures::{Declaration, declarations};
use crate::fnv_hash;
use crate::scan::top_level_heads;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expectation {
    Valid,
    Invalid(RuleId),
    InvalidUnknownRule(String),
    Unmarked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Declarations,
    TopLevelLet,
    Tests,
    Statements,
    MachineItems,
}

#[derive(Clone, Debug)]
pub struct Example {
    pub key: String,
    pub chapter: String,
    pub line: usize,
    pub hash: String,
    pub expectation: Expectation,
    pub shape: Shape,
    pub segments: Vec<(Option<String>, String)>,
    pub code: String,
}

const CONTEXT_PHRASES: &[&str] = &["assume these declarations", "use these declarations"];

pub struct ChapterHarvest {
    pub chapter: String,
    pub examples: Vec<Example>,
    pub context: Vec<Declaration>,
    pub rules: Vec<String>,
}

pub fn harvest_reference(reference: &Path) -> Result<Vec<ChapterHarvest>, String> {
    let mut paths: Vec<_> = std::fs::read_dir(reference)
        .map_err(|error| format!("{}: {error}", reference.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())?;
    paths.sort();
    let mut chapters = Vec::new();
    for path in paths {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        if !stem.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        chapters.push(harvest_chapter(&stem, &text));
    }
    Ok(chapters)
}

pub fn harvest_chapter(chapter: &str, text: &str) -> ChapterHarvest {
    let lines: Vec<&str> = text.lines().collect();
    let mut examples = Vec::new();
    let mut context = Vec::new();
    let mut index = 0;
    let mut ordinal = 0;
    while index < lines.len() {
        if lines[index].trim_end() != "```tero" {
            index += 1;
            continue;
        }
        let open = index;
        let mut close = open + 1;
        while close < lines.len() && lines[close].trim_end() != "```" {
            close += 1;
        }
        ordinal += 1;
        let body = &lines[open + 1..close.min(lines.len())];
        let is_context = lines[open.saturating_sub(3)..open]
            .iter()
            .any(|line| CONTEXT_PHRASES.iter().any(|phrase| line.contains(phrase)));
        let example = example_from(chapter, ordinal, open + 1, body);
        if is_context && example.expectation == Expectation::Unmarked {
            context.extend(declarations(&example.code));
        }
        examples.push(example);
        index = close + 1;
    }
    ChapterHarvest {
        chapter: chapter.to_string(),
        examples,
        context,
        rules: rules_defined_in(&lines),
    }
}

fn rules_defined_in(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| {
            let rest = line.strip_prefix('[')?;
            let (id, tail) = rest.split_once("] **")?;
            let valid = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
            (valid && tail.starts_with(|c: char| c.is_ascii_uppercase())).then(|| id.to_string())
        })
        .collect()
}

fn example_from(chapter: &str, ordinal: usize, line: usize, body: &[&str]) -> Example {
    let mut expectation = Expectation::Unmarked;
    let mut start = 0;
    if let Some(first) = body.first() {
        if first.trim() == "// Valid" {
            expectation = Expectation::Valid;
            start = 1;
        } else if let Some(rest) = first.trim().strip_prefix("// Invalid: [") {
            let id = rest.trim_end_matches(']');
            expectation = match RuleId::find(id) {
                Some(rule) => Expectation::Invalid(rule),
                None => Expectation::InvalidUnknownRule(id.to_string()),
            };
            start = 1;
        }
    }
    let mut segments: Vec<(Option<String>, String)> = Vec::new();
    let mut current_path = None;
    let mut current = String::new();
    for line in &body[start..] {
        if let Some(path) = line
            .trim()
            .strip_prefix("// In ")
            .and_then(|rest| rest.strip_suffix(':'))
        {
            if !current.trim().is_empty() || current_path.is_some() {
                segments.push((current_path.take(), std::mem::take(&mut current)));
            }
            current_path = Some(placement(path));
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    segments.push((current_path, current));
    let code: String = segments.iter().map(|(_, text)| text.as_str()).collect();
    Example {
        key: format!("{chapter}#{ordinal}"),
        chapter: chapter.to_string(),
        line,
        hash: fnv_hash(&body.join("\n")),
        shape: shape_of(&code),
        expectation,
        segments,
        code,
    }
}

fn placement(hint: &str) -> String {
    let hint = hint.trim();
    let folder = hint.strip_prefix("module ").unwrap_or(hint);
    if folder.ends_with(".tero") {
        folder.to_string()
    } else {
        format!("{folder}/example.tero")
    }
}

const DECLARATION_STARTS: &[&str] = &[
    "from ", "type ", "opaque ", "fn ", "needs ", "fails ", "effect ", "handler ", "machine ",
];
const MACHINE_STARTS: &[&str] = &[
    "state ",
    "start state ",
    "final state ",
    "on ",
    "after ",
    "work ",
    "initial ",
];
const TEST_STARTS: &[&str] = &["test ", "integration test ", "suite "];

pub fn shape_of(code: &str) -> Shape {
    let heads = top_level_heads(code);
    let starts_with =
        |head: &&str, starts: &[&str]| starts.iter().any(|start| head.starts_with(start));
    if heads.iter().any(|head| starts_with(head, TEST_STARTS)) {
        Shape::Tests
    } else if heads.iter().any(|head| head.starts_with("let ")) {
        Shape::TopLevelLet
    } else if heads
        .iter()
        .all(|head| starts_with(head, DECLARATION_STARTS))
    {
        Shape::Declarations
    } else if heads.iter().any(|head| starts_with(head, MACHINE_STARTS)) {
        Shape::MachineItems
    } else {
        Shape::Statements
    }
}
