use std::collections::BTreeSet;

use tero_base::{BuildMode, VirtualProject};

use crate::fixtures::{module_keys, select};
use crate::harvest::{ChapterHarvest, Example, Expectation, Shape};
use crate::metadata::Action;
use crate::run::{ENTRY, ENTRY_PATH, PLACEHOLDER, Suite, is_build_file};
use crate::scan::declares_main;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExampleRegion {
    pub path: String,
    pub start: usize,
    pub end: usize,
}

pub struct Placed {
    pub project: VirtualProject,
    pub regions: Vec<ExampleRegion>,
    pub mode: BuildMode,
}

enum Piece {
    Fixed(String),
    Example(String),
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

impl Suite {
    pub fn place(&self, chapter: &ChapterHarvest, example: &Example) -> Result<Placed, String> {
        let actions = self.actions(&example.key);
        let place_path = actions.iter().find_map(|action| match action {
            Action::Place(path) => Some(path.clone()),
            _ => None,
        });
        let wrapper = actions.iter().find_map(|action| match action {
            Action::Wrap(name) => Some(name.clone()),
            _ => None,
        });
        let no_main = actions
            .iter()
            .any(|action| matches!(action, Action::NoMain));
        let explicit = place_path.is_some() || wrapper.is_some();
        let lexical_invalid = matches!(example.expectation, Expectation::Invalid(rule) if rule.as_str().starts_with("lexical."));
        if !explicit && !lexical_invalid {
            match example.shape {
                Shape::Declarations | Shape::Tests => {}
                Shape::TopLevelLet => {
                    return Err(
                        "needs placement: a top-level let is a constant or a statement; say which"
                            .to_string(),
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
        let mode = if example.shape == Shape::Tests {
            BuildMode::Tests { integration: true }
        } else {
            BuildMode::Program
        };
        let default_path = if example.shape == Shape::Tests {
            "app/example_test.tero"
        } else {
            "app/example.tero"
        };
        let mut file_pieces: Vec<(String, Vec<Piece>)> = Vec::new();
        if explicit {
            let [(None, code)] = &example.segments[..] else {
                return Err(
                    "harness: place and wrap need exactly one segment without a `// In` line"
                        .to_string(),
                );
            };
            let path = place_path.unwrap_or_else(|| default_path.to_string());
            let pieces = match &wrapper {
                Some(name) => {
                    let text = self
                        .wrappers
                        .get(&format!("{name}.tero"))
                        .ok_or_else(|| format!("harness: wrapper {name} is missing"))?;
                    let (before, after) = text
                        .split_once(PLACEHOLDER)
                        .ok_or_else(|| format!("harness: wrapper {name} has no placeholder"))?;
                    vec![
                        Piece::Fixed(before.to_string()),
                        Piece::Example(code.clone()),
                        Piece::Fixed(after.to_string()),
                    ]
                }
                None => vec![Piece::Example(code.clone())],
            };
            file_pieces.push((path, pieces));
        } else {
            for (path, code) in &example.segments {
                let path = path.clone().unwrap_or_else(|| default_path.to_string());
                file_pieces.push((path, vec![Piece::Example(code.clone())]));
            }
        }
        for action in &actions {
            if let Action::Import { module, names } = action
                && let Some((_, pieces)) = file_pieces.first_mut()
            {
                pieces.insert(
                    0,
                    Piece::Fixed(format!(
                        "from \"{module}\" import {{ {} }};\n",
                        names.join(", ")
                    )),
                );
            }
        }
        let mut files = self.base.clone();
        if let Some(companion) = self.companions.get(&example.key) {
            for (path, text) in companion {
                if files.contains_key(path) && !is_build_file(path) {
                    return Err(format!("harness: companion would overwrite {path}"));
                }
                files.insert(path.clone(), text.clone());
            }
        }
        let companion_paths: BTreeSet<String> = self
            .companions
            .get(&example.key)
            .map(|companion| companion.keys().cloned().collect())
            .unwrap_or_default();
        let mut regions = Vec::new();
        let mut example_paths = BTreeSet::new();
        for (path, pieces) in &file_pieces {
            if !example_paths.insert(path.clone()) {
                return Err(format!("harness: two segments use {path}"));
            }
            if !is_build_file(path) && files.contains_key(path) {
                return Err(format!("harness: {path} would overwrite another file"));
            }
            if is_build_file(path) && companion_paths.contains(path) {
                return Err(format!(
                    "harness: {path} is replaced by the companion and the example"
                ));
            }
            let mut text = String::new();
            for piece in pieces {
                match piece {
                    Piece::Fixed(fixed) => text.push_str(fixed),
                    Piece::Example(code) => {
                        let start = text.len();
                        text.push_str(code);
                        regions.push(ExampleRegion {
                            path: path.clone(),
                            start,
                            end: text.len(),
                        });
                    }
                }
            }
            files.insert(path.clone(), text);
        }
        let first_path = file_pieces
            .first()
            .map(|(path, _)| path.clone())
            .unwrap_or_else(|| default_path.to_string());
        if !is_build_file(&first_path) {
            let folder = folder_of(&first_path).to_string();
            let scanned: String = file_pieces
                .iter()
                .map(|(path, _)| files[path].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let in_module: BTreeSet<String> = files
                .iter()
                .filter(|(path, _)| {
                    folder_of(path) == folder
                        && !example_paths.contains(*path)
                        && !is_build_file(path)
                })
                .flat_map(|(_, text)| module_keys(text))
                .collect();
            let selection = select(
                &scanned,
                &[&chapter.context, &self.fixtures],
                &self.fixture_imports,
                &in_module,
            );
            if !selection.declarations.is_empty() {
                let fixtures_path = if folder.is_empty() {
                    "fixtures.tero".to_string()
                } else {
                    format!("{folder}/fixtures.tero")
                };
                if files.contains_key(&fixtures_path) {
                    return Err(format!(
                        "harness: {fixtures_path} would overwrite another file"
                    ));
                }
                let mut text = String::new();
                for import in &selection.imports {
                    text.push_str(&format!(
                        "from \"{}\" import {{ {} }};\n",
                        import.module, import.name
                    ));
                }
                if !selection.imports.is_empty() {
                    text.push('\n');
                }
                for declaration in &selection.declarations {
                    text.push_str(&declaration.text);
                    text.push('\n');
                }
                files.insert(fixtures_path, text);
            }
        }
        let has_main = files
            .iter()
            .filter(|(path, _)| !is_build_file(path))
            .any(|(_, text)| declares_main(text));
        let runtime_entry = self.runtime_entry(&example.key);
        if let Some(name) = runtime_entry
            && (no_main
                || has_main
                || !matches!(example.expectation, Expectation::Invalid(_))
                || !crate::declarations(&example.code)
                    .iter()
                    .any(|decl| decl.key == name))
        {
            return Err(format!(
                "runtime-defect needs an Invalid example declaring {name} and a generated main"
            ));
        }
        if !no_main && !has_main {
            if files.contains_key(ENTRY_PATH) {
                return Err(format!(
                    "harness: {ENTRY_PATH} would overwrite another file"
                ));
            }
            let entry = match runtime_entry {
                Some(name) => format!(
                    "fn main() -> ExitCode {{\n  let _ = {name}();\n  return ExitCode.Success;\n}}\n"
                ),
                None => ENTRY.to_string(),
            };
            files.insert(ENTRY_PATH.to_string(), entry);
        }
        Ok(Placed {
            project: VirtualProject { files },
            regions,
            mode,
        })
    }
}
