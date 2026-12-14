use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use tero_base::{Code, VirtualProject};
use tero_driver::{Stop, compile};

use crate::fixtures::{Declaration, declarations, select};
use crate::harvest::{ChapterHarvest, Example, Expectation, Shape, harvest_reference};
use crate::overrides::{Action, Override, parse_overrides};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Skip(String),
    Unmarked,
}

pub struct Suite {
    pub chapters: Vec<ChapterHarvest>,
    pub base: BTreeMap<String, String>,
    pub fixtures: Vec<Declaration>,
    pub overrides: Vec<Override>,
    pub wrappers: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct ChapterReport {
    pub chapter: String,
    pub valid: usize,
    pub invalid: usize,
    pub unmarked: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

fn read_tree(
    root: &Path,
    folder: &Path,
    into: &mut BTreeMap<String, String>,
) -> Result<(), String> {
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

impl Suite {
    pub fn load(reference: &Path, conformance: &Path) -> Result<Suite, String> {
        let chapters = harvest_reference(reference)?;
        let mut base = BTreeMap::new();
        let project = conformance.join("project");
        read_tree(&project, &project, &mut base)?;
        let fixtures_text = std::fs::read_to_string(conformance.join("fixtures.tero"))
            .map_err(|error| format!("fixtures.tero: {error}"))?;
        let overrides_text = std::fs::read_to_string(conformance.join("overrides.txt"))
            .map_err(|error| format!("overrides.txt: {error}"))?;
        let mut wrappers = BTreeMap::new();
        let wrapper_folder = conformance.join("wrappers");
        read_tree(&wrapper_folder, &wrapper_folder, &mut wrappers)?;
        Ok(Suite {
            chapters,
            base,
            fixtures: declarations(&fixtures_text),
            overrides: parse_overrides(&overrides_text)?,
            wrappers,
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

    pub fn stale_overrides(&self) -> Vec<String> {
        self.overrides
            .iter()
            .filter(|entry| {
                !self
                    .examples()
                    .any(|(_, example)| example.key == entry.key && example.hash == entry.hash)
            })
            .map(|entry| format!("{} {}", entry.key, entry.hash))
            .collect()
    }

    pub fn project_for(
        &self,
        chapter: &ChapterHarvest,
        example: &Example,
    ) -> Result<VirtualProject, String> {
        let segments = match self.overrides.iter().find(|entry| entry.key == example.key) {
            Some(Override {
                action: Action::Skip(reason),
                ..
            }) => return Err(reason.clone()),
            Some(Override {
                action: Action::Wrap(name),
                ..
            }) => {
                let wrapper = self
                    .wrappers
                    .get(&format!("{name}.tero"))
                    .ok_or_else(|| format!("wrapper {name} is missing"))?;
                vec![(None, wrapper.replace("{{example}}", &example.code))]
            }
            None => match example.shape {
                Shape::Declarations | Shape::Tests => example.segments.clone(),
                Shape::Statements => return Err("statements need a wrapper".to_string()),
                Shape::MachineItems => return Err("machine items need a wrapper".to_string()),
            },
        };
        let default_path = if example.shape == Shape::Tests {
            "app/example_test.tero"
        } else {
            "app/example.tero"
        };
        let mut files = self.base.clone();
        let mut first_path = None;
        for (path, text) in segments {
            let path = path.unwrap_or_else(|| default_path.to_string());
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
        if !example.code.contains("fn main(") {
            files.insert(
                "app/entry.tero".to_string(),
                "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n".to_string(),
            );
        }
        Ok(VirtualProject { files })
    }

    pub fn run(&self, chapter: &ChapterHarvest, example: &Example) -> Outcome {
        let expected = match &example.expectation {
            Expectation::Unmarked => return Outcome::Unmarked,
            Expectation::InvalidUnknownRule(id) => {
                return Outcome::Fail(format!("the example cites [{id}], which the index lacks"));
            }
            expected => expected.clone(),
        };
        let project = match self.project_for(chapter, example) {
            Ok(project) => project,
            Err(reason) => return Outcome::Skip(reason),
        };
        let compilation = compile(&project, Stop::AfterCheck);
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
                let only_rule = compilation
                    .diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.code == Code::Rule(rule));
                if !compilation.diagnostics.is_empty() && only_rule {
                    Outcome::Pass
                } else if codes.is_empty() {
                    Outcome::Fail(format!("accepted, expected {rule}"))
                } else {
                    Outcome::Fail(format!("expected {rule}, got {}", summary()))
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
                    Outcome::Skip(_) => report.skipped += 1,
                    Outcome::Unmarked => {}
                }
                outcomes.push((example.key.clone(), outcome));
            }
            reports.push(report);
        }
        (reports, outcomes)
    }
}

pub fn render_report(reports: &[ChapterReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Chapter | Valid | Invalid | Unmarked | Pass | Fail | Skip |"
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
            report.skipped
        );
        total.valid += report.valid;
        total.invalid += report.invalid;
        total.unmarked += report.unmarked;
        total.passed += report.passed;
        total.failed += report.failed;
        total.skipped += report.skipped;
    }
    let _ = writeln!(
        out,
        "| total | {} | {} | {} | {} | {} | {} |",
        total.valid, total.invalid, total.unmarked, total.passed, total.failed, total.skipped
    );
    out
}
