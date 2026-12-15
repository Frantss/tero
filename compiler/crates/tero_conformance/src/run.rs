use std::collections::BTreeMap;
use std::path::Path;

use tero_driver::{Compilation, Stop, compile};
use tero_rules::RuleId;

use crate::fixtures::{Declaration, Import, declarations, imports};
use crate::harvest::{ChapterHarvest, Example, Expectation, harvest_reference};
use crate::metadata::{Action, Entry, parse_equivalences, parse_metadata};
use crate::scan::{Region, region_at};

pub const PLACEHOLDER: &str = "{{example}}";
pub const ENTRY: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";
pub const ENTRY_PATH: &str = "app/entry.tero";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Excluded(String),
    Unmarked,
}

#[derive(Default)]
pub struct Suite {
    pub chapters: Vec<ChapterHarvest>,
    pub base: BTreeMap<String, String>,
    pub fixtures: Vec<Declaration>,
    pub fixture_imports: Vec<Import>,
    pub metadata: Vec<Entry>,
    pub equivalences: Vec<Vec<RuleId>>,
    pub wrappers: BTreeMap<String, String>,
    pub companions: BTreeMap<String, BTreeMap<String, String>>,
    pub owners: BTreeMap<String, String>,
}

pub type CompileFn<'a> =
    &'a dyn Fn(&tero_base::VirtualProject, tero_base::BuildMode) -> Compilation;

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

fn parse_owners(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            Some((fields.next()?.to_string(), fields.next()?.to_string()))
        })
        .collect()
}

pub fn is_build_file(path: &str) -> bool {
    path == "project.tero" || path.rsplit('/').next() == Some("mod.tero")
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
        let fixture_text = read(&conformance.join("fixtures.tero"))?;
        let owners = match conformance.parent() {
            Some(root) => parse_owners(&read(&root.join("rule-owners.txt"))?),
            None => BTreeMap::new(),
        };
        let suite = Suite {
            chapters,
            base,
            fixtures: declarations(&fixture_text),
            fixture_imports: imports(&fixture_text),
            metadata: parse_metadata(&read(&conformance.join("examples.txt"))?)?,
            equivalences: parse_equivalences(&read(&conformance.join("equivalent.txt"))?)?,
            wrappers,
            companions,
            owners,
        };
        suite.validate()?;
        Ok(suite)
    }

    pub fn validate(&self) -> Result<(), String> {
        for (name, text) in &self.wrappers {
            let count = text.matches(PLACEHOLDER).count();
            if count != 1 {
                return Err(format!(
                    "wrapper {name} has {count} placeholders; it needs exactly one"
                ));
            }
            let at = text.find(PLACEHOLDER).unwrap();
            if region_at(text, at) != Region::Code {
                return Err(format!(
                    "wrapper {name} puts its placeholder in a comment or a string"
                ));
            }
        }
        for (key, files) in &self.companions {
            for path in files.keys() {
                if self.base.contains_key(path) && !is_build_file(path) {
                    return Err(format!(
                        "companion {key} would overwrite {path} of the base project"
                    ));
                }
            }
        }
        Ok(())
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
        let unused_wrappers = self
            .wrappers
            .keys()
            .filter(|name| {
                !self.metadata.iter().any(|entry| {
                    matches!(&entry.action, Action::Wrap(wrapped) if format!("{wrapped}.tero") == **name)
                })
            })
            .map(|name| format!("wrapper {name}"));
        self.metadata
            .iter()
            .filter(|entry| {
                !self
                    .examples()
                    .any(|(_, example)| example.key == entry.key && example.hash == entry.hash)
            })
            .map(|entry| format!("{} {}", entry.key, entry.hash))
            .chain(unknown_companions)
            .chain(unused_wrappers)
            .collect()
    }

    pub fn actions(&self, key: &str) -> Vec<&Action> {
        self.metadata
            .iter()
            .filter(|entry| entry.key == key)
            .map(|entry| &entry.action)
            .collect()
    }

    pub fn base_project(&self) -> tero_base::VirtualProject {
        let mut files = self.base.clone();
        files.insert(ENTRY_PATH.to_string(), ENTRY.to_string());
        tero_base::VirtualProject { files }
    }

    pub fn owner_of(&self, expectation: &Expectation) -> String {
        match expectation {
            Expectation::Invalid(rule) => self
                .owners
                .get(rule.as_str())
                .cloned()
                .unwrap_or_else(|| "none".to_string()),
            _ => "valid".to_string(),
        }
    }

    pub(crate) fn runtime_entry(&self, key: &str) -> Option<&str> {
        self.metadata.iter().find_map(|entry| match &entry.action {
            Action::RuntimeDefect(name) if entry.key == key => Some(name.as_str()),
            _ => None,
        })
    }

    pub fn run(&self, chapter: &ChapterHarvest, example: &Example) -> Outcome {
        let stop = if self.runtime_entry(&example.key).is_some() {
            Stop::AfterLower
        } else {
            Stop::AfterCheck
        };
        self.run_with(chapter, example, &|project, mode| {
            compile(project, mode, stop)
        })
    }

    pub fn retain_chapters(&mut self, names: &[String]) -> Result<(), String> {
        for name in names {
            if !self.chapters.iter().any(|chapter| chapter.chapter == *name) {
                return Err(format!("no chapter {name}"));
            }
        }
        self.chapters
            .retain(|chapter| names.contains(&chapter.chapter));
        Ok(())
    }
}
