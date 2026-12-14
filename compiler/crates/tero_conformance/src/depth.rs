use std::collections::BTreeMap;
use std::fmt::Write;

use tero_base::{BuildMode, Roots};
use tero_driver::{Phase, Stop, compile_rooted};
use wasmparser::{Validator, WasmFeatures};

use crate::harvest::{ChapterHarvest, Example, Expectation};
use crate::run::{Outcome, Suite};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Depth {
    pub checks: bool,
    pub lowers: bool,
    pub validates: bool,
    pub own_code: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DepthRow {
    pub name: String,
    pub valid: usize,
    pub passed: usize,
    pub checks: usize,
    pub lowers: usize,
    pub validates: usize,
    pub own_code: usize,
}

pub fn wasm_features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

impl Suite {
    pub fn depth_of(&self, chapter: &ChapterHarvest, example: &Example) -> Depth {
        let Ok(placed) = self.place(chapter, example) else {
            return Depth::default();
        };
        let stop = match placed.mode {
            BuildMode::Program => Stop::AfterLower,
            BuildMode::Tests { .. } => Stop::AfterCheck,
        };
        let compilation = compile_rooted(&placed.project, placed.mode, stop, Roots::Every);
        let checks = compilation.completed >= Phase::Checked;
        let Some(core) = compilation.core.as_ref().filter(|_| {
            compilation.completed == Phase::Lowered && compilation.diagnostics.is_empty()
        }) else {
            return Depth {
                checks,
                ..Depth::default()
            };
        };
        let own_code = core.functions.iter().any(|function| {
            let path = compilation.sources.get(function.span.file).path.as_str();
            placed.regions.iter().any(|region| region.path == path)
        });
        let validates = tero_wasm::emit(core, &compilation.sources)
            .ok()
            .is_some_and(|bytes| {
                Validator::new_with_features(wasm_features())
                    .validate_all(&bytes)
                    .is_ok()
            });
        Depth {
            checks,
            lowers: true,
            validates,
            own_code: validates && own_code,
        }
    }

    pub fn chapter_owner(&self, chapter: &ChapterHarvest) -> String {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for rule in &chapter.rules {
            if let Some(owner) = self.owners.get(rule) {
                *counts.entry(owner.as_str()).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map_or_else(|| "none".to_string(), |(owner, _)| owner.to_string())
    }

    pub fn depth_report(&self, outcomes: &[(String, Outcome)]) -> (Vec<DepthRow>, Vec<DepthRow>) {
        let outcome_of: BTreeMap<&str, &Outcome> = outcomes
            .iter()
            .map(|(key, outcome)| (key.as_str(), outcome))
            .collect();
        let mut chapters = Vec::new();
        let mut tracks: BTreeMap<String, DepthRow> = BTreeMap::new();
        for chapter in &self.chapters {
            let mut row = DepthRow {
                name: chapter.chapter.clone(),
                ..DepthRow::default()
            };
            for example in &chapter.examples {
                let excluded = matches!(
                    outcome_of.get(example.key.as_str()),
                    Some(Outcome::Excluded(_))
                );
                if example.expectation != Expectation::Valid || excluded {
                    continue;
                }
                let depth = self.depth_of(chapter, example);
                let passed = matches!(outcome_of.get(example.key.as_str()), Some(Outcome::Pass));
                let owner = self.chapter_owner(chapter);
                let track = tracks.entry(owner.clone()).or_insert_with(|| DepthRow {
                    name: owner,
                    ..DepthRow::default()
                });
                for target in [&mut row, track] {
                    target.valid += 1;
                    target.passed += usize::from(passed);
                    target.checks += usize::from(depth.checks);
                    target.lowers += usize::from(depth.lowers);
                    target.validates += usize::from(depth.validates);
                    target.own_code += usize::from(depth.own_code);
                }
            }
            chapters.push(row);
        }
        let mut tracks: Vec<DepthRow> = tracks.into_values().collect();
        tracks.sort_by_key(|row| track_number(&row.name));
        (chapters, tracks)
    }
}

fn track_number(name: &str) -> (u8, u32) {
    match name
        .strip_prefix('T')
        .and_then(|number| number.parse().ok())
    {
        Some(number) => (0, number),
        None => (1, 0),
    }
}

pub fn render_depth(heading: &str, rows: &[DepthRow], total_label: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| {heading} | Valid | Pass | Checks | Lowers | Validates | Own code |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|");
    let mut total = DepthRow::default();
    for row in rows.iter().filter(|row| row.valid > 0) {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            row.name, row.valid, row.passed, row.checks, row.lowers, row.validates, row.own_code
        );
        total.valid += row.valid;
        total.passed += row.passed;
        total.checks += row.checks;
        total.lowers += row.lowers;
        total.validates += row.validates;
        total.own_code += row.own_code;
    }
    let _ = writeln!(
        out,
        "| {total_label} | {} | {} | {} | {} | {} | {} |",
        total.valid, total.passed, total.checks, total.lowers, total.validates, total.own_code
    );
    out
}
