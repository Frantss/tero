use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use tero_base::{BuildMode, Code, Diagnostic, VirtualProject};
use tero_driver::{Compilation, Stop, compile};
use tero_rules::RuleId;

use crate::fixtures::{Declaration, declarations, select};
use crate::harvest::{ChapterHarvest, Example, Expectation, Shape, harvest_reference};
use crate::metadata::{Action, Entry, parse_equivalences, parse_metadata};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Excluded(String),
    Unmarked,
}

pub struct Suite {
    pub chapters: Vec<ChapterHarvest>,
    pub base: BTreeMap<String, String>,
    pub fixtures: Vec<Declaration>,
    pub metadata: Vec<Entry>,
    pub equivalences: Vec<Vec<RuleId>>,
    pub wrappers: BTreeMap<String, String>,
    pub companions: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default)]
pub struct ChapterReport {
    pub chapter: String,
    pub valid: usize,
    pub invalid: usize,
    pub unmarked: usize,
    pub passed: usize,
    pub failed: usize,
    pub excluded: usize,
}

pub struct Placed {
    pub project: VirtualProject,
    pub example_paths: BTreeSet<String>,
}

fn read_tree(
    root: &Path,
    folder: &Path,
    into: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    if !folder.exists() {
        return Ok(());
    }
    let entries =
        std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            read_tree(root, &path, into)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "tero")
        {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            into.insert(relative, text);
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn declares_main(code: &str) -> bool {
    code.lines().any(|line| {
        line.strip_prefix("fn main")
            .is_some_and(|rest| rest.trim_start().starts_with('('))
    })
}

impl Suite {
    pub fn load(reference: &Path, conformance: &Path) -> Result<Suite, String> {
        let chapters = harvest_reference(reference)?;
        let mut base = BTreeMap::new();
        let project = conformance.join("project");
        read_tree(&project, &project, &mut base)?;
        let mut wrappers = BTreeMap::new();
        let wrapper_folder = conformance.join("wrappers");
        read_tree(&wrapper_folder, &wrapper_folder, &mut wrappers)?;
        for (name, text) in &wrappers {
            let count = text.matches("{{example}}").count();
            if count != 1 {
                return Err(format!(
                    "wrapper {name} has {count} placeholders; it needs exactly one"
                ));
            }
        }
        let mut companions = BTreeMap::new();
        let companion_folder = conformance.join("companions");
        if companion_folder.exists() {
            for entry in std::fs::read_dir(&companion_folder).map_err(|error| error.to_string())? {
                let path = entry.map_err(|error| error.to_string())?.path();
                let name = path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .replacen('_', "#", 1);
                let mut files = BTreeMap::new();
                read_tree(&path, &path, &mut files)?;
                companions.insert(name, files);
            }
        }
        Ok(Suite {
            chapters,
            base,
            fixtures: declarations(&read(&conformance.join("fixtures.tero"))?),
            metadata: parse_metadata(&read(&conformance.join("examples.txt"))?)?,
            equivalences: parse_equivalences(&read(&conformance.join("equivalent.txt"))?)?,
            wrappers,
            companions,
        })
    }

    pub fn examples(&self) -> impl Iterator<Item = (&ChapterHarvest, &Example)> {
        self.chapters.iter().flat_map(|chapter| {
            chapter
                .examples
                .iter()
                .map(move |example| (chapter, example))
        })
    }

    pub fn stale_metadata(&self) -> Vec<String> {
        let unknown_companions = self
            .companions
            .keys()
            .filter(|key| !self.examples().any(|(_, example)| &example.key == *key))
            .map(|key| format!("companion {key}"));
        self.metadata
            .iter()
            .filter(|entry| {
                !self
                    .examples()
                    .any(|(_, example)| example.key == entry.key && example.hash == entry.hash)
            })
            .map(|entry| format!("{} {}", entry.key, entry.hash))
            .chain(unknown_companions)
            .collect()
    }

    fn actions(&self, key: &str) -> Vec<&Action> {
        self.metadata
            .iter()
            .filter(|entry| entry.key == key)
            .map(|entry| &entry.action)
            .collect()
    }

    pub fn base_project(&self) -> VirtualProject {
        let mut files = self.base.clone();
        files.insert("app/entry.tero".to_string(), ENTRY.to_string());
        VirtualProject { files }
    }

    pub fn place(&self, chapter: &ChapterHarvest, example: &Example) -> Result<Placed, String> {
        let actions = self.actions(&example.key);
        let lexical_invalid = matches!(example.expectation, Expectation::Invalid(rule) if rule.as_str().starts_with("lexical."));
        let mut segments = example.segments.clone();
        let mut placed = false;
        for action in &actions {
            match action {
                Action::Place(path) => {
                    segments = vec![(Some(path.clone()), example.code.clone())];
                    placed = true;
                }
                Action::Wrap(name) => {
                    let wrapper = self
                        .wrappers
                        .get(&format!("{name}.tero"))
                        .ok_or_else(|| format!("harness: wrapper {name} is missing"))?;
                    segments = vec![(None, wrapper.replace("{{example}}", &example.code))];
                    placed = true;
                }
                _ => {}
            }
        }
        if !placed && !lexical_invalid {
            match example.shape {
                Shape::Declarations | Shape::Tests => {}
                Shape::TopLevelLet => {
                    return Err(
                        "needs placement: top-level let is a constant or a statement".to_string(),
                    );
                }
                Shape::Statements => {
                    return Err("needs placement: statements need a wrapper".to_string());
                }
                Shape::MachineItems => {
                    return Err("needs placement: machine items need a wrapper".to_string());
                }
            }
        }
        for action in &actions {
            if let Action::Import { module, names } = action
                && let Some((_, text)) = segments.first_mut()
            {
                *text = format!(
                    "from \"{module}\" import {{ {} }};\n{text}",
                    names.join(", ")
                );
            }
        }
        let default_path = if example.shape == Shape::Tests {
            "app/example_test.tero"
        } else {
            "app/example.tero"
        };
        let mut files = self.base.clone();
        if let Some(companion) = self.companions.get(&example.key) {
            for (path, text) in companion {
                files.insert(path.clone(), text.clone());
            }
        }
        let mut example_paths = BTreeSet::new();
        let mut first_path = None;
        for (path, text) in segments {
            let path = path.unwrap_or_else(|| default_path.to_string());
            let build_file = path == "project.tero" || path.ends_with("mod.tero");
            if !build_file && files.contains_key(&path) {
                return Err(format!("harness: {path} would overwrite another file"));
            }
            if !example_paths.insert(path.clone()) {
                return Err(format!("harness: two segments use {path}"));
            }
            first_path.get_or_insert_with(|| path.clone());
            files.insert(path, text);
        }
        let first_path = first_path.unwrap_or_else(|| default_path.to_string());
        let is_build_file = first_path == "project.tero" || first_path.ends_with("mod.tero");
        if !is_build_file {
            let chosen = select(&example.code, &[&chapter.context, &self.fixtures]);
            if !chosen.is_empty() {
                let folder = first_path
                    .rsplit_once('/')
                    .map(|(folder, _)| folder)
                    .unwrap_or("app");
                let text: String = chosen
                    .iter()
                    .map(|declaration| format!("{}\n", declaration.text))
                    .collect();
                files.insert(format!("{folder}/fixtures.tero"), text);
            }
        }
        let no_main = actions
            .iter()
            .any(|action| matches!(action, Action::NoMain));
        if !no_main && !declares_main(&example.code) {
            files.insert("app/entry.tero".to_string(), ENTRY.to_string());
        }
        Ok(Placed {
            project: VirtualProject { files },
            example_paths,
        })
    }

    fn accepts(&self, expected: RuleId, diagnostic: &Diagnostic) -> bool {
        match diagnostic.code {
            Code::Rule(rule) => {
                rule == expected
                    || self
                        .equivalences
                        .iter()
                        .any(|class| class.contains(&expected) && class.contains(&rule))
            }
            _ => false,
        }
    }

    pub fn run(&self, chapter: &ChapterHarvest, example: &Example) -> Outcome {
        for action in self.actions(&example.key) {
            match action {
                Action::Exclude { milestone, reason } => {
                    return Outcome::Excluded(format!("{milestone}: {reason}"));
                }
                Action::ReferenceError(reason) => {
                    return Outcome::Excluded(format!("Reference error: {reason}"));
                }
                _ => {}
            }
        }
        let expected = match &example.expectation {
            Expectation::Unmarked => return Outcome::Unmarked,
            Expectation::InvalidUnknownRule(id) => {
                return Outcome::Fail(format!("the example cites [{id}], which the index lacks"));
            }
            expected => expected.clone(),
        };
        let placed = match self.place(chapter, example) {
            Ok(placed) => placed,
            Err(reason) => return Outcome::Fail(reason),
        };
        let mode = if example.shape == Shape::Tests {
            BuildMode::Tests { integration: true }
        } else {
            BuildMode::Program
        };
        let compilation = compile(&placed.project, mode, Stop::AfterCheck);
        self.judge(&expected, &placed, &compilation)
    }

    fn judge(&self, expected: &Expectation, placed: &Placed, compilation: &Compilation) -> Outcome {
        let codes: BTreeSet<String> = compilation
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect();
        let summary = || codes.iter().cloned().collect::<Vec<_>>().join(", ");
        match expected {
            Expectation::Valid if codes.is_empty() => Outcome::Pass,
            Expectation::Valid => Outcome::Fail(format!("rejected with {}", summary())),
            Expectation::Invalid(rule) => {
                if compilation.diagnostics.is_empty() {
                    return Outcome::Fail(format!("accepted, expected {rule}"));
                }
                let all_expected = compilation
                    .diagnostics
                    .iter()
                    .all(|diagnostic| self.accepts(*rule, diagnostic));
                if !all_expected {
                    return Outcome::Fail(format!("expected {rule}, got {}", summary()));
                }
                let in_example = compilation.diagnostics.iter().any(|diagnostic| {
                    let file = compilation.sources.get(diagnostic.span.file);
                    placed.example_paths.contains(&file.path) || diagnostic.span.file.0 == 0
                });
                if in_example {
                    Outcome::Pass
                } else {
                    Outcome::Fail(format!("{rule} was reported outside the example"))
                }
            }
            _ => unreachable!(),
        }
    }

    pub fn report(&self) -> (Vec<ChapterReport>, Vec<(String, Outcome)>) {
        let mut reports = Vec::new();
        let mut outcomes = Vec::new();
        for chapter in &self.chapters {
            let mut report = ChapterReport {
                chapter: chapter.chapter.clone(),
                ..ChapterReport::default()
            };
            for example in &chapter.examples {
                match example.expectation {
                    Expectation::Valid => report.valid += 1,
                    Expectation::Invalid(_) | Expectation::InvalidUnknownRule(_) => {
                        report.invalid += 1
                    }
                    Expectation::Unmarked => report.unmarked += 1,
                }
                let outcome = self.run(chapter, example);
                match outcome {
                    Outcome::Pass => report.passed += 1,
                    Outcome::Fail(_) => report.failed += 1,
                    Outcome::Excluded(_) => report.excluded += 1,
                    Outcome::Unmarked => {}
                }
                outcomes.push((example.key.clone(), outcome));
            }
            reports.push(report);
        }
        (reports, outcomes)
    }
}

const ENTRY: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";

pub fn render_report(reports: &[ChapterReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Chapter | Valid | Invalid | Unmarked | Pass | Fail | Excluded |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|");
    let mut total = ChapterReport::default();
    for report in reports {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            report.chapter,
            report.valid,
            report.invalid,
            report.unmarked,
            report.passed,
            report.failed,
            report.excluded
        );
        total.valid += report.valid;
        total.invalid += report.invalid;
        total.unmarked += report.unmarked;
        total.passed += report.passed;
        total.failed += report.failed;
        total.excluded += report.excluded;
    }
    let _ = writeln!(
        out,
        "| total | {} | {} | {} | {} | {} | {} |",
        total.valid, total.invalid, total.unmarked, total.passed, total.failed, total.excluded
    );
    out
}
